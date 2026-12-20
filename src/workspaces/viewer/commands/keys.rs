//! The keys of the commands: one chord matches a key press and also gives the text a menu row
//! shows, so the two never disagree.
use slint::platform::Key as SlintKey;

/// The modifiers held with a key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Mods {
    pub(super) ctrl: bool,
    pub(super) alt: bool,
    pub(super) shift: bool,
}

/// A key without its modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    /// A letter, matched on the Latin key of a Russian layout too; Shift counts.
    Letter(char),
    /// A digit or a sign, matched as typed; Shift does not count, since layouts need it for
    /// different signs.
    Symbol(char),
    /// A function key, F1 to F12.
    F(u8),
    Enter,
    Escape,
    Delete,
    PageUp,
    PageDown,
}

/// A key with its modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Chord {
    pub(super) mods: Mods,
    pub(super) key: Key,
}

const NONE: Mods = Mods {
    ctrl: false,
    alt: false,
    shift: false,
};

pub(super) const fn plain(key: Key) -> Chord {
    Chord { mods: NONE, key }
}
pub(super) const fn ctrl(key: Key) -> Chord {
    Chord {
        mods: Mods { ctrl: true, ..NONE },
        key,
    }
}
pub(super) const fn ctrl_shift(key: Key) -> Chord {
    Chord {
        mods: Mods {
            ctrl: true,
            shift: true,
            ..NONE
        },
        key,
    }
}
pub(super) const fn alt(key: Key) -> Chord {
    Chord {
        mods: Mods { alt: true, ..NONE },
        key,
    }
}

/// The text Slint gives a function key.
fn function_text(n: u8) -> Option<slint::SharedString> {
    let key = match n {
        1 => SlintKey::F1,
        2 => SlintKey::F2,
        3 => SlintKey::F3,
        4 => SlintKey::F4,
        5 => SlintKey::F5,
        6 => SlintKey::F6,
        7 => SlintKey::F7,
        8 => SlintKey::F8,
        9 => SlintKey::F9,
        10 => SlintKey::F10,
        11 => SlintKey::F11,
        12 => SlintKey::F12,
        _ => return None,
    };
    Some(key.into())
}

impl Chord {
    /// Whether a key press is this chord. `letter` is `latin(text)`.
    pub(super) fn matches(&self, text: &str, letter: &str, mods: Mods) -> bool {
        match self.key {
            Key::Letter(c) => mods == self.mods && letter.chars().eq(std::iter::once(c)),
            Key::Symbol(c) => {
                mods.ctrl == self.mods.ctrl
                    && mods.alt == self.mods.alt
                    && text.chars().eq(std::iter::once(c))
            }
            Key::F(n) => mods == self.mods && function_text(n).is_some_and(|f| f == text),
            Key::Enter => mods == self.mods && text == "\n",
            Key::Escape => mods == self.mods && slint::SharedString::from(SlintKey::Escape) == text,
            Key::Delete => mods == self.mods && slint::SharedString::from(SlintKey::Delete) == text,
            Key::PageUp => mods == self.mods && slint::SharedString::from(SlintKey::PageUp) == text,
            Key::PageDown => {
                mods == self.mods && slint::SharedString::from(SlintKey::PageDown) == text
            }
        }
    }

    /// The chord as a menu row shows it, such as `Ctrl+Shift+O`.
    pub(super) fn text(&self) -> String {
        let mut text = String::new();
        if self.mods.ctrl {
            text.push_str("Ctrl+");
        }
        if self.mods.alt {
            text.push_str("Alt+");
        }
        if self.mods.shift {
            text.push_str("Shift+");
        }
        match self.key {
            Key::Letter(c) => text.extend(c.to_uppercase()),
            // A minus sign reads better than a hyphen beside Ctrl+.
            Key::Symbol('-') => text.push('−'),
            Key::Symbol(c) => text.push(c),
            Key::F(n) => text.push_str(&format!("F{n}")),
            Key::Enter => text.push_str("Enter"),
            Key::Escape => text.push_str("Esc"),
            Key::Delete => text.push_str("Del"),
            Key::PageUp => text.push_str("PgUp"),
            Key::PageDown => text.push_str("PgDn"),
        }
        text
    }
}

/// The Latin letter on the same key of a Russian layout, so Ctrl+S works there too.
pub(crate) fn latin(text: &str) -> String {
    const PAIRS: [(char, char); 33] = [
        ('й', 'q'),
        ('ц', 'w'),
        ('у', 'e'),
        ('к', 'r'),
        ('е', 't'),
        ('н', 'y'),
        ('г', 'u'),
        ('ш', 'i'),
        ('щ', 'o'),
        ('з', 'p'),
        ('х', '['),
        ('ъ', ']'),
        ('ф', 'a'),
        ('ы', 's'),
        ('в', 'd'),
        ('а', 'f'),
        ('п', 'g'),
        ('р', 'h'),
        ('о', 'j'),
        ('л', 'k'),
        ('д', 'l'),
        ('ж', ';'),
        ('э', '\''),
        ('я', 'z'),
        ('ч', 'x'),
        ('с', 'c'),
        ('м', 'v'),
        ('и', 'b'),
        ('т', 'n'),
        ('ь', 'm'),
        ('б', ','),
        ('ю', '.'),
        ('ё', '`'),
    ];
    let lower = text.to_lowercase();
    let mut chars = lower.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => PAIRS
            .iter()
            .find(|(cyrillic, _)| *cyrillic == c)
            .map_or(c, |(_, l)| *l)
            .to_string(),
        _ => lower,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_letters_match_on_latin_and_russian_layouts() {
        assert_eq!(latin("S"), "s");
        assert_eq!(latin("ы"), "s");
        assert_eq!(latin("Щ"), "o");
        assert_eq!(latin("я"), "z");
        assert_eq!(latin("1"), "1");
        assert_eq!(latin(""), "");
    }

    #[test]
    fn a_chord_matches_its_key_and_shows_its_text() {
        let save = ctrl(Key::Letter('s'));
        let held = Mods { ctrl: true, ..NONE };
        assert!(save.matches("ы", &latin("ы"), held));
        assert!(!save.matches(
            "s",
            "s",
            Mods {
                shift: true,
                ..held
            }
        ));
        assert_eq!(save.text(), "Ctrl+S");
        assert_eq!(ctrl_shift(Key::Letter('x')).text(), "Ctrl+Shift+X");
        // Shift does not count for a sign: Ctrl and + is Ctrl, Shift and = on most layouts.
        let zoom = ctrl(Key::Symbol('+'));
        assert!(zoom.matches(
            "+",
            "+",
            Mods {
                shift: true,
                ..held
            }
        ));
        assert_eq!(ctrl(Key::Symbol('-')).text(), "Ctrl+−");
        assert_eq!(alt(Key::Enter).text(), "Alt+Enter");
        assert!(alt(Key::Enter).matches("\n", "\n", Mods { alt: true, ..NONE }));
        assert_eq!(plain(Key::Escape).text(), "Esc");
        assert!(plain(Key::F(11)).matches(&slint::SharedString::from(SlintKey::F11), "", NONE));
    }
}
