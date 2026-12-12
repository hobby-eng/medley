//! The window's own secret fields: keys go one at a time into locked SPC pages. A password is shown
//! as dots alone; secret text is shown once, as the person typed it.

use secret_protection_core::Secret;
use unicode_segmentation::UnicodeSegmentation;

/// The password, the secret text, the decoy's password and the decoy's text, in this order.
pub struct Fields([Secret; 4]);

pub const PASSWORD: usize = 0;
pub const TEXT: usize = 1;
pub const DECOY_PASSWORD: usize = 2;
pub const DECOY_TEXT: usize = 3;

const CAPACITY: [usize; 4] = [4096, 32 * 1024, 4096, 32 * 1024];
const BACKSPACE: &str = "\u{8}";

impl Fields {
    pub fn new() -> Result<Self, String> {
        let [password, text, decoy_password, decoy_text] = CAPACITY;
        Ok(Self([
            locked(password)?,
            locked(text)?,
            locked(decoy_password)?,
            locked(decoy_text)?,
        ]))
    }

    /// Replace a grapheme selection without any ordinary-memory copy or undo history.
    pub fn edit_range(
        &mut self,
        field: usize,
        input: &str,
        anchor: i32,
        cursor: i32,
        command: i32,
    ) -> Result<usize, String> {
        let value = self.0.get(field).ok_or("Unknown protected field.")?;
        let text = value.as_str().ok_or("Invalid field encoding.")?;
        let text_field = matches!(field, TEXT | DECOY_TEXT);
        if input
            .chars()
            .any(|c| is_non_text(c) && !(text_field && c == '\n'))
        {
            return Err("This field does not accept control characters.".into());
        }
        let mut boundaries: Vec<usize> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        boundaries.push(text.len());
        let count = boundaries.len() - 1;
        let a = usize::try_from(anchor)
            .map_err(|_| "Invalid selection.")?
            .min(count);
        let b = usize::try_from(cursor)
            .map_err(|_| "Invalid selection.")?
            .min(count);
        let (mut first, mut last) = (a.min(b), a.max(b));
        if first == last {
            if command == 1 {
                first = first.saturating_sub(1);
            } else if command == 2 {
                last = (last + 1).min(count);
            }
        }
        let (start, end) = (boundaries[first], boundaries[last]);
        let inserted = if command == 0 { input.as_bytes() } else { &[] };
        let length = text.len() - (end - start) + inserted.len();
        if length > CAPACITY[field] {
            return Err(format!("Field limit: {} UTF-8 bytes.", CAPACITY[field]));
        }
        let mut replacement = locked(CAPACITY[field])?;
        replacement
            .push(&value.as_bytes()[..start])
            .map_err(|e| e.to_string())?;
        replacement.push(inserted).map_err(|e| e.to_string())?;
        let next = replacement.as_str().unwrap_or("").graphemes(true).count();
        replacement
            .push(&value.as_bytes()[end..])
            .map_err(|e| e.to_string())?;
        self.0[field] = replacement;
        Ok(next)
    }
    pub fn display_text(&self, field: usize) -> slint::SharedString {
        self.0
            .get(field)
            .and_then(Secret::as_str)
            .unwrap_or("")
            .into()
    }

    /// Takes one key: Backspace removes the last character, text is added, a new line only in
    /// a text field. Whether the key was taken.
    pub fn key(&mut self, field: usize, pressed: &str) -> Result<bool, String> {
        let Some(value) = self.0.get_mut(field) else {
            return Err("Unknown protected field.".into());
        };
        if pressed == BACKSPACE {
            if let Some(start) = value
                .as_bytes()
                .iter()
                .rposition(|byte| byte & 0xc0 != 0x80)
            {
                value.truncate(start);
            }
            return Ok(true);
        }
        let text_field = matches!(field, TEXT | DECOY_TEXT);
        let taken = !pressed.is_empty()
            && (pressed == "\n" && text_field || !pressed.chars().any(is_non_text));
        if taken {
            value
                .push(pressed.as_bytes())
                .map_err(|error| error.to_string())?;
        }
        Ok(taken)
    }

    /// Explicit password editing, including select-all replacement. Refused input preserves it.
    pub fn password_edit(
        &mut self,
        field: usize,
        text: &str,
        replace: bool,
    ) -> Result<bool, String> {
        if !matches!(field, PASSWORD | DECOY_PASSWORD) {
            return Err("Unknown password field.".into());
        }
        if text == BACKSPACE || text == "\u{7f}" {
            if replace {
                self.0[field].truncate(0);
                return Ok(true);
            }
            return if text == BACKSPACE {
                self.key(field, text)
            } else {
                Ok(true)
            };
        }
        if text.is_empty() || text.chars().any(is_non_text) {
            return Ok(false);
        }
        self.password_insert(field, text, replace)?;
        Ok(true)
    }
    pub fn password_insert(
        &mut self,
        field: usize,
        text: &str,
        replace: bool,
    ) -> Result<(), String> {
        if !matches!(field, PASSWORD | DECOY_PASSWORD) {
            return Err("Unknown password field.".into());
        }
        if text.chars().any(is_non_text) {
            return Err("The password contains a control character.".into());
        }
        let size = if replace { 0 } else { self.len(field) };
        if text.len() > CAPACITY[field].saturating_sub(size) {
            return Err("The password exceeds 4096 UTF-8 bytes.".into());
        }
        if replace {
            self.0[field].truncate(0);
        }
        self.0[field]
            .push(text.as_bytes())
            .map_err(|e| e.to_string())
    }
    pub fn password_shown(&self, field: usize, revealed: bool) -> slint::SharedString {
        if revealed && matches!(field, PASSWORD | DECOY_PASSWORD) {
            self.0[field].as_str().unwrap_or("").into()
        } else {
            self.shown(field).into()
        }
    }

    /// A bounded mask; plaintext display uses the separate display model.
    pub fn shown(&self, field: usize) -> String {
        let text = self.0.get(field).and_then(Secret::as_str);
        "•".repeat(text.map_or(0, |text| text.graphemes(true).count()))
    }

    /// Shaped display lines in GUI memory, outside the secret owner's page guarantees.
    /// The protected process and zeroing allocator apply to these reconstructible copies.
    pub fn display_lines(&self, field: usize) -> slint::ModelRc<slint::SharedString> {
        let text = self.0.get(field).and_then(Secret::as_str).unwrap_or("");
        slint::ModelRc::new(slint::VecModel::from(
            text.split('\n')
                .map(slint::SharedString::from)
                .collect::<Vec<_>>(),
        ))
    }

    pub fn replace_password(&mut self, field: usize, value: Secret) {
        if matches!(field, PASSWORD | DECOY_PASSWORD) {
            self.0[field] = value;
        }
    }

    /// The bytes typed into `field`.
    pub fn len(&self, field: usize) -> usize {
        self.0.get(field).map_or(0, |value| value.as_bytes().len())
    }

    /// Takes the fields a job needs out of the window, leaving them empty there.
    pub fn take(&mut self, active: [bool; 4]) -> Result<[Secret; 4], String> {
        let size = |index: usize| if active[index] { CAPACITY[index] } else { 0 };
        let [a, b, c, d] = [size(0), size(1), size(2), size(3)];
        let mut replacements = [locked(a)?, locked(b)?, locked(c)?, locked(d)?];
        for ((current, replacement), take) in self.0.iter_mut().zip(&mut replacements).zip(active) {
            if take {
                std::mem::swap(current, replacement);
            }
        }
        Ok(replacements)
    }

    /// Copies the fields a job needs, keeping them in the window.
    pub fn snapshot(&self, active: [bool; 4]) -> Result<[Secret; 4], String> {
        let [a, b, c, d] = self.0.each_ref();
        let [one, two, three, four] = active;
        Ok([
            copy_field(a, one)?,
            copy_field(b, two)?,
            copy_field(c, three)?,
            copy_field(d, four)?,
        ])
    }
}

fn copy_field(field: &Secret, selected: bool) -> Result<Secret, String> {
    let bytes = if selected { field.as_bytes() } else { &[] };
    let mut kept = locked(bytes.len())?;
    kept.push(bytes).map_err(|error| error.to_string())?;
    Ok(kept)
}

fn locked(capacity: usize) -> Result<Secret, String> {
    crate::security::buffer(capacity)
}

fn is_non_text(character: char) -> bool {
    character.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&character)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn edits_replace_only_selected_graphemes_and_refused_edits_preserve_input() -> Result<(), String>
    {
        let mut fields = Fields::new()?;
        fields.edit_range(PASSWORD, "aé👩‍💻z", 0, 0, 0)?;
        assert_eq!(fields.shown(PASSWORD), "••••");
        fields.edit_range(PASSWORD, "!", 1, 3, 0)?;
        assert_eq!(fields.display_text(PASSWORD), "a!z");
        fields.edit_range(PASSWORD, "", 2, 2, 1)?;
        assert_eq!(fields.display_text(PASSWORD), "az");
        fields.edit_range(PASSWORD, "", 1, 1, 2)?;
        assert_eq!(fields.display_text(PASSWORD), "a");
        assert!(fields.edit_range(PASSWORD, "bad\n", 0, 1, 0).is_err());
        assert!(
            fields
                .edit_range(PASSWORD, &"x".repeat(4097), 0, 1, 0)
                .is_err()
        );
        assert_eq!(fields.display_text(PASSWORD), "a");
        fields.edit_range(TEXT, "first\nsecond", 0, 0, 0)?;
        assert_eq!(fields.display_text(TEXT), "first\nsecond");
        Ok(())
    }
    #[test]
    fn generated_password_can_be_replaced_erased_and_pasted_without_partial_errors()
    -> Result<(), String> {
        let mut fields = Fields::new()?;
        let mut generated = locked(4096)?;
        generated
            .push(b"public-generated-fixture")
            .map_err(|e| e.to_string())?;
        fields.replace_password(PASSWORD, generated);
        assert!(fields.password_edit(PASSWORD, BACKSPACE, true)?);
        assert_eq!(fields.len(PASSWORD), 0);
        fields.password_insert(PASSWORD, "public pasted fixture", false)?;
        let before = fields.password_shown(PASSWORD, true);
        assert!(
            fields
                .password_insert(PASSWORD, "bad\nvalue", true)
                .is_err()
        );
        assert!(
            fields
                .password_insert(PASSWORD, &"x".repeat(4097), true)
                .is_err()
        );
        assert_eq!(fields.password_shown(PASSWORD, true), before);
        assert!(!fields.password_edit(PASSWORD, "\u{f700}", true)?);
        assert_eq!(fields.password_shown(PASSWORD, true), before);
        fields.password_edit(PASSWORD, "new fixture", true)?;
        assert_eq!(fields.password_shown(PASSWORD, true), "new fixture");
        fields.password_edit(PASSWORD, "\u{7f}", true)?;
        assert_eq!(fields.len(PASSWORD), 0);
        assert_eq!(fields.len(DECOY_PASSWORD), 0);
        Ok(())
    }
    #[test]
    fn displayed_lines_preserve_unicode_and_blank_lines() -> Result<(), String> {
        let mut fields = Fields::new()?;
        fields.key(TEXT, "cafe\u{301}")?;
        fields.key(TEXT, "\n")?;
        fields.key(TEXT, "\n")?;
        fields.key(TEXT, "\u{6f22}\u{5b57}")?;
        let rows = fields.display_lines(TEXT);
        assert_eq!(rows.row_count(), 3);
        assert_eq!(rows.row_data(0).as_deref(), Some("cafe\u{301}"));
        assert_eq!(rows.row_data(1).as_deref(), Some(""));
        assert_eq!(rows.row_data(2).as_deref(), Some("\u{6f22}\u{5b57}"));
        assert_eq!(
            fields.0[TEXT].as_str(),
            Some("cafe\u{301}\n\n\u{6f22}\u{5b57}")
        );
        Ok(())
    }
}
