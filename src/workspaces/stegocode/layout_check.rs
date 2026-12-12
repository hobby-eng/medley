//! Pointer regressions against the real layout; fixtures contain no private data.
use super::Main;
use slint::{
    ComponentHandle, LogicalPosition,
    platform::{PointerEventButton, WindowEvent},
};
use std::{cell::RefCell, collections::BTreeMap, path::Path, rc::Rc};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn snapshot(ui: &Main, output: Option<&Path>, name: &str) -> Result<()> {
    let pixels = ui.window().take_snapshot()?;
    if let Some(output) = output {
        image::save_buffer(
            output.join(name),
            pixels.as_bytes(),
            pixels.width(),
            pixels.height(),
            image::ColorType::Rgba8,
        )?;
    }
    Ok(())
}
fn click(ui: &Main, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
}
fn drag(ui: &Main, from: f32, to: f32) {
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: LogicalPosition::new(320., from),
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(320., to),
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: LogicalPosition::new(320., to),
        button: PointerEventButton::Left,
    });
}

pub(crate) fn check(ui: &Main, output: Option<&Path>) -> Result<()> {
    ui.set_workspace(0);
    ui.set_workspace(2);
    ui.set_tab(0);
    ui.set_mode_i(1);
    ui.set_kind(0);
    ui.set_decoy_kind(0);
    ui.set_depth(1);
    ui.set_menu_visible(true);
    ui.set_secrets_open(true);
    ui.set_selected(0);
    ui.set_carrier_list_height(240.);
    ui.set_carrier_details_height(160.);
    ui.window().set_size(slint::PhysicalSize::new(1060, 1200));
    ui.show()?;
    snapshot(ui, output, "focus-before.png")?;
    click(ui, 710., 384.);
    assert_eq!(
        ui.get_active_record(),
        0,
        "Secret password must activate its card"
    );
    click(ui, 710., 798.);
    assert_eq!(
        ui.get_active_record(),
        1,
        "Decoy password must activate its card"
    );
    snapshot(ui, output, "focus-decoy.png")?;
    click(ui, 710., 300.);
    assert_eq!(
        ui.get_active_record(),
        0,
        "Secret text must activate its card"
    );
    let message = ui.get_message_text();
    let decoy = ui.get_decoy_text();
    click(ui, 950., 212.);
    assert_eq!(ui.get_kind(), 1);
    assert_eq!(ui.get_decoy_kind(), 0);
    click(ui, 710., 212.);
    click(ui, 950., 626.);
    assert_eq!(ui.get_kind(), 0);
    assert_eq!(ui.get_decoy_kind(), 1);
    click(ui, 710., 626.);
    for key in [
        slint::platform::Key::RightArrow,
        slint::platform::Key::Return,
    ] {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
        assert_eq!(
            ui.get_decoy_kind(),
            1,
            "Enter must preserve the arrow-selected tab"
        );
    }
    click(ui, 710., 626.);
    assert_eq!(ui.get_message_text(), message);
    assert_eq!(ui.get_decoy_text(), decoy);
    snapshot(ui, output, "record-tabs.png")?;
    drag(ui, 514., 614.);
    assert_eq!(
        ui.get_carrier_list_height(),
        340.,
        "List divider follows the pointer"
    );
    snapshot(ui, None, "")?;
    drag(ui, 614., 200.);
    assert_eq!(
        ui.get_carrier_list_height(),
        128.,
        "List cannot collapse below a full row"
    );
    ui.set_carrier_list_height(240.);
    snapshot(ui, None, "")?;
    drag(ui, 686., 736.);
    assert_eq!(
        ui.get_carrier_details_height(),
        210.,
        "Details divider follows the pointer"
    );
    ui.set_carrier_details_height(160.);
    ui.window().set_size(slint::PhysicalSize::new(1060, 800));
    let geometry = Rc::new(RefCell::new(BTreeMap::new()));
    let reports = Rc::clone(&geometry);
    ui.on_report_drop_area(move |target, x, y, w, h| {
        reports.borrow_mut().insert(target, (x, y, w, h));
    });
    snapshot(ui, output, "workspace-top.png")?;
    // Scroll in the column gutter, outside nested list/detail scroll areas.
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(648., 650.),
        delta_x: 0.,
        delta_y: -620.,
    });
    snapshot(ui, output, "workspace-bottom.png")?;
    let areas = geometry.borrow();
    let carrier = areas
        .get(&1)
        .ok_or("Carrier geometry missing after scroll")?;
    let viewport = areas
        .get(&4)
        .ok_or("Clipped viewport geometry missing after scroll")?;
    assert!(
        carrier.1 < 0.,
        "The whole carrier panel must scroll, not just its list"
    );
    assert!(
        viewport.1 >= 95. && viewport.3 <= 705.,
        "Drop viewport must stay inside the visible workspace"
    );
    drop(areas);
    ui.on_report_drop_area(|_, _, _, _, _| {});
    ui.hide()?;
    ui.set_workspace(0);
    ui.set_selected(-1);
    ui.set_secrets_open(false);
    ui.window().set_size(slint::PhysicalSize::new(1060, 800));
    Ok(())
}
