//! Frozen minimal TSF document port (`ImeeTsfDocumentPort.v1`).
//!
//! The DLL only exposes what cannot live outside the host process: whether a
//! focused document exists, one already-addressed plain-text edit, and the
//! real edit-session result echoed with an opaque ticket. Routing, leases,
//! retries, model/AI logic and higher protocols stay out of this module.

use crate::service::{Inner, log_line};
use imee_core::tsf_port::{
    CAP_DEFERRED_COMPLETION, CAP_INSERT, CAP_REGISTERED, CAP_REPLACE_SELECTION, OP_APPLY, OP_PROBE,
    PORT_MAGIC, STATUS_APPLIED, STATUS_BUSY, STATUS_INVALID_REQUEST, STATUS_NOT_FOCUSED,
    STATUS_PENDING, STATUS_REJECTED, decode_apply, pack_probe, send_completion,
};
use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::TextServices::{
    INSERT_TEXT_AT_SELECTION_FLAGS, ITfContext, ITfEditSession, ITfEditSession_Impl,
    ITfInsertAtSelection, TF_ES_ASYNCDONTCARE, TF_ES_READWRITE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetForegroundWindow,
    GetWindowLongPtrW, RegisterClassExW, SetWindowLongPtrW, WM_COPYDATA, WM_NCDESTROY, WNDCLASSEXW,
    WS_OVERLAPPED,
};
use windows::core::{Interface, Result as WinResult, w};

const PORT_CLASS_W: windows::core::PCWSTR = w!("ImeeTsfDocumentPort.v1");

#[cfg(target_pointer_width = "64")]
unsafe fn set_user_data(hwnd: HWND, raw: isize) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw) };
}

#[cfg(target_pointer_width = "32")]
unsafe fn set_user_data(hwnd: HWND, raw: isize) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as i32) };
}

#[cfg(target_pointer_width = "64")]
unsafe fn user_data(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) }
}

#[cfg(target_pointer_width = "32")]
unsafe fn user_data(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as isize }
}

pub(crate) struct CommitSinkWindow {
    hwnd: HWND,
}

impl CommitSinkWindow {
    pub(crate) fn spawn(weak: Weak<RefCell<Inner>>) -> Option<Self> {
        let module = unsafe { GetModuleHandleW(None).ok()? };
        let hinst = HINSTANCE(module.0);
        let mut wc = WNDCLASSEXW::default();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(port_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = PORT_CLASS_W;
        unsafe {
            let _ = RegisterClassExW(&wc);
        }
        let raw = Box::into_raw(Box::new(weak));
        match unsafe {
            CreateWindowExW(
                Default::default(),
                PORT_CLASS_W,
                w!("Imee TSF Document Port"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                None,
            )
        } {
            Ok(hwnd) => {
                unsafe { set_user_data(hwnd, raw as isize) };
                Some(Self { hwnd })
            }
            Err(_) => {
                unsafe {
                    drop(Box::from_raw(raw));
                }
                None
            }
        }
    }
}

impl Drop for CommitSinkWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn port_proc(
    hwnd: HWND,
    msg: u32,
    _wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_COPYDATA => {
                if lparam.0 == 0 {
                    return LRESULT(STATUS_INVALID_REQUEST as isize);
                }
                let cds = &*(lparam.0 as *const COPYDATASTRUCT);
                if cds.dwData != PORT_MAGIC || cds.lpData.is_null() || cds.cbData == 0 {
                    return LRESULT(STATUS_INVALID_REQUEST as isize);
                }
                let bytes =
                    std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                let raw = user_data(hwnd) as *const Weak<RefCell<Inner>>;
                if raw.is_null() {
                    return LRESULT(STATUS_NOT_FOCUSED as isize);
                }
                let Some(rc) = (&*raw).upgrade() else {
                    return LRESULT(STATUS_NOT_FOCUSED as isize);
                };
                let Ok(mut inner) = rc.try_borrow_mut() else {
                    return LRESULT(STATUS_BUSY as isize);
                };
                match bytes[0] {
                    OP_PROBE => LRESULT(pack_probe(inner.port_capabilities()) as isize),
                    OP_APPLY => match decode_apply(bytes) {
                        Ok(request) => LRESULT(inner.apply_document_port(request) as isize),
                        Err(_) => LRESULT(STATUS_INVALID_REQUEST as isize),
                    },
                    _ => LRESULT(STATUS_INVALID_REQUEST as isize),
                }
            }
            WM_NCDESTROY => {
                let raw = user_data(hwnd) as *mut Weak<RefCell<Inner>>;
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

pub(crate) fn capabilities(inner: &Inner) -> u32 {
    let mut caps = CAP_REGISTERED;
    if inner.has_focused_document() {
        caps |= CAP_INSERT | CAP_REPLACE_SELECTION | CAP_DEFERRED_COMPLETION;
    }
    caps
}

pub(crate) fn insert_text_with_ack(inner: &Inner, text: &str, ticket: u64, ack_hwnd: u64) -> u8 {
    let Some(context) = inner.focused_context() else {
        return STATUS_NOT_FOCUSED;
    };
    if ack_hwnd == 0 {
        return STATUS_INVALID_REQUEST;
    }
    let edit = InsertTextEdit {
        context: context.clone(),
        text: text.encode_utf16().collect(),
        ticket,
        ack_hwnd,
        result: Rc::new(Cell::new(None)),
    };
    let result = Rc::clone(&edit.result);
    let iface: ITfEditSession = edit.into();
    match unsafe {
        context.RequestEditSession(
            inner.commit_client_id(),
            &iface,
            TF_ES_ASYNCDONTCARE | TF_ES_READWRITE,
        )
    } {
        Ok(hr) if hr.is_ok() => match result.get() {
            Some(true) => STATUS_APPLIED,
            Some(false) => STATUS_REJECTED,
            None => STATUS_PENDING,
        },
        Ok(hr) => {
            log_line(&inner.paths, &format!("port edit session failed hr={hr:?}"));
            STATUS_REJECTED
        }
        Err(error) => {
            log_line(
                &inner.paths,
                &format!("port RequestEditSession failed: {error}"),
            );
            STATUS_REJECTED
        }
    }
}

#[windows::core::implement(ITfEditSession)]
struct InsertTextEdit {
    context: ITfContext,
    text: Vec<u16>,
    ticket: u64,
    ack_hwnd: u64,
    result: Rc<Cell<Option<bool>>>,
}

impl ITfEditSession_Impl for InsertTextEdit_Impl {
    fn DoEditSession(&self, ec: u32) -> WinResult<()> {
        if self.result.get().is_some() {
            return Ok(());
        }
        let outcome: WinResult<()> = (|| {
            if self.text.is_empty() {
                return Ok(());
            }
            let insert: ITfInsertAtSelection = self.context.cast()?;
            let range = unsafe {
                insert.InsertTextAtSelection(ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), &self.text)?
            };
            drop(range);
            Ok(())
        })();
        let ok = outcome.is_ok();
        self.result.set(Some(ok));
        let _ = send_completion(
            self.ack_hwnd as usize,
            self.ticket,
            if ok { STATUS_APPLIED } else { STATUS_REJECTED },
        );
        outcome
    }
}

pub(crate) fn foreground_matches(target_hwnd: u64, target_pid: u32) -> bool {
    if target_pid != std::process::id() {
        return false;
    }
    let foreground = unsafe { GetForegroundWindow() };
    foreground.0 as u64 == target_hwnd && !foreground.0.is_null()
}
