//! Two fingers spread or pinched on a touchpad, which winit does not report on Linux: Medley
//! listens for the pinch through Wayland's pointer gestures on a connection of its own over
//! winit's display, and turns each change into a zoom step at the pointer, which the window gets
//! as the wheel turned with Ctrl held, so every view zooms as the wheel zooms it. Nothing else of
//! the pointer is used, and the connection reads only this window's pinches.
use super::wayland::{MOST_SEATS, guest, release_seats};
use slint::winit_030::winit::{event_loop::OwnedDisplayHandle, window::Window};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::ObjectId,
    protocol::{wl_pointer, wl_registry, wl_seat},
};
use wayland_protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_pinch_v1, zwp_pointer_gestures_v1,
};

/// A zoom factor pinched, with the pointer's place in the window's logical pixels.
pub(super) type Step = (f64, (f64, f64));

/// The pinches over the window, as zoom steps.
pub(super) struct Pinches {
    queue: EventQueue<State>,
    state: State,
    connection: Connection,
    // Fields drop in declaration order: the real display stays until the proxies are gone.
    _display_owner: OwnedDisplayHandle,
}

/// A seat's pointer of this connection, with its pinch once the compositor offers gestures.
struct Pointer {
    seat: ObjectId,
    pointer: wl_pointer::WlPointer,
    pinch: Option<zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1>,
}

impl Pointer {
    fn release(self) {
        if let Some(pinch) = self.pinch {
            pinch.destroy();
        }
        if self.pointer.version() >= 3 {
            self.pointer.release();
        }
    }
}

#[derive(Default)]
struct State {
    surface: usize,
    gestures: Option<zwp_pointer_gestures_v1::ZwpPointerGesturesV1>,
    seats: Vec<wl_seat::WlSeat>,
    pointers: Vec<Pointer>,
    /// The pointer is over this window, at `position`, in the window's logical pixels.
    over: bool,
    position: (f64, f64),
    /// The scale the pinch under way had last; none while no pinch over the window goes on.
    last: Option<f64>,
    /// The zoom factors waiting, each with the pointer's place.
    steps: Vec<Step>,
}

impl Pinches {
    /// Listens for pinches over `window`; `None` off Wayland.
    pub fn new(window: &Window, owner: OwnedDisplayHandle) -> Result<Option<Self>, String> {
        let Some((connection, surface)) = guest(window, &owner)? else {
            return Ok(None);
        };
        let queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        connection.flush().map_err(|e| e.to_string())?;
        Ok(Some(Self {
            queue,
            state: State {
                surface,
                ..State::default()
            },
            connection,
            _display_owner: owner,
        }))
    }

    /// The zoom factors pinched since the last call, each with the pointer's place. Only this
    /// connection's queue is dispatched; winit reads the shared socket.
    pub fn poll(&mut self) -> Result<Vec<Step>, String> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| e.to_string())?;
        self.connection.flush().map_err(|e| e.to_string())?;
        Ok(std::mem::take(&mut self.state.steps))
    }
}

impl State {
    /// A pinch for every pointer, once the compositor offers gestures.
    fn hook(&mut self, qh: &QueueHandle<Self>) {
        if let Some(gestures) = &self.gestures {
            for hooked in self.pointers.iter_mut().filter(|p| p.pinch.is_none()) {
                hooked.pinch = Some(gestures.get_pinch_gesture(&hooked.pointer, qh, ()));
            }
        }
    }

    /// Whether `surface` is this window's.
    fn ours(&self, surface: &impl Proxy) -> bool {
        surface.id().as_ptr() as usize == self.surface
    }
}

impl Drop for Pinches {
    fn drop(&mut self) {
        for pointer in self.state.pointers.drain(..) {
            pointer.release();
        }
        if let Some(gestures) = self.state.gestures.take()
            && gestures.version() >= 2
        {
            gestures.release();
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
            if interface == "zwp_pointer_gestures_v1" && state.gestures.is_none() {
                state.gestures = Some(registry.bind(name, version.min(3), qh, ()));
                state.hook(qh);
            } else if interface == "wl_seat" && state.seats.len() < MOST_SEATS {
                state
                    .seats
                    .push(registry.bind(name, version.min(5), qh, ()));
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        else {
            return;
        };
        let has = state.pointers.iter().position(|p| p.seat == seat.id());
        match (capabilities.contains(wl_seat::Capability::Pointer), has) {
            (true, None) => {
                state.pointers.push(Pointer {
                    seat: seat.id(),
                    pointer: seat.get_pointer(qh, ()),
                    pinch: None,
                });
                state.hook(qh);
            }
            // A pointer the seat no longer has is given back; a new one comes when it returns.
            (false, Some(i)) => {
                state.pointers.swap_remove(i).release();
                state.over = false;
                state.last = None;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                state.over = state.ours(&surface);
                state.position = (surface_x, surface_y);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => state.position = (surface_x, surface_y),
            wl_pointer::Event::Leave { .. } => {
                state.over = false;
                state.last = None;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwp_pointer_gestures_v1::ZwpPointerGesturesV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &zwp_pointer_gestures_v1::ZwpPointerGesturesV1,
        _: zwp_pointer_gestures_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1,
        event: zwp_pointer_gesture_pinch_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_pointer_gesture_pinch_v1::Event::Begin { surface, .. } => {
                state.last = (state.over && state.ours(&surface)).then_some(1.0);
            }
            zwp_pointer_gesture_pinch_v1::Event::Update { scale, .. } => {
                if let Some(last) = state.last
                    && scale.is_finite()
                    && scale > 0.0
                    && last > 0.0
                {
                    state.steps.push((scale / last, state.position));
                    state.last = Some(scale);
                }
            }
            zwp_pointer_gesture_pinch_v1::Event::End { .. } => state.last = None,
            _ => {}
        }
    }
}

/// The wheel's turn, in logical pixels, that zooms by `factor` as Medley's views zoom: a notch
/// of 60 pixels by a quarter.
pub(super) fn turn_for(factor: f64) -> f64 {
    60.0 * factor.ln() / 1.25_f64.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinch_turns_the_wheel_as_much_as_it_zooms() {
        assert!((turn_for(1.25) - 60.0).abs() < 1e-9);
        assert!((turn_for(1.0 / 1.25) + 60.0).abs() < 1e-9);
        assert_eq!(turn_for(1.0), 0.0);
    }
}
