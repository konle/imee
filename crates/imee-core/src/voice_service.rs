//! Voice-service configuration helpers and the explicit compatibility-input
//! gesture. Final text submission lives in `crate::text_commit`.

use std::path::Path;

pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;
pub const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub virtual_key: u32,
}

impl HotkeySpec {
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.modifiers & MOD_CONTROL != 0 {
            parts.push("Ctrl");
        }
        if self.modifiers & MOD_ALT != 0 {
            parts.push("Alt");
        }
        if self.modifiers & MOD_SHIFT != 0 {
            parts.push("Shift");
        }
        if self.modifiers & MOD_WIN != 0 {
            parts.push("Win");
        }
        let key = if (b'A' as u32..=b'Z' as u32).contains(&self.virtual_key) {
            ((self.virtual_key as u8) as char).to_string()
        } else if (b'0' as u32..=b'9' as u32).contains(&self.virtual_key) {
            ((self.virtual_key as u8) as char).to_string()
        } else if (0x70..=0x87).contains(&self.virtual_key) {
            format!("F{}", self.virtual_key - 0x6F)
        } else if self.virtual_key == 0x20 {
            "Space".into()
        } else {
            format!("VK{:02X}", self.virtual_key)
        };
        parts.push(&key);
        parts.join("+")
    }
}

/// Parse persisted shortcut text such as "Ctrl+Alt+V". A plain F-key is
/// allowed; letter/digit keys require at least one modifier.
pub fn parse_hotkey(text: &str) -> Option<HotkeySpec> {
    let mut modifiers = 0u32;
    let mut key: Option<u32> = None;
    for raw in text.split('+') {
        let token = raw.trim().to_ascii_uppercase();
        if token.is_empty() {
            return None;
        }
        match token.as_str() {
            "CTRL" | "CONTROL" => modifiers |= MOD_CONTROL,
            "ALT" => modifiers |= MOD_ALT,
            "SHIFT" => modifiers |= MOD_SHIFT,
            "WIN" | "WINDOWS" | "META" => modifiers |= MOD_WIN,
            _ => {
                if key.is_some() {
                    return None;
                }
                let vk = if token.len() == 1 && token.as_bytes()[0].is_ascii_alphanumeric() {
                    token.as_bytes()[0] as u32
                } else if token == "SPACE" {
                    0x20
                } else if let Some(n) = token.strip_prefix('F').and_then(|s| s.parse::<u32>().ok())
                {
                    if !(1..=24).contains(&n) {
                        return None;
                    }
                    0x6F + n
                } else {
                    return None;
                };
                key = Some(vk);
            }
        }
    }
    let virtual_key = key?;
    let is_function = (0x70..=0x87).contains(&virtual_key);
    if modifiers == 0 && !is_function {
        return None;
    }
    Some(HotkeySpec {
        modifiers,
        virtual_key,
    })
}

/// Stable, per-home mutex name for the single resident voice service instance.
pub fn service_mutex_name(home: &Path) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for b in home.to_string_lossy().to_lowercase().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("Local\\Imee.VoiceService.{hash:016x}")
}

/// Collapse a selection to its right edge before an insertion-only action
/// (reply draft / information result). This is an explicit producer gesture,
/// not final text delivery; the text itself still goes through the commit
/// router and is acknowledged by the real document sink.
#[cfg(windows)]
pub fn collapse_selection_to_end() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_RIGHT,
    };
    let make = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_RIGHT,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [make(Default::default()), make(KEYEVENTF_KEYUP)];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
pub fn collapse_selection_to_end() {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hotkey_parser_normalizes_common_combinations() {
        let a = parse_hotkey("Ctrl+Alt+V").unwrap();
        assert_eq!(a.display(), "Ctrl+Alt+V");
        assert_eq!(a.modifiers, MOD_CONTROL | MOD_ALT);
        assert_eq!(a.virtual_key, b'V' as u32);
        let f = parse_hotkey("shift+F9").unwrap();
        assert_eq!(f.display(), "Shift+F9");
        assert!(parse_hotkey("V").is_none());
        assert_eq!(parse_hotkey("Ctrl+V+Alt").unwrap().display(), "Ctrl+Alt+V");
        assert!(parse_hotkey("Ctrl+NoSuchKey").is_none());
    }
    #[test]
    fn general_capslock_switch_generates_rime_patch() {
        let dir = tempfile::tempdir().unwrap();
        crate::catalog::write_rime_patch(dir.path(), &["wanxiang_pro".into()], true).unwrap();
        let text = std::fs::read_to_string(dir.path().join("default.custom.yaml")).unwrap();
        assert!(text.contains("good_old_caps_lock: false"));
        crate::catalog::write_rime_patch(dir.path(), &["wanxiang_pro".into()], false).unwrap();
        let text = std::fs::read_to_string(dir.path().join("default.custom.yaml")).unwrap();
        assert!(text.contains("good_old_caps_lock: true"));
    }
    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrips_remote_api_key_without_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::config::AppPaths::new(dir.path());
        crate::ai::save_ai_api_key(&paths, "sk-qa-example-secret").unwrap();
        let raw = std::fs::read(dir.path().join("secrets").join("ai_api_key.dpapi")).unwrap();
        assert!(!raw.windows(10).any(|w| w == b"sk-qa-exam"));
        assert_eq!(
            crate::ai::load_ai_api_key(&paths).as_deref(),
            Some("sk-qa-example-secret")
        );
        crate::ai::save_ai_api_key(&paths, "").unwrap();
        assert!(crate::ai::load_ai_api_key(&paths).is_none());
    }
}
