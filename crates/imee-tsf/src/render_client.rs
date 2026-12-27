//! Stable TSF-side client of the disposable `imee-ui-host.exe` renderer.

use crate::presenter::Frame;
use crate::service::{Inner, log_line};
use imee_core::ipc::{PipeEndpoint, connect_pipe};
use imee_core::render_protocol::{HostCommand, HostEvent};
use imee_core::shared_frame::FrameReader;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::ptr;
use std::rc::Weak;
use std::time::Duration;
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

enum HostLink {
    /// Desktop fallback: one disposable child per TSF instance, connected over
    /// inherited stdin/stdout pipes.
    Child { child: Child, stdin: ChildStdin },
    /// Normal path, including restricted AppContainer/modern hosts: a
    /// desktop-owned broker already has desktop launch rights and multiplexes
    /// isolated renderer children over a per-home named pipe.
    Broker { endpoint: PipeEndpoint },
}

pub struct UiHost {
    link: HostLink,
    receiver: HWND,
}

enum ReceiverEvent {
    Host(HostEvent),
    PresenterFrame(Frame),
}

unsafe extern "system" fn receiver_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_HOST_EVENT {
            let event = Box::from_raw(lparam.0 as *mut ReceiverEvent);
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Weak<RefCell<Inner>>;
            if !raw.is_null() {
                if let Some(rc) = (&*raw).upgrade() {
                    if let Ok(mut inner) = rc.try_borrow_mut() {
                        match *event {
                            ReceiverEvent::Host(event) => inner.on_host_event(event),
                            ReceiverEvent::PresenterFrame(frame) => {
                                inner.on_presenter_frame(frame)
                            }
                        }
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
    crate::service::locate_bundled_binary(&["imee-ui-host.exe", "imee-ui-host"])
}

/// Transfer ownership of one event to the receiver window. The window proc
/// reclaims it on WM_HOST_EVENT; on a failed post this thread reclaims it.
fn post_receiver_event(receiver_addr: usize, event: ReceiverEvent) -> bool {
    if receiver_addr == 0 {
        // Display-only session: no event window could be created in this
        // host. Keep draining the event pipe so the renderer never blocks.
        drop(event);
        return true;
    }
    let ptr = Box::into_raw(Box::new(event));
    unsafe {
        if PostMessageW(
            HWND(receiver_addr as *mut _),
            WM_HOST_EVENT,
            WPARAM(0),
            LPARAM(ptr as isize),
        )
        .is_err()
        {
            drop(Box::from_raw(ptr));
            return false;
        }
    }
    true
}

/// Post an internally generated event to this TIP's receiver window. Used by
/// the asynchronous caret probe so TSF callbacks never re-enter `Inner`.
pub(crate) fn post_host_event(receiver_addr: usize, event: HostEvent) -> bool {
    post_receiver_event(receiver_addr, ReceiverEvent::Host(event))
}

struct EventChannel {
    receiver_addr: usize,
    paths: imee_core::config::AppPaths,
    frame_reader: Option<FrameReader>,
    frame_error_logged: bool,
}

impl EventChannel {
    fn new(receiver: HWND, paths: &imee_core::config::AppPaths) -> Self {
        Self {
            receiver_addr: receiver.0 as usize,
            paths: paths.clone(),
            frame_reader: None,
            frame_error_logged: false,
        }
    }

    fn frame_reader_for(&mut self, mapping: &str) -> Option<&mut FrameReader> {
        if self
            .frame_reader
            .as_ref()
            .is_some_and(|reader| reader.name() == mapping)
        {
            return self.frame_reader.as_mut();
        }
        match FrameReader::open(mapping) {
            Ok(reader) => {
                self.frame_reader = Some(reader);
                self.frame_error_logged = false;
                self.frame_reader.as_mut()
            }
            Err(error) => {
                if !self.frame_error_logged {
                    log_line(
                        &self.paths,
                        &format!("presenter shared frame open failed: {error}"),
                    );
                    self.frame_error_logged = true;
                }
                None
            }
        }
    }

    fn deliver(&mut self, event: HostEvent) -> bool {
        match event {
            HostEvent::PresenterFrame {
                mapping,
                slot,
                seq,
                x,
                y,
                width,
                height,
                radius,
            } => {
                if width <= 0 || height <= 0 {
                    return true;
                }
                let receiver_addr = self.receiver_addr;
                let Some(reader) = self.frame_reader_for(&mapping) else {
                    return true;
                };
                let Some(pixels) =
                    reader.read(slot, seq, width as u32, height as u32)
                else {
                    // Another keypress overwrote this slot before the copy.
                    // A newer frame event is already queued behind it.
                    return true;
                };
                post_receiver_event(
                    receiver_addr,
                    ReceiverEvent::PresenterFrame(Frame {
                        width,
                        height,
                        x,
                        y,
                        radius,
                        pixels,
                    }),
                )
            }
            event => post_receiver_event(self.receiver_addr, ReceiverEvent::Host(event)),
        }
    }
}

impl UiHost {
    pub fn spawn(weak: Weak<RefCell<Inner>>, paths: &imee_core::config::AppPaths) -> Option<Self> {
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
        let receiver = match unsafe {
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
        } {
            Ok(hwnd) => hwnd,
            Err(error) => {
                log_line(
                    paths,
                    &format!(
                        "ui host event receiver unavailable: {error}; rendering display-only through the broker"
                    ),
                );
                HWND(ptr::null_mut())
            }
        };
        if !receiver.0.is_null() {
            let raw = Box::into_raw(Box::new(weak));
            set_receiver_user_data(receiver, raw as isize);
        }

        // Prefer the desktop broker. A modern packaged TSF host may be able to
        // reach this named pipe while being unable to CreateProcess a desktop
        // renderer itself. If no broker is running, ask the host executable to
        // start one (works from ordinary desktop hosts), then retry.
        let pipe_name = paths.render_pipe_name();
        let mut broker = connect_pipe(&pipe_name, Duration::ZERO).ok();
        if broker.is_none() {
            // AppContainer TSF hosts usually cannot read HKLM\Software\Imee to
            // resolve the installation directory, so host_executable() may be
            // unknown here. Only resolve it when the already-running desktop
            // broker is actually absent and this process has to start one.
            if let Some(exe) = host_executable() {
                let _ = Command::new(&exe)
                    .arg("--broker")
                    .arg("--home")
                    .arg(&paths.home)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW | 0x00000008) // DETACHED_PROCESS
                    .spawn();
                broker = connect_pipe(&pipe_name, Duration::from_millis(1800)).ok();
            }
        }
        if let Some(mut commands) = broker {
            let Ok(event_pipe) = commands.recv::<String>() else {
                unsafe {
                    let _ = DestroyWindow(receiver);
                }
                return None;
            };
            let Ok(mut events) = connect_pipe(&event_pipe, Duration::from_secs(2)) else {
                unsafe {
                    let _ = DestroyWindow(receiver);
                }
                return None;
            };
            let mut channel = EventChannel::new(receiver, paths);
            std::thread::spawn(move || {
                loop {
                    match events.recv::<HostEvent>() {
                        Ok(event) => {
                            if !channel.deliver(event) {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                log_line(&channel.paths, "renderer broker session closed");
            });
            log_line(paths, "ui host connected via desktop renderer broker");
            return Some(Self {
                link: HostLink::Broker { endpoint: commands },
                receiver,
            });
        }

        // Compatibility fallback for development builds and desktops without
        // the resident broker. Restricted hosts normally never reach here.
        let Some(exe) = host_executable() else {
            log_line(
                paths,
                "ui host executable not found and renderer broker unavailable",
            );
            unsafe {
                let _ = DestroyWindow(receiver);
            }
            return None;
        };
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
        let mut channel = EventChannel::new(receiver, paths);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<HostEvent>(&line) {
                    Ok(event) => {
                        if !channel.deliver(event) {
                            break;
                        }
                    }
                    Err(e) => log_line(&channel.paths, &format!("ui host event rejected: {e}")),
                }
            }
        });
        log_line(paths, &format!("ui host started pid={}", child.id()));
        Some(Self {
            link: HostLink::Child { child, stdin },
            receiver,
        })
    }

    pub fn send(&mut self, command: &HostCommand) -> bool {
        match &mut self.link {
            HostLink::Child { stdin, .. } => {
                let Ok(mut line) = serde_json::to_string(command) else {
                    return false;
                };
                line.push('\n');
                stdin.write_all(line.as_bytes()).is_ok() && stdin.flush().is_ok()
            }
            HostLink::Broker { endpoint } => endpoint.send(command).is_ok(),
        }
    }

    pub fn receiver_addr(&self) -> usize {
        self.receiver.0 as usize
    }
}

#[cfg(target_pointer_width = "64")]
fn set_receiver_user_data(hwnd: HWND, raw: isize) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw) };
}

#[cfg(target_pointer_width = "32")]
fn set_receiver_user_data(hwnd: HWND, raw: isize) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as i32) };
}

impl Drop for UiHost {
    fn drop(&mut self) {
        let _ = self.send(&HostCommand::Shutdown);
        if let HostLink::Child { child, .. } = &mut self.link {
            let _ = child.kill();
            let _ = child.wait();
        }
        // This receiver is a top-level window owned by the disposable host
        // generation. Earlier builds leaked it, which would let a broadcast
        // final voice text be delivered more than once in the same app.
        if !self.receiver.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.receiver);
            }
        }
    }
}
