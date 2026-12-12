//! Password generation directly into protected storage; UI displays a copy in its protected process.
use super::*;
use secret_protection_core::Secret;
const WORDS: &str = include_str!("../../../data/eff_large_wordlist.txt");
const SIMILAR: &[u8] = b"Oo0Il1";
const CLASSES: [&[u8]; 4] = [
    b"abcdefghijklmnopqrstuvwxyz",
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    b"0123456789",
    b"!@#$%^&*()-_=+[]{}:,.?/",
];

fn alphabet(enabled: [bool; 4], exclude: bool) -> Vec<u8> {
    CLASSES
        .iter()
        .zip(enabled)
        .filter(|(_, on)| *on)
        .flat_map(|(s, _)| s.iter().copied())
        .filter(|c| !exclude || !SIMILAR.contains(c))
        .collect()
}
/// Entropy of independent uniform draws; this does not estimate manual passwords.
fn entropy_bits(kind: i32, count: i32, enabled: [bool; 4], exclude: bool) -> Option<f64> {
    let choices = match kind {
        1 if (4..=32).contains(&count) => 7776,
        2 if (12..=128).contains(&count) => alphabet(enabled, exclude).len(),
        _ => return None,
    };
    (choices > 0).then(|| f64::from(count) * (choices as f64).log2())
}
fn entropy_label(kind: i32, count: i32, enabled: [bool; 4], exclude: bool) -> String {
    match entropy_bits(kind, count, enabled, exclude) {
        Some(bits) => format!("Generator entropy: ≈ {bits:.1} bits"),
        None if kind == 0 => "Manual input: entropy cannot be determined.".into(),
        None => "Choose a valid length and at least one character class.".into(),
    }
}
fn choose(bound: usize, random: &mut Secret) -> Result<usize, String> {
    let bound = u32::try_from(bound).map_err(|e| e.to_string())?;
    if bound == 0 {
        return Err("Select at least one character class.".into());
    }
    let limit = u32::MAX - u32::MAX % bound;
    for _ in 0..128 {
        getrandom::fill(random.as_mut_bytes())
            .map_err(|_| "The operating system random source failed.".to_owned())?;
        let b = random.as_bytes();
        let value = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if value < limit {
            return usize::try_from(value % bound).map_err(|e| e.to_string());
        }
    }
    Err("The random source did not produce an admissible sample.".into())
}
fn generate(
    words: bool,
    count: usize,
    enabled: [bool; 4],
    exclude: bool,
) -> Result<Secret, String> {
    if !(if words { 4..=32 } else { 12..=128 }).contains(&count) {
        return Err("Choose 4–32 words or 12–128 characters.".into());
    }
    let alphabet = alphabet(enabled, exclude);
    if !words && alphabet.is_empty() {
        return Err("Select at least one character class.".into());
    }
    let dictionary: Vec<&str> = if words {
        WORDS
            .lines()
            .filter_map(|line| line.split_once('\t').map(|(_, word)| word))
            .collect()
    } else {
        Vec::new()
    };
    if words && dictionary.len() != 7776 {
        return Err("The bundled wordlist is invalid.".into());
    }
    let mut out = crate::security::buffer(4096)?;
    let mut random = crate::security::buffer(4)?;
    random.push(&[0; 4]).map_err(|e| e.to_string())?;
    for i in 0..count {
        if words {
            if i > 0 {
                out.push(b" ").map_err(|e| e.to_string())?;
            }
            out.push(dictionary[choose(dictionary.len(), &mut random)?].as_bytes())
                .map_err(|e| e.to_string())?;
        } else {
            out.push(&[alphabet[choose(alphabet.len(), &mut random)?]])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}
pub(super) fn wire(ui: &Main, state: &Rc<RefCell<State>>) {
    wire_editing(ui, state);
    ui.on_password_entropy(|kind, count, lower, upper, digits, symbols, exclude| {
        entropy_label(kind, count, [lower, upper, digits, symbols], exclude).into()
    });
    let (weak, state) = (ui.as_weak(), Rc::clone(state));
    ui.on_generate_password(
        move |field, kind, count, lower, upper, digits, symbols, exclude| {
            let Some(ui) = weak.upgrade() else { return };
            let mut state = state.borrow_mut();
            if ui.get_busy() || !ui.get_secrets_open() {
                return;
            }
            if !matches!(field, 0 | 1) || !matches!(kind, 1 | 2) {
                ui.set_generator_status("Select a password field and generation method.".into());
                return;
            }
            let field = if field == 0 { PASSWORD } else { DECOY_PASSWORD };
            let result = secret_protection_core::strict(
                crate::security::GUARANTEES,
                1024 * 1024,
                move || {
                    generate(
                        kind == 1,
                        usize::try_from(count).unwrap_or(0),
                        [lower, upper, digits, symbols],
                        exclude,
                    )
                },
            )
            .map_err(|e| e.to_string())
            .and_then(|r| r);
            match result {
                Ok(password) => {
                    if let Some(fields) = &mut state.fields {
                        fields.replace_password(field, password);
                        ui.set_generated_lines(fields.display_lines(field));
                        show_fields(&ui, fields);
                        let bits =
                            entropy_label(kind, count, [lower, upper, digits, symbols], exclude);
                        ui.set_generator_status(
                            format!("Applied password · {bits}. Record it before closing.").into(),
                        );
                        sizing::schedule(&ui, &mut state);
                    }
                }
                Err(error) => ui.set_generator_status(error.into()),
            }
        },
    );
}
fn field_index(index: i32) -> Option<usize> {
    match index {
        0 => Some(PASSWORD),
        1 => Some(DECOY_PASSWORD),
        _ => None,
    }
}
fn editable(ui: &Main) -> bool {
    ui.get_workspace() == 2 && ui.get_secrets_open() && !ui.get_busy()
}
fn edit_password(
    ui: &Main,
    state: &mut State,
    index: i32,
    text: &str,
    replace: bool,
    pasted: bool,
) -> bool {
    if !editable(ui) {
        return false;
    }
    let Some(field) = field_index(index) else {
        return false;
    };
    let Some(fields) = state.fields.as_mut() else {
        return false;
    };
    let result = if pasted {
        fields.password_insert(field, text, replace).map(|()| true)
    } else {
        fields.password_edit(field, text, replace)
    };
    match result {
        Ok(true) => {
            ui.invoke_close_generator();
            show_fields(ui, fields);
            sizing::schedule(ui, state);
            true
        }
        Ok(false) => false,
        Err(error) => {
            ui.set_toast(error.into());
            false
        }
    }
}
fn wire_editing(ui: &Main, state: &Rc<RefCell<State>>) {
    let (weak, state_edit) = (ui.as_weak(), Rc::clone(state));
    ui.on_password_edit(move |index, key, replace| {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        edit_password(
            &ui,
            &mut state_edit.borrow_mut(),
            index,
            &key,
            replace,
            false,
        )
    });
    let (weak, state_paste) = (ui.as_weak(), Rc::clone(state));
    ui.on_paste_password(move |index, replace| {
        let Some(ui) = weak.upgrade() else {
            return false;
        };
        if !editable(&ui) || field_index(index).is_none() {
            return false;
        }
        // Slint 1.19 exposes clipboard access through its pinned context API. Read only
        // for an explicit paste command. The temporary String uses our zeroing allocator.
        let result = slint::private_unstable_api::ensure_context()
            .map_err(|e| e.to_string())
            .and_then(|context| {
                context
                    .platform()
                    .clipboard_text(slint::platform::Clipboard::DefaultClipboard)
                    .ok_or_else(|| "No text is available from the clipboard.".to_owned())
            });
        match result {
            Ok(text) => edit_password(
                &ui,
                &mut state_paste.borrow_mut(),
                index,
                &text,
                replace,
                true,
            ),
            Err(error) => {
                ui.set_toast(error.into());
                false
            }
        }
    });
    let (weak, state_clear) = (ui.as_weak(), Rc::clone(state));
    ui.on_clear_password(move |index| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        edit_password(
            &ui,
            &mut state_clear.borrow_mut(),
            index,
            "\u{8}",
            true,
            false,
        );
    });
    let (weak, state_show) = (ui.as_weak(), Rc::clone(state));
    ui.on_toggle_password(move |index| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if !editable(&ui) {
            return;
        }
        match index {
            0 => ui.set_password_visible(!ui.get_password_visible()),
            1 => ui.set_decoy_password_visible(!ui.get_decoy_password_visible()),
            _ => return,
        }
        if let Some(fields) = state_show.borrow().fields.as_ref() {
            show_fields(&ui, fields);
        }
    });
    let weak = ui.as_weak();
    ui.on_copy_generated_password(move || {
        use slint::Model;
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if !editable(&ui) {
            return;
        }
        let Some(text) = ui
            .get_generated_lines()
            .row_data(0)
            .filter(|text| !text.is_empty())
        else {
            return;
        };
        match slint::private_unstable_api::ensure_context() {
            Ok(context) => {
                context
                    .platform()
                    .set_clipboard_text(&text, slint::platform::Clipboard::DefaultClipboard);
                ui.set_generator_status(
                    "Copy requested. Clipboard history may retain the password.".into(),
                );
            }
            Err(error) => {
                ui.set_generator_status(format!("Cannot access clipboard: {error}").into())
            }
        }
    });
}
pub(super) fn hide_passwords(ui: &Main, state: &State) {
    ui.set_password_visible(false);
    ui.set_decoy_password_visible(false);
    if let Some(fields) = &state.fields {
        show_fields(ui, fields);
    }
}
#[cfg(test)]
pub(super) fn check_editing(ui: &Main, clipboard: &Rc<RefCell<String>>) -> Result<(), String> {
    let state = Rc::new(RefCell::new(State {
        fields: Some(Fields::new()?),
        ..Default::default()
    }));
    wire_editing(ui, &state);
    ui.set_workspace(2);
    ui.set_secrets_open(true);
    *clipboard.borrow_mut() = "public pasted password".into();
    assert!(ui.invoke_paste_password(0, true));
    assert!(!ui.get_pw_dots().contains("public"));
    ui.invoke_toggle_password(0);
    assert_eq!(ui.get_pw_dots(), "public pasted password");
    assert!(!ui.get_decoy_password_visible());
    *clipboard.borrow_mut() = "refused\ntext".into();
    assert!(!ui.invoke_paste_password(0, true));
    assert_eq!(ui.get_pw_dots(), "public pasted password");
    assert!(ui.invoke_password_edit(0, "replacement".into(), true));
    assert_eq!(ui.get_pw_dots(), "replacement");
    assert!(ui.invoke_password_edit(0, "\u{8}".into(), true));
    assert!(ui.get_pw_dots().is_empty());
    ui.set_generated_lines(ModelRc::new(VecModel::from(vec![SharedString::from(
        "public generated fixture",
    )])));
    ui.invoke_copy_generated_password();
    assert_eq!(*clipboard.borrow(), "public generated fixture");
    ui.invoke_clear_password(0);
    use slint::Model;
    assert_eq!(ui.get_generated_lines().row_count(), 0);
    *clipboard.borrow_mut() = "unchanged".into();
    ui.invoke_copy_generated_password();
    assert_eq!(*clipboard.borrow(), "unchanged");
    ui.set_busy(true);
    assert!(!ui.invoke_paste_password(0, true));
    ui.set_busy(false);
    hide_passwords(ui, &state.borrow());
    assert!(!ui.get_password_visible() && !ui.get_decoy_password_visible());
    ui.set_workspace(0);
    assert!(!ui.invoke_paste_password(0, true));
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn similar_symbols_are_excluded_only_when_requested() {
        let filtered = alphabet([true; 4], true);
        assert!(SIMILAR.iter().all(|c| !filtered.contains(c)));
        let all = alphabet([true; 4], false);
        assert!(SIMILAR.iter().all(|c| all.contains(c)));
        assert!(alphabet([false; 4], true).is_empty());
        assert_eq!(alphabet([false, false, true, false], true), b"23456789");
    }
    #[test]
    fn entropy_matches_uniform_generation_and_rejects_manual_input() {
        let digits = [false, false, true, false];
        assert_eq!(entropy_bits(2, 12, digits, true), Some(36.0));
        assert!((entropy_bits(2, 12, digits, false).unwrap() - 39.863137).abs() < 0.000001);
        assert!((entropy_bits(1, 6, [false; 4], true).unwrap() - 77.548875).abs() < 0.000001);
        assert_eq!(entropy_bits(0, 24, [true; 4], false), None);
        assert_eq!(entropy_bits(2, 24, [false; 4], false), None);
        assert_eq!(entropy_bits(2, -1, digits, false), None);
        assert_eq!(entropy_bits(2, 129, digits, false), None);
    }
    #[test]
    fn protected_generation_obeys_the_selected_alphabet() -> Result<(), String> {
        let (length, allowed) =
            secret_protection_core::strict(crate::security::GUARANTEES, 1024 * 1024, || {
                generate(false, 24, [false, false, true, false], true).map(|password| {
                    (
                        password.as_bytes().len(),
                        password.as_bytes().iter().all(|b| b"23456789".contains(b)),
                    )
                })
            })
            .map_err(|e| e.to_string())??;
        assert_eq!(length, 24);
        assert!(allowed);
        Ok(())
    }
    #[test]
    fn dictionary_has_7776_unique_entries() {
        let words: std::collections::BTreeSet<_> = WORDS
            .lines()
            .map(|l| l.split_once('\t').unwrap().1)
            .collect();
        assert_eq!(words.len(), 7776);
        assert!(
            words
                .iter()
                .all(|word| word.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
        );
    }
}
