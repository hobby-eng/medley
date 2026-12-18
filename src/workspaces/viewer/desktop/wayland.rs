//! File-only Wayland drop adapter for winit 0.30, which has no Wayland DnD receiver.
//! No clipboard reads, network URLs, drag sources, or permission changes.
#![allow(
    unsafe_code,
    reason = "Borrow winit's live libwayland display without owning or closing it"
)]
use slint::winit_030::winit::{
    event_loop::OwnedDisplayHandle,
    raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle},
    window::Window,
};
use std::{
    collections::HashSet,
    io::Read,
    os::{
        fd::AsFd,
        unix::{ffi::OsStringExt, net::UnixStream},
    },
    path::PathBuf,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    backend::ObjectId,
    protocol::{wl_data_device, wl_data_device_manager, wl_data_offer, wl_registry, wl_seat},
};
const MAX_BYTES: usize = 64 * 1024;
const MAX_OFFERS: usize = 16;
/// The most seats a connection of Medley's own looks at.
pub(super) const MOST_SEATS: usize = 16;

/// Gives back the seats bound on a connection of Medley's own.
pub(super) fn release_seats(seats: &mut Vec<wl_seat::WlSeat>) {
    for seat in seats.drain(..) {
        if seat.version() >= 5 {
            seat.release();
        }
    }
}
const MAX_FILES: usize = 256;
const MIME: &str = "text/uri-list";

pub(super) struct Receiver {
    queue: EventQueue<State>,
    state: State,
    connection: Connection,
    // Fields drop in declaration order: retain the real display until all guest proxies are gone.
    _display_owner: OwnedDisplayHandle,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Context {
    pub workspace: i32,
    pub epoch: u64,
    pub routing: u64,
    pub mode: i32,
    pub tab: i32,
    pub kind: i32,
    pub decoy_kind: i32,
}
pub(super) struct Batch {
    pub context: Context,
    pub paths: Vec<PathBuf>,
    pub position: (f64, f64),
}
pub(super) fn display_owner() -> Result<std::sync::mpsc::Receiver<OwnedDisplayHandle>, String> {
    let (send, receive) = std::sync::mpsc::channel();
    slint::winit_030::invoke_from_active_event_loop(move |event_loop| {
        let _ = send.send(event_loop.owned_display_handle());
    })
    .map_err(|e| e.to_string())?;
    Ok(receive)
}
struct State {
    position: (f64, f64),
    surface: usize,
    context: Context,
    accepting: bool,
    copy: HashSet<ObjectId>,
    manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    seats: Vec<wl_seat::WlSeat>,
    devices: Vec<wl_data_device::WlDataDevice>,
    offers: Vec<wl_data_offer::WlDataOffer>,
    uri: HashSet<ObjectId>,
    active: Option<wl_data_offer::WlDataOffer>,
    transfer: Option<Transfer>,
    error: Option<String>,
}
struct Transfer {
    position: (f64, f64),
    context: Context,
    offer: wl_data_offer::WlDataOffer,
    stream: UnixStream,
    bytes: Vec<u8>,
    started: Instant,
}
/// A connection of Medley's own over winit's live Wayland display, for the window's surface,
/// and the surface's address; `None` off Wayland. The caller keeps `owner` for as long as the
/// connection and its proxies live, and drops it after them.
pub(super) fn guest(
    window: &Window,
    owner: &OwnedDisplayHandle,
) -> Result<Option<(Connection, usize)>, String> {
    let display = owner.display_handle().map_err(|e| e.to_string())?.as_raw();
    let surface = window.window_handle().map_err(|e| e.to_string())?.as_raw();
    let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) =
        (display, surface)
    else {
        return Ok(None);
    };
    let window_display = window.display_handle().map_err(|e| e.to_string())?.as_raw();
    if window_display != RawDisplayHandle::Wayland(display) {
        return Err("Window and Wayland display do not match.".into());
    }
    // SAFETY: the caller's owner retains the live winit connection, including after an event-loop
    // error; it drops after the guest queue, proxies and backend. Guest mode neither owns nor
    // disconnects wl_display.
    let backend = unsafe {
        wayland_client::backend::Backend::from_foreign_display(display.display.as_ptr().cast())
    };
    Ok(Some((
        Connection::from_backend(backend),
        surface.surface.as_ptr() as usize,
    )))
}

impl Receiver {
    pub fn new(
        window: &Window,
        owner: OwnedDisplayHandle,
        context: Context,
    ) -> Result<Option<Self>, String> {
        let Some((connection, surface)) = guest(window, &owner)? else {
            return Ok(None);
        };
        let queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        connection.flush().map_err(|e| e.to_string())?;
        Ok(Some(Self {
            queue,
            state: State {
                position: (0., 0.),
                surface,
                context,
                accepting: true,
                copy: HashSet::new(),
                manager: None,
                seats: Vec::new(),
                devices: Vec::new(),
                offers: Vec::new(),
                uri: HashSet::new(),
                active: None,
                transfer: None,
                error: None,
            },
            connection,
            _display_owner: owner,
        }))
    }
    pub fn ready(&self) -> bool {
        self.state.manager.is_some() && !self.state.devices.is_empty()
    }
    pub fn poll(&mut self, context: Context) -> Result<Option<Batch>, String> {
        if context != self.state.context {
            // Drain old, not-yet-dispatched Enter/Drop events without admitting them
            // under the new session. Also cancel transfers already in progress.
            self.state.accepting = false;
            self.state.cancel();
            self.queue
                .dispatch_pending(&mut self.state)
                .map_err(|e| e.to_string())?;
            self.state.cancel();
            self.state.context = context;
            self.state.accepting = true;
        }
        // Winit reads the shared display socket. Dispatch only this adapter's queue;
        // no blocking roundtrip/read is allowed on the GUI thread.
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| e.to_string())?;
        self.connection.flush().map_err(|e| e.to_string())?;
        if !self.ready() {
            return Ok(None);
        }
        if let Some(error) = self.state.error.take() {
            return Err(error);
        }
        let Some(mut transfer) = self.state.transfer.take() else {
            return Ok(None);
        };
        let result = transfer.read();
        match result {
            Ok(false) => {
                self.state.transfer = Some(transfer);
                Ok(None)
            }
            Ok(true) => {
                let paths = parse_uri_list(&transfer.bytes);
                let permitted = copy_permitted(
                    transfer.offer.version(),
                    self.state.copy.contains(&transfer.offer.id()),
                );
                if paths.is_ok() && permitted && transfer.offer.version() >= 3 {
                    transfer.offer.finish();
                }
                self.state.forget(&transfer.offer);
                transfer.offer.destroy();
                if !permitted || transfer.context != context {
                    return Ok(None);
                }
                paths.map(|paths| {
                    Some(Batch {
                        context: transfer.context,
                        position: transfer.position,
                        paths,
                    })
                })
            }
            Err(error) => {
                self.state.forget(&transfer.offer);
                transfer.offer.destroy();
                Err(error)
            }
        }
    }
}
fn copy_permitted(version: u32, confirmed: bool) -> bool {
    version < 3 || confirmed
}
impl Transfer {
    fn read(&mut self) -> Result<bool, String> {
        if self.started.elapsed() >= Duration::from_secs(3) {
            return Err("File drop timed out.".into());
        }
        let mut buffer = [0_u8; 4096];
        loop {
            match self.stream.read(&mut buffer) {
                Ok(0) => return Ok(true),
                Ok(n) => {
                    if self.bytes.len() + n > MAX_BYTES {
                        return Err("The dropped file list is too large.".into());
                    }
                    self.bytes.extend_from_slice(&buffer[..n]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(false),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("Cannot receive dropped files: {e}")),
            }
        }
    }
}
impl State {
    fn devices(&mut self, qh: &QueueHandle<Self>) {
        if let Some(manager) = &self.manager {
            for seat in &self.seats[self.devices.len()..] {
                self.devices.push(manager.get_data_device(seat, qh, ()));
            }
        }
    }
    fn forget(&mut self, offer: &wl_data_offer::WlDataOffer) {
        self.uri.remove(&offer.id());
        self.copy.remove(&offer.id());
        self.offers.retain(|known| known != offer);
    }
    fn cancel(&mut self) {
        self.leave();
        if let Some(transfer) = self.transfer.take() {
            self.forget(&transfer.offer);
            transfer.offer.destroy();
        }
    }
    fn leave(&mut self) {
        if let Some(offer) = self.active.take() {
            self.forget(&offer);
            offer.destroy();
        }
    }
}
impl Drop for Receiver {
    fn drop(&mut self) {
        self.state.cancel();
        for offer in self.state.offers.drain(..) {
            offer.destroy();
        }
        for device in self.state.devices.drain(..) {
            if device.version() >= 2 {
                device.release();
            }
        }
        release_seats(&mut self.state.seats);
        let _ = self.connection.flush();
    }
}
impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "wl_data_device_manager" && state.manager.is_none() {
                state.manager = Some(registry.bind(name, version.min(3), qh, ()));
            } else if interface == "wl_seat" && state.seats.len() < MOST_SEATS {
                state
                    .seats
                    .push(registry.bind(name, version.min(7), qh, ()));
            }
            state.devices(qh);
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_data_device_manager::WlDataDeviceManager,
        _: wl_data_device_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_offer::Event::Offer { mime_type }
                if mime_type == MIME && state.offers.contains(offer) =>
            {
                state.uri.insert(offer.id());
            }
            wl_data_offer::Event::Action { dnd_action } => {
                if dnd_action
                    == wayland_client::WEnum::Value(wl_data_device_manager::DndAction::Copy)
                {
                    state.copy.insert(offer.id());
                } else {
                    state.copy.remove(&offer.id());
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                if state.offers.len() < MAX_OFFERS {
                    state.offers.push(id);
                } else {
                    id.destroy();
                }
            }
            wl_data_device::Event::Enter {
                serial,
                surface,
                id,
                x,
                y,
            } => {
                state.leave();
                state.position = (x, y);
                if let Some(offer) = id {
                    if state.accepting
                        && surface.id().as_ptr() as usize == state.surface
                        && state.uri.contains(&offer.id())
                        && state.transfer.is_none()
                    {
                        offer.accept(serial, Some(MIME.into()));
                        if offer.version() >= 3 {
                            offer.set_actions(
                                wl_data_device_manager::DndAction::Copy,
                                wl_data_device_manager::DndAction::Copy,
                            );
                        }
                        state.active = Some(offer);
                    } else {
                        offer.accept(serial, None);
                        state.forget(&offer);
                        offer.destroy();
                    }
                }
            }
            wl_data_device::Event::Motion { x, y, .. } => state.position = (x, y),
            wl_data_device::Event::Leave => state.leave(),
            wl_data_device::Event::Drop => {
                if let Some(offer) = state.active.take() {
                    if !state.accepting
                        || !copy_permitted(offer.version(), state.copy.contains(&offer.id()))
                    {
                        state.forget(&offer);
                        offer.destroy();
                        return;
                    }
                    match UnixStream::pair().and_then(|(read, write)| {
                        read.set_nonblocking(true)?;
                        Ok((read, write))
                    }) {
                        Ok((stream, write)) => {
                            offer.receive(MIME.into(), write.as_fd());
                            state.transfer = Some(Transfer {
                                position: state.position,
                                context: state.context,
                                offer,
                                stream,
                                bytes: Vec::new(),
                                started: Instant::now(),
                            });
                        }
                        Err(e) => {
                            state.forget(&offer);
                            offer.destroy();
                            state.error = Some(format!("Cannot receive file drop: {e}"));
                        }
                    }
                }
            }
            // Clipboard offers are never read.
            wl_data_device::Event::Selection { id: Some(offer) } => {
                state.forget(&offer);
                offer.destroy();
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(State, wl_data_device::WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ())]);
}
fn parse_uri_list(bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    if bytes.len() > MAX_BYTES {
        return Err("The dropped file list is too large.".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Invalid file drop encoding.")?;
    let mut paths = Vec::new();
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let path = line
            .strip_prefix("file://localhost")
            .filter(|p| p.starts_with('/'))
            .or_else(|| line.strip_prefix("file://").filter(|p| p.starts_with('/')))
            .ok_or("Only local files can be dropped.")?;
        if path.contains(['?', '#']) {
            return Err("Invalid local file URI.".into());
        }
        let mut decoded = Vec::with_capacity(path.len());
        let mut chars = path.bytes();
        while let Some(byte) = chars.next() {
            if byte == b'%' {
                let high = chars
                    .next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or("Invalid URI escape.")?;
                let low = chars
                    .next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or("Invalid URI escape.")?;
                decoded.push((high * 16 + low) as u8);
            } else {
                decoded.push(byte);
            }
        }
        if decoded.contains(&0) {
            return Err("Invalid file path.".into());
        }
        if paths.len() == MAX_FILES {
            return Err("Drop at most 256 files at once.".into());
        }
        paths.push(PathBuf::from(std::ffi::OsString::from_vec(decoded)));
    }
    Ok(paths)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modern_offers_require_confirmed_copy() {
        assert!(!copy_permitted(3, false));
        assert!(copy_permitted(3, true));
        assert!(copy_permitted(2, false));
    }
    #[test]
    fn accepts_local_uri_lists_without_network_or_shell_interpretation() {
        assert_eq!(
            parse_uri_list(
                b"# list\r\nfile:///tmp/a%20b.jpg\r\nfile://localhost/tmp/%D1%84.jpg\r\n"
            )
            .unwrap(),
            vec![PathBuf::from("/tmp/a b.jpg"), PathBuf::from("/tmp/ф.jpg")]
        );
        for bad in [
            "https://example.com/a.jpg",
            "file://remote/a.jpg",
            "file:///tmp/%00.jpg",
            "file:///tmp/%Q0",
            "file:///tmp/a.jpg#fragment",
        ] {
            assert!(parse_uri_list(bad.as_bytes()).is_err());
        }
        assert!(parse_uri_list(&vec![b'a'; MAX_BYTES + 1]).is_err());
        assert!(parse_uri_list("file:///tmp/a.jpg\n".repeat(MAX_FILES + 1).as_bytes()).is_err());
    }
}
