//! Stable TSF-side client of the disposable `imee-ui-host.exe` renderer.

use crate::service::{Inner, log_line};
use imee_core::render_protocol::{HostCommand, HostEvent};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::ptr;
use std::rc::Weak;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, PostMessageW,
    RegisterClassExW, SetWindowLongPtrW, WINDOW_EX_STYLE, WM_APP, WM_NCDESTROY, WNDCLASSEXW,
    WS_OVERLAPPED,
};
use windows::core::w;

const WM_HOST_EVENT: u32 = WM_APP + 310;
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct UiHost {
    child: Child,
    stdin: ChildStdin,
    receiver: HWND,
}

unsafe extern "system" fn receiver_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_HOST_EVENT {
            let event = Box::from_raw(lparam.0 as *mut HostEvent);
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Weak<RefCell<Inner>>;
            if !raw.is_null() {
                if let Some(rc) = (&*raw).upgrade() {
                    if let Ok(mut inner) = rc.try_borrow_mut() {
                        inner.on_host_event(*event);
                    }
                }
            }
            return LRESULT(0);
        }
        if msg == WM_NCDESTROY {
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Weak<RefCell<Inner>>;
            if !raw.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(raw));
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

fn host_executable() -> Option<std::path::PathBuf> {
    if let Some(explicit) = std::env::var_os("IMEE_UI_HOST_EXE") {
        let p = std::path::PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    let dir = crate::service::module_dir()?;
    for name in ["imee-ui-host.exe", "imee-ui-host"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

impl UiHost {
    pub fn spawn(weak: Weak<RefCell<Inner>>, paths: &imee_core::config::AppPaths) -> Option<Self> {
        let exe = match host_executable() {
            Some(p) => p,
            None => {
                log_line(paths, "ui host not found; using legacy in-process renderer");
                return None;
            }
        };
        let hinst = HINSTANCE(unsafe { GetModuleHandleW(None).ok()?.0 });
        let class = w!("ImeeRenderReceiver.v1");
        let mut wc = WNDCLASSEXW::default();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(receiver_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class;
        unsafe {
            RegisterClassExW(&wc);
        }
        let receiver = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Imee Host Events"),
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
        .ok()?;
        let raw = Box::into_raw(Box::new(weak));
        unsafe {
            SetWindowLongPtrW(receiver, GWLP_USERDATA, raw as isize);
        }
        let mut child = match Command::new(&exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                log_line(paths, &format!("ui host spawn failed: {e}"));
                unsafe {
                    let _ = DestroyWindow(receiver);
                }
                return None;
            }
        };
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let receiver_addr = receiver.0 as usize;
        let log_paths = paths.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<HostEvent>(&line) {
                    Ok(event) => unsafe {
                        let ptr = Box::into_raw(Box::new(event));
                        if PostMessageW(
                            HWND(receiver_addr as *mut _),
                            WM_HOST_EVENT,
                            WPARAM(0),
                            LPARAM(ptr as isize),
                        )
                        .is_err()
                        {
                            drop(Box::from_raw(ptr));
                            break;
                        }
                    },
                    Err(e) => log_line(&log_paths, &format!("ui host event rejected: {e}")),
                }
            }
        });
        log_line(paths, &format!("ui host started pid={}", child.id()));
        Some(Self {
            child,
            stdin,
            receiver,
        })
    }

    pub fn send(&mut self, command: &HostCommand) -> bool {
        let Ok(mut line) = serde_json::to_string(command) else {
            return false;
        };
        line.push('\n');
        let ok = self.stdin.write_all(line.as_bytes()).is_ok() && self.stdin.flush().is_ok();
        ok
    }

    pub fn receiver_addr(&self) -> usize {
        self.receiver.0 as usize
    }
}

impl Drop for UiHost {
    fn drop(&mut self) {
        let _ = self.send(&HostCommand::Shutdown);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
