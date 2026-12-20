//! Coordination between the resident voice service and stable TSF bridges.
//! The service owns hotkeys/capture/overlay/models; TSF only receives the final
//! plain text through WM_COPYDATA and commits it in the foreground session.

use std::path::Path;

pub const VOICE_FINAL_MAGIC: usize = 0x494D_4556; // "IMEV"
pub const VOICE_RECEIVER_CLASS: &str = "ImeeRenderReceiver.v1";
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

#[cfg(windows)]
pub fn broadcast_voice_text(text: &str) -> usize {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA,
    };
    if text.is_empty() {
        return 0;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    let cds = COPYDATASTRUCT {
        dwData: VOICE_FINAL_MAGIC,
        cbData: bytes as u32,
        lpData: wide.as_ptr() as *mut std::ffi::c_void,
    };
    let mut receivers: Vec<HWND> = Vec::new();
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        unsafe {
            let mut buf = [0u16; 128];
            let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
            if String::from_utf16_lossy(&buf[..n]) == VOICE_RECEIVER_CLASS {
                (*(data.0 as *mut Vec<HWND>)).push(hwnd);
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM((&mut receivers as *mut Vec<HWND>) as isize),
        );
    }
    let mut delivered = 0usize;
    for receiver in receivers {
        let mut result = 0usize;
        let ok = unsafe {
            SendMessageTimeoutW(
                receiver,
                WM_COPYDATA,
                WPARAM(receiver.0 as usize),
                LPARAM((&cds as *const COPYDATASTRUCT) as isize),
                SMTO_ABORTIFHUNG,
                500,
                Some(&mut result),
            )
        };
        if ok.0 != 0 && result != 0 {
            delivered += 1;
        }
    }
    delivered
}

#[cfg(not(windows))]
pub fn broadcast_voice_text(_text: &str) -> usize {
    0
}

/// Outcome of submitting final plain text. The native path uses the frozen
/// v1 TSF receiver. Compatibility typing is an explicit fallback for already
/// loaded legacy bridges or applications without the native receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    Native(usize),
    CompatibilityTyped,
    NoTarget,
}

impl CommitOutcome {
    pub fn label(self) -> &'static str {
        match self {
            Self::Native(_) => "已提交到当前输入框（原生 TSF）",
            Self::CompatibilityTyped => "已通过兼容键入送入当前应用",
            Self::NoTarget => "没有可接收文字的前台输入目标",
        }
    }
    pub fn success(self) -> bool {
        !matches!(self, Self::NoTarget)
    }
}

/// Single submission entry for every text producer (voice, AI actions, future
/// input sources). Never send model output straight to TSF or synthetic input.
#[cfg(windows)]
pub fn commit_final_text(text: &str) -> CommitOutcome {
    if text.is_empty() {
        return CommitOutcome::NoTarget;
    }
    let native = broadcast_voice_text(text);
    if native > 0 {
        return CommitOutcome::Native(native);
    }
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return CommitOutcome::NoTarget;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(foreground, Some(&mut pid));
    }
    if pid == std::process::id() || pid == 0 {
        return CommitOutcome::NoTarget;
    }
    if send_unicode_units(text) > 0 {
        CommitOutcome::CompatibilityTyped
    } else {
        CommitOutcome::NoTarget
    }
}

#[cfg(not(windows))]
pub fn commit_final_text(_text: &str) -> CommitOutcome {
    CommitOutcome::NoTarget
}

#[cfg(windows)]
fn send_unicode_units(text: &str) -> usize {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
        VIRTUAL_KEY,
    };
    let mut sent = 0usize;
    for unit in text.encode_utf16() {
        let make = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [
            make(KEYEVENTF_UNICODE),
            make(KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ];
        let n = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if n == 0 {
            break;
        }
        sent += 1;
    }
    sent
}

/// Collapse a selection to its right edge before an insertion-only action
/// (reply draft / information result). This is keyboard input, not text commit.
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
