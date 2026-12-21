//! Opt-in compatibility capture for applications without UI Automation text
//! selection. It refuses rich/non-text clipboard contents it cannot restore
//! losslessly, waits for the global hotkey modifiers to be released, and only
//! synthesizes Ctrl+C while the recorded target is foreground.

use crate::context::CaptureFailure;
use std::mem::size_of;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_C, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

const CF_UNICODETEXT: u32 = 13;
const CF_TEXT: u32 = 1;
const CF_OEMTEXT: u32 = 7;
const CF_LOCALE: u32 = 16;

fn open_with_retry() -> bool {
    for _ in 0..8 {
        if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    false
}

/// Snapshot only plain text. If the clipboard contains images, files, HTML or
/// any custom format, return a distinct failure instead of destroying data we
/// cannot restore faithfully.
fn snapshot_plain_text() -> Result<Option<String>, CaptureFailure> {
    if !open_with_retry() {
        return Err(CaptureFailure::ClipboardBusy);
    }
    let mut formats = Vec::new();
    let mut format = unsafe { EnumClipboardFormats(0) };
    while format != 0 && formats.len() < 64 {
        formats.push(format);
        format = unsafe { EnumClipboardFormats(format) };
    }
    let has_rich = formats
        .iter()
        .any(|f| !matches!(*f, CF_UNICODETEXT | CF_TEXT | CF_OEMTEXT | CF_LOCALE));
    if has_rich {
        unsafe {
            let _ = CloseClipboard();
        }
        return Err(CaptureFailure::ClipboardRichContent);
    }
    let text = if formats.contains(&CF_UNICODETEXT) {
        read_unicode_locked()?
    } else {
        None
    };
    unsafe {
        let _ = CloseClipboard();
    }
    Ok(text)
}

fn read_unicode_locked() -> Result<Option<String>, CaptureFailure> {
    let Ok(handle) = (unsafe { GetClipboardData(CF_UNICODETEXT) }) else {
        return Ok(None);
    };
    let global = HGLOBAL(handle.0);
    let ptr = unsafe { GlobalLock(global) } as *const u16;
    if ptr.is_null() {
        return Ok(None);
    }
    let units = unsafe { GlobalSize(global) } / size_of::<u16>();
    let mut text = Vec::new();
    for index in 0..units {
        let unit = unsafe { *ptr.add(index) };
        if unit == 0 {
            break;
        }
        text.push(unit);
    }
    unsafe {
        let _ = GlobalUnlock(global);
    }
    Ok(Some(String::from_utf16_lossy(&text)))
}

fn read_clipboard_text() -> Result<String, CaptureFailure> {
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.is_err() || !open_with_retry() {
        return Err(CaptureFailure::ClipboardEmpty);
    }
    let result = read_unicode_locked();
    unsafe {
        let _ = CloseClipboard();
    }
    match result? {
        Some(text) if !text.trim().is_empty() => Ok(text),
        _ => Err(CaptureFailure::ClipboardEmpty),
    }
}

/// Used by the panel's image paste router: ordinary Ctrl+V keeps pasting
/// non-empty clipboard text into the focused editor; only an image-only
/// clipboard becomes an attachment automatically.
pub fn has_nonempty_text() -> bool {
    read_clipboard_text().is_ok()
}

fn write_plain_text(text: &str) -> Result<(), CaptureFailure> {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = units.len() * size_of::<u16>();
    let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }
        .map_err(|_| CaptureFailure::ClipboardRestore)?;
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        unsafe {
            let _ = GlobalFree(global);
        }
        return Err(CaptureFailure::ClipboardRestore);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(units.as_ptr() as *const u8, ptr as *mut u8, bytes);
        let _ = GlobalUnlock(global);
    }
    let stored = unsafe { SetClipboardData(CF_UNICODETEXT, HANDLE(global.0)) };
    if stored.is_err() {
        unsafe {
            let _ = GlobalFree(global);
        }
        return Err(CaptureFailure::ClipboardRestore);
    }
    Ok(())
}

fn restore(previous: Option<&str>) -> Result<(), CaptureFailure> {
    if !open_with_retry() {
        return Err(CaptureFailure::ClipboardRestore);
    }
    let result = (|| {
        unsafe { EmptyClipboard() }.map_err(|_| CaptureFailure::ClipboardRestore)?;
        if let Some(text) = previous {
            write_plain_text(text)?;
        }
        Ok(())
    })();
    unsafe {
        let _ = CloseClipboard();
    }
    result
}

fn wait_modifiers_released() -> bool {
    let deadline = Instant::now() + Duration::from_millis(450);
    loop {
        let held = unsafe {
            (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0
                || (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0
        };
        if !held {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn send_ctrl_c() -> bool {
    let make = |vk: VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [
        make(VK_CONTROL, Default::default()),
        make(VK_C, Default::default()),
        make(VK_C, KEYEVENTF_KEYUP),
        make(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) == inputs.len() as u32 }
}

pub fn capture(target: isize) -> Result<String, CaptureFailure> {
    if !wait_modifiers_released() {
        return Err(CaptureFailure::HotkeyStillHeld);
    }
    let previous = snapshot_plain_text()?;
    if unsafe { GetForegroundWindow().0 as isize } != target {
        return Err(CaptureFailure::TargetLost);
    }
    let sequence = unsafe { GetClipboardSequenceNumber() };
    if !send_ctrl_c() {
        return Err(CaptureFailure::ClipboardCopyFailed);
    }
    let deadline = Instant::now() + Duration::from_millis(550);
    let mut captured = None;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        if unsafe { GetClipboardSequenceNumber() } != sequence {
            captured = read_clipboard_text().ok();
            if captured.is_some() {
                break;
            }
        }
    }
    // Give the target a moment to finish writing all clipboard formats before
    // replacing its output with the original plain-text content.
    std::thread::sleep(Duration::from_millis(30));
    let restored = restore(previous.as_deref());
    let text = captured.ok_or(CaptureFailure::ClipboardCopyTimeout)?;
    restored?;
    Ok(text)
}
