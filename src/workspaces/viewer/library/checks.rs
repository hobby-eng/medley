//! Checks of the library state driven through the workers' events, without a window system:
//! the immediate preview, listing, facts, thumbnails, sorting and an interrupted listing.
use super::*;
use crate::files::thumbnails::Size;
use io::{Facts, thumbnails::Thumb};
use slint::{Model, SharedPixelBuffer};

/// A library holding one photo with a 4 × 3 thumbnail. Its requests go to `requests`; its
/// thumbnail threads send to `events`.
fn library(requests: mpsc::Sender<Request>, events: &mpsc::Sender<Event>) -> Library {
    let counters = Counters {
        scan: Arc::new(AtomicU64::new(1)),
        selection: Arc::new(AtomicU64::new(0)),
        tone: Arc::new(AtomicU64::new(0)),
        subfolders: Arc::default(),
        frame: Arc::default(),
    };
    let thumbnails = Thumbnails::start(events, counters.scan.clone()).unwrap();
    let mut items = Catalogue::default();
    items.add("public.jpg".into());
    items[0].row.thumb = Image::from_rgba8(SharedPixelBuffer::new(4, 3));
    items[0].thumb = Some(Size::Large);
    Library {
        labelling: HashMap::new(),
        rows: Rc::new(VecModel::default()),
        events: events.clone(),
        turns_seen: crate::turns::Seen::now(),
        preview_ready: false,
        preview_upright: false,
        preview_pixels: None,
        photo_size: None,
        frames: (0, 1),
        cine: None,
        stopped: false,
        #[cfg(feature = "medical")]
        contrast: super::contrast::State::default(),
        #[cfg(feature = "medical")]
        planes: None,
        batching: super::batch::Batching::default(),
        items,
        visible: vec![0],
        position: vec![Some(0)],
        layout: lines::Layout::default(),
        lines: Rc::new(VecModel::default()),
        residency: residency::Residency::default(),
        holding: HashSet::from([0]),
        thumbnails,
        taken: 0,
        order_due: false,
        ordered: Instant::now(),
        tree: tree::Tree::default(),
        open_folder: None,
        selected: None,
        #[cfg(feature = "medical")]
        measuring: measuring::Measuring::default(),
        meta_photo: None,
        meta_forms: Default::default(),
        meta_all: Vec::new(),
        meta_shown: None,
        #[cfg(feature = "subject")]
        subject: super::jobs::Job::default(),
        comparison: std::sync::Arc::default(),
        association_types: Vec::new(),
        scanners: Vec::new(),
        scan_folder: None,
        scan_pages: 0,
        aligning: std::cell::RefCell::default(),
        scan_albums: Vec::new(),
        scan_chosen: None,
        scanning: false,
        scan_stop: std::sync::Arc::default(),
        chosen: false,
        shift_from: None,
        showing: true,
        duplicates: None,
        narrow: None,
        folded: std::collections::HashSet::new(),
        person_names: std::collections::HashMap::new(),
        group_keys: Vec::new(),
        organizing: organize::Organizing::new(None),
        opener: Rc::new(|_| {}),
        programs: actions::Programs::default(),
        targets: Vec::new(),
        counters,
        requests,
        #[cfg(feature = "faces")]
        faces: super::faces::State::new(std::sync::mpsc::channel().0),
        side: super::split::Side::new(),
        map: super::map::Map::new(),
        #[cfg(feature = "music")]
        music: super::music::State::new(),
        #[cfg(feature = "books")]
        books: super::books::State::new(),
        #[cfg(feature = "ocr")]
        ocr: super::ocr::State::new(),
        #[cfg(feature = "translate")]
        translation: super::translate::State::new(),
        printing: None,
        canvas: None,
        canvases: 0,
        compared: std::cell::RefCell::default(),
        comparing: std::cell::RefCell::default(),
        dropped: Vec::new(),
        to_trash: Vec::new(),
        trashing: std::collections::HashSet::new(),
    }
}

fn preview_size(ui: &Main) -> (u32, u32) {
    let size = ui.get_browser_preview().size();
    (size.width, size.height)
}

pub(in super::super) fn check_immediate_preview(ui: &Main) {
    let (requests, receive) = mpsc::channel();
    let (events, from_threads) = mpsc::channel();
    let mut library = library(requests, &events);
    library.select(ui, 0);
    assert_eq!(preview_size(ui), (4, 3));
    assert!(!ui.get_browser_native_preview());
    assert!(matches!(receive.try_recv(), Ok(Request::Select(1, _))));
    library.event(ui, Event::Preview(0, SharedPixelBuffer::new(8, 6), true));
    assert_eq!(preview_size(ui), (4, 3), "a stale preview is dropped");
    library.event(ui, Event::Preview(1, SharedPixelBuffer::new(8, 6), true));
    assert_eq!(preview_size(ui), (8, 6));
    check_listing(ui, &mut library, &receive);
    check_sorting(ui, &mut library);
    check_interrupted_listing(ui, &mut library, &receive, &from_threads);
}

fn thumbnail(number: u64, path: &str) -> Event {
    Event::Thumbnail(Box::new(Thumb {
        number,
        path: path.into(),
        size: Size::Large,
        pixels: SharedPixelBuffer::new(4, 3),
        dims: Some((4, 3)),
        upright: false,
    }))
}

fn facts(g: u64, path: &str, date: &str, bytes: u64) -> Event {
    Event::Facts(
        g,
        vec![Facts {
            path: path.into(),
            bytes: Some(bytes),
            date: date.into(),
            modified: date.into(),
            dims: Some((9, 9)),
            position: None,
            labels: None,
            turn: 0,
            #[cfg(feature = "medical")]
            scan: None,
        }],
    )
}

fn check_listing(ui: &Main, library: &mut Library, receive: &mpsc::Receiver<Request>) {
    library.event(ui, Event::Folder(1, "public-folder".into()));
    library.event(
        ui,
        Event::Listed(1, vec!["new.jpg".into(), "broken.png".into()]),
    );
    assert_eq!(ui.get_browser_rows().row_count(), 2);
    assert_eq!(library.items[0].row.dims.as_str(), "Loading…");
    assert!(matches!(
        receive.try_recv(),
        Ok(Request::BackgroundSelect(_, _))
    ));
    // By name, broken.png comes first and new.jpg second.
    library.select(ui, 1);
    assert!(matches!(receive.try_recv(), Ok(Request::Select(_, _))));
    let model = ui.get_browser_rows();
    library.event(ui, facts(1, "new.jpg", "2024-01-02 10:00", 1024));
    library.event(ui, thumbnail(1, "new.jpg"));
    assert_eq!(ui.get_browser_rows(), model, "rows change in place");
    assert_eq!(
        preview_size(ui),
        (4, 3),
        "the thumbnail stands in for the preview"
    );
    assert_eq!(library.items[0].row.dims.as_str(), "4 × 3");
    assert_eq!(library.items[0].row.size.as_str(), "1.0 KiB");
    assert_eq!(library.taken, 1);
    library.event(
        ui,
        Event::Unreadable(2, "broken.png".into(), "Invalid public fixture".into()),
    );
    assert_eq!(library.items[1].row.dims.as_str(), "Unavailable");
    assert!(library.items[1].failed, "it is not asked for again");
    library.event(ui, facts(0, "new.jpg", "1999-01-01 00:00", 1));
    library.event(ui, thumbnail(3, "gone.jpg"));
    assert_eq!(
        library.items[0].date, "2024-01-02 10:00",
        "stale facts are dropped"
    );
    assert_eq!(library.taken, 3);
}

fn check_sorting(ui: &Main, library: &mut Library) {
    library.event(ui, Event::Listed(1, vec!["a-late.jpg".into()]));
    library.event(ui, facts(1, "a-late.jpg", "2025-05-05 05:05", 9));
    let first = |ui: &Main| ui.get_browser_rows().row_data(0).map(|row| row.name);
    ui.set_browser_sort(0);
    library.refresh(ui);
    assert_eq!(first(ui).as_deref(), Some("a-late.jpg"));
    ui.set_browser_sort(1);
    library.refresh(ui);
    assert_eq!(
        first(ui).as_deref(),
        Some("broken.png"),
        "no date sorts first"
    );
    ui.set_browser_sort(2);
    library.refresh(ui);
    assert_eq!(first(ui).as_deref(), Some("broken.png"));
    ui.set_query("late".into());
    library.refresh(ui);
    assert_eq!(ui.get_browser_rows().row_count(), 1);
    ui.set_query("".into());
    ui.set_browser_sort(0);
    library.refresh(ui);
}

fn check_interrupted_listing(
    ui: &Main,
    library: &mut Library,
    receive: &mpsc::Receiver<Request>,
    from_threads: &mpsc::Receiver<Event>,
) {
    while receive.try_recv().is_ok() {}
    library.event(ui, Event::Listed(1, vec!["pending.jpg".into()]));
    library.counters.scan.store(2, Ordering::Relaxed);
    library.event(ui, Event::ScanAborted(1, "stale cancellation".into()));
    library.event(
        ui,
        Event::ScanAborted(2, "Folder selection cancelled".into()),
    );
    assert!(
        receive.try_recv().is_err(),
        "nothing is listed again from disk"
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let event = from_threads
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the facts of the waiting photos in the current generation");
        if let Event::Facts(2, facts) = event {
            assert!(
                facts
                    .iter()
                    .any(|f| f.path == std::path::Path::new("pending.jpg"))
            );
            break;
        }
    }
}
