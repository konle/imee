//! Tray-only notification-area context menu. Kept outside shared TSF code so
//! the resident input shim never links AI menus or lifecycle policy.

use imee_core::protocol::MenuModel;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MENU_ITEM_FLAGS, MF_CHECKED,
    MF_DISABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, PostMessageW,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::PCWSTR;

const CMD_SETTINGS: u32 = 2;
const CMD_RESTART_ENGINE: u32 = 3;
const CMD_RELOAD: u32 = 4;
const CMD_OPEN_AI: u32 = 5;
const CMD_RESTART_AI: u32 = 6;
const CMD_BINARY_BASE: u32 = 100;
const CMD_GROUP_BASE: u32 = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    RestartEngine,
    ReloadFrontend,
    OpenAi,
    RestartAi,
    SetSwitch { index: usize, state: usize },
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

struct MenuGuard(windows::Win32::UI::WindowsAndMessaging::HMENU);
impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

fn append(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    flags: MENU_ITEM_FLAGS,
    id: usize,
    label: &str,
) -> bool {
    let text = wide(label);
    unsafe { AppendMenuW(menu, flags, id, PCWSTR(text.as_ptr())).is_ok() }
}

pub fn execute_tray_menu(owner: usize, model: &MenuModel, ai_status: &str) -> u32 {
    let hwnd = HWND(owner as *mut std::ffi::c_void);
    let Ok(root) = (unsafe { CreatePopupMenu() }) else {
        return 0;
    };
    let root = MenuGuard(root);
    let Ok(schema_menu) = (unsafe { CreatePopupMenu() }) else {
        return 0;
    };
    let schema_menu = MenuGuard(schema_menu);
    for (index, sw) in model.switches.iter().enumerate() {
        if sw.labels.len() == 2 {
            let label = sw.labels.get(1).map(String::as_str).unwrap_or("开启");
            let mut text = label.to_string();
            if let Some(shortcut) = &sw.shortcut {
                text.push('\t');
                text.push_str(shortcut);
            }
            let flags = MF_STRING
                | if sw.active > 0 {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            append(
                schema_menu.0,
                flags,
                (CMD_BINARY_BASE + index as u32 * 2 + u32::from(sw.active == 0)) as usize,
                &text,
            );
        } else if sw.labels.len() > 2 {
            let Ok(group) = (unsafe { CreatePopupMenu() }) else {
                continue;
            };
            let group = MenuGuard(group);
            for (state, label) in sw.labels.iter().enumerate() {
                let flags = MF_STRING
                    | if state == sw.active {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                append(
                    group.0,
                    flags,
                    (CMD_GROUP_BASE + index as u32 * 16 + state as u32) as usize,
                    label,
                );
            }
            let mut title = sw.labels.join(" / ");
            if let Some(shortcut) = &sw.shortcut {
                title.push_str("  ");
                title.push_str(shortcut);
            }
            let text = wide(&title);
            unsafe {
                let _ = AppendMenuW(
                    schema_menu.0,
                    MF_POPUP,
                    group.0.0 as usize,
                    PCWSTR(text.as_ptr()),
                );
            }
            std::mem::forget(group);
        }
    }
    let mode = model
        .switches
        .iter()
        .find(|s| s.id() == "ascii_mode")
        .and_then(|s| s.labels.get(s.active))
        .map(String::as_str)
        .unwrap_or("");
    let header = if mode.is_empty() {
        model.schema_name.clone()
    } else {
        format!("{} · {}", model.schema_name, mode)
    };
    let header_wide = wide(&header);
    unsafe {
        let _ = AppendMenuW(
            root.0,
            MF_POPUP,
            schema_menu.0.0 as usize,
            PCWSTR(header_wide.as_ptr()),
        );
    }
    std::mem::forget(schema_menu);
    append(root.0, MF_STRING | MF_DISABLED | MF_GRAYED, 0, ai_status);
    append(root.0, MF_STRING, CMD_OPEN_AI as usize, "打开 AI 助手");
    append(root.0, MF_STRING, CMD_RESTART_AI as usize, "重启 AI 助手");
    append(root.0, MF_SEPARATOR, 0, "");
    append(root.0, MF_STRING, CMD_SETTINGS as usize, "打开 Imee 设置…");
    append(root.0, MF_STRING, CMD_RESTART_ENGINE as usize, "重启引擎");
    append(root.0, MF_STRING, CMD_RELOAD as usize, "重载界面与配置");
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return 0;
    }
    let cmd = unsafe {
        TrackPopupMenuEx(
            root.0,
            (TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        )
        .0 as u32
    };
    unsafe {
        let _ = PostMessageW(
            hwnd,
            WM_NULL,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(0),
        );
    }
    cmd
}

pub fn decode(cmd: u32) -> Option<TrayAction> {
    match cmd {
        0 => None,
        CMD_SETTINGS => Some(TrayAction::OpenSettings),
        CMD_RESTART_ENGINE => Some(TrayAction::RestartEngine),
        CMD_RELOAD => Some(TrayAction::ReloadFrontend),
        CMD_OPEN_AI => Some(TrayAction::OpenAi),
        CMD_RESTART_AI => Some(TrayAction::RestartAi),
        c if c >= CMD_BINARY_BASE && c < CMD_BINARY_BASE + 100 => {
            let relative = c - CMD_BINARY_BASE;
            Some(TrayAction::SetSwitch {
                index: (relative / 2) as usize,
                state: (relative % 2) as usize,
            })
        }
        c if c >= CMD_GROUP_BASE => {
            let relative = c - CMD_GROUP_BASE;
            Some(TrayAction::SetSwitch {
                index: (relative / 16) as usize,
                state: (relative % 16) as usize,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_ai_commands_decode_without_engine_state() {
        assert_eq!(decode(CMD_SETTINGS), Some(TrayAction::OpenSettings));
        assert_eq!(decode(CMD_OPEN_AI), Some(TrayAction::OpenAi));
        assert_eq!(decode(CMD_RESTART_AI), Some(TrayAction::RestartAi));
        assert_eq!(
            decode(CMD_BINARY_BASE + 4),
            Some(TrayAction::SetSwitch { index: 2, state: 0 })
        );
        assert_eq!(decode(0), None);
    }
}
