//! The bars that View shows or hides, and Properties of a selected photo.
use super::super::{Command, Info, Main, MenuRows, Panels, System};
use super::{Outcome, press, wait};
use slint::{ComponentHandle, Model, platform::Key};

/// The menus show what this system offers: on Linux every feature, the background where the
/// desktop takes one.
pub(super) fn check_features(ui: &Main) -> Outcome {
    let system = ui.global::<System>();
    let features = crate::platform::features();
    assert_eq!(
        (
            system.get_chooser(),
            system.get_open_with(),
            system.get_send()
        ),
        (features.chooser, features.open_with, features.send)
    );
    assert_eq!(system.get_background(), features.background);
    // Tools shows Open in hex editor only where one is installed.
    assert_eq!(system.get_hex(), features.hex);
    let menus = ui.global::<MenuRows>();
    menus.invoke_open_menu(5);
    let hex = super::global_rows(menus.get_top())
        .iter()
        .any(|r| r.command == Command::OpenHex);
    assert_eq!(hex, features.hex, "the row follows the system");
    #[cfg(target_os = "linux")]
    assert!(features.chooser && features.trash && features.reveal);
    Ok(())
}

pub(super) fn check_bars(ui: &Main) -> Outcome {
    let shown = |command: Command| {
        let panels = ui.global::<Panels>();
        match command {
            Command::ToggleSearchBar => panels.get_search(),
            Command::ToggleToolbar => panels.get_toolbar(),
            Command::ToggleFilmstrip => panels.get_filmstrip(),
            _ => panels.get_status(),
        }
    };
    for command in [
        Command::ToggleSearchBar,
        Command::ToggleToolbar,
        Command::ToggleFilmstrip,
        Command::ToggleStatusBar,
    ] {
        assert!(shown(command));
        ui.invoke_run(command);
        assert!(!shown(command), "{command:?} hides its bar");
        ui.invoke_run(command);
        assert!(shown(command), "{command:?} shows it again");
    }
    Ok(())
}

pub(super) fn check_properties(ui: &Main) -> Outcome {
    ui.invoke_browser_select(2);
    wait(ui, "the properties of forest.jpg", |ui| {
        ui.global::<Info>()
            .get_rows()
            .iter()
            .any(|row| row.label.as_str() == "Name" && row.value.as_str() == "forest.jpg")
    })?;
    // The hash comes after the rest, in the File section.
    wait(ui, "the file's SHA-256", |ui| {
        ui.global::<Info>()
            .get_rows()
            .iter()
            .any(|row| row.label.as_str() == "SHA-256" && row.value.len() == 64)
    })?;
    let rows: Vec<(bool, String, String)> = ui
        .global::<Info>()
        .get_rows()
        .iter()
        .map(|row| (row.heading, row.label.to_string(), row.value.to_string()))
        .collect();
    let value = |label: &str| {
        rows.iter()
            .find(|(heading, l, _)| !heading && l == label)
            .map(|(_, _, v)| v.as_str())
    };
    let headings: Vec<&str> = rows
        .iter()
        .filter(|(heading, _, _)| *heading)
        .map(|(_, label, _)| label.as_str())
        .collect();
    assert_eq!(
        headings,
        ["File", "Image"],
        "a photo without EXIF has no camera section"
    );
    assert_eq!(value("Dimensions"), Some("64 × 48 px (0.0 MP)"));
    assert_eq!(value("Format"), Some("JPEG"));
    assert!(value("Coding").is_some_and(|c| c.contains("DCT")));
    assert!(value("Size").is_some_and(|s| s.contains("bytes")));
    // Each standard has its tab, and Find narrows the open one.
    let info = ui.global::<Info>();
    let tabs: Vec<String> = info.get_tabs().iter().map(|t| t.to_string()).collect();
    assert_eq!(tabs, ["File", "Image", "EXIF", "XMP", "Other", "Structure"]);
    info.set_tab(1);
    info.set_find("dimen".into());
    info.invoke_filter();
    let shown = |info: &Info| -> Vec<String> {
        info.get_shown()
            .iter()
            .map(|row| row.label.to_string())
            .collect()
    };
    assert_eq!(shown(&info), ["Dimensions"]);
    info.set_tab(2);
    info.set_find("".into());
    info.invoke_filter();
    assert_eq!(shown(&info), ["Note"], "a photo without EXIF says so");
    assert_eq!(info.get_open().as_str(), "EXIF");
    info.set_tab(0);
    info.invoke_filter();
    assert!(shown(&info).contains(&"SHA-256".to_owned()));
    Ok(())
}

/// After the photos were renamed, Properties describes the selected photo under its new name.
pub(super) fn check_properties_after_rename(ui: &Main) -> Outcome {
    let selected = usize::try_from(ui.get_browser_selected())?;
    let name = ui
        .get_browser_rows()
        .row_data(selected)
        .map(|row| row.name.to_string())
        .unwrap_or_default();
    assert!(name.starts_with("trip-"), "{name}");
    wait(ui, "the properties under the new name", |ui| {
        ui.global::<Info>()
            .get_rows()
            .iter()
            .any(|row| row.label.as_str() == "Name" && row.value.as_str() == name)
    })
}

/// Alt+Enter opens Properties over the list, which then holds the keyboard; it runs last.
pub(super) fn check_properties_key(ui: &Main) -> Outcome {
    let selected = ui.get_browser_selected();
    press(ui, &[Key::Alt], "\n");
    assert_eq!(
        ui.get_browser_selected(),
        selected,
        "the list stays as it was"
    );
    press(ui, &[Key::Control], "3");
    assert_ne!(ui.get_browser_view(), 1, "the open window takes the keys");
    Ok(())
}
