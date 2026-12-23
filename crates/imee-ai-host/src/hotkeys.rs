//! Dedicated message-pumping thread for global AI hotkeys. It owns no model
//! or UI; it only emits semantic Open/Translate requests to the Rune host.

use imee_core::config::{AiSettings, AppPaths};
use imee_core::voice_service::{MOD_NOREPEAT, parse_hotkey};
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
    RegisterClassExW, SetTimer, TranslateMessage, WM_APP, WM_HOTKEY, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("ImeeAiHotkeys.v1");
const ID_OPEN: i32 = 0x4941;
const ID_TRANSLATE: i32 = 0x4942;
/// Private window message used by another Imee process to ask the resident host
/// to present its existing window through Rune's own AppHandle activation path.
pub const MSG_SHOW_FROM_SETTINGS: u32 = WM_APP + 0x41;
const TIMER_CONFIG: usize = 1;

#[derive(Clone, Copy, Debug)]
pub enum Hotkey {
    Open {
        target: isize,
    },
    Translate {
        target: isize,
    },
    /// Settings-page "start/show": raise the existing panel without capturing
    /// the settings window or discarding the user's draft.
    Show,
}

struct State {
    paths: AppPaths,
    settings: AiSettings,
    open: bool,
    translate: bool,
}

static SENDER: OnceLock<mpsc::Sender<Hotkey>> = OnceLock::new();
static WAKE: OnceLock<Arc<dyn Fn() + Send + Sync>> = OnceLock::new();
static STATE: Mutex<Option<State>> = Mutex::new(None);

#[derive(Default)]
pub struct HotkeyHealth {
    pub open_registered: AtomicBool,
    pub translate_registered: AtomicBool,
}

fn register(hwnd: HWND, id: i32, text: &str) -> bool {
    let Some(spec) = parse_hotkey(text) else {
        crate::diagnostics::info(&format!(
            "hotkey {text}: invalid format or missing modifier"
        ));
        return false;
    };
    match unsafe {
        RegisterHotKey(
            hwnd,
            id,
            HOT_KEY_MODIFIERS(spec.modifiers | MOD_NOREPEAT),
            spec.virtual_key,
        )
    } {
        Ok(()) => {
            crate::diagnostics::info(&format!("hotkey registered: {text}"));
            true
        }
        Err(e) => {
            crate::diagnostics::info(&format!("hotkey registration failed: {text}: {e}"));
            eprintln!("[ai-host] cannot register {text}: {e}");
            false
        }
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY => {
                let target = GetForegroundWindow().0 as isize;
                let event = match wparam.0 as i32 {
                    ID_OPEN => Hotkey::Open { target },
                    ID_TRANSLATE => Hotkey::Translate { target },
                    _ => return LRESULT(0),
                };
                if let Some(tx) = SENDER.get() {
                    let _ = tx.send(event);
                    if let Some(wake) = WAKE.get() {
                        wake();
                    }
                }
                LRESULT(0)
            }
            MSG_SHOW_FROM_SETTINGS => {
                if let Some(tx) = SENDER.get() {
                    let _ = tx.send(Hotkey::Show);
                    if let Some(wake) = WAKE.get() {
                        wake();
                    }
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_CONFIG {
                    if let Ok(mut guard) = STATE.lock() {
                        if let Some(state) = guard.as_mut() {
                            let fresh = state.paths.load_settings().unwrap_or_default().ai;
                            if fresh.enabled != state.settings.enabled
                                || fresh.hotkey != state.settings.hotkey
                                || fresh.translate_hotkey != state.settings.translate_hotkey
                            {
                                if state.open {
                                    let _ = UnregisterHotKey(hwnd, ID_OPEN);
                                }
                                if state.translate {
                                    let _ = UnregisterHotKey(hwnd, ID_TRANSLATE);
                                }
                                state.open =
                                    fresh.enabled && register(hwnd, ID_OPEN, &fresh.hotkey);
                                state.translate = fresh.enabled
                                    && !fresh.translate_hotkey.trim().is_empty()
                                    && register(hwnd, ID_TRANSLATE, &fresh.translate_hotkey);
                                if let Some(health) = HEALTH.get() {
                                    health.open_registered.store(state.open, Ordering::Relaxed);
                                    health
                                        .translate_registered
                                        .store(state.translate, Ordering::Relaxed);
                                }
                                crate::diagnostics::info(&format!(
                                    "configuration refreshed enabled={} open={} translate={}",
                                    fresh.enabled, state.open, state.translate
                                ));
                                state.settings = fresh;
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

static HEALTH: OnceLock<Arc<HotkeyHealth>> = OnceLock::new();

pub fn spawn(
    paths: AppPaths,
    settings: AiSettings,
    tx: mpsc::Sender<Hotkey>,
    health: Arc<HotkeyHealth>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let _ = SENDER.set(tx);
    let _ = HEALTH.set(Arc::clone(&health));
    let _ = WAKE.set(wake);
    let _ = std::thread::Builder::new()
        .name("imee-ai-hotkeys".into())
        .spawn(move || unsafe {
            let hmodule = GetModuleHandleW(None).unwrap_or_default();
            let hinst = HINSTANCE(hmodule.0);
            let mut wc = WNDCLASSEXW::default();
            wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(proc_);
            wc.hInstance = hinst;
            wc.lpszClassName = CLASS;
            let _ = RegisterClassExW(&wc);
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("Imee AI hotkeys"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            ) else {
                return;
            };
            let open = settings.enabled && register(hwnd, ID_OPEN, &settings.hotkey);
            let translate = settings.enabled
                && !settings.translate_hotkey.trim().is_empty()
                && register(hwnd, ID_TRANSLATE, &settings.translate_hotkey);
            health.open_registered.store(open, Ordering::Relaxed);
            health
                .translate_registered
                .store(translate, Ordering::Relaxed);
            crate::diagnostics::info(&format!(
                "hotkey thread ready open={open} translate={translate} ({}, {})",
                settings.hotkey, settings.translate_hotkey
            ));
            eprintln!(
                "[ai-host] hotkeys open={open} translate={translate} ({}, {})",
                settings.hotkey, settings.translate_hotkey
            );
            *STATE.lock().unwrap() = Some(State {
                paths,
                settings,
                open,
                translate,
            });
            let _ = SetTimer(hwnd, TIMER_CONFIG, 500, None);
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
}
