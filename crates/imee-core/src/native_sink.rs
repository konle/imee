//! Reusable Windows message endpoint for application-native text sinks.
//!
//! A UI process owns the document and applies edits on its UI thread. This
//! module owns only the transport: a dedicated hidden window forwards offers
//! to the UI and waits for that UI to acknowledge the real edit result.

use crate::text_commit::{
    CAP_APPLICATION, CAP_INSERT, CAP_REGISTERED, CAP_REPLACE_SELECTION, CommitMessage,
    CommitStatus, copy_data_envelope,
};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassExW, SetWindowLongPtrW,
    TranslateMessage, WM_CLOSE, WM_COPYDATA, WM_NCDESTROY, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::w;

const NATIVE_SINK_CLASS_W: windows::core::PCWSTR = w!("ImeeNativeTextSink.v2");

#[cfg(target_pointer_width = "64")]
unsafe fn set_user_data(hwnd: HWND, raw: isize) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw);
    }
}

#[cfg(target_pointer_width = "32")]
unsafe fn set_user_data(hwnd: HWND, raw: isize) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as i32);
    }
}

#[cfg(target_pointer_width = "64")]
unsafe fn user_data(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) }
}

#[cfg(target_pointer_width = "32")]
unsafe fn user_data(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as isize }
}

pub struct NativeSinkRequest {
    pub request_id: u64,
    pub target_window: u64,
    pub target_pid: u32,
    pub intent: crate::text_commit::CommitIntent,
    pub text: String,
    reply: SyncSender<CommitStatus>,
}

impl NativeSinkRequest {
    pub fn respond(self, status: CommitStatus) {
        let _ = self.reply.send(status);
    }
}

struct SinkShared {
    capabilities: AtomicU32,
    ui_thread: u32,
    requests: Sender<NativeSinkRequest>,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// Server-side endpoint used by an application-native UI (for example the
/// egui AI panel). The UI drains requests during its normal update and calls
/// `respond` only after applying or rejecting the edit.
pub struct NativeTextSinkHost {
    shared: Arc<SinkShared>,
    requests: Receiver<NativeSinkRequest>,
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl NativeTextSinkHost {
    pub fn spawn(wake: Box<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(SinkShared {
            capabilities: AtomicU32::new(CAP_REGISTERED | CAP_APPLICATION),
            ui_thread: unsafe { GetCurrentThreadId() },
            requests: tx,
            wake,
        });
        let thread_shared = Arc::clone(&shared);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<isize, String>>(1);
        let thread = std::thread::Builder::new()
            .name("imee-native-commit-sink".into())
            .spawn(move || unsafe {
                let Ok(module) = GetModuleHandleW(None) else {
                    let _ = ready_tx.send(Err("无法取得应用提交接收器模块句柄".into()));
                    return;
                };
                let hinst = HINSTANCE(module.0);
                let mut wc = WNDCLASSEXW::default();
                wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
                wc.lpfnWndProc = Some(native_sink_proc);
                wc.hInstance = hinst;
                wc.lpszClassName = NATIVE_SINK_CLASS_W;
                let _ = RegisterClassExW(&wc);
                let raw = Box::into_raw(Box::new(Arc::clone(&thread_shared)));
                match CreateWindowExW(
                    Default::default(),
                    NATIVE_SINK_CLASS_W,
                    w!("Imee Native Text Sink"),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    hinst,
                    None,
                ) {
                    Ok(hwnd) => {
                        set_user_data(hwnd, raw as isize);
                        let _ = ready_tx.send(Ok(hwnd.0 as isize));
                        let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    Err(error) => {
                        drop(Box::from_raw(raw));
                        let _ = ready_tx.send(Err(format!("无法创建应用提交接收器：{error}")));
                    }
                }
            })
            .map_err(|error| format!("无法启动应用提交接收线程：{error}"))?;
        let hwnd = match ready_rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(Ok(hwnd)) => hwnd,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err("应用提交接收器启动超时".into()),
        };
        Ok(Self {
            shared,
            requests: rx,
            hwnd,
            thread: Some(thread),
        })
    }

    /// Declare which local field currently owns keyboard focus. `None` removes
    /// insert/replace capabilities while keeping the endpoint registered so the
    /// router never falls back to synthetic typing into an Imee-owned window.
    pub fn set_focus(&self, field: Option<u32>) {
        let caps = if field.is_some() {
            CAP_REGISTERED | CAP_APPLICATION | CAP_INSERT | CAP_REPLACE_SELECTION
        } else {
            CAP_REGISTERED | CAP_APPLICATION
        };
        self.shared.capabilities.store(caps, Ordering::Release);
    }

    pub fn try_recv(&self) -> Option<NativeSinkRequest> {
        self.requests.try_recv().ok()
    }

    pub fn window_handle(&self) -> isize {
        self.hwnd
    }
}

impl Drop for NativeTextSinkHost {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(
                HWND(self.hwnd as *mut c_void),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

unsafe extern "system" fn native_sink_proc(
    hwnd: HWND,
    msg: u32,
    _wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_COPYDATA => {
                let raw = user_data(hwnd) as *const Arc<SinkShared>;
                if raw.is_null() {
                    return LRESULT(CommitStatus::Rejected.code() as isize);
                }
                let shared = &**raw;
                let Some(envelope) = copy_data_envelope(lparam) else {
                    return LRESULT(CommitStatus::InvalidRequest.code() as isize);
                };
                match envelope.message {
                    CommitMessage::Query => {
                        let caps = shared.capabilities.load(Ordering::Acquire);
                        let packed = (u64::from(shared.ui_thread) << 32) | u64::from(caps);
                        LRESULT(packed as isize)
                    }
                    CommitMessage::Offer {
                        request_id,
                        target_hwnd,
                        target_pid,
                        intent,
                        text,
                        ..
                    } => {
                        if target_pid != std::process::id() {
                            return LRESULT(CommitStatus::TargetChanged.code() as isize);
                        }
                        let caps = shared.capabilities.load(Ordering::Acquire);
                        if caps & intent.capability() == 0 {
                            return LRESULT(CommitStatus::NotFocused.code() as isize);
                        }
                        let (reply, response) = mpsc::sync_channel(1);
                        if shared
                            .requests
                            .send(NativeSinkRequest {
                                request_id,
                                target_window: target_hwnd,
                                target_pid,
                                intent,
                                text,
                                reply,
                            })
                            .is_err()
                        {
                            return LRESULT(CommitStatus::Busy.code() as isize);
                        }
                        (shared.wake)();
                        match response.recv_timeout(Duration::from_millis(1200)) {
                            Ok(status) => LRESULT(status.code() as isize),
                            Err(_) => LRESULT(CommitStatus::Busy.code() as isize),
                        }
                    }
                }
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let raw = user_data(hwnd) as *mut Arc<SinkShared>;
                if !raw.is_null() {
                    set_user_data(hwnd, 0);
                    drop(Box::from_raw(raw));
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, _wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_commit::{
        COMMIT_PROTOCOL_VERSION, CommitEnvelope, CommitIntent, send_envelope,
    };

    #[test]
    fn query_and_offer_round_trip_through_the_native_transport() {
        let host = NativeTextSinkHost::spawn(Box::new(|| {})).unwrap();
        let hwnd = host.window_handle() as usize;
        let query = CommitEnvelope {
            version: COMMIT_PROTOCOL_VERSION,
            message: CommitMessage::Query,
        };
        let packed = send_envelope(hwnd, &query, 500).unwrap() as u64;
        assert_eq!((packed >> 32) as u32, unsafe { GetCurrentThreadId() });
        assert_eq!((packed as u32) & CAP_REGISTERED, CAP_REGISTERED);
        assert_eq!((packed as u32) & CAP_INSERT, 0);
        host.set_focus(Some(7));
        let packed = send_envelope(hwnd, &query, 500).unwrap() as u64;
        assert_eq!((packed as u32) & CAP_INSERT, CAP_INSERT);

        let producer = std::thread::spawn(move || {
            let offer = CommitEnvelope {
                version: COMMIT_PROTOCOL_VERSION,
                message: CommitMessage::Offer {
                    request_id: 99,
                    target_hwnd: 123,
                    target_pid: std::process::id(),
                    intent: CommitIntent::Insert,
                    text: "原生输入".into(),
                    ack_hwnd: 0,
                },
            };
            send_envelope(hwnd, &offer, 1500)
        });
        let request = host.requests.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(request.request_id, 99);
        assert_eq!(request.text, "原生输入");
        assert_eq!(request.intent, CommitIntent::Insert);
        request.respond(CommitStatus::Applied);
        assert_eq!(producer.join().unwrap(), Some(CommitStatus::Applied.code()));
    }
}
