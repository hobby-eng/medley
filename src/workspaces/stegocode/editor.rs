//! Selection and shaping metadata; secret edits remain inside locked SPC owners.
use super::*;
use slint::Model;
use unicode_segmentation::UnicodeSegmentation;
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<State>>) {
    ui.global::<EditorTools>().on_layout(layout);
    ui.global::<EditorTools>().on_position(|layout, index| {
        layout.glyphs.iter().find(|g| g.index == index).map_or(
            EditorPosition {
                column: layout.end_column,
                row: layout.rows - 1,
            },
            |g| EditorPosition {
                column: g.column,
                row: g.row,
            },
        )
    });
    ui.global::<EditorTools>().on_hit(hit);
    let (weak, state) = (ui.as_weak(), Rc::clone(state));
    ui.on_edit_protected(move |field, text, anchor, cursor, command, paste| {
        let Some(ui) = weak.upgrade() else {
            return -1;
        };
        if ui.get_workspace() != 2 || ui.get_busy() || !ui.get_secrets_open() {
            return -1;
        }
        let input = if paste {
            match slint::private_unstable_api::ensure_context()
                .ok()
                .and_then(|c| {
                    c.platform()
                        .clipboard_text(slint::platform::Clipboard::DefaultClipboard)
                }) {
                Some(text) => text,
                None => {
                    ui.set_toast("No text is available from the clipboard.".into());
                    return -1;
                }
            }
        } else {
            text.to_string()
        };
        let mut state = state.borrow_mut();
        let Some(fields) = state.fields.as_mut() else {
            return -1;
        };
        match fields.edit_range(field as usize, &input, anchor, cursor, command) {
            Ok(cursor) => {
                show_fields(&ui, fields);
                ui.invoke_close_generator();
                sizing::schedule(&ui, &mut state);
                cursor as i32
            }
            Err(error) => {
                ui.set_toast(error.into());
                -1
            }
        }
    });
}
fn hit(layout: EditorLayout, column: i32, row: i32) -> i32 {
    let mut last = 0;
    for glyph in layout.glyphs.iter() {
        if glyph.row > row {
            return last;
        }
        if glyph.row == row && (glyph.column >= column || glyph.text.is_empty()) {
            return glyph.index;
        }
        last = glyph.index + 1;
    }
    last
}
fn layout(text: SharedString, columns: i32, single: bool) -> EditorLayout {
    let mut glyphs = Vec::new();
    let (mut column, mut row) = (0, 0);
    for (index, glyph) in text.graphemes(true).enumerate() {
        if !single && column >= columns.max(1) {
            column = 0;
            row += 1;
        }
        glyphs.push(EditorGlyph {
            text: if glyph == "\n" {
                "".into()
            } else {
                glyph.into()
            },
            column,
            row,
            index: index as i32,
        });
        if !single && glyph == "\n" {
            column = 0;
            row += 1;
        } else {
            column += 1;
        }
    }
    EditorLayout {
        count: glyphs.len() as i32,
        rows: row + 1,
        end_column: column,
        glyphs: ModelRc::new(VecModel::from(glyphs)),
    }
}

#[cfg(test)]
pub(super) fn check_editing(ui: &Main, clipboard: &Rc<RefCell<String>>) -> Result<(), String> {
    let state = Rc::new(RefCell::new(State {
        fields: Some(Fields::new()?),
        ..Default::default()
    }));
    wire(ui, &state);
    ui.set_workspace(2);
    ui.set_secrets_open(true);
    ui.set_password_visible(true);
    assert_eq!(
        ui.invoke_edit_protected(0, "public fixture".into(), 0, 0, 0, false),
        14
    );
    *clipboard.borrow_mut() = "pasted".into();
    assert_eq!(ui.invoke_edit_protected(0, "".into(), 7, 14, 0, true), 13);
    assert_eq!(ui.get_pw_dots(), "public pasted");
    assert_eq!(ui.invoke_edit_protected(0, "".into(), 7, 13, 2, false), 7);
    assert_eq!(ui.get_pw_dots(), "public ");
    assert_eq!(
        ui.invoke_edit_protected(1, "first\nsecond".into(), 0, 0, 0, false),
        12
    );
    assert_eq!(ui.invoke_edit_protected(1, "X".into(), 2, 4, 0, false), 3);
    assert_eq!(ui.get_message_text(), "fiXt\nsecond");
    // Exercise the actual FocusScope, caret and clipboard shortcut, not just its callback.
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    ui.set_mode_i(0);
    ui.set_tab(0);
    ui.set_kind(0);
    ui.set_depth(0);
    ui.set_menu_visible(true);
    ui.window().set_size(slint::PhysicalSize::new(1060, 800));
    ui.show().map_err(|e| e.to_string())?;
    let _ = ui.window().take_snapshot().map_err(|e| e.to_string())?;
    let position = slint::LogicalPosition::new(700., 380.);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    let key = |text: SharedString| {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key("a".into());
    key("v".into());
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(ui.get_pw_dots(), "pasted");
    key(Key::Home.into());
    key(Key::RightArrow.into());
    key(Key::RightArrow.into());
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    key(Key::RightArrow.into());
    key(Key::RightArrow.into());
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Shift.into(),
    });
    key(Key::Backspace.into());
    assert_eq!(ui.get_pw_dots(), "paed");
    key("XY".into());
    assert_eq!(ui.get_pw_dots(), "paXYed");
    ui.hide().map_err(|e| e.to_string())?;
    entry::clear(ui, &mut state.borrow_mut());
    assert!(ui.get_message_text().is_empty() && ui.get_decoy_text().is_empty());
    assert_eq!(*clipboard.borrow(), "pasted");
    ui.set_workspace(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_stays_on_short_and_empty_lines() {
        let value = layout("ab\n12345\n\nx".into(), 80, false);
        assert_eq!(hit(value.clone(), 5, 0), 2);
        assert_eq!(hit(value.clone(), 5, 1), 8);
        assert_eq!(hit(value, 5, 2), 9);
    }
}
