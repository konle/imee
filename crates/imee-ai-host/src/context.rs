//! Read-only text selection capture with explicit failure classification.
//!
//! The default path never edits the target or synthetic-copies. A bounded
//! UI Automation worker tries the focused element and a few ancestors, with a
//! short retry budget for providers that populate lazily. The opt-in clipboard
//! compatibility path lives in `clipboard.rs` and is used only when read-only
//! UIA cannot obtain ordinary editable selection text.

use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const UIA_TIMEOUT: Duration = Duration::from_millis(900);
pub const UIA_ATTEMPTS: u8 = 3;
pub const MAX_ANCESTOR_DEPTH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureSource {
    Uia,
    Clipboard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureFailure {
    NoTarget,
    TargetLost,
    TimedOut,
    WorkerUnavailable,
    Protected,
    NoTextPattern,
    NoSelection,
    Empty,
    UiaError(String),
    ClipboardBusy,
    ClipboardRichContent,
    ClipboardCopyFailed,
    ClipboardCopyTimeout,
    ClipboardEmpty,
    ClipboardRestore,
    HotkeyStillHeld,
}

impl CaptureFailure {
    pub fn message(&self) -> String {
        match self {
            Self::NoTarget => "未记录到可读取的前台窗口".into(),
            Self::TargetLost => "读取前焦点已经离开目标窗口".into(),
            Self::TimedOut => "应用没有在限定时间内响应 UI Automation".into(),
            Self::WorkerUnavailable => "无法启动只读选区采集线程".into(),
            Self::Protected => "目标是密码或受保护控件，按隐私策略不读取".into(),
            Self::NoTextPattern => "该控件未暴露 UI Automation 文本模式".into(),
            Self::NoSelection => "当前焦点没有可读取的文本选区".into(),
            Self::Empty => "当前选区没有可读取的非空文字".into(),
            Self::UiaError(detail) => format!("UI Automation 读取失败：{detail}"),
            Self::ClipboardBusy => "剪贴板被其他程序占用".into(),
            Self::ClipboardRichContent => {
                "原剪贴板含图片、文件、HTML 等富内容，为避免无法恢复未使用兼容复制".into()
            }
            Self::ClipboardCopyFailed => "无法向目标发送兼容复制按键".into(),
            Self::ClipboardCopyTimeout => "目标未在限定时间内复制选中文字".into(),
            Self::ClipboardEmpty => "剪贴板中没有可读取的文本".into(),
            Self::ClipboardRestore => "已尝试复制，但原剪贴板内容未能恢复".into(),
            Self::HotkeyStillHeld => "热键修饰键尚未释放，为避免误组合键未执行兼容复制".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CaptureResult {
    pub text: String,
    pub source: CaptureSource,
    pub target_label: String,
    pub depth: usize,
    pub attempts: u8,
    pub derived_pattern2: bool,
    pub elapsed_ms: u64,
}

#[derive(Clone, Debug)]
pub struct CaptureOutcome {
    pub result: Option<CaptureResult>,
    pub failure: Option<CaptureFailure>,
    pub elapsed_ms: u64,
}

impl CaptureOutcome {
    pub fn status_line(&self) -> String {
        match (&self.result, &self.failure) {
            (Some(captured), _) => match captured.source {
                CaptureSource::Uia => format!(
                    "已从 {} 的当前选区捕获 {} 字（只读 UIA{}，节点层级 {}，尝试 {} 次，{} ms）",
                    captured.target_label,
                    captured.text.chars().count(),
                    if captured.derived_pattern2 {
                        " TextPattern2"
                    } else {
                        ""
                    },
                    captured.depth,
                    captured.attempts,
                    captured.elapsed_ms
                ),
                CaptureSource::Clipboard => format!(
                    "已从 {} 通过可选的剪贴板兼容模式捕获 {} 字（原剪贴板已尝试恢复，{} ms）",
                    captured.target_label,
                    captured.text.chars().count(),
                    captured.elapsed_ms
                ),
            },
            (None, Some(failure)) => {
                format!(
                    "未自动带入选中文字：{}（{} ms）",
                    failure.message(),
                    self.elapsed_ms
                )
            }
            (None, None) => "未自动带入选中文字".into(),
        }
    }
}

fn target_label(target: isize) -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowThreadProcessId};
        let hwnd = HWND(target as *mut core::ffi::c_void);
        let mut class = [0u16; 128];
        GetClassNameW(hwnd, &mut class);
        let class: String = class
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8 as char)
            .collect();
        let pid = GetWindowThreadProcessId(hwnd, None);
        if class.is_empty() {
            format!("前台窗口 PID {pid}")
        } else {
            format!("{class}（PID {pid}）")
        }
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        "前台窗口".into()
    }
}

#[cfg(windows)]
mod uia {
    use super::{CaptureFailure, MAX_ANCESTOR_DEPTH};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationTextPattern2,
        UIA_IsPasswordPropertyId, UIA_TextPatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    use windows::core::Interface;

    pub struct RawCapture {
        pub text: String,
        pub depth: usize,
        pub derived_pattern2: bool,
    }

    fn is_password(element: &windows::Win32::UI::Accessibility::IUIAutomationElement) -> bool {
        unsafe {
            element
                .GetCurrentPropertyValue(UIA_IsPasswordPropertyId)
                .ok()
                .and_then(|variant| bool::try_from(&variant).ok())
                .unwrap_or(false)
        }
    }

    /// One read attempt: focused element first, then up to four ancestor
    /// elements (the document hosting selection is often above a focused
    /// child). Never returns text from a protected element or another process.
    pub fn read_once(target: isize) -> Result<RawCapture, CaptureFailure> {
        if unsafe { GetForegroundWindow().0 as isize } != target {
            return Err(CaptureFailure::TargetLost);
        }
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if initialized.is_err() {
            return Err(CaptureFailure::UiaError(format!(
                "COM 初始化失败：0x{:08X}",
                initialized.0 as u32
            )));
        }
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| CaptureFailure::UiaError(e.to_string()))?;
        let focused = unsafe { automation.GetFocusedElement() }
            .map_err(|e| CaptureFailure::UiaError(format!("取焦点元素失败：{e}")))?;
        let walker = unsafe { automation.ControlViewWalker() }.ok();
        let mut current = focused;
        let mut last = CaptureFailure::NoTextPattern;
        for depth in 0..=MAX_ANCESTOR_DEPTH {
            if is_password(&current) {
                return Err(CaptureFailure::Protected);
            }
            let pattern: Result<IUIAutomationTextPattern, _> =
                unsafe { current.GetCurrentPatternAs(UIA_TextPatternId) };
            if let Ok(pattern) = pattern {
                let derived_pattern2 = pattern.cast::<IUIAutomationTextPattern2>().is_ok();
                match unsafe { pattern.GetSelection() } {
                    Ok(ranges) => match unsafe { ranges.Length() } {
                        Ok(length) if length > 0 => {
                            let mut readable = None;
                            for index in 0..length {
                                let Ok(range) = (unsafe { ranges.GetElement(index) }) else {
                                    continue;
                                };
                                let Ok(raw) = (unsafe { range.GetText(-1) }) else {
                                    continue;
                                };
                                let text = raw.to_string().trim_matches('\0').to_string();
                                if !text.trim().is_empty() {
                                    readable = Some(text);
                                    break;
                                }
                            }
                            if let Some(text) = readable {
                                return Ok(RawCapture {
                                    text: text.chars().take(24_000).collect(),
                                    depth,
                                    derived_pattern2,
                                });
                            }
                            last = CaptureFailure::Empty;
                        }
                        Ok(_) => last = CaptureFailure::NoSelection,
                        Err(e) => last = CaptureFailure::UiaError(format!("读取选区数量失败：{e}")),
                    },
                    Err(e) => last = CaptureFailure::UiaError(format!("读取选区失败：{e}")),
                }
            } else {
                last = CaptureFailure::NoTextPattern;
            }
            let Some(ref walker) = walker else {
                break;
            };
            let Ok(parent) = (unsafe { walker.GetParentElement(&current) }) else {
                break;
            };
            current = parent;
        }
        Err(last)
    }
}

fn capture_uia(target: isize) -> (Result<uia::RawCapture, CaptureFailure>, u8) {
    let mut last = CaptureFailure::NoTarget;
    let mut attempts = 0;
    for attempt in 0..UIA_ATTEMPTS {
        attempts = attempt + 1;
        last = match uia::read_once(target) {
            Ok(found) => return (Ok(found), attempts),
            Err(failure) => failure,
        };
        if matches!(last, CaptureFailure::Protected | CaptureFailure::TargetLost) {
            break;
        }
        if attempt + 1 < UIA_ATTEMPTS {
            std::thread::sleep(Duration::from_millis(45));
        }
    }
    (Err(last), attempts)
}

/// Capture the selected text before the AI panel takes foreground.
pub fn capture(target: isize, clipboard_fallback: bool) -> CaptureOutcome {
    let started = Instant::now();
    let label = target_label(target);
    if target == 0 {
        return CaptureOutcome {
            result: None,
            failure: Some(CaptureFailure::NoTarget),
            elapsed_ms: 0,
        };
    }
    let (tx, rx) = mpsc::sync_channel(1);
    let worker_started = std::thread::Builder::new()
        .name("imee-uia-capture".into())
        .spawn(move || {
            let _ = tx.send(capture_uia(target));
        });
    let (uia_result, attempts) = if worker_started.is_ok() {
        match rx.recv_timeout(UIA_TIMEOUT) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let failure = CaptureFailure::TimedOut;
                return finish_failure(&label, failure, started);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let failure = CaptureFailure::WorkerUnavailable;
                return finish_failure(&label, failure, started);
            }
        }
    } else {
        let failure = CaptureFailure::WorkerUnavailable;
        return finish_failure(&label, failure, started);
    };
    if let Ok(raw) = uia_result {
        let elapsed_ms = started.elapsed().as_millis() as u64;
        crate::diagnostics::info(&format!(
            "capture source=uia target=[{label}] depth={} attempts={attempts} pattern2={} chars={} elapsed_ms={elapsed_ms}",
            raw.depth,
            raw.derived_pattern2,
            raw.text.chars().count()
        ));
        return CaptureOutcome {
            result: Some(CaptureResult {
                text: raw.text,
                source: CaptureSource::Uia,
                target_label: label,
                depth: raw.depth,
                attempts,
                derived_pattern2: raw.derived_pattern2,
                elapsed_ms,
            }),
            failure: None,
            elapsed_ms,
        };
    }
    let uia_failure = uia_result.err().unwrap_or(CaptureFailure::Empty);
    // Synthetic Ctrl+C is allowed only after a completed read-only inspection
    // definitively found an unprotected control without readable selection.
    // Timeouts, worker failures and unknown COM errors must fail closed.
    if !clipboard_fallback || !clipboard_fallback_allowed(&uia_failure) {
        return finish_failure(&label, uia_failure, started);
    }
    match crate::clipboard::capture(target) {
        Ok(text) if !text.trim().is_empty() => {
            let elapsed_ms = started.elapsed().as_millis() as u64;
            crate::diagnostics::info(&format!(
                "capture source=clipboard-fallback target=[{label}] uia_failure=[{}] chars={} elapsed_ms={elapsed_ms}",
                uia_failure.message(),
                text.chars().count()
            ));
            CaptureOutcome {
                result: Some(CaptureResult {
                    text: text.chars().take(24_000).collect(),
                    source: CaptureSource::Clipboard,
                    target_label: label,
                    depth: 0,
                    attempts,
                    derived_pattern2: false,
                    elapsed_ms,
                }),
                failure: None,
                elapsed_ms,
            }
        }
        Ok(_) => finish_failure(&label, CaptureFailure::ClipboardEmpty, started),
        Err(failure) => finish_failure(&label, failure, started),
    }
}

/// Fail closed: only a completed read-only inspection that found an ordinary,
/// unprotected control without readable selection may use synthetic Ctrl+C.
pub(crate) fn clipboard_fallback_allowed(failure: &CaptureFailure) -> bool {
    matches!(
        failure,
        CaptureFailure::NoTextPattern | CaptureFailure::NoSelection | CaptureFailure::Empty
    )
}

fn finish_failure(label: &str, failure: CaptureFailure, started: Instant) -> CaptureOutcome {
    let elapsed_ms = started.elapsed().as_millis() as u64;
    crate::diagnostics::info(&format!(
        "capture failed target=[{label}] reason=[{}] elapsed_ms={elapsed_ms}",
        failure.message()
    ));
    CaptureOutcome {
        result: None,
        failure: Some(failure),
        elapsed_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_fallback_fails_closed_for_unknown_or_protected_states() {
        for allowed in [
            CaptureFailure::NoTextPattern,
            CaptureFailure::NoSelection,
            CaptureFailure::Empty,
        ] {
            assert!(clipboard_fallback_allowed(&allowed));
        }
        for denied in [
            CaptureFailure::Protected,
            CaptureFailure::TimedOut,
            CaptureFailure::TargetLost,
            CaptureFailure::WorkerUnavailable,
            CaptureFailure::NoTarget,
            CaptureFailure::UiaError("unknown".into()),
        ] {
            assert!(!clipboard_fallback_allowed(&denied), "{denied:?}");
        }
    }

    #[test]
    fn failure_status_is_explicit_and_never_pretends_success() {
        let outcome = CaptureOutcome {
            result: None,
            failure: Some(CaptureFailure::NoTextPattern),
            elapsed_ms: 15,
        };
        let line = outcome.status_line();
        assert!(line.contains("未自动带入选中文字"));
        assert!(line.contains("文本模式"));
        assert!(line.contains("15 ms"));
    }
}
