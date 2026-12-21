//! Lightweight notification-area host. It owns no Rime state: every menu is
//! generated from the engine's compiled YAML and every change is published by
//! the daemon to all active input sessions.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod menu;

use ai::AiSupervisor;
use imee_core::brand_icon::{BrandIconSet, BrandMode};
use imee_core::client::{ensure_daemon, restart_daemon};
use imee_core::config::AppPaths;
use imee_core::ipc::connect_pipe;
use imee_core::protocol::{MenuAction, MenuModel, Request, Response};
use std::fs::OpenOptions;
use std::io::Write;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::ptr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, IDC_ARROW, KillTimer, LoadCursorW, MSG, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_DESTROY, WM_LBUTTONUP, WM_NCDESTROY, WM_NULL,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

const CALLBACK_MESSAGE: u32 = WM_APP + 100;
const MODEL_UPDATED_MESSAGE: u32 = WM_APP + 101;
const ICON_ID: u32 = 1;
const STATUS_TIMER_ID: usize = 0x1EE;
const STATUS_POLL_MS: u32 = 1500;

struct TrayState {
    hwnd: HWND,
    paths: AppPaths,
    icons: BrandIconSet,
    mode: BrandMode,
    model: MenuModel,
    taskbar_created: u32,
    refresh_pending: bool,
    ai: AiSupervisor,
}

fn log(paths: &AppPaths, message: &str) {
    let _ = std::fs::create_dir_all(&paths.logs);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.logs.join("tray.log"))
    {
        let _ = writeln!(f, "[tray:{stamp}] {message}");
    }
}

fn home_from_args() -> AppPaths {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--home") {
        if let Some(dir) = args.get(i + 1) {
            return AppPaths::new(PathBuf::from(dir));
        }
    }
    AppPaths::discover()
}

/// Keep the desktop renderer broker available before any TSF host activates.
/// Restricted modern hosts can talk to its named pipe but cannot launch a
/// desktop helper themselves. The broker owns a per-home mutex, so a duplicate
/// launch from the Run key or a second tray is a harmless immediate no-op.
fn ensure_render_broker(paths: &AppPaths) {
    let exe = std::env::var_os("IMEE_UI_HOST_EXE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(|dir| dir.join("imee-ui-host.exe")))
                .filter(|path| path.is_file())
        });
    let Some(exe) = exe else {
        log(paths, "renderer broker skipped: imee-ui-host.exe not found");
        return;
    };
    match Command::new(&exe)
        .arg("--broker")
        .arg("--home")
        .arg(&paths.home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000 | 0x00000008) // CREATE_NO_WINDOW | DETACHED_PROCESS
        .spawn()
    {
        Ok(_) => log(
            paths,
            &format!("renderer broker ensured: {}", exe.display()),
        ),
        Err(error) => log(paths, &format!("renderer broker launch failed: {error}")),
    }
}

fn with_engine(
    paths: &AppPaths,
    first: Request,
    second: Option<Request>,
) -> imee_core::Result<Response> {
    ensure_daemon(paths, Duration::from_secs(12))?;
    let mut endpoint = connect_pipe(&paths.pipe_name(), Duration::from_millis(800))
        .map_err(|e| imee_core::ImeeError::Ipc(e.to_string()))?;
    let created: Response = endpoint
        .request(&Request::CreateSession)
        .map_err(|e| imee_core::ImeeError::Ipc(e.to_string()))?;
    if let Response::Error { message } = created {
        return Err(imee_core::ImeeError::Other(message));
    }
    let response: Response = endpoint
        .request(&first)
        .map_err(|e| imee_core::ImeeError::Ipc(e.to_string()))?;
    if let Response::Error { message } = response {
        return Err(imee_core::ImeeError::Other(message));
    }
    if let Some(next) = second {
        let response: Response = endpoint
            .request(&next)
            .map_err(|e| imee_core::ImeeError::Ipc(e.to_string()))?;
        if let Response::Error { message } = response {
            return Err(imee_core::ImeeError::Other(message));
        }
        return Ok(response);
    }
    Ok(response)
}

fn load_menu(paths: &AppPaths) -> MenuModel {
    match with_engine(paths, Request::GetMenu, None) {
        Ok(Response::Menu(model)) => model,
        Ok(_) => MenuModel::default(),
        Err(e) => {
            log(paths, &format!("load menu failed: {e}"));
            MenuModel {
                title: "Imee".into(),
                schema_name: "Imee 输入法".into(),
                engine_ready: false,
                notice: e.to_string(),
                ..MenuModel::default()
            }
        }
    }
}

fn tooltip(model: &MenuModel) -> String {
    let mode = model
        .switches
        .iter()
        .find(|s| s.id() == "ascii_mode")
        .and_then(|s| s.labels.get(s.active))
        .map(String::as_str)
        .unwrap_or("");
    if model.schema_name.is_empty() {
        "Imee 输入法".into()
    } else if mode.is_empty() {
        format!("Imee · {}", model.schema_name)
    } else {
        format!("Imee · {} · {}", model.schema_name, mode)
    }
}

fn mode_from_model(model: &MenuModel) -> BrandMode {
    let ascii = model
        .switches
        .iter()
        .find(|s| s.id() == "ascii_mode")
        .map(|s| s.active > 0)
        .unwrap_or(false);
    BrandMode::from_engine(model.engine_ready, ascii)
}

fn initial_model() -> MenuModel {
    MenuModel {
        title: "Imee".into(),
        schema_name: "Imee 万象输入法".into(),
        notice: "正在连接引擎…".into(),
        ..MenuModel::default()
    }
}

/// Query the engine off the tray UI thread. A slow or absent engine must never
/// block the notification icon, its right-click menu, or the Settings command.
fn request_model_refresh(hwnd: HWND, paths: &AppPaths) {
    let paths = paths.clone();
    let owner = hwnd.0 as isize;
    std::thread::spawn(move || {
        let model = load_menu(&paths);
        let raw = Box::into_raw(Box::new(model));
        let posted = unsafe {
            PostMessageW(
                HWND(owner as *mut std::ffi::c_void),
                MODEL_UPDATED_MESSAGE,
                WPARAM(0),
                LPARAM(raw as isize),
            )
        };
        if posted.is_err() {
            // The tray window went away while the engine replied.
            drop(unsafe { Box::from_raw(raw) });
        }
    });
}

fn notify(paths: &AppPaths, message: &str) -> bool {
    log(paths, message);
    true
}

fn open_settings(paths: &AppPaths) -> bool {
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("imee.exe")))
    else {
        return notify(paths, "open settings failed: cannot locate imee.exe");
    };
    match std::process::Command::new(&exe)
        .arg("--page")
        .arg("menus")
        .spawn()
    {
        Ok(_) => notify(paths, "settings opened from tray"),
        Err(e) => notify(paths, &format!("open settings failed: {e}")),
    }
}

fn apply_action(paths: &AppPaths, action: menu::TrayAction) -> Option<MenuModel> {
    match action {
        menu::TrayAction::OpenSettings => {
            open_settings(paths);
            None
        }
        menu::TrayAction::RestartEngine => {
            let paths = paths.clone();
            log(&paths, "engine restart requested from tray");
            std::thread::spawn(move || {
                match restart_daemon(&paths, Duration::from_secs(15), Duration::from_secs(45)) {
                    Ok((old, new)) => log(
                        &paths,
                        &format!("engine restarted old_pid={old:?} new_pid={new}"),
                    ),
                    Err(e) => log(&paths, &format!("engine restart failed: {e}")),
                }
            });
            None
        }
        menu::TrayAction::ReloadFrontend => {
            log(paths, "tray refreshed from engine");
            Some(load_menu(paths))
        }
        menu::TrayAction::OpenAi | menu::TrayAction::RestartAi => None,
        menu::TrayAction::SetSwitch { index, state } => {
            let request = Request::MenuAction {
                action: MenuAction::SetSwitch { index, state },
            };
            match with_engine(paths, request, None) {
                Ok(Response::Menu(model)) => {
                    log(
                        paths,
                        &format!("tray set switch index={index} state={state}"),
                    );
                    Some(model)
                }
                Ok(_) => None,
                Err(e) => {
                    log(paths, &format!("tray switch failed: {e}"));
                    None
                }
            }
        }
    }
}

fn icon_data(state: &TrayState) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = state.hwnd;
    nid.uID = ICON_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = CALLBACK_MESSAGE;
    nid.hIcon = state.icons.handle(state.mode).unwrap_or_default();
    let tip = tooltip(&state.model);
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    nid
}

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayState;
        if !raw.is_null() && msg == (*raw).taskbar_created {
            // Explorer can restart or finish initializing after the tray
            // process. Re-register our icon instead of disappearing forever.
            let state = &mut *raw;
            if Shell_NotifyIconW(NIM_ADD, &icon_data(state)).as_bool() {
                log(&state.paths, "tray icon re-registered after TaskbarCreated");
            }
            return LRESULT(0);
        }
        if !raw.is_null() && msg == WM_TIMER && wparam.0 == STATUS_TIMER_ID {
            let state = &mut *raw;
            state.ai.tick();
            if !state.refresh_pending {
                state.refresh_pending = true;
                request_model_refresh(hwnd, &state.paths);
            }
            return LRESULT(0);
        }
        if msg == MODEL_UPDATED_MESSAGE {
            if raw.is_null() || lparam.0 == 0 {
                return LRESULT(0);
            }
            let state = &mut *raw;
            state.refresh_pending = false;
            state.model = *Box::from_raw(lparam.0 as *mut MenuModel);
            let mode = mode_from_model(&state.model);
            if mode != state.mode {
                log(
                    &state.paths,
                    &format!("tray mode update {:?} -> {:?}", state.mode, mode),
                );
                state.mode = mode;
            }
            let _ = Shell_NotifyIconW(NIM_MODIFY, &icon_data(state));
            return LRESULT(0);
        }
        if msg == CALLBACK_MESSAGE {
            let event = lparam.0 as u32;
            if event == WM_RBUTTONUP && !raw.is_null() {
                let state = &mut *raw;
                // Use the cached, asynchronously refreshed menu. Settings and
                // other stateless commands are available even when Rime has
                // never produced a candidate or the engine is still starting.
                log(
                    &state.paths,
                    "tray right-click menu opened from cached model",
                );
                let _ = SetForegroundWindow(hwnd);
                let ai_status = state.ai.status_line();
                let cmd = menu::execute_tray_menu(hwnd.0 as usize, &state.model, &ai_status);
                log(&state.paths, &format!("tray menu closed command={cmd}"));
                let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                if let Some(action) = menu::decode(cmd) {
                    match action {
                        menu::TrayAction::OpenAi => {
                            state.ai.restart(true);
                        }
                        menu::TrayAction::RestartAi => {
                            state.ai.restart(false);
                        }
                        other => {
                            if let Some(model) = apply_action(&state.paths, other) {
                                state.model = model;
                                state.mode = mode_from_model(&state.model);
                                let data = icon_data(state);
                                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
                            }
                        }
                    }
                }
            } else if event == WM_LBUTTONUP && !raw.is_null() {
                let state = &mut *raw;
                open_settings(&state.paths);
            }
            return LRESULT(0);
        }
        if msg == WM_DESTROY {
            if !raw.is_null() {
                let data = icon_data(&*raw);
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                let _ = KillTimer(hwnd, STATUS_TIMER_ID);
            }
            PostQuitMessage(0);
            return LRESULT(0);
        }
        if msg == WM_NCDESTROY && !raw.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(raw));
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let paths = home_from_args();
    paths.ensure_dirs()?;
    log(
        &paths,
        &format!("starting imee-tray home={}", paths.home.display()),
    );
    ensure_render_broker(&paths);
    let hmodule = unsafe { GetModuleHandleW(None)? };
    let hinst = HINSTANCE(hmodule.0);
    let icons = BrandIconSet::new();
    let icon = icons.handle(BrandMode::Inactive).unwrap_or_default();
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let class = w!("ImeeTrayHost.v1");
    let mut wc = WNDCLASSEXW::default();
    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
    wc.style = CS_DROPSHADOW;
    wc.lpfnWndProc = Some(tray_proc);
    wc.hInstance = hinst;
    wc.hIcon = icon;
    wc.hCursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };
    wc.lpszClassName = class;
    let atom = unsafe { RegisterClassExW(&wc) };
    if atom == 0 {
        // Already running is expected: a second login/install launch is a no-op.
        if let Ok(existing) = unsafe {
            windows::Win32::UI::WindowsAndMessaging::FindWindowW(
                class,
                windows::core::PCWSTR::null(),
            )
        } {
            if !existing.0.is_null() {
                log(&paths, "second tray instance ignored");
                return Ok(());
            }
        }
        return Err(format!(
            "RegisterClassExW failed: {}",
            std::io::Error::last_os_error()
        )
        .into());
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Imee Tray"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            HWND(ptr::null_mut()),
            None,
            hinst,
            None,
        )?
    };
    let mut state = Box::new(TrayState {
        hwnd,
        paths: paths.clone(),
        icons,
        mode: BrandMode::Inactive,
        model: initial_model(),
        taskbar_created,
        refresh_pending: true,
        ai: AiSupervisor::new(paths.clone()),
    });
    state.mode = mode_from_model(&state.model);
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            (&mut *state as *mut TrayState) as isize,
        );
    }
    let data = icon_data(&state);
    if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
        log(&paths, "Shell_NotifyIconW(NIM_ADD) failed");
        return Err("Shell_NotifyIconW(NIM_ADD) failed".into());
    }
    unsafe {
        let _ = SetTimer(hwnd, STATUS_TIMER_ID, STATUS_POLL_MS, None);
    }
    request_model_refresh(hwnd, &paths);
    log(
        &paths,
        &format!(
            "branded tray icon registered mode={:?}; TaskbarCreated={taskbar_created}",
            state.mode
        ),
    );
    // Ownership is now tied to the window; raw pointer lives until WM_NCDESTROY.
    let _ = Box::into_raw(state);
    let mut msg = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut msg, HWND(ptr::null_mut()), 0, 0) };
        if result.0 <= 0 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        let paths = home_from_args();
        log(&paths, &format!("tray exited: {e}"));
    }
}
