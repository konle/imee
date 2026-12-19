//! Win32 virtual keys → X11-style key symbols expected by `RimeProcessKey`.
//! Mirrors the conversion used by Weasel (special keys first, then layout-aware ToUnicodeEx).

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyboardState, ToUnicodeEx,
};

pub const SHIFT_MASK: u32 = 1 << 0;
pub const LOCK_MASK: u32 = 1 << 1;
pub const CONTROL_MASK: u32 = 1 << 2;
pub const ALT_MASK: u32 = 1 << 3;
pub const RELEASE_MASK: u32 = 1 << 14;

pub const GRAVE: i32 = 0x60;

/// Information captured from the Win32 event before sending to librime.
#[derive(Clone, Copy, Debug)]
pub struct RimeKey {
    pub keycode: i32,
    pub mask: u32,
}

fn special(vk: u16, extended: bool) -> Option<i32> {
    let code = match vk {
        0x08 => 0xFF08, // VK_BACK
        0x09 => 0xFF09, // VK_TAB
        0x0C => 0xFF0B, // VK_CLEAR
        0x0D => {
            if extended {
                0xFF8D
            } else {
                0xFF0D
            }
        } // VK_RETURN / KP_Enter
        0x10 => 0xFFE1, // VK_SHIFT
        0xA0 => 0xFFE1, // VK_LSHIFT
        0xA1 => 0xFFE2, // VK_RSHIFT
        0x11 => {
            if extended {
                0xFFE4
            } else {
                0xFFE3
            }
        }
        0xA2 => 0xFFE3,                             // VK_LCONTROL
        0xA3 => 0xFFE4,                             // VK_RCONTROL
        0x12 => 0xFFE9,                             // VK_MENU
        0xA4 => 0xFFE9,                             // VK_LMENU
        0xA5 => 0xFFEA,                             // VK_RMENU
        0x13 => 0xFF13,                             // VK_PAUSE
        0x14 => 0xFFE5,                             // VK_CAPITAL
        0x1B => 0xFF1B,                             // VK_ESCAPE
        0x20 => 0x20,                               // VK_SPACE
        0x21 => 0xFF55,                             // VK_PRIOR
        0x22 => 0xFF56,                             // VK_NEXT
        0x23 => 0xFF57,                             // VK_END
        0x24 => 0xFF50,                             // VK_HOME
        0x25 => 0xFF51,                             // VK_LEFT
        0x26 => 0xFF52,                             // VK_UP
        0x27 => 0xFF53,                             // VK_RIGHT
        0x28 => 0xFF54,                             // VK_DOWN
        0x29 => 0xFF60,                             // VK_SELECT
        0x2B => 0xFF62,                             // VK_EXECUTE
        0x2D => 0xFF63,                             // VK_INSERT
        0x2E => 0xFFFF,                             // VK_DELETE
        0x2F => 0xFF6A,                             // VK_HELP
        0x5B => 0xFFE7,                             // VK_LWIN
        0x5C => 0xFFE8,                             // VK_RWIN
        0x60..=0x69 => 0xFFB0 + (vk - 0x60) as i32, // VK_NUMPAD0..9
        0x6A => 0xFFAA,                             // VK_MULTIPLY
        0x6B => 0xFFAB,                             // VK_ADD
        0x6C => 0xFFAC,                             // VK_SEPARATOR
        0x6D => 0xFFAD,                             // VK_SUBTRACT
        0x6E => 0xFFAE,                             // VK_DECIMAL
        0x6F => 0xFFAF,                             // VK_DIVIDE
        0x90 => 0xFF7F,                             // VK_NUMLOCK
        0x91 => 0xFF14,                             // VK_SCROLL
        0x03 => 0xFF69,                             // VK_CANCEL
        0x5D => 0xFF67,                             // VK_APPS
        0x70..=0x87 => 0xFFBE + (vk - 0x70) as i32, // VK_F1..F24
        _ => return None,
    };
    Some(code)
}

/// Convert a WM_KEYDOWN/WM_KEYUP event. Returns None for unsupported keys.
pub fn translate(vk: u16, lparam: isize, is_up: bool) -> Option<RimeKey> {
    let mut state = [0u8; 256];
    if unsafe { GetKeyboardState(&mut state) }.is_err() {
        return None;
    }
    let mut mask = 0u32;
    // TSF may deliver callbacks on a thread whose per-thread key state is not
    // populated (seen with synthetic input and some hosts). Combine both views.
    let down = |vk: usize| {
        state[vk] & 0x80 != 0 || (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0)
    };
    let shift = down(0x10);
    let control = down(0x11);
    let alt = down(0x12);
    if shift {
        mask |= SHIFT_MASK;
    }
    if state[0x14] & 0x01 != 0 || unsafe { GetAsyncKeyState(0x14) } as u16 & 0x0001 != 0 {
        mask |= LOCK_MASK;
    }
    if control {
        mask |= CONTROL_MASK;
    }
    if alt {
        mask |= ALT_MASK;
    }
    // Rime expects the CapsLock keysym before observing the toggled modifier.
    if vk == 0x14 && !is_up {
        mask ^= LOCK_MASK;
    }
    if is_up {
        mask |= RELEASE_MASK;
    }
    let scan = ((lparam >> 16) & 0xFF) as u32;
    let extended = (lparam >> 24) & 1 != 0;
    if let Some(code) = special(vk, extended) {
        // Raw modifier keys are not routed into composition. Their state is in mask.
        if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
            return Some(RimeKey {
                keycode: code,
                mask,
            });
        }
        return Some(RimeKey {
            keycode: code,
            mask,
        });
    }
    // Let ToUnicodeEx see Shift/CapsLock but hide Ctrl/Alt so Ctrl+` yields grave.
    let mut table = state;
    table[0x10] = if shift {
        table[0x10] | 0x80
    } else {
        table[0x10] & !0x80
    };
    table[0x11] = 0;
    table[0x12] = 0;
    let mut buf = [0u16; 8];
    let layout = unsafe { GetKeyboardLayout(0) };
    let n = unsafe { ToUnicodeEx(vk as u32, scan, &table, &mut buf, 0, layout) };
    if n >= 1 {
        // Keysyms for ASCII / BMP characters are their Unicode code points.
        Some(RimeKey {
            keycode: i32::from(buf[0]),
            mask,
        })
    } else {
        None
    }
}
