//! Target-addressed final text commit protocol (v2).
//!
//! Producers submit final plain text with an explicit edit intent. A router
//! binds a target lease to the foreground window/thread, selects exactly one
//! registered sink, and reports only what that sink actually acknowledged.
//! Sinks own the document: TSF adapters commit through an edit session, while
//! application-native UI adapters edit their own text model directly.

use serde::{Deserialize, Serialize};

pub const COMMIT_PROTOCOL_VERSION: u32 = 2;
pub const COMMIT_MAGIC: usize = 0x494D_4332; // "IMC2"
pub const NATIVE_SINK_CLASS: &str = "ImeeNativeTextSink.v2";
pub const TSF_SINK_CLASS: &str = crate::tsf_port::PORT_CLASS;
const MAX_ENVELOPE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_COMMIT_TEXT_BYTES: usize = 1024 * 1024;

pub const CAP_REGISTERED: u32 = 1 << 0;
pub const CAP_INSERT: u32 = 1 << 1;
pub const CAP_REPLACE_SELECTION: u32 = 1 << 2;
pub const CAP_DEFERRED_ACK: u32 = 1 << 3;
pub const CAP_APPLICATION: u32 = 1 << 4;
pub const CAP_TSF: u32 = 1 << 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommitIntent {
    /// Insert at the caret, replacing an active selection as normal typing
    /// would. This is the voice/dictation intent.
    Insert,
    /// Replace an existing selection. The producer must already have verified
    /// that the intended selection is still present.
    ReplaceSelection,
}

impl CommitIntent {
    pub fn capability(self) -> u32 {
        match self {
            Self::Insert => CAP_INSERT,
            Self::ReplaceSelection => CAP_REPLACE_SELECTION,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum CommitStatus {
    Applied = 1,
    NotFocused = 2,
    TargetChanged = 3,
    UnsupportedIntent = 4,
    Stale = 5,
    Rejected = 6,
    Busy = 7,
    InvalidRequest = 8,
    AcceptedPending = 9,
}

impl CommitStatus {
    pub fn from_code(code: usize) -> Option<Self> {
        match code as u8 {
            1 => Some(Self::Applied),
            2 => Some(Self::NotFocused),
            3 => Some(Self::TargetChanged),
            4 => Some(Self::UnsupportedIntent),
            5 => Some(Self::Stale),
            6 => Some(Self::Rejected),
            7 => Some(Self::Busy),
            8 => Some(Self::InvalidRequest),
            9 => Some(Self::AcceptedPending),
            _ => None,
        }
    }

    pub fn code(self) -> usize {
        self as u8 as usize
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitEnvelope {
    pub version: u32,
    #[serde(flatten)]
    pub message: CommitMessage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommitMessage {
    Query,
    Offer {
        request_id: u64,
        target_hwnd: u64,
        target_pid: u32,
        intent: CommitIntent,
        text: String,
        ack_hwnd: u64,
    },
}

pub fn encode_envelope(envelope: &CommitEnvelope) -> Result<Vec<u8>, String> {
    if let CommitMessage::Offer { text, .. } = &envelope.message
        && (text.is_empty() || text.len() > MAX_COMMIT_TEXT_BYTES)
    {
        return Err("提交文本为空或超过大小限制".into());
    }
    let bytes = serde_json::to_vec(envelope).map_err(|error| error.to_string())?;
    if bytes.len() > MAX_ENVELOPE_BYTES {
        return Err("提交消息超过大小限制".into());
    }
    Ok(bytes)
}

pub fn decode_envelope(bytes: &[u8]) -> Result<CommitEnvelope, String> {
    if bytes.is_empty() || bytes.len() > MAX_ENVELOPE_BYTES {
        return Err("提交消息为空或超过大小限制".into());
    }
    let envelope: CommitEnvelope =
        serde_json::from_slice(bytes).map_err(|error| format!("提交消息格式无效：{error}"))?;
    if envelope.version != COMMIT_PROTOCOL_VERSION {
        return Err(format!("不支持的提交协议版本 {}", envelope.version));
    }
    if let CommitMessage::Offer { text, .. } = &envelope.message
        && (text.is_empty() || text.len() > MAX_COMMIT_TEXT_BYTES)
    {
        return Err("提交文本为空或超过大小限制".into());
    }
    Ok(envelope)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitTarget {
    /// An Imee-owned UI surface editing its own text model directly.
    Application,
    /// A TSF text service adapter editing a host application's document.
    Tsf,
}

impl CommitTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::Application => "应用原生输入框",
            Self::Tsf => "原生 TSF 输入框",
        }
    }
}

/// Observable delivery result. Only a document owner's `Applied` acknowledgement
/// counts as success. The explicit compatibility gesture is best-effort input,
/// not proof that an editable target accepted it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    Applied(CommitTarget),
    Unconfirmed(CommitTarget),
    Rejected {
        target: CommitTarget,
        status: CommitStatus,
    },
    TargetChanged,
    CompatibilityTyped,
    NoTarget,
}

impl CommitOutcome {
    pub fn success(self) -> bool {
        matches!(self, Self::Applied(_))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Applied(CommitTarget::Application) => "已写入当前输入框（应用原生）",
            Self::Applied(CommitTarget::Tsf) => "已写入当前输入框（原生 TSF）",
            Self::Unconfirmed(_) => "已交给目标，但未收到写入确认",
            Self::Rejected {
                status: CommitStatus::NotFocused,
                ..
            } => "未写入：当前没有聚焦的可编辑输入框",
            Self::Rejected {
                status: CommitStatus::TargetChanged,
                ..
            }
            | Self::TargetChanged => "未写入：目标窗口或焦点已经改变",
            Self::Rejected {
                status: CommitStatus::UnsupportedIntent,
                ..
            } => "未写入：当前输入框不支持此编辑操作",
            Self::Rejected {
                status: CommitStatus::Stale,
                ..
            } => "未写入：提交请求已经过期",
            Self::Rejected {
                status: CommitStatus::Busy,
                ..
            } => "未写入：目标输入框正忙，请稍后重试",
            Self::Rejected {
                status: CommitStatus::InvalidRequest,
                ..
            } => "未写入：提交请求无效",
            Self::Rejected { .. } => "未写入：目标拒绝了文字提交",
            Self::CompatibilityTyped => "已尝试兼容键入，但目标没有确认写入",
            Self::NoTarget => "没有可接收文字的前台输入目标",
        }
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread::JoinHandle;
    use std::time::Duration;
    use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
        VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows,
        GWLP_USERDATA, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
        GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, PostQuitMessage,
        RegisterClassExW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetWindowLongPtrW,
        TranslateMessage, WM_CLOSE, WM_COPYDATA, WM_NCDESTROY, WNDCLASSEXW, WS_OVERLAPPED,
    };
    use windows::core::w;

    static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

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

    pub fn next_request_id() -> u64 {
        let serial = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed) as u32;
        ((u64::from(std::process::id())) << 32) | u64::from(serial.max(1))
    }

    pub(crate) fn send_bytes(hwnd: usize, bytes: &[u8], timeout_ms: u32) -> Option<usize> {
        if hwnd == 0 || bytes.is_empty() || bytes.len() > MAX_ENVELOPE_BYTES {
            return None;
        }
        let cds = COPYDATASTRUCT {
            dwData: COMMIT_MAGIC,
            cbData: bytes.len() as u32,
            lpData: bytes.as_ptr() as *mut c_void,
        };
        let mut result = 0usize;
        let ok = unsafe {
            SendMessageTimeoutW(
                HWND(hwnd as *mut c_void),
                WM_COPYDATA,
                WPARAM(hwnd),
                LPARAM((&cds as *const COPYDATASTRUCT) as isize),
                SMTO_ABORTIFHUNG,
                timeout_ms,
                Some(&mut result),
            )
        };
        (ok.0 != 0).then_some(result)
    }

    pub fn send_envelope(hwnd: usize, envelope: &CommitEnvelope, timeout_ms: u32) -> Option<usize> {
        let bytes = encode_envelope(envelope).ok()?;
        send_bytes(hwnd, &bytes, timeout_ms)
    }

    pub unsafe fn copy_data_envelope(lparam: LPARAM) -> Option<CommitEnvelope> {
        if lparam.0 == 0 {
            return None;
        }
        let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if cds.dwData != COMMIT_MAGIC
            || cds.lpData.is_null()
            || cds.cbData == 0
            || cds.cbData as usize > MAX_ENVELOPE_BYTES
        {
            return None;
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) };
        decode_envelope(bytes).ok()
    }

    /// A lease captures the actual foreground top-level window and its input
    /// thread when an utterance or edit begins. Final delivery revalidates it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TargetLease {
        hwnd: isize,
        thread_id: u32,
        pid: u32,
    }

    impl TargetLease {
        pub fn capture() -> Option<Self> {
            let hwnd = unsafe { GetForegroundWindow() };
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            (thread_id != 0 && pid != 0).then_some(Self {
                hwnd: hwnd.0 as isize,
                thread_id,
                pid,
            })
        }

        pub fn window_handle(self) -> isize {
            self.hwnd
        }

        pub fn is_current(self) -> bool {
            let hwnd = HWND(self.hwnd as *mut c_void);
            if !unsafe { IsWindow(hwnd).as_bool() }
                || !unsafe { IsWindowVisible(hwnd).as_bool() }
                || unsafe { GetForegroundWindow() } != hwnd
            {
                return false;
            }
            let mut pid = 0u32;
            let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            thread_id == self.thread_id && pid == self.pid
        }
    }

    struct AckInbox {
        hwnd: isize,
        rx: Receiver<(u64, CommitStatus)>,
        join: Option<JoinHandle<()>>,
    }

    fn status_from_port(code: u8) -> Option<CommitStatus> {
        use crate::tsf_port;
        match code {
            tsf_port::STATUS_APPLIED => Some(CommitStatus::Applied),
            tsf_port::STATUS_PENDING => Some(CommitStatus::AcceptedPending),
            tsf_port::STATUS_NOT_FOCUSED => Some(CommitStatus::NotFocused),
            tsf_port::STATUS_TARGET_CHANGED => Some(CommitStatus::TargetChanged),
            tsf_port::STATUS_UNSUPPORTED_INTENT => Some(CommitStatus::UnsupportedIntent),
            tsf_port::STATUS_REJECTED => Some(CommitStatus::Rejected),
            tsf_port::STATUS_BUSY => Some(CommitStatus::Busy),
            tsf_port::STATUS_INVALID_REQUEST => Some(CommitStatus::InvalidRequest),
            _ => None,
        }
    }

    unsafe extern "system" fn ack_proc(
        hwnd: HWND,
        msg: u32,
        _wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match msg {
                WM_COPYDATA => {
                    if lparam.0 != 0 {
                        let cds = &*(lparam.0 as *const COPYDATASTRUCT);
                        if cds.dwData == crate::tsf_port::PORT_MAGIC
                            && !cds.lpData.is_null()
                            && cds.cbData as usize <= 64
                        {
                            let bytes = std::slice::from_raw_parts(
                                cds.lpData as *const u8,
                                cds.cbData as usize,
                            );
                            if let Some((ticket, code)) = crate::tsf_port::decode_completion(bytes)
                                && let Some(status) = status_from_port(code)
                            {
                                let raw = user_data(hwnd) as *const Sender<(u64, CommitStatus)>;
                                if !raw.is_null() {
                                    let _ = (&*raw).send((ticket, status));
                                }
                                return LRESULT(1);
                            }
                        }
                    }
                    LRESULT(0)
                }
                WM_CLOSE => {
                    let _ = DestroyWindow(hwnd);
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                WM_NCDESTROY => {
                    let raw = user_data(hwnd) as *mut Sender<(u64, CommitStatus)>;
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

    impl AckInbox {
        fn start() -> Result<Self, String> {
            let (tx, rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<isize, String>>(1);
            let join = std::thread::Builder::new()
                .name("imee-commit-ack".into())
                .spawn(move || unsafe {
                    let class = w!("ImeeCommitAck.v2");
                    let Ok(module) = GetModuleHandleW(None) else {
                        let _ = ready_tx.send(Err("无法取得提交确认模块句柄".into()));
                        return;
                    };
                    let hinst = HINSTANCE(module.0);
                    let mut wc = WNDCLASSEXW::default();
                    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
                    wc.lpfnWndProc = Some(ack_proc);
                    wc.hInstance = hinst;
                    wc.lpszClassName = class;
                    let _ = RegisterClassExW(&wc);
                    let raw = Box::into_raw(Box::new(tx));
                    match CreateWindowExW(
                        Default::default(),
                        class,
                        w!("Imee Commit Acknowledgement"),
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
                            let _ = ready_tx.send(Err(format!("无法创建提交确认窗口：{error}")));
                        }
                    }
                })
                .map_err(|error| format!("无法启动提交确认线程：{error}"))?;
            match ready_rx.recv_timeout(Duration::from_millis(800)) {
                Ok(Ok(hwnd)) => Ok(Self {
                    hwnd,
                    rx,
                    join: Some(join),
                }),
                Ok(Err(error)) => Err(error),
                Err(_) => Err("提交确认窗口启动超时".into()),
            }
        }

        fn wait(&self, request_id: u64, timeout: Duration) -> Option<CommitStatus> {
            let deadline = std::time::Instant::now() + timeout;
            loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                match self.rx.recv_timeout(remaining) {
                    Ok((id, status)) if id == request_id => return Some(status),
                    Ok(_) => continue,
                    Err(_) => return None,
                }
            }
        }
    }

    impl Drop for AckInbox {
        fn drop(&mut self) {
            unsafe {
                let _ = PostMessageW(
                    HWND(self.hwnd as *mut c_void),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    fn window_class(hwnd: HWND) -> String {
        let mut buffer = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
        String::from_utf16_lossy(&buffer[..len])
    }

    fn registered_sinks(pid: u32) -> Vec<(HWND, CommitTarget)> {
        unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
            unsafe {
                let state = &mut *(data.0 as *mut (u32, Vec<(HWND, CommitTarget)>));
                let mut owner = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut owner));
                if owner == state.0 {
                    let class = window_class(hwnd);
                    let target = if class == NATIVE_SINK_CLASS {
                        Some(CommitTarget::Application)
                    } else if class == TSF_SINK_CLASS {
                        Some(CommitTarget::Tsf)
                    } else {
                        None
                    };
                    if let Some(target) = target {
                        state.1.push((hwnd, target));
                    }
                }
                BOOL(1)
            }
        }
        let mut state = (pid, Vec::new());
        unsafe {
            let _ = EnumWindows(
                Some(collect),
                LPARAM((&mut state as *mut (u32, Vec<(HWND, CommitTarget)>)) as isize),
            );
        }
        state.1
    }

    fn query_application_sink(hwnd: HWND) -> Option<(u32, u32)> {
        let envelope = CommitEnvelope {
            version: COMMIT_PROTOCOL_VERSION,
            message: CommitMessage::Query,
        };
        let raw = send_envelope(hwnd.0 as usize, &envelope, 350)? as u64;
        let caps = raw as u32;
        let mut owner_tid = (raw >> 32) as u32;
        if owner_tid == 0 && caps & CAP_REGISTERED != 0 {
            let mut pid = 0u32;
            owner_tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        }
        (caps & CAP_REGISTERED != 0 && owner_tid != 0).then_some((owner_tid, caps))
    }

    fn query_tsf_port(hwnd: HWND) -> Option<(u32, u32)> {
        let raw = crate::tsf_port::send_raw(hwnd.0 as usize, &crate::tsf_port::encode_probe(), 350)?
            as u64;
        let caps = raw as u32;
        let mut owner_tid = (raw >> 32) as u32;
        if owner_tid == 0 && caps & crate::tsf_port::CAP_REGISTERED != 0 {
            let mut pid = 0u32;
            owner_tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        }
        (caps & crate::tsf_port::CAP_REGISTERED != 0 && owner_tid != 0).then_some((owner_tid, caps))
    }

    fn select_sink(lease: TargetLease) -> Option<(usize, CommitTarget, u32)> {
        let sinks = registered_sinks(lease.pid);
        let trace = std::env::var_os("IMEE_COMMIT_TRACE").is_some();
        if trace {
            eprintln!(
                "commit trace: target pid={} tid={} sinks={:?}",
                lease.pid, lease.thread_id, sinks
            );
        }
        for (hwnd, _) in sinks
            .iter()
            .copied()
            .filter(|(_, kind)| *kind == CommitTarget::Application)
        {
            let queried = query_application_sink(hwnd);
            if trace {
                eprintln!(
                    "commit trace: application hwnd={} query={queried:?}",
                    hwnd.0 as usize
                );
            }
            if let Some((owner_tid, caps)) = queried
                && owner_tid == lease.thread_id
            {
                return Some((hwnd.0 as usize, CommitTarget::Application, caps));
            }
        }
        for (hwnd, _) in sinks
            .iter()
            .copied()
            .filter(|(_, kind)| *kind == CommitTarget::Tsf)
        {
            let queried = query_tsf_port(hwnd);
            if trace {
                eprintln!(
                    "commit trace: tsf port hwnd={} query={queried:?}",
                    hwnd.0 as usize
                );
            }
            if let Some((owner_tid, caps)) = queried
                && owner_tid == lease.thread_id
            {
                return Some((hwnd.0 as usize, CommitTarget::Tsf, caps));
            }
        }
        None
    }

    fn is_imee_process(pid: u32) -> bool {
        if pid == std::process::id() {
            return true;
        }
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return false;
        };
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                windows::core::PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )
        };
        if ok.is_ok() {
            let path = String::from_utf16_lossy(&buffer[..len as usize]);
            let name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
            if name.to_ascii_lowercase().starts_with("imee") {
                return true;
            }
        }
        false
    }

    pub fn commit_text_with_lease(
        text: &str,
        intent: CommitIntent,
        lease: TargetLease,
    ) -> CommitOutcome {
        if text.is_empty() || text.len() > MAX_COMMIT_TEXT_BYTES {
            return CommitOutcome::NoTarget;
        }
        if !lease.is_current() {
            return CommitOutcome::TargetChanged;
        }
        if let Some((sink_hwnd, target, caps)) = select_sink(lease) {
            match target {
                CommitTarget::Application => {
                    if caps & intent.capability() == 0 {
                        return CommitOutcome::Rejected {
                            target,
                            status: CommitStatus::NotFocused,
                        };
                    }
                    let request_id = next_request_id();
                    let offer = CommitEnvelope {
                        version: COMMIT_PROTOCOL_VERSION,
                        message: CommitMessage::Offer {
                            request_id,
                            target_hwnd: lease.hwnd as u64,
                            target_pid: lease.pid,
                            intent,
                            text: text.to_string(),
                            ack_hwnd: 0,
                        },
                    };
                    let Some(code) = send_envelope(sink_hwnd, &offer, 1500) else {
                        return CommitOutcome::Unconfirmed(target);
                    };
                    return match CommitStatus::from_code(code) {
                        Some(CommitStatus::Applied) => CommitOutcome::Applied(target),
                        Some(status) => CommitOutcome::Rejected { target, status },
                        None => CommitOutcome::Rejected {
                            target,
                            status: CommitStatus::InvalidRequest,
                        },
                    };
                }
                CommitTarget::Tsf => {
                    use crate::tsf_port;
                    let port_intent = match intent {
                        CommitIntent::Insert => tsf_port::INTENT_INSERT,
                        CommitIntent::ReplaceSelection => tsf_port::INTENT_REPLACE_SELECTION,
                    };
                    let wanted_cap = if intent == CommitIntent::Insert {
                        tsf_port::CAP_INSERT
                    } else {
                        tsf_port::CAP_REPLACE_SELECTION
                    };
                    if caps & wanted_cap == 0 {
                        return CommitOutcome::Rejected {
                            target,
                            status: CommitStatus::NotFocused,
                        };
                    }
                    let inbox = match AckInbox::start() {
                        Ok(inbox) => inbox,
                        Err(_) => {
                            return CommitOutcome::Rejected {
                                target,
                                status: CommitStatus::Busy,
                            };
                        }
                    };
                    let ticket = next_request_id();
                    let Ok(bytes) = tsf_port::encode_apply(
                        ticket,
                        lease.hwnd as u64,
                        lease.pid,
                        port_intent,
                        inbox.hwnd as u64,
                        text,
                    ) else {
                        return CommitOutcome::Rejected {
                            target,
                            status: CommitStatus::InvalidRequest,
                        };
                    };
                    let Some(code) = tsf_port::send_raw(sink_hwnd, &bytes, 1500) else {
                        return CommitOutcome::Unconfirmed(target);
                    };
                    let Some(status) = u8::try_from(code).ok().and_then(status_from_port) else {
                        return CommitOutcome::Rejected {
                            target,
                            status: CommitStatus::InvalidRequest,
                        };
                    };
                    return match status {
                        CommitStatus::Applied => CommitOutcome::Applied(target),
                        CommitStatus::AcceptedPending => {
                            match inbox.wait(ticket, Duration::from_millis(2200)) {
                                Some(CommitStatus::Applied) => CommitOutcome::Applied(target),
                                Some(status) => CommitOutcome::Rejected { target, status },
                                None => CommitOutcome::Unconfirmed(target),
                            }
                        }
                        status => CommitOutcome::Rejected { target, status },
                    };
                }
            }
        }
        if is_imee_process(lease.pid) {
            return CommitOutcome::NoTarget;
        }
        if send_unicode_units(text) > 0 {
            CommitOutcome::CompatibilityTyped
        } else {
            CommitOutcome::NoTarget
        }
    }

    pub fn commit_text(text: &str, intent: CommitIntent) -> CommitOutcome {
        if text.is_empty() {
            return CommitOutcome::NoTarget;
        }
        let Some(lease) = TargetLease::capture() else {
            return CommitOutcome::NoTarget;
        };
        commit_text_with_lease(text, intent, lease)
    }

    pub fn commit_final_text(text: &str) -> CommitOutcome {
        commit_text(text, CommitIntent::Insert)
    }

    fn send_unicode_units(text: &str) -> usize {
        let mut sent = 0usize;
        for unit in text.encode_utf16() {
            let make = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let inputs = [
                make(KEYEVENTF_UNICODE),
                make(KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ];
            let n = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
            if n == 0 {
                break;
            }
            sent += 1;
        }
        sent
    }

    #[cfg(test)]
    #[test]
    fn deferred_ack_transport_waits_for_matching_document_receipt() {
        let inbox = AckInbox::start().unwrap();
        let hwnd = inbox.hwnd as usize;
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            let _ = crate::tsf_port::send_completion(hwnd, 54, crate::tsf_port::STATUS_REJECTED);
            crate::tsf_port::send_completion(hwnd, 55, crate::tsf_port::STATUS_APPLIED)
        });
        assert_eq!(
            inbox.wait(55, Duration::from_secs(1)),
            Some(CommitStatus::Applied)
        );
        assert!(sender.join().unwrap());
    }
}

#[cfg(windows)]
pub use windows_impl::copy_data_envelope;
#[cfg(windows)]
pub use windows_impl::{
    TargetLease, commit_final_text, commit_text, commit_text_with_lease, next_request_id,
    send_envelope,
};

#[cfg(not(windows))]
pub fn commit_text(_text: &str, _intent: CommitIntent) -> CommitOutcome {
    CommitOutcome::NoTarget
}

#[cfg(not(windows))]
pub fn commit_final_text(_text: &str) -> CommitOutcome {
    CommitOutcome::NoTarget
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offer_round_trips_final_unicode_text_and_intent() {
        let envelope = CommitEnvelope {
            version: COMMIT_PROTOCOL_VERSION,
            message: CommitMessage::Offer {
                request_id: 42,
                target_hwnd: 0x1234,
                target_pid: 77,
                intent: CommitIntent::Insert,
                text: "语音最终文字\n第二行".into(),
                ack_hwnd: 0x5678,
            },
        };
        let bytes = encode_envelope(&envelope).unwrap();
        assert_eq!(decode_envelope(&bytes).unwrap(), envelope);
    }

    #[test]
    fn invalid_versions_empty_text_and_oversized_messages_are_rejected() {
        let mut envelope = CommitEnvelope {
            version: 1,
            message: CommitMessage::Query,
        };
        assert!(decode_envelope(&encode_envelope(&envelope).unwrap()).is_err());
        envelope.version = COMMIT_PROTOCOL_VERSION;
        envelope.message = CommitMessage::Offer {
            request_id: 1,
            target_hwnd: 1,
            target_pid: 1,
            intent: CommitIntent::Insert,
            text: String::new(),
            ack_hwnd: 0,
        };
        assert!(encode_envelope(&envelope).is_err());
        envelope.message = CommitMessage::Offer {
            request_id: 1,
            target_hwnd: 1,
            target_pid: 1,
            intent: CommitIntent::Insert,
            text: "x".repeat(MAX_COMMIT_TEXT_BYTES + 1),
            ack_hwnd: 0,
        };
        assert!(encode_envelope(&envelope).is_err());
    }

    #[test]
    fn outcomes_only_report_document_owner_ack_as_success() {
        assert!(CommitOutcome::Applied(CommitTarget::Application).success());
        assert!(CommitOutcome::Applied(CommitTarget::Tsf).success());
        assert!(!CommitOutcome::CompatibilityTyped.success());
        assert!(
            CommitOutcome::CompatibilityTyped
                .label()
                .contains("没有确认")
        );
        assert!(!CommitOutcome::Unconfirmed(CommitTarget::Tsf).success());
        assert!(!CommitOutcome::NoTarget.success());
        assert!(
            !CommitOutcome::Rejected {
                target: CommitTarget::Application,
                status: CommitStatus::NotFocused
            }
            .success()
        );
        assert!(CommitOutcome::TargetChanged.label().contains("未写入"));
    }

    #[cfg(windows)]
    #[test]
    fn status_codes_round_trip_and_unknown_codes_are_not_success() {
        for status in [
            CommitStatus::Applied,
            CommitStatus::NotFocused,
            CommitStatus::TargetChanged,
            CommitStatus::UnsupportedIntent,
            CommitStatus::Stale,
            CommitStatus::Rejected,
            CommitStatus::Busy,
            CommitStatus::InvalidRequest,
            CommitStatus::AcceptedPending,
        ] {
            assert_eq!(CommitStatus::from_code(status.code()), Some(status));
        }
        assert_eq!(CommitStatus::from_code(0), None);
        assert_eq!(CommitStatus::from_code(255), None);
    }
}
