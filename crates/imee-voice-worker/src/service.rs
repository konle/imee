//! Resident dictation service: global hotkey, warm SenseVoice model, WASAPI
//! capture, native non-activating live overlay, and final-text delivery to the
//! active stable TSF instance. Local only; no Ollama/network inference.

use super::{Engine, build_capture, choose_input_device, resample_linear};
use imee_core::config::AppPaths;
use imee_core::text_commit::{CommitIntent, TargetLease, commit_text_with_lease};
use imee_core::voice_service::{MOD_NOREPEAT, parse_hotkey, service_mutex_name};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{
    COLORREF, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetStockObject, HDC, HFONT, HGDIOBJ, InvalidateRect, NULL_PEN, PAINTSTRUCT, RoundRect, SRCCOPY,
    SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_TOPMOST, IDC_ARROW,
    LoadCursorW, PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SetLayeredWindowAttributes, SetTimer, SetWindowPos, TranslateMessage,
    WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const OVERLAY_CLASS: PCWSTR = w!("ImeeVoiceOverlay.v2");
const OVERLAY_W: i32 = 820;
const OVERLAY_H: i32 = 116;
const HOTKEY_TOGGLE: i32 = 0x494D;
const HOTKEY_CANCEL: i32 = 0x494E;
const TIMER_PAINT: usize = 1;
const BG: COLORREF = COLORREF(0x00261C18); // BGR of rgb(24,28,38)
const ACCENT: COLORREF = COLORREF(0x00A6E6A0); // BGR of rgb(160,230,166)
const TEXT: COLORREF = COLORREF(0x00F1F2F5);
const MUTED: COLORREF = COLORREF(0x00AAA6A0);
const DANGER: COLORREF = COLORREF(0x009999F2);
const F_SINGLE: u32 = 0x0000_0001 | 0x0000_0004 | 0x0000_0020 | 0x0000_0800;
const F_LEFT: u32 = 0x0000_0000;
const F_NOPREFIX: u32 = 0x0000_0800;
const F_END_ELLIPSIS: u32 = 0x0000_8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Loading,
    Ready,
    Listening,
    Finalizing,
    ShowingFinal,
    Error,
}

#[derive(Debug)]
struct UiModel {
    mode: Mode,
    show: bool,
    partial: String,
    message: String,
    device: String,
    level: f32,
    elapsed_ms: u64,
    pending_end: bool,
    changed_at: Option<Instant>,
}

impl UiModel {
    fn new(mode: Mode) -> Self {
        Self {
            mode,
            show: false,
            partial: String::new(),
            message: String::new(),
            device: String::new(),
            level: 0.0,
            elapsed_ms: 0,
            pending_end: false,
            changed_at: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Command {
    Toggle,
    Cancel,
    Reload,
}

struct Runtime {
    commands: mpsc::Sender<Command>,
    ui: Arc<Mutex<UiModel>>,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn runtime() -> Option<&'static Runtime> {
    RUNTIME.get()
}

fn send_command(command: Command) {
    if let Some(rt) = runtime() {
        let _ = rt.commands.send(command);
    }
}

fn paint_overlay(hwnd: HWND) {
    let Some(rt) = runtime() else { return };
    let Ok(ui) = rt.ui.lock() else { return };
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, OVERLAY_W, OVERLAY_H);
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        let full = RECT {
            left: 0,
            top: 0,
            right: OVERLAY_W,
            bottom: OVERLAY_H,
        };
        let bg = CreateSolidBrush(BG);
        FillRect(mem, &full, bg);
        let _ = DeleteObject(HGDIOBJ(bg.0));
        let _ = SetBkMode(mem, TRANSPARENT);

        // Animated microphone badge and level bars, driven by real capture RMS.
        let accent = CreateSolidBrush(ACCENT);
        let old_brush = SelectObject(mem, HGDIOBJ(accent.0));
        let _ = SelectObject(mem, GetStockObject(NULL_PEN));
        let cx = 56;
        let cy = 58;
        let _ = RoundRect(mem, cx - 27, cy - 27, cx + 27, cy + 27, 54, 54);
        let white = CreateSolidBrush(TEXT);
        let _ = SelectObject(mem, HGDIOBJ(white.0));
        let _ = RoundRect(mem, cx - 6, cy - 16, cx + 6, cy + 5, 12, 12);
        let _ = RoundRect(mem, cx - 1, cy + 5, cx + 1, cy + 17, 4, 4);
        let _ = RoundRect(mem, cx - 9, cy + 15, cx + 9, cy + 18, 6, 6);

        let now = ui.elapsed_ms as f32 / 1000.0;
        let amplitude = if ui.mode == Mode::Listening {
            ((ui.level + 0.0008).sqrt() * 250.0).clamp(2.5, 35.0)
        } else {
            2.0
        };
        let _ = SelectObject(mem, HGDIOBJ(accent.0));
        for i in 0..14 {
            let wave = ((now * 9.0 + i as f32 * 0.83).sin() * 0.5 + 0.5).abs();
            let h = (4.0 + amplitude * (0.35 + 0.65 * wave)).min(40.0) as i32;
            let x = 103 + i * 8;
            let _ = RoundRect(mem, x, cy - h / 2, x + 4, cy + h / 2, 4, 4);
        }
        let _ = SelectObject(mem, old_brush);
        let _ = DeleteObject(HGDIOBJ(accent.0));
        let _ = DeleteObject(HGDIOBJ(white.0));

        let font = CreateFontW(
            -27,
            0,
            0,
            0,
            650,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Microsoft YaHei UI"),
        );
        let small = CreateFontW(
            -17,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Microsoft YaHei UI"),
        );
        let old_font = SelectObject(mem, HGDIOBJ(font.0));
        let title = match ui.mode {
            Mode::Loading => "正在加载本地语音模型…".to_string(),
            Mode::Listening if ui.pending_end => format!(
                "即将提交 {:.1}s  ·  继续说话可接着输入，Esc 取消",
                ui.elapsed_ms as f32 / 1000.0,
            ),
            Mode::Listening => format!(
                "正在聆听 {:.1}s  ·  再按热键立即提交，Esc 取消",
                ui.elapsed_ms as f32 / 1000.0,
            ),
            Mode::Finalizing => "正在生成最终文字（本地 CPU）…".into(),
            Mode::ShowingFinal => format!("✓ {}", ui.message),
            Mode::Error => format!("语音输入不可用：{}", ui.message),
            Mode::Ready => String::new(),
        };
        let mut title_rect = RECT {
            left: 235,
            top: 14,
            right: OVERLAY_W - 52,
            bottom: 42,
        };
        let _ = SetTextColor(
            mem,
            if ui.mode == Mode::Error {
                DANGER
            } else if ui.mode == Mode::ShowingFinal {
                ACCENT
            } else {
                MUTED
            },
        );
        let _ = SelectObject(mem, HGDIOBJ(small.0));
        let mut title_w: Vec<u16> = title.encode_utf16().collect();
        DrawTextW(
            mem,
            &mut title_w,
            &mut title_rect,
            windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(
                F_SINGLE | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
            ),
        );

        let body = if ui.partial.is_empty() {
            match ui.mode {
                Mode::Error => "检查麦克风权限、模型目录与设置，然后再次按快捷键重试。",
                Mode::Finalizing => "临时文字：请稍候…",
                _ => "请开始说话，停顿后自动提交…",
            }
        } else {
            ui.partial.as_str()
        };
        let mut body_rect = RECT {
            left: 235,
            top: 47,
            right: OVERLAY_W - 52,
            bottom: 100,
        };
        let _ = SelectObject(mem, HGDIOBJ(font.0));
        let _ = SetTextColor(
            mem,
            if ui.partial.is_empty() && ui.mode != Mode::ShowingFinal {
                MUTED
            } else {
                TEXT
            },
        );
        let mut body_w: Vec<u16> = body.encode_utf16().collect();
        DrawTextW(
            mem,
            &mut body_w,
            &mut body_rect,
            windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(
                F_SINGLE | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
            ),
        );
        let _ = SelectObject(mem, HGDIOBJ(old_font.0));
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(small.0));
        let _ = SetTextColor(mem, MUTED);
        let mut close_w: Vec<u16> = "×".encode_utf16().collect();
        let mut close_rect = RECT {
            left: OVERLAY_W - 49,
            top: 33,
            right: OVERLAY_W - 18,
            bottom: 76,
        };
        let _ = SelectObject(mem, HGDIOBJ(small.0));
        DrawTextW(
            mem,
            &mut close_w,
            &mut close_rect,
            windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(F_SINGLE | F_NOPREFIX),
        );
        let _ = BitBlt(dc, 0, 0, OVERLAY_W, OVERLAY_H, mem, 0, 0, SRCCOPY);
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                paint_overlay(hwnd);
                LRESULT(0)
            }
            WM_TIMER => {
                let Some(rt) = runtime() else {
                    return LRESULT(0);
                };
                if let Ok(mut ui) = rt.ui.lock() {
                    if ui.mode == Mode::Error
                        && ui
                            .changed_at
                            .map(|t| t.elapsed() > Duration::from_secs(4))
                            .unwrap_or(false)
                    {
                        ui.mode = Mode::Ready;
                        ui.show = false;
                        ui.partial.clear();
                    }
                    if ui.mode == Mode::ShowingFinal
                        && ui
                            .changed_at
                            .map(|t| t.elapsed() > Duration::from_millis(1300))
                            .unwrap_or(false)
                    {
                        ui.mode = Mode::Ready;
                        ui.show = false;
                        ui.partial.clear();
                    }
                    let visible =
                        windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool();
                    if ui.show && !visible {
                        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                            hwnd,
                            SW_SHOWNOACTIVATE,
                        );
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE
                                | SWP_NOOWNERZORDER
                                | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                                | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE,
                        );
                    } else if !ui.show && visible {
                        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_HIDE);
                    }
                }
                let _ = InvalidateRect(hwnd, None, false);
                LRESULT(0)
            }
            WM_HOTKEY => {
                match wparam.0 as i32 {
                    HOTKEY_TOGGLE => send_command(Command::Toggle),
                    HOTKEY_CANCEL => send_command(Command::Cancel),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                if x > OVERLAY_W - 72 {
                    send_command(Command::Cancel);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn set_error(ui: &Arc<Mutex<UiModel>>, message: String) {
    if let Ok(mut ui) = ui.lock() {
        ui.mode = Mode::Error;
        ui.show = true;
        ui.message = message;
        ui.partial.clear();
        ui.level = 0.0;
        ui.changed_at = Some(Instant::now());
    }
}

fn audio_rms(buf: &[f32], start: usize) -> f32 {
    let chunk = buf.get(start..).unwrap_or(&[]);
    if chunk.is_empty() {
        0.0
    } else {
        (chunk.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / chunk.len() as f64).sqrt() as f32
    }
}

fn listening_session(
    paths: &AppPaths,
    hwnd_addr: usize,
    ui: &Arc<Mutex<UiModel>>,
    engine: &Engine,
    cancel_rx: &mpsc::Receiver<Command>,
) -> bool {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let Some(target_lease) = TargetLease::capture() else {
        set_error(ui, "没有可接收语音文字的前台输入目标。".into());
        return false;
    };
    let host = cpal::default_host();
    let device = match choose_input_device(&host, engine.voice.input_device.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            set_error(ui, e);
            return false;
        }
    };
    let device_name = device.name().unwrap_or_else(|_| "默认输入设备".into());
    let supported = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            set_error(ui, format!("无法读取麦克风格式：{e}"));
            return false;
        }
    };
    let native_rate = supported.sample_rate().0;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let mono = Arc::new(Mutex::new(Vec::<f32>::with_capacity(
        native_rate as usize * 8,
    )));
    let errors = Arc::new(Mutex::new(None::<String>));
    let stream = match build_capture(&device, &config, format, &mono, &errors) {
        Ok(s) => s,
        Err(e) => {
            set_error(ui, e);
            return false;
        }
    };
    if let Err(e) = stream.play() {
        set_error(ui, format!("启动麦克风采集失败：{e}"));
        return false;
    }
    let hwnd = HWND(hwnd_addr as *mut c_void);
    let _ = unsafe { RegisterHotKey(hwnd, HOTKEY_CANCEL, Default::default(), 0x1B) };
    {
        let mut u = ui.lock().unwrap();
        u.mode = Mode::Listening;
        u.show = true;
        u.message.clear();
        u.device = device_name.clone();
        u.partial.clear();
        u.level = 0.0;
        u.elapsed_ms = 0;
        u.pending_end = false;
        u.changed_at = Some(Instant::now());
    }
    let started = Instant::now();
    let online = engine.new_stream();
    let mut checked = 0usize;
    let mut speech_started = false;
    let mut last_voice = Instant::now();
    let mut last_partial_len = 0usize;
    let mut last_partial_at = Instant::now() - Duration::from_secs(2);
    let threshold = engine.voice.speech_rms;
    let soft_silence = Duration::from_millis(engine.voice.soft_endpoint_ms as u64);
    let hard_silence = Duration::from_millis(engine.voice.endpoint_silence_ms as u64);
    let max_utterance = Duration::from_secs_f32(engine.voice.max_utterance_seconds);
    let mut outcome = "commit";
    loop {
        match cancel_rx.recv_timeout(Duration::from_millis(35)) {
            Ok(Command::Cancel) => {
                outcome = "cancel";
                break;
            }
            Ok(Command::Toggle) => break,
            Ok(Command::Reload) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                outcome = "cancel";
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(err) = errors.lock().ok().and_then(|e| e.clone()) {
            let _ = stream.pause();
            drop(stream);
            let _ = unsafe { UnregisterHotKey(hwnd, HOTKEY_CANCEL) };
            set_error(ui, format!("麦克风采集出错：{err}"));
            return false;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(started);
        let (rms, len, new_native, snapshot) = {
            let Ok(buf) = mono.lock() else { break };
            let start = checked.min(buf.len());
            let rms = audio_rms(&buf, start);
            let len = buf.len();
            let new_native = if online.is_some() {
                buf[start..len].to_vec()
            } else {
                Vec::new()
            };
            let snapshot = if online.is_none()
                && speech_started
                && len.saturating_sub(last_partial_len) > native_rate as usize / 4
                && now.duration_since(last_partial_at) >= Duration::from_millis(380)
            {
                Some(buf.clone())
            } else {
                None
            };
            (rms, len, new_native, snapshot)
        };
        checked = len;
        // Hysteresis: starting speech needs the configured threshold, but a
        // quieter continuation syllable only needs 55% and keeps the same turn.
        let active_threshold = if speech_started {
            threshold * 0.55
        } else {
            threshold
        };
        if rms >= active_threshold {
            speech_started = true;
            last_voice = now;
            if let Ok(mut u) = ui.lock() {
                u.pending_end = false;
            }
        }
        if let Some(stream) = online.as_ref() {
            if !new_native.is_empty() {
                let pcm = resample_linear(&new_native, native_rate, 16000);
                let text = engine.feed_stream(stream, &pcm);
                if !text.is_empty() {
                    if let Ok(mut u) = ui.lock() {
                        u.partial = text;
                    }
                }
            }
        }
        if let Ok(mut u) = ui.lock() {
            u.level = u.level * 0.55 + rms * 0.45;
            u.elapsed_ms = elapsed.as_millis() as u64;
            if speech_started && now.duration_since(last_voice) >= soft_silence {
                u.pending_end = true;
            }
        }
        if let Some(samples) = snapshot {
            last_partial_len = len;
            last_partial_at = now;
            let pcm = resample_linear(&samples, native_rate, 16000);
            if let Ok((text, _)) = engine.decode(16000, &pcm) {
                if let Ok(mut u) = ui.lock() {
                    u.partial = text;
                }
            }
        }
        if speech_started && now.duration_since(last_voice) >= hard_silence {
            break;
        }
        if !speech_started && elapsed >= Duration::from_secs_f32(engine.voice.max_seconds) {
            outcome = "nospeech";
            break;
        }
        if speech_started && elapsed >= max_utterance {
            outcome = "max";
            break;
        }
    }
    let _ = stream.pause();
    drop(stream);
    let _ = unsafe { UnregisterHotKey(hwnd, HOTKEY_CANCEL) };
    if outcome == "cancel" {
        if let Ok(mut u) = ui.lock() {
            u.mode = Mode::Ready;
            u.show = false;
            u.partial.clear();
            u.level = 0.0;
            u.pending_end = false;
        }
        return false;
    }
    if !speech_started || outcome == "nospeech" {
        set_error(
            ui,
            format!("在「{device_name}」上没有检测到足够人声。请检查麦克风或降低灵敏度阈值。"),
        );
        return false;
    }
    if let Ok(mut u) = ui.lock() {
        u.mode = Mode::Finalizing;
        u.level = 0.0;
        u.pending_end = false;
        u.message = "正在生成最终文字…".into();
    }
    let text = match online.as_ref() {
        Some(stream) => match engine.finish_stream(stream) {
            Ok(t) => t,
            Err(e) => {
                set_error(ui, e);
                return false;
            }
        },
        None => {
            let native = mono.lock().map(|b| b.clone()).unwrap_or_default();
            let pcm = resample_linear(&native, native_rate, 16000);
            match engine.decode(16000, &pcm) {
                Ok((t, _)) => t,
                Err(e) => {
                    set_error(ui, e);
                    return false;
                }
            }
        }
    };
    let delivery = commit_text_with_lease(&text, CommitIntent::Insert, target_lease);
    let delivered = delivery.success();
    if let Ok(mut u) = ui.lock() {
        u.mode = if delivered {
            Mode::ShowingFinal
        } else {
            Mode::Error
        };
        u.partial = text.clone();
        u.message = format!(
            "{} · {}",
            delivery.label(),
            if engine.engine_name == "streaming" {
                "X-ASR 流式 Zipformer 本地识别"
            } else {
                "SenseVoice 本地识别"
            }
        );
        u.show = true;
        u.changed_at = Some(Instant::now());
    }
    let _ = paths;
    false
}

fn command_loop(
    paths: AppPaths,
    hwnd_addr: usize,
    ui: Arc<Mutex<UiModel>>,
    rx: mpsc::Receiver<Command>,
) {
    let mut loaded = Engine::load(&paths);
    if let Err(e) = &loaded {
        if let Ok(mut u) = ui.lock() {
            u.mode = Mode::Loading; // hidden until user asks; error shown on Toggle
            u.message = e.clone();
        }
    } else if let Ok(mut u) = ui.lock() {
        u.mode = Mode::Ready;
    }
    loop {
        let Ok(command) = rx.recv() else { break };
        match command {
            Command::Reload => {
                // Settings changed: rebuild engine outside capture; overlay is
                // hidden or showing a final result, so this cannot cut speech.
                loaded = Engine::load(&paths);
                if let Ok(mut u) = ui.lock() {
                    if u.mode != Mode::ShowingFinal {
                        u.mode = if loaded.is_ok() {
                            Mode::Ready
                        } else {
                            Mode::Loading
                        };
                        u.show = false;
                        u.partial.clear();
                        if let Err(e) = &loaded {
                            u.message = e.clone();
                        }
                    }
                }
            }
            Command::Toggle => match &loaded {
                Err(e) => set_error(&ui, e.clone()),
                Ok((engine, _load_ms)) => {
                    let _ = listening_session(&paths, hwnd_addr, &ui, engine, &rx);
                }
            },
            Command::Cancel => {}
        }
    }
}

/// Run the single resident instance for this Imee home. Blocks until process exit.
pub fn run(paths: &AppPaths) -> Result<(), String> {
    let mutex_name = service_mutex_name(&paths.home);
    let mutex_w: Vec<u16> = mutex_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let _mutex = unsafe { CreateMutexW(None, false, PCWSTR(mutex_w.as_ptr())) }
        .map_err(|e| format!("无法创建语音服务单实例锁：{e}"))?;
    if unsafe { GetLastError() } == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
        return Ok(());
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let hmodule = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let hinst = HINSTANCE(hmodule.0);
    let mut wc = WNDCLASSEXW::default();
    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(overlay_proc);
    wc.hInstance = hinst;
    wc.hCursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };
    wc.lpszClassName = OVERLAY_CLASS;
    unsafe { RegisterClassExW(&wc) };
    let mut work = RECT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            windows::Win32::UI::WindowsAndMessaging::SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            Default::default(),
        );
    }
    let x = if work.right > work.left {
        (work.left + work.right - OVERLAY_W) / 2
    } else {
        600
    };
    let y = if work.bottom > work.top {
        work.bottom - OVERLAY_H - 54
    } else {
        900
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            OVERLAY_CLASS,
            w!("Imee 语音输入"),
            WS_POPUP,
            x,
            y,
            OVERLAY_W,
            OVERLAY_H,
            None,
            None,
            hinst,
            None,
        )
    }
    .map_err(|e| format!("无法创建语音悬浮窗：{e}"))?;
    unsafe {
        let region = CreateRoundRectRgn(0, 0, OVERLAY_W + 1, OVERLAY_H + 1, 44, 44);
        let _ = SetWindowRgn(hwnd, region, true);
        let _ = SetLayeredWindowAttributes(
            hwnd,
            COLORREF(0),
            242,
            windows::Win32::UI::WindowsAndMessaging::LWA_ALPHA,
        );
    }
    let (tx, rx) = mpsc::channel::<Command>();
    let ui = Arc::new(Mutex::new(UiModel::new(Mode::Loading)));
    let _ = RUNTIME.set(Runtime {
        commands: tx.clone(),
        ui: ui.clone(),
    });
    let settings_path = paths.settings.clone();
    let hwnd_addr = hwnd.0 as usize;
    let mut last_settings_mtime = std::fs::metadata(&settings_path)
        .and_then(|m| m.modified())
        .ok();
    let mut current_settings = paths.load_settings().unwrap_or_default();
    let register_current_hotkey = |spec_text: &str| -> bool {
        if let Some(spec) = parse_hotkey(spec_text) {
            match unsafe {
                RegisterHotKey(
                    hwnd,
                    HOTKEY_TOGGLE,
                    windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS(
                        spec.modifiers | MOD_NOREPEAT,
                    ),
                    spec.virtual_key,
                )
            } {
                Ok(()) => {
                    eprintln!("[voice-service] hotkey registered: {}", spec.display());
                    return true;
                }
                Err(e) => eprintln!(
                    "[voice-service] hotkey registration failed for {}: {e}",
                    spec.display()
                ),
            }
        } else {
            eprintln!("[voice-service] invalid hotkey: {spec_text}");
        }
        false
    };
    let mut hotkey_registered =
        current_settings.voice.enabled && register_current_hotkey(&current_settings.voice.hotkey);
    let _ = unsafe { SetTimer(hwnd, TIMER_PAINT, 33, None) };
    let command_ui = ui.clone();
    let command_paths = paths.clone();
    std::thread::spawn(move || command_loop(command_paths, hwnd_addr, command_ui, rx));
    eprintln!(
        "[voice-service] started home={} hotkey={} registered={hotkey_registered}",
        paths.home.display(),
        current_settings.voice.hotkey
    );
    let mut last_poll = Instant::now();
    let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if last_poll.elapsed() >= Duration::from_millis(450) {
            last_poll = Instant::now();
            let mtime = std::fs::metadata(&settings_path)
                .and_then(|m| m.modified())
                .ok();
            if mtime.is_some() && mtime != last_settings_mtime {
                last_settings_mtime = mtime;
                let fresh = paths.load_settings().unwrap_or_default();
                if fresh.voice.hotkey != current_settings.voice.hotkey
                    || fresh.voice.enabled != current_settings.voice.enabled
                {
                    if hotkey_registered {
                        let _ = unsafe { UnregisterHotKey(hwnd, HOTKEY_TOGGLE) };
                        hotkey_registered = false;
                    }
                    if fresh.voice.enabled {
                        hotkey_registered = register_current_hotkey(&fresh.voice.hotkey);
                    }
                    eprintln!("[voice-service] hotkey updated: {}", fresh.voice.hotkey);
                }
                if fresh.voice != current_settings.voice {
                    send_command(Command::Reload);
                }
                current_settings = fresh;
            }
        }
    }
    Ok(())
}

#[allow(dead_code)]
fn _keep_types(
    _: Option<HWND>,
    _: Option<HFONT>,
    _: HDC,
    _: LPARAM,
    _: WPARAM,
    _: LRESULT,
    _: SystemTime,
    _: &[u8],
) {
}
