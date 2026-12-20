//! Native, keyboard-accessible context menu shared by the candidate popup.
//! Its schema section is rebuilt from the engine's compiled YAML model on every
//! open, so custom schemes and Wanxiang releases need no code changes here.

use crate::protocol::MenuModel;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MENU_ITEM_FLAGS, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, PostMessageW, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::PCWSTR;

const CMD_OPEN_PANEL: u32 = 1;
const CMD_OPEN_SETTINGS: u32 = 2;
const CMD_RESTART_ENGINE: u32 = 3;
const CMD_RELOAD_FRONTEND: u32 = 4;
const CMD_VOICE_INPUT: u32 = 5;
const CMD_BINARY_BASE: u32 = 100;
const CMD_GROUP_BASE: u32 = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextAction {
    OpenPanel,
    OpenSettings,
    RestartEngine,
    ReloadFrontend,
    VoiceInput,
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

/// Build and run the native menu on a worker thread. The callback must have
/// released its RefCell borrow: Windows dispatches TSF focus notifications into
/// the host UI thread while the menu's modal message loop is active.
pub fn execute_context_command(owner: usize, model: &MenuModel, include_voice: bool) -> u32 {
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
            // A binary switch is shown as a checkable capability. The label is
            // the non-default/second state (e.g. 提示开, 英译中, 全角); checked
            // means that state is active. Clicking checked turns it back off.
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
            // Ownership of the submenu transfers to its parent.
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
    // Ownership transfers to the root menu.
    std::mem::forget(schema_menu);

    append(
        root.0,
        MF_STRING,
        CMD_OPEN_PANEL as usize,
        "打开状态面板…\tCtrl+`",
    );
    append(
        root.0,
        MF_STRING,
        CMD_OPEN_SETTINGS as usize,
        "打开 Imee 设置…",
    );
    append(root.0, MF_SEPARATOR, 0, "");
    append(root.0, MF_STRING, CMD_RESTART_ENGINE as usize, "重启引擎");
    append(
        root.0,
        MF_STRING,
        CMD_RELOAD_FRONTEND as usize,
        "重载界面与配置",
    );
    if include_voice {
        append(root.0, MF_SEPARATOR, 0, "");
        append(
            root.0,
            MF_STRING,
            CMD_VOICE_INPUT as usize,
            "离线语音输入（本地识别）…",
        );
    }

    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return 0;
    }
    // Do not activate or change the foreground thread here. The menu is owned
    // by the current foreground input host; forcing our NOACTIVATE popup
    // foreground would make TSF cancel the composition being edited.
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

/// Decode a command produced by `execute_context_command`; all state needed
/// for binary toggles is encoded in the numeric command ID, so no raw pointers
/// or non-Send UI handles cross the worker boundary.
pub fn decode_context_command(cmd: u32) -> Option<ContextAction> {
    match cmd {
        0 => None,
        CMD_OPEN_PANEL => Some(ContextAction::OpenPanel),
        CMD_OPEN_SETTINGS => Some(ContextAction::OpenSettings),
        CMD_RESTART_ENGINE => Some(ContextAction::RestartEngine),
        CMD_RELOAD_FRONTEND => Some(ContextAction::ReloadFrontend),
        CMD_VOICE_INPUT => Some(ContextAction::VoiceInput),
        c if c >= CMD_BINARY_BASE && c < CMD_BINARY_BASE + 100 => {
            let relative = c - CMD_BINARY_BASE;
            let index = (relative / 2) as usize;
            let state = (relative % 2) as usize;
            Some(ContextAction::SetSwitch { index, state })
        }
        c if c >= CMD_GROUP_BASE => {
            let relative = c - CMD_GROUP_BASE;
            let index = (relative / 16) as usize;
            let state = (relative % 16) as usize;
            Some(ContextAction::SetSwitch { index, state })
        }
        _ => None,
    }
}
