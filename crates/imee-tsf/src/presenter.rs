//! Minimal TSF-owned presenter for immersive/AppContainer hosts.
//!
//! Some Windows shell surfaces (Start menu/SearchHost) run in a higher DWM
//! composition band than ordinary desktop windows. A desktop-owned topmost
//! window cannot cover them, but an owned popup created inside the host
//! process inherits the host's band. This module is deliberately only a
//! window/bitmap/presenter primitive: layout, theme, fonts, anchor policy and
//! hit testing stay in `imee-ui-host.exe`. The renderer sends ready-to-blit
//! pixels through [`imee_core::shared_frame`] and resolves pointer clicks.

use crate::service::Inner;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::rc::{Rc, Weak};
use std::sync::Once;
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateRectRgn, CreateRoundRectRgn,
    DIB_RGB_COLORS, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY, SetWindowRgn, StretchDIBits,
    UpdateWindow,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TokenIsAppContainer};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::TextServices::{ITfThreadMgr, ITfThreadMgrEx};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, GA_ROOT, GWLP_USERDATA,
    GetAncestor, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, HTCLIENT,
    HWND_TOPMOST, IDC_ARROW, IsWindow, LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT,
    WM_RBUTTONUP, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Interface, w};

const PRESENTER_CLASS: windows::core::PCWSTR = w!("ImeeHostPresenter.v1");

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub radius: i32,
    pub pixels: Vec<u8>,
}

#[derive(Default)]
struct Surface {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}

struct WindowData {
    inner: Weak<RefCell<Inner>>,
    surface: Rc<RefCell<Surface>>,
}

static REGISTER_CLASS: Once = Once::new();

fn register_presenter_class() -> Option<HINSTANCE> {
    let hmodule = unsafe { GetModuleHandleW(None).ok()? };
    let hinst = HINSTANCE(hmodule.0);
    REGISTER_CLASS.call_once(|| unsafe {
        let mut wc = WNDCLASSEXW::default();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = Some(presenter_proc);
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        wc.lpszClassName = PRESENTER_CLASS;
        RegisterClassExW(&wc);
    });
    Some(hinst)
}

fn same_process_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() || !unsafe { IsWindow(hwnd).as_bool() } {
        return false;
    }
    let mut pid = 0u32;
    let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    tid != 0 && pid == unsafe { GetCurrentProcessId() }
}

/// Resolve the host's top-level owner window. TSF documentation requires
/// `ITfContextView::GetWnd`, with `GetFocus` as the fallback; we also keep a
/// same-process foreground window fallback for windowless contexts.
pub(crate) fn resolve_host_owner(view_wnd: Option<HWND>) -> Option<HWND> {
    let mut candidate = view_wnd.unwrap_or_default();
    if !same_process_window(candidate) {
        candidate = unsafe { GetFocus() };
    }
    if !same_process_window(candidate) {
        let foreground = unsafe { GetForegroundWindow() };
        if same_process_window(foreground) {
            candidate = foreground;
        } else {
            return None;
        }
    }
    let root = unsafe { GetAncestor(candidate, GA_ROOT) };
    if !root.0.is_null() && same_process_window(root) {
        Some(root)
    } else {
        Some(candidate)
    }
}

pub(crate) fn process_is_app_container() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut is_app_container = 0u32;
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenIsAppContainer,
            Some(&mut is_app_container as *mut _ as *mut c_void),
            size_of::<u32>() as u32,
            &mut returned,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && is_app_container != 0
    }
}

pub(crate) fn active_flags(thread_mgr: &ITfThreadMgr) -> u32 {
    thread_mgr
        .cast::<ITfThreadMgrEx>()
        .ok()
        .and_then(|mgr| unsafe { mgr.GetActiveFlags().ok() })
        .unwrap_or(0)
}

unsafe fn window_data(hwnd: HWND) -> *mut WindowData {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowData }
}

#[cfg(target_pointer_width = "64")]
unsafe fn set_window_data(hwnd: HWND, raw: isize) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw) };
}

#[cfg(target_pointer_width = "32")]
unsafe fn set_window_data(hwnd: HWND, raw: isize) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as i32) };
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let data = window_data(hwnd);
        if data.is_null() {
            return;
        }
        let Ok(surface) = (*data).surface.try_borrow() else {
            return;
        };
        if surface.width <= 0 || surface.height <= 0 || surface.pixels.is_empty() {
            return;
        }
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = surface.width;
        bmi.bmiHeader.biHeight = -surface.height;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let _ = StretchDIBits(
            hdc,
            0,
            0,
            surface.width,
            surface.height,
            0,
            0,
            surface.width,
            surface.height,
            Some(surface.pixels.as_ptr() as *const c_void),
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe fn forward_pointer(hwnd: HWND, lparam: LPARAM, right: bool) {
    unsafe {
        let data = window_data(hwnd);
        if data.is_null() {
            return;
        }
        let Some(inner) = (*data).inner.upgrade() else {
            return;
        };
        let x = (lparam.0 & 0xffff) as i16 as i32;
        let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
        if let Ok(mut inner) = inner.try_borrow_mut() {
            inner.forward_presenter_pointer(x, y, right);
        }
    }
}

unsafe extern "system" fn presenter_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_NCHITTEST => LRESULT(HTCLIENT as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                paint(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                forward_pointer(hwnd, lparam, false);
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                forward_pointer(hwnd, lparam, true);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let data = window_data(hwnd);
                if !data.is_null() {
                    set_window_data(hwnd, 0);
                    drop(Box::from_raw(data));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub(crate) struct Presenter {
    hwnd: HWND,
    owner: HWND,
    surface: Rc<RefCell<Surface>>,
}

impl Presenter {
    pub(crate) fn new() -> Self {
        Self {
            hwnd: HWND(ptr::null_mut()),
            owner: HWND(ptr::null_mut()),
            surface: Rc::new(RefCell::new(Surface::default())),
        }
    }

    pub(crate) fn show(
        &mut self,
        owner: HWND,
        frame: Frame,
        inner: &Weak<RefCell<Inner>>,
    ) -> bool {
        if !same_process_window(owner) {
            return false;
        }
        let Frame {
            x,
            y,
            width,
            height,
            radius,
            pixels,
        } = frame;
        if width <= 0
            || height <= 0
            || pixels.len() != width as usize * height as usize * 4
        {
            return false;
        }
        let alive = !self.hwnd.0.is_null() && unsafe { IsWindow(self.hwnd).as_bool() };
        if !alive || self.owner != owner {
            self.destroy_window();
            let Some(hinst) = register_presenter_class() else {
                return false;
            };
            let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let hwnd = match unsafe {
                CreateWindowExW(
                    ex,
                    PRESENTER_CLASS,
                    w!("Imee Candidates"),
                    WS_POPUP,
                    x,
                    y,
                    width,
                    height,
                    owner,
                    None,
                    hinst,
                    None,
                )
            } {
                Ok(hwnd) => hwnd,
                Err(_) => return false,
            };
            let data = Box::into_raw(Box::new(WindowData {
                inner: inner.clone(),
                surface: Rc::clone(&self.surface),
            }));
            unsafe {
                set_window_data(hwnd, data as isize);
            }
            self.hwnd = hwnd;
            self.owner = owner;
        }
        {
            let mut surface = self.surface.borrow_mut();
            surface.width = width;
            surface.height = height;
            surface.pixels = pixels;
        }
        let radius = radius.max(0);
        unsafe {
            let region = if radius > 0 {
                CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2)
            } else {
                CreateRectRgn(0, 0, width + 1, height + 1)
            };
            if !region.0.is_null() {
                let _ = SetWindowRgn(self.hwnd, region, true);
            }
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(self.hwnd, None, false);
            let _ = UpdateWindow(self.hwnd);
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }

    pub(crate) fn hide(&mut self) {
        if !self.hwnd.0.is_null() && unsafe { IsWindow(self.hwnd).as_bool() } {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    fn destroy_window(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
        self.hwnd = HWND(ptr::null_mut());
        self.owner = HWND(ptr::null_mut());
    }

    pub(crate) fn destroy(&mut self) {
        self.destroy_window();
        let mut surface = self.surface.borrow_mut();
        surface.width = 0;
        surface.height = 0;
        surface.pixels.clear();
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.destroy_window();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::WS_OVERLAPPED;

    #[test]
    fn presenter_creates_paints_and_hides_owned_window() {
        unsafe {
            let owner = CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Imee presenter test owner"),
                WS_OVERLAPPED,
                0,
                0,
                120,
                80,
                None,
                None,
                None,
                None,
            )
            .expect("owner window creates");
            let mut presenter = Presenter::new();
            let weak = Weak::<RefCell<Inner>>::new();
            let shown = presenter.show(
                owner,
                Frame {
                    x: 0,
                    y: 0,
                    width: 4,
                    height: 3,
                    radius: 2,
                    pixels: vec![0x80; 4 * 3 * 4],
                },
                &weak,
            );
            assert!(shown);
            assert!(!presenter.hwnd.0.is_null());
            assert!(IsWindow(presenter.hwnd).as_bool());
            assert_eq!(presenter.owner, owner);
            presenter.hide();
            assert!(!windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(presenter.hwnd).as_bool());
            presenter.destroy();
            assert!(presenter.hwnd.0.is_null());
            let _ = DestroyWindow(owner);
        }
    }
}
