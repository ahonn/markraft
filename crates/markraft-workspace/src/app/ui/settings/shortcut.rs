//! What a keystroke means to a shortcut field that is listening. A global shortcut is
//! kept as the string `global-hotkey` parses (`Alt+N`, `Ctrl+Shift+Space`), because that
//! is what the settings file has always held; a command's is kept as GPUI spells it.

use crate::shortcuts::{Chord, is_reserved};
use gpui::Keystroke;

/// What one keystroke does to a recorder that is listening.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Recorded {
    /// Only modifiers so far; the chord is still being held.
    Waiting,
    /// Escape on its own: stop listening and keep the shortcut there was.
    Cancelled,
    /// Backspace or Delete on its own: no shortcut at all.
    Cleared,
    Bound(String),
    /// A chord that cannot be the shortcut, and the message ID that says why.
    Refused(&'static str),
}

const RESERVED: &str = if cfg!(windows) {
    "shortcuts.reserved-windows"
} else {
    "shortcuts.reserved"
};

/// What the keystroke says to the recorder itself, rather than as a chord.
fn answer(keystroke: &Keystroke) -> Option<Recorded> {
    let held = &keystroke.modifiers;
    let bare = !(held.control || held.alt || held.shift || held.platform);
    match keystroke.key.as_str() {
        "escape" if bare => Some(Recorded::Cancelled),
        "backspace" | "delete" if bare => Some(Recorded::Cleared),
        "" | "shift" | "control" | "alt" | "platform" | "function" | "capslock" => {
            Some(Recorded::Waiting)
        }
        _ => None,
    }
}

/// A chord for one of the app's own commands. The keys that type and move the caret stay
/// theirs, and so does the one chord vim's Normal mode takes ahead of the app.
pub(super) fn record_command(keystroke: &Keystroke, vim: bool) -> Recorded {
    if let Some(answer) = answer(keystroke) {
        return answer;
    }
    let chord = Chord::of(keystroke);
    let spelled = chord.spelled();
    if keystroke.modifiers.function || Chord::parse(&spelled).is_none() {
        Recorded::Refused("shortcuts.invalid-key")
    } else if chord.is_fixed() {
        Recorded::Refused(RESERVED)
    } else if is_reserved(&chord) {
        Recorded::Refused("shortcuts.fixed")
    } else if vim && Chord::parse("ctrl-r").as_ref() == Some(&chord) {
        Recorded::Refused("shortcuts.reserved-vim")
    } else {
        Recorded::Bound(spelled)
    }
}

/// A chord for a global shortcut. One that works in every app, such as ⌘C, would stop
/// working in all of them.
pub(super) fn record(keystroke: &Keystroke) -> Recorded {
    if let Some(answer) = answer(keystroke) {
        return answer;
    }
    let chord = Chord::of(keystroke);
    if !chord.is_fixed() && is_reserved(&chord) {
        return Recorded::Refused("shortcuts.fixed");
    }
    let held = &keystroke.modifiers;
    let Some(key) = key_name(&keystroke.key) else {
        return Recorded::Refused("settings.shortcut-invalid-key");
    };
    // Shift alone would take a capital letter from every app on this Mac.
    if !(held.control || held.alt || held.platform) {
        return Recorded::Refused(if cfg!(windows) {
            "settings.shortcut-needs-modifier-windows"
        } else {
            "settings.shortcut-needs-modifier"
        });
    }
    let mut parts = Vec::new();
    for (on, name) in [
        (held.control, "Ctrl"),
        (held.alt, "Alt"),
        (chord.is_shifted(), "Shift"),
        (held.platform, "Cmd"),
    ] {
        if on {
            parts.push(name);
        }
    }
    parts.push(key);
    Recorded::Bound(parts.join("+"))
}

/// The name `global-hotkey` reads for a key as GPUI reports it. A shifted digit or
/// symbol is read back to the key it is printed on, which is what the chord binds.
fn key_name(key: &str) -> Option<&'static str> {
    const LETTERS: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    const FUNCTIONS: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphabetic() {
            return Some(LETTERS[(c.to_ascii_uppercase() as u8 - b'A') as usize]);
        }
        if c.is_ascii_digit() {
            return Some(DIGITS[(c as u8 - b'0') as usize]);
        }
        let printed = match c {
            '!' => '1',
            '@' => '2',
            '#' => '3',
            '$' => '4',
            '%' => '5',
            '^' => '6',
            '&' => '7',
            '*' => '8',
            '(' => '9',
            ')' => '0',
            other => other,
        };
        if printed.is_ascii_digit() {
            return Some(DIGITS[(printed as u8 - b'0') as usize]);
        }
        return Some(match printed {
            '`' | '~' => "Backquote",
            '-' | '_' => "Minus",
            '=' | '+' => "Equal",
            '[' | '{' => "BracketLeft",
            ']' | '}' => "BracketRight",
            '\\' | '|' => "Backslash",
            ';' | ':' => "Semicolon",
            '\'' | '"' => "Quote",
            ',' | '<' => "Comma",
            '.' | '>' => "Period",
            '/' | '?' => "Slash",
            _ => return None,
        });
    }
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<usize>().ok())
        && (1..=12).contains(&n)
    {
        return Some(FUNCTIONS[n - 1]);
    }
    Some(match key {
        "space" => "Space",
        "enter" => "Enter",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "escape" => "Escape",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        _ => return None,
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use gpui::Modifiers;

    fn press(key: &str, modifiers: Modifiers) -> Recorded {
        record(&Keystroke {
            modifiers,
            key: key.into(),
            key_char: None,
        })
    }

    fn with(control: bool, alt: bool, shift: bool, platform: bool) -> Modifiers {
        Modifiers {
            control,
            alt,
            shift,
            platform,
            function: false,
        }
    }

    #[::core::prelude::v1::test]
    fn a_chord_is_written_the_way_the_settings_file_holds_it() {
        assert_eq!(
            press("n", with(false, true, false, false)),
            Recorded::Bound("Alt+N".into())
        );
        assert_eq!(
            press("space", with(true, false, true, false)),
            Recorded::Bound("Ctrl+Shift+Space".into())
        );
        assert_eq!(
            press("k", with(true, true, true, true)),
            Recorded::Bound("Ctrl+Alt+Shift+Cmd+K".into())
        );
        assert_eq!(
            press("f5", with(false, false, false, true)),
            Recorded::Bound("Cmd+F5".into())
        );
    }

    #[::core::prelude::v1::test]
    fn every_recorded_chord_parses_as_a_global_hotkey() {
        use std::str::FromStr;
        for (key, modifiers) in [
            ("n", with(false, true, false, false)),
            ("1", with(true, false, false, false)),
            ("!", with(true, false, true, false)),
            ("/", with(false, false, false, true)),
            ("?", with(false, true, true, false)),
            ("up", with(true, true, false, false)),
            ("pagedown", with(false, false, false, true)),
            ("f12", with(true, false, false, false)),
        ] {
            let Recorded::Bound(shortcut) = press(key, modifiers) else {
                panic!("{key} was not bound");
            };
            global_hotkey::hotkey::HotKey::from_str(&shortcut)
                .unwrap_or_else(|error| panic!("{shortcut}: {error}"));
        }
    }

    #[::core::prelude::v1::test]
    fn a_shifted_symbol_binds_the_key_it_is_printed_on() {
        assert_eq!(
            press("!", with(true, false, true, false)),
            Recorded::Bound("Ctrl+Shift+1".into())
        );
        assert_eq!(
            press("?", with(false, true, true, false)),
            Recorded::Bound("Alt+Shift+Slash".into())
        );
    }

    #[::core::prelude::v1::test]
    fn bare_escape_cancels_and_bare_backspace_clears() {
        assert_eq!(press("escape", Modifiers::default()), Recorded::Cancelled);
        assert_eq!(press("backspace", Modifiers::default()), Recorded::Cleared);
        assert_eq!(press("delete", Modifiers::default()), Recorded::Cleared);
        // With a modifier, both are keys like any other.
        assert_eq!(
            press("escape", with(true, false, false, false)),
            Recorded::Bound("Ctrl+Escape".into())
        );
    }

    #[::core::prelude::v1::test]
    fn modifiers_alone_wait_and_a_key_without_one_is_refused() {
        assert_eq!(
            press("shift", with(false, false, true, false)),
            Recorded::Waiting
        );
        assert_eq!(
            press("platform", with(false, false, false, true)),
            Recorded::Waiting
        );
        assert!(matches!(
            press("n", Modifiers::default()),
            Recorded::Refused(_)
        ));
        assert!(matches!(
            press("n", with(false, false, true, false)),
            Recorded::Refused(_)
        ));
        assert!(matches!(
            press("volumeup", with(true, false, false, false)),
            Recorded::Refused(_)
        ));
    }

    // What the page draws a global shortcut by must read every one it can record.
    #[::core::prelude::v1::test]
    fn a_recorded_global_shortcut_is_the_chord_that_was_pressed() {
        for (key, modifiers) in [
            ("n", with(false, true, false, false)),
            ("!", with(true, false, true, false)),
            ("?", with(false, true, true, false)),
            ("up", with(true, true, false, false)),
            ("space", with(true, false, false, false)),
            ("pagedown", with(false, false, false, true)),
            ("`", with(false, false, false, true)),
            ("f12", with(true, false, false, false)),
        ] {
            let Recorded::Bound(shortcut) = press(key, modifiers) else {
                panic!("{key} was not bound");
            };
            let pressed = Chord::of(&Keystroke {
                modifiers,
                key: key.into(),
                key_char: None,
            });
            assert_eq!(Chord::parse_global(&shortcut), Some(pressed), "{shortcut}");
        }
    }

    // GPUI folds ⇧ into a digit or a symbol: ⌃⇧1 arrives as ⌃ and `!`.
    #[::core::prelude::v1::test]
    fn a_shifted_digit_or_symbol_keeps_its_shift() {
        for (key, modifiers, shortcut) in [
            ("!", with(true, false, false, false), "Ctrl+Shift+1"),
            ("?", with(false, true, false, false), "Alt+Shift+Slash"),
            (
                "{",
                with(false, false, false, true),
                "Shift+Cmd+BracketLeft",
            ),
            ("1", with(true, false, false, false), "Ctrl+1"),
            ("/", with(false, true, false, false), "Alt+Slash"),
        ] {
            assert_eq!(press(key, modifiers), Recorded::Bound(shortcut.into()));
        }
    }

    #[::core::prelude::v1::test]
    fn a_command_takes_any_chord_but_the_typing_keys() {
        let press = |key: &str, modifiers, vim| {
            record_command(
                &Keystroke {
                    modifiers,
                    key: key.into(),
                    key_char: None,
                },
                vim,
            )
        };
        let command = with(false, false, false, true);
        assert_eq!(press("&", command, false), Recorded::Bound("cmd-&".into()));
        assert_eq!(press("-", command, false), Recorded::Bound("cmd--".into()));
        assert_eq!(
            press("f5", Modifiers::default(), false),
            Recorded::Bound("f5".into())
        );
        assert_eq!(
            press("a", Modifiers::default(), false),
            Recorded::Refused(RESERVED)
        );
        assert_eq!(
            press("tab", with(false, false, true, false), false),
            Recorded::Refused(RESERVED)
        );
        let control = with(true, false, false, false);
        assert_eq!(press("r", control, false), Recorded::Bound("ctrl-r".into()));
        assert_eq!(
            press("r", control, true),
            Recorded::Refused("shortcuts.reserved-vim")
        );
        assert_eq!(
            press("escape", Modifiers::default(), true),
            Recorded::Cancelled
        );
    }
}
