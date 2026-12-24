//! Parsing and display helpers for the configurable status-panel hotkey.
//!
//! The persisted setting historically used Rime key names such as
//! `Control+grave`. The settings recorder stores friendly labels such as
//! `Ctrl+Alt+M`, so both forms are accepted here. The TSF front-end converts
//! Win32 keys to Rime keysyms and asks [`MenuHotkey::matches`] whether a key
//! event should open or close the status panel.

/// Normalized key chord: a Rime keysym plus the modifier state that must match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuHotkey {
    pub keycode: i32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl MenuHotkey {
    /// The built-in default (`Ctrl + \``), also the safe fallback when the
    /// persisted value cannot be parsed.
    pub fn ctrl_grave() -> Self {
        Self {
            keycode: 0x60,
            ctrl: true,
            alt: false,
            shift: false,
        }
    }

    /// Compare a translated Rime key event with this chord. Letter keys are
    /// compared case-insensitively because Shift/CapsLock changes the keysym
    /// produced by `ToUnicodeEx`, while the modifier mask still disambiguates
    /// Shift chords.
    pub fn matches(&self, keycode: i32, ctrl: bool, alt: bool, shift: bool) -> bool {
        if self.ctrl != ctrl || self.alt != alt || self.shift != shift {
            return false;
        }
        if self.keycode == keycode {
            return true;
        }
        normalize_letter(self.keycode) == normalize_letter(keycode)
    }
}

fn normalize_letter(keycode: i32) -> i32 {
    if (b'A' as i32..=b'Z' as i32).contains(&keycode) {
        keycode + 32
    } else {
        keycode
    }
}

/// Parse either Rime syntax (`Control+grave`) or the settings recorder's
/// display syntax (`Ctrl + Alt + M`). A bare letter/digit/space requires a
/// modifier; bare function keys F1–F24 are allowed.
pub fn parse_menu_hotkey(text: &str) -> Option<MenuHotkey> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut keycode: Option<i32> = None;
    for raw in text.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return None;
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            // TSF cannot reliably observe/claim the Windows key; refusing it
            // here avoids a hotkey that silently never matches.
            "win" | "windows" | "meta" | "super" => return None,
            other => {
                if keycode.is_some() {
                    return None;
                }
                let code = match other {
                    "grave" | "backtick" | "`" => 0x60,
                    "space" => 0x20,
                    "minus" => 0x2D,
                    "equal" => 0x3D,
                    "bracketleft" => 0x5B,
                    "bracketright" => 0x5D,
                    "backslash" => 0x5C,
                    "semicolon" => 0x3B,
                    "apostrophe" => 0x27,
                    "comma" => 0x2C,
                    "period" => 0x2E,
                    "slash" => 0x2F,
                    value if value.len() == 1 => value.as_bytes()[0] as i32,
                    value if value.starts_with('f') => {
                        let number: u32 = value[1..].parse().ok()?;
                        if !(1..=24).contains(&number) {
                            return None;
                        }
                        0xFFBE + number as i32 - 1
                    }
                    _ => return None,
                };
                keycode = Some(code);
            }
        }
    }
    let keycode = keycode?;
    let is_function = (0xFFBE..=0xFFD5).contains(&keycode);
    if !ctrl && !alt && !shift && !is_function {
        return None;
    }
    Some(MenuHotkey {
        keycode,
        ctrl,
        alt,
        shift,
    })
}

/// Human-friendly label for buttons and menu headers. Never panics on old or
/// invalid persisted values; those are returned verbatim.
pub fn friendly_menu_hotkey(text: &str) -> String {
    let Some(spec) = parse_menu_hotkey(text) else {
        return text.to_string();
    };
    let mut parts = Vec::new();
    if spec.ctrl {
        parts.push("Ctrl".to_string());
    }
    if spec.alt {
        parts.push("Alt".to_string());
    }
    if spec.shift {
        parts.push("Shift".to_string());
    }
    parts.push(display_keycode(spec.keycode));
    parts.join(" + ")
}

fn display_keycode(keycode: i32) -> String {
    match keycode {
        0x60 => "`".into(),
        0x20 => "Space".into(),
        0xFFBE..=0xFFD5 => format!("F{}", keycode - 0xFFBE + 1),
        code if (b'a' as i32..=b'z' as i32).contains(&code) => {
            ((code as u8).to_ascii_uppercase() as char).to_string()
        }
        code if (b'A' as i32..=b'Z' as i32).contains(&code) => ((code as u8) as char).to_string(),
        code if (0x20..=0x7E).contains(&code) => (code as u8 as char).to_string(),
        code => format!("Key{code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_recorded_hotkeys_normalize_and_match() {
        let default = parse_menu_hotkey("Control+grave").unwrap();
        assert_eq!(default, MenuHotkey::ctrl_grave());
        assert!(default.matches(0x60, true, false, false));
        assert!(!default.matches(0x60, true, true, false));
        assert_eq!(friendly_menu_hotkey("Control+grave"), "Ctrl + `");

        let recorded = parse_menu_hotkey("Ctrl + Alt + m").unwrap();
        assert!(recorded.matches(b'm' as i32, true, true, false));
        assert!(recorded.matches(b'M' as i32, true, true, false));
        assert!(!recorded.matches(b'm' as i32, true, false, false));
        assert_eq!(friendly_menu_hotkey("Ctrl+Alt+M"), "Ctrl + Alt + M");

        let f9 = parse_menu_hotkey("F9").unwrap();
        assert!(f9.matches(0xFFBE + 8, false, false, false));
        assert_eq!(friendly_menu_hotkey("F9"), "F9");
    }

    #[test]
    fn invalid_or_unsupported_values_are_rejected_cleanly() {
        assert!(parse_menu_hotkey("").is_none());
        assert!(parse_menu_hotkey("A").is_none());
        assert!(parse_menu_hotkey("Ctrl+Alt").is_none());
        assert!(parse_menu_hotkey("Win+Shift+M").is_none());
        assert!(parse_menu_hotkey("Ctrl+F25").is_none());
        assert_eq!(friendly_menu_hotkey("legacy-value"), "legacy-value");
    }
}
