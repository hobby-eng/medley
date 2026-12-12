//! Render the actual Slint components with synthetic images, without a display server.
use slint::{
    ComponentHandle, ModelRc, PhysicalSize, PlatformError, SharedString, VecModel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::rc::Rc;
slint::slint! {
    #[edition = "1.19"]
    import { Main, PhotoRow, FolderRow, Cell, Theme } from "../ui/app.slint";
    export { Main, PhotoRow, FolderRow, Cell, Theme }
}
#[path = "../src/workspaces/stegocode/layout_check.rs"]
mod layout_check;
struct SnapshotPlatform(Rc<MinimalSoftwareWindow>);
impl Platform for SnapshotPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}
fn names(items: impl Iterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        items.map(SharedString::from).collect::<Vec<_>>(),
    ))
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--native-frame") {
        return native_frame();
    }
    let output = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .ok_or("Pass a new output directory")?;
    std::fs::create_dir(&output)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SnapshotPlatform(window.clone())))?;
    let ui = Main::new()?;
    let width = match std::env::args_os().nth(2) {
        Some(value) => value
            .to_str()
            .ok_or("Width must be an integer")?
            .parse::<u32>()?,
        None => 1060,
    };
    if !(960..=4096).contains(&width) {
        return Err("Width must be between 960 and 4096".into());
    }
    let height = std::env::args()
        .nth(3)
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(800);
    if !(720..=2160).contains(&height) {
        return Err("Height must be between 720 and 2160".into());
    }
    window.set_size(PhysicalSize::new(width, height));
    ui.set_mode_options(names(stego_core::Mode::ALL.iter().map(|m| m.name().into())));
    ui.set_model_options(names(
        stego_core::CostModel::ALL.iter().map(|m| m.name().into()),
    ));
    ui.set_rule_options(names(
        stego_core::SiteRule::ALL.iter().map(|m| m.name().into()),
    ));
    ui.set_length_options(names(
        stego_core::Length::ALL.iter().map(|m| m.name().into()),
    ));
    ui.set_rate_options(names(
        ["0.010", "0.020", "0.050", "0.100"]
            .into_iter()
            .map(str::to_owned),
    ));
    ui.set_memory_options(names((0..30).map(|n| {
        format!(
            "{n} · {} MiB",
            stego_core::WorkFactor::new(0, n)
                .map(|w| w.memory_kib() / 1024)
                .unwrap_or(0)
        )
    })));
    let cells = |pairs: &[(&str, &str)]| {
        ModelRc::new(VecModel::from(
            pairs
                .iter()
                .map(|(label, value)| Cell {
                    label: (*label).into(),
                    value: (*value).into(),
                    note: "Synthetic display fixture".into(),
                    warn: false,
                })
                .collect::<Vec<_>>(),
        ))
    };
    ui.set_method_cells(cells(&[
        ("Mode", "Nested"),
        ("Secret layer", "Padding"),
        ("Cost model", "J-UNIWARD"),
        ("Site rule", "grow1"),
        ("Trellis", "h = 10"),
        ("Rate", "0.050"),
        ("Length", "auto"),
    ]));
    ui.set_key_cells(cells(&[
        ("Set", "Any 2 of 3"),
        ("Secret stretch", "PIM 0 · L0"),
        ("Keys", "HKDF-SHA-256"),
        ("Cipher", "XChaCha20"),
        ("Check", "Read-back"),
        ("Self-test", "Passed"),
        ("Protection", "SPC 0.4.1"),
    ]));
    ui.set_photo_cells(cells(&[
        ("Container", "Baseline"),
        ("Coefficients", "0.9 M AC"),
        ("Restart", "None"),
        ("After image", "None"),
        ("Room", "3.4 KiB"),
        ("Memory", "0.2 GB"),
        ("Notices", "None"),
    ]));
    ui.set_capacity_total("3481 B".into());
    ui.set_capacity_used("32 B".into());
    ui.set_capacity_free("3449 B".into());
    ui.set_browser_native_preview(true);
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(480, 320);
    for (i, p) in buffer.make_mut_slice().iter_mut().enumerate() {
        let x = (i % 480) as u8;
        let y = (i / 480) as u8;
        *p = slint::Rgba8Pixel::new(x, y, 90, 255);
    }
    let photo = slint::Image::from_rgba8(buffer);
    let rows = (0..4)
        .map(|n| PhotoRow {
            name: format!("Photo-{:02}.jpg", n + 1).into(),
            thumb: photo.clone(),
            format: "Baseline 4:4:4".into(),
            dims: "1024 × 1024".into(),
            size: "1.2 MiB".into(),
            room: "3.4 KiB".into(),
            status: "ready".into(),
            ok: true,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    ui.set_browser_rows(ModelRc::new(VecModel::from(rows.clone())));
    ui.set_browser_selected(0);
    ui.set_folders(ModelRc::new(VecModel::from(vec![
        FolderRow {
            name: "Pictures".into(),
            path: "/public/Pictures".into(),
            depth: 0,
            selected: false,
        },
        FolderRow {
            name: "Public fixtures".into(),
            path: "/public/Pictures/fixtures".into(),
            depth: 1,
            selected: true,
        },
        FolderRow {
            name: "Landscapes".into(),
            path: "/public/Pictures/landscapes".into(),
            depth: 1,
            selected: false,
        },
    ])));
    ui.set_tags(names(
        ["Landscape", "Travel", "Reference"]
            .into_iter()
            .map(str::to_owned),
    ));

    ui.set_browser_location("Pictures / Public fixtures".into());
    ui.set_browser_preview(photo.clone());
    ui.set_edit_preview(photo.clone());
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    ui.set_preview(photo);
    ui.set_preview_caption("Photo-01.jpg · 1024 × 1024".into());
    ui.set_photo_count(4);
    ui.set_count_text("4 photos · 4 ready".into());
    ui.set_protection("Layout fixture — no secrets".into());
    ui.set_payload_label("A deliberately very long public fixture filename.bin · 32 B".into());
    ui.set_mode_i(2);
    ui.set_kind(1);
    ui.set_fit_text(
        "Fits at selected rate\nSecret: 32 B / 3.4 KiB\nEstimate; writing verifies the result."
            .into(),
    );
    assert_eq!(ui.get_workspace(), 0, "startup must be the viewer");
    let weak = ui.as_weak();
    ui.on_enter_private(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_workspace(2);
        }
    });
    ui.show()?;
    use slint::platform::{Key, WindowEvent};
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::F5.into(),
    });
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::F5.into(),
    });
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(ui.get_workspace(), 2, "Ctrl+F5 must request private entry");

    for (theme, name) in [(3, "gray"), (4, "light"), (1, "night")] {
        if std::env::args()
            .nth(4)
            .is_some_and(|selected| selected != name)
        {
            continue;
        }
        ui.global::<Theme>().set_v(theme);
        for (workspace, view, depth, tab, suffix) in [
            (0, 2, 0, 0, "grid"),
            (0, 3, 0, 0, "preview"),
            (0, 3, 0, 0, "preview-no-menu"),
            (0, 1, 0, 0, "table"),
            (0, 0, 0, 0, "list"),
            (1, 3, 0, 0, "edit"),
            (2, 1, 0, 0, "stego"),
            (2, 1, 1, 0, "stego-advanced"),
            (2, 1, 1, 1, "recover-advanced"),
        ] {
            ui.set_workspace(workspace);
            ui.set_menu_visible(suffix != "preview-no-menu");
            ui.set_browser_view(view);
            ui.set_depth(depth);
            ui.set_tab(tab);
            let pixels = ui.window().take_snapshot()?;
            image::save_buffer(
                output.join(format!("{name}-{suffix}.png")),
                pixels.as_bytes(),
                pixels.width(),
                pixels.height(),
                image::ColorType::Rgba8,
            )?;
        }
    }
    ui.global::<Theme>().set_v(3);
    ui.set_workspace(2);
    ui.set_tab(0);
    layout_check::check(&ui, Some(&output))?;
    ui.on_password_entropy(|kind, count, _, _, _, _, _| {
        let size: f64 = if kind == 1 { 7776.0 } else { 79.0 };
        format!(
            "Generator entropy: ≈ {:.1} bits",
            f64::from(count) * size.log2()
        )
        .into()
    });
    for (kind, name) in [(1, "password-words"), (2, "password-characters")] {
        ui.set_generator_kind(kind);
        ui.set_generator_count(if kind == 1 { 6 } else { 24 });
        ui.invoke_show_generator(0);
        ui.set_generated_lines(slint::ModelRc::new(slint::VecModel::from(vec![
            slint::SharedString::from("public layout fixture password"),
        ])));
        ui.set_generator_status(
            "Copy requested. Clipboard history may retain the password.".into(),
        );
        let pixels = ui.window().take_snapshot()?;
        image::save_buffer(
            output.join(format!("{name}.png")),
            pixels.as_bytes(),
            pixels.width(),
            pixels.height(),
            image::ColorType::Rgba8,
        )?;
        ui.invoke_close_generator();
    }
    ui.set_memory_limits("This window: 8 MiB soft / 8 MiB hard. The new limit applies only to the new window and its workers.".into());
    ui.set_memory_result("No secret state is transferred to the new window.".into());
    ui.invoke_show_memory_preparation();
    let pixels = ui.window().take_snapshot()?;
    image::save_buffer(
        output.join("memory-preparation.png"),
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )?;
    ui.invoke_hide_memory_preparation();
    ui.invoke_hide_leave_prompt();
    ui.invoke_close_generator();
    ui.set_workspace(0);
    ui.set_menu_visible(true);
    let _ = ui.window().take_snapshot()?;
    let position = slint::LogicalPosition::new(138., 78.);
    for event in [
        slint::platform::WindowEvent::PointerPressed {
            position,
            button: slint::platform::PointerEventButton::Left,
        },
        slint::platform::WindowEvent::PointerReleased {
            position,
            button: slint::platform::PointerEventButton::Left,
        },
    ] {
        ui.window().dispatch_event(event);
    }
    let pixels = ui.window().take_snapshot()?;
    image::save_buffer(
        output.join("view-menu.png"),
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )?;
    for (index, point) in std::env::args().skip(5).enumerate() {
        let (x, y) = point.split_once(',').ok_or("Expected x,y probe point")?;
        let position = slint::LogicalPosition::new(x.parse()?, y.parse()?);
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::PointerPressed {
                position,
                button: slint::platform::PointerEventButton::Left,
            });
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::PointerReleased {
                position,
                button: slint::platform::PointerEventButton::Left,
            });
        let pixels = ui.window().take_snapshot()?;
        image::save_buffer(
            output.join(format!("menu-step-{index}.png")),
            pixels.as_bytes(),
            pixels.width(),
            pixels.height(),
            image::ColorType::Rgba8,
        )?;
    }
    println!("Final appearance: {}", ui.global::<Theme>().get_v());
    Ok(())
}

// Inspect the real backend decorations; an offscreen render cannot establish their absence.
fn native_frame() -> Result<(), Box<dyn std::error::Error>> {
    use slint::winit_030::WinitWindowAccessor;
    let output = std::env::args_os()
        .nth(2)
        .map(std::path::PathBuf::from)
        .ok_or("Pass a new output directory")?;
    std::fs::create_dir(&output)?;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let ui = Main::new()?;
    let closed = Rc::new(std::cell::Cell::new(false));
    let close_seen = closed.clone();
    ui.window().on_close_requested(move || {
        close_seen.set(true);
        slint::CloseRequestResponse::KeepWindowShown
    });
    let result = Rc::new(std::cell::RefCell::new(None));
    let outcome = result.clone();
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(500), move || {
        let check = || -> Result<(), String> {
            let ui = weak.upgrade().ok_or("Window disappeared")?;
            if ui.window().with_winit_window(|w| w.is_decorated()) != Some(false) {
                return Err("Native window decorations are still enabled".into());
            }
            let pixels = ui.window().take_snapshot().map_err(|e| e.to_string())?;
            image::save_buffer(
                output.join("native-window.png"),
                pixels.as_bytes(),
                pixels.width(),
                pixels.height(),
                image::ColorType::Rgba8,
            )
            .map_err(|e| e.to_string())?;
            ui.window()
                .dispatch_event_with_result(slint::platform::WindowEvent::CloseRequested)
                .map_err(|e| e.to_string())?;
            if !closed.get() || !ui.window().is_visible() {
                return Err("Close request bypassed its veto handler".into());
            }
            Ok(())
        };
        *outcome.borrow_mut() = Some(check());
        let _ = slint::quit_event_loop();
    });
    ui.run()?;
    result
        .borrow_mut()
        .take()
        .ok_or("Native check did not run")??;
    println!("Native decorations disabled; close-request veto preserved.");
    Ok(())
}
