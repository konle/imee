//! Disposable out-of-process renderer. It owns no input or Rime state.
//! The TSF shim feeds it snapshots over stdin and receives semantic clicks on
//! stdout. Updating/replacing this executable therefore never requires Windows
//! or any application hosting the TSF DLL to restart.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod window;

use imee_core::appearance::{
    RuntimeAppearance, load_render_appearance, settings_changed_message_id,
};
use imee_core::config::AppPaths;
use imee_core::protocol::{EngineSnapshot, MenuModel};
use imee_core::render_protocol::{HostCommand, HostEvent, RENDER_PROTOCOL, RenderState};
use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::mem::size_of;
use std::ptr;
use std::rc::{Rc, Weak};
use std::sync::mpsc;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetCursorPos,
    GetWindowLongPtrW, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetWindowLongPtrW, TranslateMessage, WINDOW_EX_STYLE,
    WM_NCDESTROY, WM_NULL, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

pub struct UiState {
    /// Global per-user configuration. This disposable process is the owner of
    /// appearance interpretation; the TSF shim only forwards input/UI facts.
    pub paths: AppPaths,
    pub appearance: RuntimeAppearance,
    private_font_loaded: Option<String>,
    pub palette: window::Palette,
    pub weak_self: Weak<RefCell<UiState>>,
    pub snapshot: EngineSnapshot,
    pub menu: Option<MenuModel>,
    pub menu_selected: usize,
    pub menu_hwnd: Option<HWND>,
    pub candidate_hwnd: Option<HWND>,
    pub candidate_layout: window::CandidateLayout,
    pub menu_layout: window::MenuLayout,
    pub candidate_scale: f32,
    pub show_comments: bool,
    pub candidate_font: Option<String>,
    pub candidate_font_path: Option<String>,
    pub caret: Option<RECT>,
}

impl UiState {
    pub fn emit(&self, event: HostEvent) {
        if let Ok(line) = serde_json::to_string(&event) {
            if std::env::var_os("IMEE_HOST_TRACE").is_some() {
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(std::env::temp_dir().join("imee-host-events.log"))
                {
                    let _ = writeln!(f, "{line}");
                }
            }
            let stdout = std::io::stdout();
            let mut out = stdout.lock();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
    }

    pub fn caret_rect(&self) -> RECT {
        self.caret.unwrap_or_default()
    }

    pub fn caret_rect_or_cursor(&self) -> (i32, i32) {
        if let Some(r) = self.caret {
            return (r.left, r.bottom);
        }
        let mut p = windows::Win32::Foundation::POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }
}

fn to_rect(r: imee_core::render_protocol::UiRect) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn register_private_font(path: &str) -> bool {
    if !std::path::Path::new(path).is_file() {
        return false;
    }
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        // Private, process-scoped registration from Imee's managed fonts copy.
        // No system font installation or HKLM change is needed.
        windows::Win32::Graphics::Gdi::AddFontResourceExW(
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::Graphics::Gdi::FR_PRIVATE,
            None,
        ) > 0
    }
}

fn set_appearance(inner: &mut UiState, appearance: RuntimeAppearance) {
    let appearance = appearance.normalized();
    inner.palette = window::palette(&appearance.palette);
    inner.candidate_scale = appearance.candidate_scale;
    inner.show_comments = appearance.show_comments;
    inner.candidate_font = appearance.candidate_font.clone();
    inner.candidate_font_path = appearance.candidate_font_path.clone();
    if inner.private_font_loaded.as_deref() != appearance.candidate_font_path.as_deref() {
        inner.private_font_loaded = appearance
            .candidate_font_path
            .as_deref()
            .filter(|path| register_private_font(path))
            .map(str::to_string);
    }
    inner.appearance = appearance;
}

fn appearance_from_disk(inner: &UiState) -> Option<RuntimeAppearance> {
    load_render_appearance(&inner.paths).ok().flatten()
}

fn apply(state: &Rc<RefCell<UiState>>, render: RenderState) {
    let mut inner = state.borrow_mut();
    inner.snapshot = render.snapshot;
    inner.menu = render.menu;
    inner.menu_selected = render.menu_selected;
    // The persisted per-user snapshot is authoritative even when an older TSF
    // shim launched this helper: that shim knows only frozen typed fields.
    // Typed RenderState values are solely a rolling-upgrade fallback when the
    // settings file does not exist yet.
    let appearance = appearance_from_disk(&inner).unwrap_or_else(|| {
        RuntimeAppearance {
            palette: render.palette,
            candidate_scale: render.scale,
            show_comments: render.show_comments,
            candidate_font: render.candidate_font,
            candidate_font_path: render.candidate_font_path,
        }
        .normalized()
    });
    set_appearance(&mut inner, appearance);
    inner.caret = render.caret.map(to_rect);
    if inner.menu.is_some() {
        window::hide_window(inner.candidate_hwnd);
        window::show_menu_window(&mut inner);
    } else {
        window::hide_window(inner.menu_hwnd);
        let snap = &inner.snapshot;
        let has_candidates = snap
            .menu
            .as_ref()
            .map(|m| !m.candidates.is_empty())
            .unwrap_or(false);
        let has_preedit = snap
            .composition
            .as_ref()
            .map(|c| !c.preedit.is_empty())
            .unwrap_or(false);
        let show = snap.engine_ready && (has_candidates || (snap.status.composing && has_preedit));
        if show {
            window::show_candidate_window(&mut inner);
        } else {
            window::hide_window(inner.candidate_hwnd);
        }
    }
    let hwnd = inner.candidate_hwnd.or(inner.menu_hwnd);
    // WM_PAINT borrows the same RefCell. Release our update borrow before
    // UpdateWindow sends it synchronously, otherwise paint is skipped and the
    // freshly shown window stays blank until an unrelated repaint.
    drop(inner);
    if let Some(hwnd) = hwnd {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            let _ = windows::Win32::Graphics::Gdi::UpdateWindow(hwnd);
        }
    }
}

/// Reload renderer-owned appearance after the GUI broadcasts a settings
/// revision. Repaint/re-layout only windows that are actually on screen, so an
/// idle but visible candidate popup changes font/theme without another key.
/// Returns true when the normalized snapshot changed.
fn refresh_visible_appearance(state: &Rc<RefCell<UiState>>) -> bool {
    let Some(appearance) = ({
        let inner = state.borrow();
        appearance_from_disk(&inner)
    }) else {
        return false;
    };
    let mut inner = state.borrow_mut();
    if inner.appearance == appearance {
        return false;
    }
    let candidate_visible = inner
        .candidate_hwnd
        .map(|h| unsafe { IsWindowVisible(h).as_bool() })
        .unwrap_or(false);
    let menu_visible = inner
        .menu_hwnd
        .map(|h| unsafe { IsWindowVisible(h).as_bool() })
        .unwrap_or(false);
    set_appearance(&mut inner, appearance);
    if menu_visible {
        let _ = window::show_menu_window(&mut inner);
    } else if candidate_visible {
        let _ = window::show_candidate_window(&mut inner);
    }
    let hwnd = if menu_visible {
        inner.menu_hwnd
    } else if candidate_visible {
        inner.candidate_hwnd
    } else {
        None
    };
    drop(inner);
    if let Some(hwnd) = hwnd {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            let _ = windows::Win32::Graphics::Gdi::UpdateWindow(hwnd);
        }
    }
    true
}

unsafe extern "system" fn pump_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == settings_changed_message_id() {
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Weak<RefCell<UiState>>;
            if !raw.is_null() {
                if let Some(state) = (*raw).upgrade() {
                    let _ = refresh_visible_appearance(&state);
                }
            }
            return LRESULT(0);
        }
        if msg == WM_NCDESTROY {
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Weak<RefCell<UiState>>;
            if !raw.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(raw));
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

fn main() {
    // TSF host applications (Chromium/Electron, Qt, WinUI) are per-monitor
    // DPI aware and report caret coordinates in physical pixels. This helper
    // must use the same coordinate space; otherwise Windows bitmap-scales our
    // GDI surface (blurry text) and virtualizes/misplaces the popup.
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let (tx, rx) = mpsc::channel::<HostCommand>();
    // Dedicated stdin thread keeps the UI/message pump responsive even while
    // modal context menus are open or Windows delivers nested paint messages.
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<HostCommand>(&line) {
                Ok(cmd) => {
                    let shutdown = matches!(cmd, HostCommand::Shutdown);
                    if tx.send(cmd).is_err() {
                        break;
                    }
                    if shutdown {
                        break;
                    }
                }
                Err(e) => {
                    let _ = writeln!(
                        std::io::stderr(),
                        "[imee-ui-host] command json rejected: {e}"
                    );
                }
            }
        }
    });

    let hmodule = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let hinst = HINSTANCE(hmodule.0);
    let class = w!("ImeeUiHostPump.v1");
    let mut wc = WNDCLASSEXW::default();
    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(pump_proc);
    wc.hInstance = hinst;
    wc.lpszClassName = class;
    unsafe {
        RegisterClassExW(&wc);
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Imee UI Host"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            HWND(ptr::null_mut()),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();
    if hwnd.0.is_null() {
        return;
    }
    let paths = AppPaths::discover();
    let initial = load_render_appearance(&paths)
        .ok()
        .flatten()
        .unwrap_or_default();
    let private_font_loaded = initial
        .candidate_font_path
        .as_deref()
        .filter(|path| register_private_font(path))
        .map(str::to_string);
    let state: Rc<RefCell<UiState>> = Rc::new_cyclic(|weak| {
        RefCell::new(UiState {
            paths: paths.clone(),
            palette: window::palette(&initial.palette),
            candidate_scale: initial.candidate_scale,
            show_comments: initial.show_comments,
            candidate_font: initial.candidate_font.clone(),
            candidate_font_path: initial.candidate_font_path.clone(),
            private_font_loaded,
            appearance: initial.clone(),
            weak_self: weak.clone(),
            snapshot: EngineSnapshot::unavailable(""),
            menu: None,
            menu_selected: 0,
            menu_hwnd: None,
            candidate_hwnd: None,
            candidate_layout: Default::default(),
            menu_layout: Default::default(),
            caret: None,
        })
    });
    let raw = Box::into_raw(Box::new(Rc::downgrade(&state)));
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
    }
    let mut msg = MSG::default();
    loop {
        unsafe {
            while PeekMessageW(&mut msg, HWND(ptr::null_mut()), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        match rx.recv_timeout(std::time::Duration::from_millis(4)) {
            Ok(HostCommand::Render(render)) => {
                if render.protocol != RENDER_PROTOCOL {
                    state.borrow().emit(HostEvent::HostUnavailable {
                        reason: format!(
                            "renderer protocol {} != {}",
                            render.protocol, RENDER_PROTOCOL
                        ),
                    });
                    continue;
                }
                apply(&state, render);
            }
            Ok(HostCommand::HideCandidate) => {
                let inner = state.borrow();
                window::hide_window(inner.candidate_hwnd);
            }
            Ok(HostCommand::HideMenu) => {
                let inner = state.borrow();
                window::hide_window(inner.menu_hwnd);
            }
            Ok(HostCommand::ContextMenu { model }) => {
                // Run the native popup on this disposable host thread. TSF's UI
                // thread remains completely free; the returned numeric command
                // is sent back through stdout for the shim to decode/execute.
                let cmd =
                    imee_core::context_menu::execute_context_command(hwnd.0 as usize, &model, true);
                state
                    .borrow()
                    .emit(HostEvent::ContextCommand { command: cmd });
                unsafe {
                    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                }
            }
            Ok(HostCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    let inner = state.borrow();
    window::hide_window(inner.candidate_hwnd);
    window::hide_window(inner.menu_hwnd);
    unsafe {
        PostQuitMessage(0);
    }
}
