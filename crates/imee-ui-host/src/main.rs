//! Disposable out-of-process renderer. It owns no input or Rime state.
//! The TSF shim feeds it snapshots over stdin and receives semantic clicks on
//! stdout. Updating/replacing this executable therefore never requires Windows
//! or any application hosting the TSF DLL to restart.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod window;

use imee_core::anchor::{AnchorPolicy, AnchorSource, UiPoint};
use imee_core::appearance::{
    ResolvedBackdrop, ResolvedTheme, RuntimeAppearance, detect_system_appearance,
    load_render_appearance, resolve_backdrop, resolve_theme, settings_changed_message_id,
};
use imee_core::config::AppPaths;
use imee_core::protocol::{EngineSnapshot, MenuModel};
use imee_core::render_protocol::{
    HostCommand, HostEvent, PresenterPointerButton, RENDER_PROTOCOL, RenderState, UiRect,
};
use imee_core::shared_frame::{FrameWriter, SHARED_FRAME_SLOTS};
use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::ptr;
use std::rc::{Rc, Weak};
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetCursorPos,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, MSG, PM_REMOVE,
    PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW, SetWindowLongPtrW,
    TranslateMessage, WINDOW_EX_STYLE, WM_NCDESTROY, WM_NULL, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

const CREATE_NO_WINDOW: u32 = 0x08000000;

fn paths_from_args() -> AppPaths {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--home" {
            if let Some(dir) = args.next() {
                return AppPaths::new(PathBuf::from(dir));
            }
        }
    }
    AppPaths::discover()
}

fn broker_log(paths: &AppPaths, message: &str) {
    let _ = std::fs::create_dir_all(&paths.logs);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.logs.join("ui-host.log"))
    {
        let _ = writeln!(file, "[ui-host:{secs}] {message}");
    }
}

fn broker_trace(paths: &AppPaths, message: &str) {
    if std::env::var_os("IMEE_RENDER_TRACE").is_some() {
        broker_log(paths, message);
    }
}

/// Desktop-side renderer broker. Restricted TSF hosts (for example packaged
/// Windows shells) cannot reliably create a desktop child process. They can,
/// however, connect to this already-running desktop pipe. Each connection gets
/// an isolated renderer child, preserving the existing stdin/stdout JSON-line
/// protocol and ensuring a crash in one host's renderer cannot affect another.
fn run_broker() -> std::io::Result<()> {
    let paths = paths_from_args();
    let Some(_instance) = imee_core::instance::acquire_instance("RenderBroker", &paths.home)?
    else {
        return Ok(());
    };
    paths
        .ensure_dirs()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let name = paths.render_pipe_name();
    let mut listener = imee_core::ipc::PipeListener::bind(&name)?;
    broker_log(
        &paths,
        &format!("listening on {name} pid={}", std::process::id()),
    );
    loop {
        match listener.accept() {
            Ok(endpoint) => {
                let client_paths = paths.clone();
                broker_trace(&paths, "renderer client accepted");
                std::thread::spawn(move || {
                    if let Err(error) = serve_broker_client(endpoint, &client_paths) {
                        broker_log(&client_paths, &format!("renderer session ended: {error}"));
                    }
                });
            }
            Err(error) => {
                broker_log(&paths, &format!("accept error: {error}"));
                std::thread::sleep(Duration::from_millis(80));
            }
        }
    }
}

fn serve_broker_client(
    endpoint: imee_core::ipc::PipeEndpoint,
    paths: &AppPaths,
) -> std::io::Result<()> {
    use imee_core::render_protocol::{HostCommand, HostEvent};
    use std::sync::atomic::{AtomicU64, Ordering};
    static SESSIONS: AtomicU64 = AtomicU64::new(1);
    let mut commands = endpoint;
    // Windows synchronous duplex pipes serialize concurrent read/write on
    // duplicated handles. Use two one-way pipes instead: TSF writes commands
    // here and reads renderer events from its own session pipe. This keeps
    // both directions independent even while a large frame is being sent.
    let session = SESSIONS.fetch_add(1, Ordering::Relaxed);
    let event_pipe = format!(
        r"\\.\pipe\imee-render-events-{}-{session}",
        std::process::id()
    );
    let mut event_listener = imee_core::ipc::PipeListener::bind(&event_pipe)?;
    commands
        .send(&event_pipe)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    broker_trace(paths, &format!("offered event pipe {event_pipe}"));
    let mut events = event_listener.accept()?;
    broker_trace(paths, "renderer event channel connected");
    let exe = std::env::current_exe()?;
    let mut child = Command::new(exe)
        .arg("--home")
        .arg(&paths.home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    broker_trace(paths, &format!("renderer child pid={}", child.id()));
    let mut child_stdin = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("renderer stdin unavailable"))?;
    let child_stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("renderer stdout unavailable"))?;
    let event_paths = paths.clone();
    let event_reader = std::thread::spawn(move || {
        for line in std::io::BufReader::new(child_stdout).lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<HostEvent>(&line) {
                Ok(event) => {
                    broker_trace(&event_paths, &format!("event from renderer: {line}"));
                    if events.send(&event).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    broker_log(&event_paths, &format!("renderer event rejected: {error}"))
                }
            }
        }
    });
    loop {
        let Ok(command) = commands.recv::<HostCommand>() else {
            broker_trace(paths, "command pipe closed");
            break;
        };
        let shutdown = matches!(command, HostCommand::Shutdown);
        broker_trace(
            paths,
            &format!(
                "command from TSF: {}",
                if shutdown { "shutdown" } else { "frame" }
            ),
        );
        let Ok(mut line) = serde_json::to_string(&command) else {
            continue;
        };
        line.push('\n');
        if child_stdin.write_all(line.as_bytes()).is_err() || child_stdin.flush().is_err() {
            break;
        }
        if shutdown {
            break;
        }
    }
    drop(child_stdin);
    let _ = child.kill();
    let _ = child.wait();
    let _ = event_reader.join();
    Ok(())
}

pub struct PresenterPublisher {
    paths: AppPaths,
    writer: Option<FrameWriter>,
    seq: u64,
    logged_frame: bool,
    logged_failure: bool,
}

impl PresenterPublisher {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            writer: None,
            seq: 0,
            logged_frame: false,
            logged_failure: false,
        }
    }

    fn publish(&mut self, frame: window::PresenterFrame) -> Option<HostEvent> {
        if frame.width <= 0 || frame.height <= 0 {
            return None;
        }
        if self.writer.is_none() {
            match FrameWriter::create() {
                Ok(writer) => {
                    broker_log(
                        &self.paths,
                        &format!("presenter frame mapping created name={}", writer.name()),
                    );
                    self.writer = Some(writer);
                }
                Err(error) => {
                    if !self.logged_failure {
                        broker_log(
                            &self.paths,
                            &format!("presenter shared mapping unavailable: {error}"),
                        );
                        self.logged_failure = true;
                    }
                    return None;
                }
            }
        }
        let seq = self.seq.wrapping_add(1).max(1);
        let slot = ((seq - 1) % SHARED_FRAME_SLOTS as u64) as u32;
        let Some(writer) = self.writer.as_mut() else {
            return None;
        };
        match writer.write(slot, seq, frame.width as u32, frame.height as u32, &frame.pixels) {
            Ok(()) => {
                self.seq = seq;
                if !self.logged_frame {
                    broker_log(
                        &self.paths,
                        &format!(
                            "presenter frame published size={}x{} at=({}, {}) radius={}",
                            frame.width, frame.height, frame.x, frame.y, frame.radius
                        ),
                    );
                    self.logged_frame = true;
                }
                Some(HostEvent::PresenterFrame {
                    mapping: writer.name().to_string(),
                    slot,
                    seq,
                    x: frame.x,
                    y: frame.y,
                    width: frame.width,
                    height: frame.height,
                    radius: frame.radius,
                })
            }
            Err(error) => {
                if !self.logged_failure {
                    broker_log(
                        &self.paths,
                        &format!(
                            "presenter frame publish failed size={}x{}: {error}",
                            frame.width, frame.height
                        ),
                    );
                    self.logged_failure = true;
                }
                None
            }
        }
    }
}

pub struct UiState {
    /// Global per-user configuration. This disposable process is the owner of
    /// appearance interpretation; the TSF shim only forwards input/UI facts.
    pub paths: AppPaths,
    pub appearance: RuntimeAppearance,
    private_font_loaded: Option<String>,
    pub palette: window::Palette,
    /// Paint-ready appearance resolved from the shared theme contract. Both
    /// candidate and menu painters read their colours/shape/typography from
    /// this snapshot, so a settings broadcast re-themes every native surface.
    pub theme: ResolvedTheme,
    /// Environment-resolved candidate background material (solid / image /
    /// wallpaper / acrylic). Menus keep using the plain theme palette.
    pub backdrop: ResolvedBackdrop,
    /// Cached candidate background pixels for the last rendered size/theme.
    pub candidate_backdrop: Option<window::CandidateBackdropCache>,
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
    /// Physical-pixel stage reserved by the settings preview rail. Only the
    /// preview adapter sets this; it affects placement, never painting.
    pub preview_dock: Option<RECT>,
    /// Effective anchor chosen out-of-process for the current frame.
    pub caret: Option<RECT>,
    pub caret_source: AnchorSource,
    pub anchor_policy: AnchorPolicy,
    pub presenter: PresenterPublisher,
    pub presenter_requested: bool,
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
        (0, 0)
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

fn pointer_observation() -> Option<UiPoint> {
    let mut p = windows::Win32::Foundation::POINT::default();
    unsafe { GetCursorPos(&mut p) }
        .ok()
        .map(|_| UiPoint { x: p.x, y: p.y })
}

fn foreground_window_rect() -> Option<UiRect> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.ok().map(|_| UiRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

/// Anchor interpretation belongs to this disposable process, not the TSF DLL.
/// Legacy frames keep their frozen `caret` behavior; v0.9 frames carry raw
/// TSF evidence and are never allowed to jump to a mouse on another monitor.
fn resolved_anchor(
    render: &RenderState,
    policy: &mut AnchorPolicy,
) -> imee_core::anchor::AnchorDecision {
    policy.choose(
        render.caret_evidence.as_ref(),
        render.caret,
        pointer_observation(),
        foreground_window_rect(),
    )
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
    let resolved = resolve_theme(&appearance.theme, detect_system_appearance());
    let backdrop = resolve_backdrop(&resolved, &inner.paths);
    if backdrop != inner.backdrop {
        // The pixels are also keyed by theme palette and size, but a changed
        // material drops the old buffer immediately instead of holding it
        // until the next candidate layout.
        inner.candidate_backdrop = None;
    }
    inner.palette = window::Palette::from_theme(&resolved);
    inner.theme = resolved;
    inner.backdrop = backdrop;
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

fn apply_with(
    state: &Rc<RefCell<UiState>>,
    render: RenderState,
    preview: Option<(RuntimeAppearance, RECT)>,
) {
    let mut inner = state.borrow_mut();
    let presenter_requested = render.presenter && preview.is_none();
    let (anchor, anchor_source) = if let Some((_, dock)) = &preview {
        // The GUI already chose the physical-pixel dock. Keep the candidate
        // path below purely renderer-owned; the preview adapter supplies its
        // anchor explicitly and does not consult pointer/foreground heuristics.
        let caret = render.caret.unwrap_or(UiRect {
            left: dock.left,
            top: dock.top,
            right: dock.left,
            bottom: dock.top,
        });
        (caret, AnchorSource::Legacy)
    } else {
        let anchor = resolved_anchor(&render, &mut inner.anchor_policy);
        (anchor.rect, anchor.source)
    };
    if preview.is_some() {
        inner.preview_dock = preview.as_ref().map(|(_, dock)| *dock);
    } else {
        inner.preview_dock = None;
    }
    inner.presenter_requested = presenter_requested;
    inner.snapshot = render.snapshot;
    inner.menu = render.menu;
    inner.menu_selected = render.menu_selected;
    // The persisted per-user snapshot is authoritative even when an older TSF
    // shim launched this helper: that shim knows only frozen typed fields.
    // Typed RenderState values are solely a rolling-upgrade fallback when the
    // settings file does not exist yet.
    let appearance = preview
        .map(|(appearance, _)| appearance)
        .or_else(|| appearance_from_disk(&inner))
        .unwrap_or_else(|| {
            let legacy_theme =
                imee_core::appearance::ThemeSettings::from_legacy_palette(&render.palette);
            RuntimeAppearance {
                palette: render.palette,
                candidate_scale: render.scale,
                show_comments: render.show_comments,
                candidate_font: render.candidate_font,
                candidate_font_path: render.candidate_font_path,
                theme: legacy_theme,
            }
            .normalized()
        });
    set_appearance(&mut inner, appearance);
    inner.caret = Some(to_rect(anchor));
    inner.caret_source = anchor_source;
    if std::env::var_os("IMEE_ANCHOR_TRACE").is_some() {
        broker_log(
            &inner.paths,
            &format!(
                "anchor source={:?} rect=({}, {})-({}, {})",
                anchor_source, anchor.left, anchor.top, anchor.right, anchor.bottom
            ),
        );
    }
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
            if presenter_requested {
                // The host requires an owned popup in its own composition
                // band. Keep layout/appearance/hit-testing here and publish
                // pixels for TSF's minimal presenter window instead.
                window::hide_window(inner.candidate_hwnd);
                if let Some(frame) = window::render_candidate_frame(&mut inner) {
                    if let Some(event) = inner.presenter.publish(frame) {
                        inner.emit(event);
                    }
                }
            } else {
                window::show_candidate_window(&mut inner);
            }
        } else {
            window::hide_window(inner.candidate_hwnd);
        }
    }
    let hwnd = if presenter_requested && inner.menu.is_none() {
        None
    } else {
        inner.candidate_hwnd.or(inner.menu_hwnd)
    };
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

fn apply(state: &Rc<RefCell<UiState>>, render: RenderState) {
    apply_with(state, render, None);
}

fn apply_preview(
    state: &Rc<RefCell<UiState>>,
    render: RenderState,
    appearance: RuntimeAppearance,
    dock: UiRect,
) {
    let dock = to_rect(dock);
    apply_with(state, render, Some((appearance, dock)));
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
    if std::env::args().skip(1).any(|arg| arg == "--broker") {
        if let Err(error) = run_broker() {
            broker_log(&paths_from_args(), &format!("broker fatal: {error}"));
        }
        return;
    }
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
    let paths = paths_from_args();
    let initial = load_render_appearance(&paths)
        .ok()
        .flatten()
        .unwrap_or_default();
    let private_font_loaded = initial
        .candidate_font_path
        .as_deref()
        .filter(|path| register_private_font(path))
        .map(str::to_string);
    let initial_theme = resolve_theme(&initial.theme, detect_system_appearance());
    let initial_backdrop = resolve_backdrop(&initial_theme, &paths);
    let state: Rc<RefCell<UiState>> = Rc::new_cyclic(|weak| {
        RefCell::new(UiState {
            paths: paths.clone(),
            palette: window::Palette::from_theme(&initial_theme),
            theme: initial_theme,
            backdrop: initial_backdrop,
            candidate_backdrop: None,
            candidate_scale: initial.candidate_scale,
            show_comments: initial.show_comments,
            candidate_font: initial.candidate_font.clone(),
            candidate_font_path: initial.candidate_font_path.clone(),
            preview_dock: None,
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
            caret_source: AnchorSource::Origin,
            anchor_policy: AnchorPolicy::default(),
            presenter: PresenterPublisher::new(paths.clone()),
            presenter_requested: false,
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
                // v1 is an additive envelope: future shims may send more
                // optional fields without making this renderer reject frames.
                // Only a genuinely incompatible major version is unavailable.
                if !(imee_core::render_protocol::RENDER_PROTOCOL_MIN..=RENDER_PROTOCOL)
                    .contains(&render.protocol)
                {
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
            Ok(HostCommand::Preview {
                render,
                appearance,
                dock,
            }) => {
                if !(imee_core::render_protocol::RENDER_PROTOCOL_MIN..=RENDER_PROTOCOL)
                    .contains(&render.protocol)
                {
                    state.borrow().emit(HostEvent::HostUnavailable {
                        reason: format!(
                            "preview protocol {} != {}",
                            render.protocol, RENDER_PROTOCOL
                        ),
                    });
                    continue;
                }
                apply_preview(&state, *render, *appearance, dock);
            }
            Ok(HostCommand::PresenterPointer { x, y, button }) => {
                let inner = state.borrow();
                if inner.presenter_requested && inner.menu.is_none() {
                    match button {
                        PresenterPointerButton::Left => {
                            if let Some(index) = inner.candidate_layout.hit(x, y) {
                                inner.emit(HostEvent::CandidateClick { index });
                            }
                        }
                        PresenterPointerButton::Right => {
                            inner.emit(HostEvent::CandidateContext);
                        }
                    }
                }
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
