//! Native GDI candidate window and YAML-generated status menu.
//! Both are non-activating topmost tool windows painted by the TSF UI thread.

use crate::UiState;
use imee_core::protocol::EngineSnapshot;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetDC, GetStockObject, GetTextExtentPoint32W, HDC, HFONT, HGDIOBJ, InvalidateRect, NULL_PEN,
    PAINTSTRUCT, ReleaseDC, RoundRect, SRCCOPY, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, HMENU, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MA_NOACTIVATE,
    RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WNDCLASSEXW, WNDPROC, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: COLORREF,
    pub surface: COLORREF,
    pub highlight: COLORREF,
    pub accent: COLORREF,
    pub on_accent: COLORREF,
    pub text: COLORREF,
    pub secondary: COLORREF,
    pub muted: COLORREF,
    pub border: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn palette(name: &str) -> Palette {
    match name {
        "midnight" => Palette {
            bg: rgb(24, 27, 35),
            surface: rgb(37, 43, 56),
            highlight: rgb(46, 54, 72),
            accent: rgb(242, 181, 92),
            on_accent: rgb(28, 26, 22),
            text: rgb(245, 242, 233),
            secondary: rgb(170, 180, 195),
            muted: rgb(116, 127, 146),
            border: rgb(54, 62, 78),
        },
        "jade" => Palette {
            bg: rgb(243, 249, 246),
            surface: rgb(225, 239, 232),
            highlight: rgb(212, 235, 223),
            accent: rgb(24, 128, 99),
            on_accent: rgb(250, 255, 252),
            text: rgb(24, 50, 43),
            secondary: rgb(84, 117, 106),
            muted: rgb(128, 154, 144),
            border: rgb(201, 222, 213),
        },
        _ => Palette {
            bg: rgb(250, 247, 241),
            surface: rgb(239, 232, 221),
            highlight: rgb(235, 225, 210),
            accent: rgb(165, 82, 45),
            on_accent: rgb(255, 252, 245),
            text: rgb(45, 38, 33),
            secondary: rgb(121, 108, 97),
            muted: rgb(154, 143, 133),
            border: rgb(222, 211, 196),
        },
    }
}

#[derive(Clone, Default)]
pub struct CandidateLayout {
    pub width: i32,
    pub height: i32,
    pub header_h: i32,
    pub rows: Vec<Vec<RECT>>,
}

impl CandidateLayout {
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        for (r, row) in self.rows.iter().enumerate() {
            for (c, rect) in row.iter().enumerate() {
                if x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom {
                    // Rows always contain consecutive candidates of one page.
                    let mut index = c;
                    for prev in &self.rows[..r] {
                        index += prev.len();
                    }
                    return Some(index);
                }
            }
        }
        None
    }
}

#[derive(Clone)]
pub struct ChipHit {
    pub rect: RECT,
    pub index: usize, // schema index or switch index
    pub state: usize,
    pub is_schema: bool,
    pub is_active: bool,
}

#[derive(Clone, Default)]
pub struct MenuLayout {
    pub width: i32,
    pub height: i32,
    pub schema_rows: Vec<(RECT, usize)>,
    pub switch_rows: Vec<(RECT, usize)>,
    pub chips: Vec<ChipHit>,
    pub title_y: i32,
    pub subtitle_y: i32,
    pub section_schema_y: i32,
    pub rows_start_y: i32,
    pub section_switch_y: i32,
    pub footer_y: i32,
}

impl MenuLayout {
    pub fn hit(&self, x: i32, y: i32) -> Option<MenuHit> {
        for chip in &self.chips {
            if x >= chip.rect.left
                && x < chip.rect.right
                && y >= chip.rect.top
                && y < chip.rect.bottom
            {
                return Some(if chip.is_schema {
                    MenuHit::Schema { index: chip.index }
                } else if chip.is_active {
                    MenuHit::ActiveSwitch { index: chip.index }
                } else {
                    MenuHit::SetSwitch {
                        index: chip.index,
                        state: chip.state,
                    }
                });
            }
        }
        for (rect, idx) in &self.switch_rows {
            if x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom {
                return Some(MenuHit::SwitchRow { index: *idx });
            }
        }
        for (rect, idx) in &self.schema_rows {
            if x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom {
                return Some(MenuHit::Schema { index: *idx });
            }
        }
        None
    }
}

pub enum MenuHit {
    Schema { index: usize },
    SwitchRow { index: usize },
    ActiveSwitch { index: usize },
    SetSwitch { index: usize, state: usize },
}

struct Fonts {
    candidate: HFONT,
    symbol: HFONT,
    emoji: HFONT,
    preedit: HFONT,
    label: HFONT,
    comment: HFONT,
    badge: HFONT,
    title: HFONT,
    strong: HFONT,
    row: HFONT,
    tiny: HFONT,
}

impl Fonts {
    unsafe fn new(_dc: HDC, s: f32, chosen_family: Option<&str>) -> Self {
        let px = |v: f32| -((v * s).round().max(8.0) as i32);
        let yahei = w!("Microsoft YaHei UI");
        let seg = w!("Segoe UI");
        let symbol_face = w!("Segoe UI Symbol");
        let emoji_face = w!("Segoe UI Emoji");
        let chosen_utf16: Vec<u16> = chosen_family
            .filter(|f| !f.trim().is_empty())
            .map(|f| f.encode_utf16().chain(std::iter::once(0)).collect())
            .unwrap_or_default();
        let chosen = if chosen_utf16.is_empty() {
            yahei
        } else {
            PCWSTR(chosen_utf16.as_ptr())
        };
        let make = |height: i32, weight: i32, face: PCWSTR| unsafe {
            CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face)
        };
        Self {
            candidate: make(px(22.0), 600, chosen),
            symbol: make(px(22.0), 600, symbol_face),
            emoji: make(px(22.0), 500, emoji_face),
            preedit: make(px(16.0), 600, chosen),
            label: make(px(12.0), 700, seg),
            comment: make(px(12.5), 400, chosen),
            badge: make(px(11.5), 600, chosen),
            title: make(px(20.0), 700, chosen),
            strong: make(px(14.5), 700, chosen),
            row: make(px(14.0), 500, chosen),
            tiny: make(px(11.0), 500, seg),
        }
    }

    unsafe fn delete(&self) {
        for f in [
            self.candidate,
            self.symbol,
            self.emoji,
            self.preedit,
            self.label,
            self.comment,
            self.badge,
            self.title,
            self.strong,
            self.row,
            self.tiny,
        ] {
            if !f.0.is_null() {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(f.0));
                };
            }
        }
    }
}

unsafe fn measure(dc: HDC, font: HFONT, text: &str) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0));
        let mut size = windows::Win32::Foundation::SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        SelectObject(dc, old);
        size.cx
    }
}

unsafe fn draw_text(
    dc: HDC,
    font: HFONT,
    color: COLORREF,
    mut rect: RECT,
    text: &str,
    format: u32,
) {
    if text.is_empty() {
        return;
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, color);
        let flags = windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(format);
        DrawTextW(dc, &mut wide, &mut rect, flags);
        SelectObject(dc, old);
    }
}

const F_SINGLE: u32 = 0x20; // DT_SINGLELINE
const F_LEFT: u32 = 0x0;
const F_VCENTER: u32 = 0x4;
const F_NOPREFIX: u32 = 0x800;
const F_END_ELLIPSIS: u32 = 0x8000;
const F_CENTER: u32 = 0x1;
const F_RIGHT: u32 = 0x2;

unsafe fn fill_round(dc: HDC, rect: RECT, radius: i32, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(dc, HGDIOBJ(brush.0));
        let null_pen = GetStockObject(NULL_PEN);
        let old_pen = SelectObject(dc, null_pen);
        let _ = RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius * 2,
            radius * 2,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

unsafe fn fill_solid(dc: HDC, rect: RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &rect, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn display_label(label: &str, index: usize) -> String {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        format!("{}.", index + 1)
    } else if trimmed.chars().all(|c| c.is_ascii_digit()) {
        format!("{trimmed}.")
    } else {
        trimmed.to_string()
    }
}

fn clean_comment(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

/// Rime/Wanxiang can return symbol-only candidates such as ⇧ (expand more).
/// YaHei lacks several of these glyphs, so draw them with Segoe UI Symbol.
fn is_symbol_text(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        (0x2300..=0x23FF).contains(&u)
            || (0x25A0..=0x27BF).contains(&u)
            || (0x2B00..=0x2BFF).contains(&u)
    })
}

/// Segoe UI Symbol/YaHei/GDI fallback draw keycap sequences as `3□`; Segoe UI
/// Emoji's GDI outlines shape digit + FE0F + U+20E3 correctly (monochrome).
fn is_emoji_text(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        u == 0x20E3
            || u == 0xFE0F
            || (0x1F000..=0x1FAFF).contains(&u)
            || (0x2600..=0x27BF).contains(&u)
    })
}

fn candidate_font(fonts: &Fonts, text: &str) -> HFONT {
    if is_emoji_text(text) {
        fonts.emoji
    } else if is_symbol_text(text) {
        fonts.symbol
    } else {
        fonts.candidate
    }
}

const CAND_CLASS: PCWSTR = w!("ImeeCandidateWindow");
const MENU_CLASS: PCWSTR = w!("ImeeMenuWindow");

unsafe fn register(class_name: PCWSTR, proc_: WNDPROC) -> HINSTANCE {
    unsafe {
        let hmodule = GetModuleHandleW(None).unwrap_or_default();
        let hinst = HINSTANCE(hmodule.0);
        let mut wc = WNDCLASSEXW::default();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = proc_;
        wc.hInstance = hinst;
        wc.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        wc.lpszClassName = class_name;
        if RegisterClassExW(&wc) == 0 {
            // Already registered in this process: fine. Other errors surface at CreateWindowEx.
        }
        hinst
    }
}

fn store_weak(hwnd: HWND, weak: &Weak<RefCell<UiState>>) -> *mut c_void {
    let boxed = Box::new(weak.clone());
    let raw = Box::into_raw(boxed) as isize;
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw) };
    raw as *mut c_void
}

unsafe fn take_weak(hwnd: HWND) -> Option<Rc<RefCell<UiState>>> {
    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Weak<RefCell<UiState>>;
    if raw.is_null() {
        return None;
    }
    unsafe { (*raw).upgrade() }
}

fn create_popup(
    class: PCWSTR,
    title: PCWSTR,
    w: i32,
    h: i32,
    proc_: WNDPROC,
    weak: &Weak<RefCell<UiState>>,
) -> Option<HWND> {
    unsafe {
        let hinst = register(class, proc_);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex,
            class,
            title,
            WS_POPUP,
            0,
            0,
            w,
            h,
            HWND(ptr::null_mut()),
            HMENU(ptr::null_mut()),
            hinst,
            None,
        )
        .ok()?;
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
        store_weak(hwnd, weak);
        // Soft rounded clipping complements DWM corners and covers older systems.
        if let Ok(rgn) = Ok::<_, ()>(CreateRoundRectRgn(0, 0, w + 1, h + 1, 22, 22)) {
            if !rgn.0.is_null() {
                let _ = SetWindowRgn(hwnd, rgn, true);
            }
        }
        Some(hwnd)
    }
}

unsafe extern "system" fn candidate_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                paint(hwnd, false);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let raw = lparam.0;
                let x = (raw & 0xffff) as i16 as i32;
                let y = ((raw >> 16) & 0xffff) as i16 as i32;
                if let Some(rc) = take_weak(hwnd) {
                    if let Ok(inner) = rc.try_borrow_mut() {
                        if let Some(index) = inner.candidate_layout.hit(x, y) {
                            inner.emit(imee_core::render_protocol::HostEvent::CandidateClick {
                                index,
                            });
                        }
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                if let Some(rc) = take_weak(hwnd) {
                    if let Ok(inner) = rc.try_borrow() {
                        inner.emit(imee_core::render_protocol::HostEvent::CandidateContext);
                    }
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Weak<RefCell<UiState>>;
                if !raw.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(raw));
                }
                if let Some(rc) = take_weak(hwnd) {
                    /* upgrade fails after userdata cleared */
                    drop(rc);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                paint(hwnd, true);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let raw = lparam.0;
                let x = (raw & 0xffff) as i16 as i32;
                let y = ((raw >> 16) & 0xffff) as i16 as i32;
                if let Some(rc) = take_weak(hwnd) {
                    if let Ok(inner) = rc.try_borrow_mut() {
                        if let Some(hit) = inner.menu_layout.hit(x, y) {
                            let hit = match hit {
                                MenuHit::Schema { index } => {
                                    imee_core::render_protocol::MenuHitMsg::Schema { index }
                                }
                                MenuHit::SwitchRow { index } => {
                                    imee_core::render_protocol::MenuHitMsg::SwitchRow { index }
                                }
                                MenuHit::ActiveSwitch { index } => {
                                    imee_core::render_protocol::MenuHitMsg::ActiveSwitch { index }
                                }
                                MenuHit::SetSwitch { index, state } => {
                                    imee_core::render_protocol::MenuHitMsg::SetSwitch {
                                        index,
                                        state,
                                    }
                                }
                            };
                            inner.emit(imee_core::render_protocol::HostEvent::MenuClick { hit });
                        }
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                if let Some(rc) = take_weak(hwnd) {
                    if let Ok(inner) = rc.try_borrow() {
                        inner.emit(imee_core::render_protocol::HostEvent::MenuClose);
                    }
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Weak<RefCell<UiState>>;
                if !raw.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(raw));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

unsafe fn paint(hwnd: HWND, is_menu: bool) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        let Some(full) = take_weak(hwnd) else {
            let _ = EndPaint(hwnd, &ps);
            return;
        };
        // A synchronous WM_PAINT can arrive while the owning key handler still
        // holds the RefCell borrow. Leave the region invalid; the message loop
        // will deliver WM_PAINT again once the borrow is released.
        if full.try_borrow().is_err() {
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
            return;
        }
        let (bg, border) = {
            let inner = full.borrow();
            (inner.palette.bg, inner.palette.border)
        };
        fill_solid(mem, rc, border);
        fill_round(
            mem,
            RECT {
                left: 1,
                top: 1,
                right: w - 1,
                bottom: h - 1,
            },
            10,
            bg,
        );
        if is_menu {
            paint_menu(&full, mem, w, h);
        } else {
            paint_candidates(&full, mem, w, h);
        }
        let _ = BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        let _ = EndPaint(hwnd, &ps);
    }
}

/// Lay out one page of Rime candidates inside the available work-area width.
///
/// Candidate text is measured in full and allowed to grow to the monitor's
/// usable width (previously it was capped at 260 logical px, which turned long
/// Wanxiang sentence candidates into "…"). Shorter candidates wrap onto
/// additional rows around a wide sentence instead of stealing its space.
pub fn layout_candidate(inner: &UiState, dc: HDC, available_width: i32) -> CandidateLayout {
    let snap: &EngineSnapshot = &inner.snapshot;
    // One user-controlled physical-pixel scale for every application. The
    // host remains PMv2-aware so coordinates stay physical and GDI is crisp,
    // but Windows' display-DPI multiplier is deliberately not applied here:
    // the same global setting must produce the same candidate geometry under
    // Chromium/Electron and native Win32 hosts.
    let s = inner.candidate_scale.clamp(0.8, 1.6);
    unsafe {
        let fonts = Fonts::new(dc, s, inner.candidate_font.as_deref());
        let pad = (16.0 * s).round() as i32;
        let max_w = available_width.max((240.0 * s) as i32);
        let min_w = ((340.0 * s).round() as i32).min(max_w);
        let max_inner = (max_w - pad * 2).max(1);
        let cell_chrome = (26.0 * s) as i32;
        let label_gap = (5.0 * s) as i32;
        let mut layout = CandidateLayout::default();
        let schema_name = if snap.status.schema_name.is_empty() {
            "Imee".to_string()
        } else {
            snap.status.schema_name.clone()
        };
        let mode = snap
            .options
            .iter()
            .find(|o| o.name.as_deref() == Some("ascii_mode"))
            .map(|o| o.active_label.clone())
            .unwrap_or_else(|| {
                if snap.status.ascii_mode {
                    "英文".into()
                } else {
                    "中文".into()
                }
            });
        let badge_text = format!("{} · {}", schema_name, mode);
        let badge_w = measure(dc, fonts.badge, &badge_text) + (24.0 * s) as i32;
        let preedit = snap
            .composition
            .as_ref()
            .map(|c| c.preedit.clone())
            .unwrap_or_else(|| snap.input.clone());
        let preedit_w = measure(dc, fonts.preedit, &preedit) + (60.0 * s) as i32;
        let header_need = pad * 2 + preedit_w + badge_w + (16.0 * s) as i32;
        let header_h = (46.0 * s).round() as i32;
        let mut col_widths: Vec<(usize, i32)> = Vec::new();
        let mut any_comment = false;
        if let Some(menu) = &snap.menu {
            for (i, c) in menu.candidates.iter().enumerate() {
                let label = display_label(&c.label, i);
                let comment = clean_comment(&c.comment);
                if !comment.is_empty() && inner.show_comments {
                    any_comment = true;
                }
                let text_font = candidate_font(&fonts, &c.text);
                let label_w = measure(dc, fonts.label, &label);
                // All text width left after the row padding, candidate label
                // and the cell's own left/right padding.
                let natural_text_w = measure(dc, text_font, &c.text);
                let natural_comment_w = if inner.show_comments {
                    measure(dc, fonts.comment, &comment)
                } else {
                    0
                };
                let max_text_w =
                    (max_inner - cell_chrome - label_w - label_gap).max((72.0 * s) as i32);
                let text_w = natural_text_w.min(max_text_w);
                let comment_w = natural_comment_w.min(max_text_w);
                let content = label_w + label_gap + text_w.max(comment_w);
                let w = (content + cell_chrome)
                    .max((86.0 * s) as i32)
                    .min(max_inner);
                col_widths.push((i, w));
            }
        }
        // With annotations give each candidate two non-overlapping bands:
        // the main glyph sits on the upper baseline, the smaller reading/code
        // annotation below it. 64px was chosen from the 22px/12.5px font cells
        // (scaled by `s`) plus breathing room for CJK ascenders/descenders.
        let row_h = if any_comment {
            (64.0 * s).round() as i32
        } else {
            (48.0 * s).round() as i32
        };
        let gap = (2.0 * s).round() as i32;
        // Wrap whole candidates into rows that fit the available work width.
        let mut rows_w: Vec<i32> = Vec::new();
        let mut cur = 0i32;
        let mut row_count = 0usize;
        let mut assignments: Vec<(usize, i32, i32)> = vec![(0, 0, 0); col_widths.len()];
        for (pos, (_, w)) in col_widths.iter().enumerate() {
            if cur > 0 && cur + w > max_inner {
                rows_w.push(cur);
                cur = 0;
                row_count += 1;
            }
            assignments[pos] = (row_count, cur, *w);
            cur += w;
        }
        if cur > 0 {
            rows_w.push(cur);
        }
        let widest_row = pad * 2 + rows_w.iter().copied().max().unwrap_or(0);
        let width = min_w
            .max(widest_row)
            .max(header_need.min(max_w))
            .min(max_w)
            .max(min_w);
        // Keep rows left aligned inside the padded content area; choose a small inset when narrower.
        let inset = if widest_row < width {
            ((width - widest_row) / 2).max(0)
        } else {
            0
        };
        let mut rows: Vec<Vec<RECT>> = vec![Vec::new(); rows_w.len()];
        let mut y = header_h + (6.0 * s) as i32;
        for (row, row_w) in rows_w.iter().enumerate() {
            let mut x = inset + pad;
            for (pos, _) in col_widths.iter() {
                let (r, _offset, w) = assignments[*pos];
                if r != row {
                    continue;
                }
                rows[row].push(RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + row_h,
                });
                x += w;
            }
            let _ = row_w;
            y += row_h + gap;
        }
        let height = if rows.is_empty() {
            header_h + (6.0 * s) as i32
        } else {
            y - gap + (8.0 * s) as i32
        };
        layout.width = width;
        layout.height = height;
        layout.header_h = header_h;
        layout.rows = rows;
        fonts.delete();
        layout
    }
}

unsafe fn paint_candidates(full: &Rc<RefCell<UiState>>, dc: HDC, w: i32, h: i32) {
    unsafe {
        let (snap, pal, s, show_comments, fonts, layout) = {
            let inner = full.borrow();
            let s = inner.candidate_scale.clamp(0.8, 1.6);
            let fonts = Fonts::new(dc, s, inner.candidate_font.as_deref());
            (
                inner.snapshot.clone(),
                inner.palette,
                s,
                inner.show_comments,
                fonts,
                inner.candidate_layout.clone(),
            )
        };
        let pad = (16.0 * s).round() as i32;
        let accent_bar_x = pad + (2.0 * s) as i32;
        let bar = RECT {
            left: accent_bar_x,
            top: (13.0 * s) as i32,
            right: accent_bar_x + (3.0 * s).max(2.0) as i32,
            bottom: (33.0 * s) as i32,
        };
        fill_round(dc, bar, 2, pal.accent);
        let schema_name = if snap.status.schema_name.is_empty() {
            "Imee".to_string()
        } else {
            snap.status.schema_name.clone()
        };
        let mode = snap
            .options
            .iter()
            .find(|o| o.name.as_deref() == Some("ascii_mode"))
            .map(|o| o.active_label.clone())
            .unwrap_or_else(|| {
                if snap.status.ascii_mode {
                    "英文".into()
                } else {
                    "中文".into()
                }
            });
        let badge_text = format!("{} · {}", schema_name, mode);
        let badge_w = measure(dc, fonts.badge, &badge_text) + (24.0 * s) as i32;
        let badge_rect = RECT {
            left: w - pad - badge_w,
            top: (11.0 * s) as i32,
            right: w - pad,
            bottom: (35.0 * s) as i32,
        };
        fill_round(dc, badge_rect, (7.0 * s) as i32, pal.surface);
        let badge_text_rect = badge_rect;
        draw_text(
            dc,
            fonts.badge,
            pal.accent,
            badge_text_rect,
            &badge_text,
            F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
        );
        let preedit = snap
            .composition
            .as_ref()
            .map(|c| c.preedit.clone())
            .unwrap_or_else(|| snap.input.clone());
        let preedit_rect = RECT {
            left: accent_bar_x + (10.0 * s) as i32,
            top: 0,
            right: badge_rect.left - (10.0 * s) as i32,
            bottom: layout.header_h,
        };
        draw_text(
            dc,
            fonts.preedit,
            pal.text,
            preedit_rect,
            &preedit,
            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
        );
        // Divider between header and candidates.
        if !layout.rows.is_empty() {
            let line = RECT {
                left: pad,
                top: layout.header_h - 1,
                right: w - pad,
                bottom: layout.header_h,
            };
            fill_solid(dc, line, pal.border);
        }
        if let Some(menu) = &snap.menu {
            // Same condition as layout_candidate's `any_comment`.
            let comments_present = show_comments
                && menu
                    .candidates
                    .iter()
                    .any(|c| !clean_comment(&c.comment).is_empty());
            let mut idx = 0usize;
            for row in &layout.rows {
                for rect in row {
                    let Some(c) = menu.candidates.get(idx) else {
                        idx += 1;
                        continue;
                    };
                    let hi = idx == menu.highlighted;
                    if hi {
                        fill_round(dc, *rect, (10.0 * s) as i32, pal.highlight);
                    }
                    let label = display_label(&c.label, idx);
                    let lr = RECT {
                        left: rect.left + (12.0 * s) as i32,
                        top: rect.top + (8.0 * s) as i32,
                        right: rect.right,
                        bottom: rect.bottom,
                    };
                    draw_text(
                        dc,
                        fonts.label,
                        if hi { pal.accent } else { pal.secondary },
                        lr,
                        &label,
                        F_SINGLE | F_LEFT | F_NOPREFIX,
                    );
                    let label_w = measure(dc, fonts.label, &label);
                    let tx = rect.left + (12.0 * s) as i32 + label_w + (5.0 * s) as i32;
                    let tr = RECT {
                        left: tx,
                        top: rect.top
                            + if comments_present {
                                (4.0 * s) as i32
                            } else {
                                (5.0 * s) as i32
                            },
                        right: rect.right - (10.0 * s) as i32,
                        // Comments use their own line beneath this band.
                        bottom: if comments_present {
                            rect.top + (39.0 * s) as i32
                        } else {
                            rect.bottom
                        },
                    };
                    let text_font = candidate_font(&fonts, &c.text);
                    draw_text(
                        dc,
                        text_font,
                        pal.text,
                        tr,
                        &c.text,
                        F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
                    );
                    if show_comments {
                        let comment = clean_comment(&c.comment);
                        if !comment.is_empty() {
                            // Keep the annotation fully below the main glyph.
                            // It is vertically centred in its own lower band
                            // rather than top-aligned over the candidate text.
                            let cr = RECT {
                                left: tx,
                                top: rect.top + (41.0 * s) as i32,
                                right: rect.right - (10.0 * s) as i32,
                                bottom: rect.top + (61.0 * s) as i32,
                            };
                            draw_text(
                                dc,
                                fonts.comment,
                                if hi { pal.accent } else { pal.secondary },
                                cr,
                                &comment,
                                F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
                            );
                        }
                    }
                    idx += 1;
                }
            }
        }
        let _ = h;
        fonts.delete();
    }
}

pub fn layout_menu(inner: &UiState, dc: HDC) -> MenuLayout {
    let Some(model) = inner.menu.clone() else {
        return MenuLayout::default();
    };
    let s = inner.candidate_scale.clamp(0.85, 1.25).min(1.05);
    unsafe {
        let fonts = Fonts::new(dc, s * 1.06, inner.candidate_font.as_deref());
        let width = (492.0 * s).round() as i32;
        let pad = (20.0 * s).round() as i32;
        let mut layout = MenuLayout {
            width,
            ..Default::default()
        };
        let mut y = (15.0 * s) as i32;
        layout.title_y = y;
        y += (31.0 * s) as i32;
        layout.subtitle_y = y;
        y += (25.0 * s) as i32;
        layout.section_schema_y = y;
        y += (21.0 * s) as i32;
        layout.rows_start_y = y;
        for (i, schema) in model.schemas.iter().enumerate() {
            let rect = RECT {
                left: pad - (6.0 * s) as i32,
                top: y,
                right: width - pad + (6.0 * s) as i32,
                bottom: y + (33.0 * s) as i32,
            };
            layout.schema_rows.push((rect, i));
            let name_w = measure(dc, fonts.strong, &schema.name);
            let id_w = measure(dc, fonts.tiny, &schema.id);
            layout.chips.push(ChipHit {
                rect: RECT {
                    left: rect.left,
                    top: rect.top,
                    right: rect.left + (18.0 * s) as i32 + name_w + id_w.max(0),
                    bottom: rect.bottom,
                },
                index: i,
                state: 0,
                is_schema: true,
                is_active: schema.active,
            });
            y += (33.0 * s) as i32;
        }
        y += (9.0 * s) as i32;
        layout.section_switch_y = y;
        y += (24.0 * s) as i32;
        let row_h = (31.0 * s).round() as i32;
        for (i, sw) in model.switches.iter().enumerate() {
            let rect = RECT {
                left: pad - (6.0 * s) as i32,
                top: y,
                right: width - pad + (6.0 * s) as i32,
                bottom: y + row_h,
            };
            layout.switch_rows.push((rect, i));
            let mut x = rect.left + (8.0 * s) as i32;
            let chunk_h = row_h - (5.0 * s) as i32;
            for (state, label) in sw.labels.iter().enumerate() {
                let active = state == sw.active;
                let font = if active { fonts.strong } else { fonts.row };
                let tw = measure(dc, font, label).max((18.0 * s) as i32);
                let cw = tw + (20.0 * s) as i32;
                let crect = RECT {
                    left: x,
                    top: y + (2.5 * s) as i32,
                    right: x + cw,
                    bottom: y + (2.5 * s) as i32 + chunk_h,
                };
                layout.chips.push(ChipHit {
                    rect: crect,
                    index: i,
                    state,
                    is_schema: false,
                    is_active: active,
                });
                x += cw + (3.0 * s) as i32;
            }
            y += row_h;
        }
        if model.switches.is_empty() {
            y += (26.0 * s) as i32;
        }
        y += (10.0 * s) as i32;
        layout.footer_y = y;
        let height = y + (37.0 * s) as i32;
        layout.height = height.max((170.0 * s) as i32);
        fonts.delete();
        layout
    }
}

unsafe fn paint_menu(full: &Rc<RefCell<UiState>>, dc: HDC, uiw: i32, _h: i32) {
    unsafe {
        let (model, layout, pal, s, selected, fonts) = {
            let inner = full.borrow();
            let s = inner.candidate_scale.clamp(0.85, 1.25).min(1.05);
            (
                inner.menu.clone(),
                inner.menu_layout.clone(),
                inner.palette,
                s,
                inner.menu_selected,
                Fonts::new(dc, s * 1.06, inner.candidate_font.as_deref()),
            )
        };
        let Some(model) = model else {
            fonts.delete();
            return;
        };
        let width = uiw.max(layout.width);
        let pad = (20.0 * s).round() as i32;
        // Brand motif: three rising accent bars, a quiet nod to the "@" in Imee's Wanxiang roots.
        for k in 0..3 {
            let bh = (8 + k * 4) as f32 * s;
            let br = RECT {
                left: pad + (k as f32 * 7.0 * s) as i32,
                top: (18.0 * s) as i32 + (16.0 * s) as i32 - bh as i32,
                right: pad + (k as f32 * 7.0 * s) as i32 + (4.0 * s) as i32,
                bottom: (34.0 * s) as i32,
            };
            fill_round(dc, br, 2, pal.accent);
        }
        let text_left = pad + (28.0 * s) as i32;
        let title_rect = RECT {
            left: text_left,
            top: layout.title_y,
            right: width - pad,
            bottom: layout.title_y + (32.0 * s) as i32,
        };
        draw_text(
            dc,
            fonts.title,
            pal.text,
            title_rect,
            &model.title,
            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
        );
        let sub = if !model.engine_ready {
            format!("Imee · {}", model.notice)
        } else {
            format!(
                "Imee · 由 Rime YAML 实时生成 · 状态自动保存 · {}",
                model.hotkey
            )
        };
        let sub_rect = RECT {
            left: text_left,
            top: layout.subtitle_y,
            right: width - pad,
            bottom: layout.subtitle_y + (20.0 * s) as i32,
        };
        draw_text(
            dc,
            fonts.tiny,
            pal.secondary,
            sub_rect,
            &sub,
            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
        );
        // Header divider.
        fill_solid(
            dc,
            RECT {
                left: pad,
                top: (layout.section_schema_y - (8.0 * s) as i32),
                right: width - pad,
                bottom: (layout.section_schema_y - (8.0 * s) as i32) + 1,
            },
            pal.border,
        );
        let sec1 = RECT {
            left: pad,
            top: layout.section_schema_y,
            right: width - pad,
            bottom: layout.section_schema_y + (19.0 * s) as i32,
        };
        draw_text(
            dc,
            fonts.tiny,
            pal.secondary,
            sec1,
            &format!("输入方案  ·  {} 个可用", model.schemas.len()),
            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX,
        );
        for (rect, idx) in &layout.schema_rows {
            let Some(schema) = model.schemas.get(*idx) else {
                continue;
            };
            let is_sel = selected == *idx;
            if is_sel {
                fill_round(dc, *rect, (8.0 * s) as i32, pal.highlight);
            }
            // Radio indicator.
            let cx = rect.left + (18.0 * s) as i32;
            let cy = (rect.top + rect.bottom) / 2;
            let ir = (5.0 * s).max(4.0) as i32;
            if schema.active {
                draw_disc(dc, cx, cy, ir + 1, pal.accent);
                draw_disc(dc, cx, cy, (ir / 2).max(1), pal.on_accent);
            } else {
                draw_disc(dc, cx, cy, ir, pal.muted);
                draw_disc(dc, cx, cy, ir - 1, pal.bg);
            }
            let nr = RECT {
                left: rect.left + (32.0 * s) as i32,
                top: rect.top,
                right: rect.right - (146.0 * s) as i32,
                bottom: rect.bottom,
            };
            draw_text(
                dc,
                fonts.strong,
                pal.text,
                nr,
                &schema.name,
                F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
            );
            let mut idr = *rect;
            idr.left = rect.right - (140.0 * s) as i32;
            idr.right = rect.right - (10.0 * s) as i32;
            draw_text(
                dc,
                fonts.tiny,
                pal.muted,
                idr,
                &schema.id,
                F_SINGLE | F_VCENTER | F_RIGHT | F_NOPREFIX | F_END_ELLIPSIS,
            );
        }
        let sec2 = RECT {
            left: pad,
            top: layout.section_switch_y,
            right: width - pad,
            bottom: layout.section_switch_y + (20.0 * s) as i32,
        };
        draw_text(
            dc,
            fonts.tiny,
            pal.secondary,
            sec2,
            &format!(
                "方案开关  ·  {} 组，来自 schema.yaml 的 switches",
                model.switches.len()
            ),
            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
        );
        if model.switches.is_empty() {
            let r = RECT {
                left: pad + (8.0 * s) as i32,
                top: layout.section_switch_y + (24.0 * s) as i32,
                right: width - pad,
                bottom: layout.section_switch_y + (48.0 * s) as i32,
            };
            draw_text(
                dc,
                fonts.row,
                pal.muted,
                r,
                "当前方案未在 YAML 中声明可显示的 switches。",
                F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX,
            );
        }
        for (rect, idx) in &layout.switch_rows {
            let Some(sw) = model.switches.get(*idx) else {
                continue;
            };
            let is_sel = selected == model.schemas.len() + *idx;
            if is_sel {
                fill_round(dc, *rect, (8.0 * s) as i32, pal.highlight);
            }
            for chip in layout
                .chips
                .iter()
                .filter(|c| !c.is_schema && c.index == *idx)
            {
                let Some(label) = sw.labels.get(chip.state) else {
                    continue;
                };
                if chip.is_active {
                    fill_round(dc, chip.rect, (8.0 * s) as i32, pal.accent);
                    let mut tr = chip.rect;
                    tr.left += (6.0 * s) as i32;
                    tr.right -= (6.0 * s) as i32;
                    draw_text(
                        dc,
                        fonts.strong,
                        pal.on_accent,
                        tr,
                        label,
                        F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
                    );
                } else {
                    let mut tr = chip.rect;
                    tr.left += (4.0 * s) as i32;
                    tr.right -= (4.0 * s) as i32;
                    draw_text(
                        dc,
                        fonts.row,
                        pal.secondary,
                        tr,
                        label,
                        F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
                    );
                }
            }
            // Native Wanxiang toggle shortcut (e.g. Ctrl+T) is highlighted on
            // the right; unbound rows keep their technical option name.
            let (hint, hint_color) = match &sw.shortcut {
                Some(shortcut) => (shortcut.clone(), pal.accent),
                None => (
                    sw.name.clone().unwrap_or_else(|| sw.options.join("|")),
                    pal.muted,
                ),
            };
            let mut ir = *rect;
            ir.left = (rect.right - (132.0 * s) as i32).max(rect.left + (240.0 * s) as i32);
            ir.right = rect.right - (8.0 * s) as i32;
            draw_text(
                dc,
                fonts.tiny,
                hint_color,
                ir,
                &hint,
                F_SINGLE | F_VCENTER | F_RIGHT | F_NOPREFIX | F_END_ELLIPSIS,
            );
        }
        fill_solid(
            dc,
            RECT {
                left: pad,
                top: layout.footer_y,
                right: width - pad,
                bottom: layout.footer_y + 1,
            },
            pal.border,
        );
        let fr = RECT {
            left: pad + (2.0 * s) as i32,
            top: layout.footer_y + (6.0 * s) as i32,
            right: (width - pad - (124.0 * s) as i32).max(pad + 100),
            bottom: layout.footer_y + (31.0 * s) as i32,
        };
        draw_text(
            dc,
            fonts.tiny,
            pal.secondary,
            fr,
            "↑↓ 选择    Enter 切换    Esc 关闭",
            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX,
        );
        let brand = RECT {
            left: width - pad - (126.0 * s) as i32,
            top: layout.footer_y + (6.0 * s) as i32,
            right: width - pad,
            bottom: layout.footer_y + (31.0 * s) as i32,
        };
        draw_text(
            dc,
            fonts.tiny,
            pal.accent,
            brand,
            "IMEE · 万象菜单",
            F_SINGLE | F_VCENTER | F_RIGHT | F_NOPREFIX,
        );
        fonts.delete();
    }
}

unsafe fn draw_disc(dc: HDC, cx: i32, cy: i32, radius: i32, color: COLORREF) {
    unsafe {
        let rect = RECT {
            left: cx - radius,
            top: cy - radius,
            right: cx + radius + 1,
            bottom: cy + radius + 1,
        };
        let brush = CreateSolidBrush(color);
        let old = SelectObject(dc, HGDIOBJ(brush.0));
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let _ = windows::Win32::Graphics::Gdi::Ellipse(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn work_area_for(point: (i32, i32), size: (i32, i32)) -> RECT {
    unsafe {
        let rc = RECT {
            left: point.0,
            top: point.1,
            right: point.0 + size.0,
            bottom: point.1 + size.1,
        };
        let mon = windows::Win32::Graphics::Gdi::MonitorFromRect(
            &rc,
            windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
        );
        let mut info = windows::Win32::Graphics::Gdi::MONITORINFO {
            cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        if windows::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        }
    }
}

fn clamp_to_work(anchor: (i32, i32), preferred_gap: i32, w: i32, h: i32) -> (i32, i32) {
    let work = work_area_for(anchor, (w, h));
    let mut x = anchor.0;
    let mut y = anchor.1 + preferred_gap;
    if x + w > work.right - 8 {
        x = work.right - w - 8;
    }
    if x < work.left + 8 {
        x = work.left + 8;
    }
    if y + h > work.bottom - 8 {
        y = anchor.1 - h - preferred_gap;
    }
    if y < work.top + 8 {
        y = work.top + 8;
    }
    (x, y)
}

fn update_window_geometry(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, 22, 22);
        if !rgn.0.is_null() {
            let _ = SetWindowRgn(hwnd, rgn, true);
        }
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

/// Update layout, place under the caret (flipping above when near the screen edge) and show.
pub fn show_candidate_window(inner: &mut UiState) -> bool {
    let hwnd = match inner.candidate_hwnd {
        Some(h) if !h.0.is_null() => h,
        _ => {
            let Some(h) = create_popup(
                CAND_CLASS,
                w!("Imee Candidates"),
                420,
                120,
                Some(candidate_proc),
                &inner.weak_self,
            ) else {
                return false;
            };
            inner.candidate_hwnd = Some(h);
            h
        }
    };
    let caret = inner.caret_rect();
    let anchor = (caret.left, caret.bottom);
    let work = work_area_for(anchor, (0, 0));
    // Leave a small safety margin and never use more than the monitor's work
    // area. A very long Rime sentence candidate is shown in full up to here.
    let available_width = (work.right - work.left - 16).max(240);
    let dc = unsafe { GetDC(hwnd) };
    let layout = layout_candidate(inner, dc, available_width);
    unsafe {
        ReleaseDC(hwnd, dc);
    }
    inner.candidate_layout = layout.clone();
    let (x, y) = clamp_to_work(anchor, 6, layout.width, layout.height);
    update_window_geometry(hwnd, x, y, layout.width, layout.height);
    true
}

pub fn show_menu_window(inner: &mut UiState) -> bool {
    let hwnd = match inner.menu_hwnd {
        Some(h) if !h.0.is_null() => h,
        _ => {
            let Some(h) = create_popup(
                MENU_CLASS,
                w!("Imee 菜单"),
                500,
                400,
                Some(menu_proc),
                &inner.weak_self,
            ) else {
                return false;
            };
            inner.menu_hwnd = Some(h);
            h
        }
    };
    let dc = unsafe { GetDC(hwnd) };
    let mut layout = layout_menu(inner, dc);
    // Shrink very dense custom menus just enough to remain inside the work area.
    let work = work_area_for(inner.caret_rect_or_cursor(), (layout.width, layout.height));
    let max_h = (work.bottom - work.top - 24).max(200);
    if layout.height > max_h && inner.candidate_scale > 0.72 {
        inner.candidate_scale =
            (max_h as f32 / layout.height as f32 * inner.candidate_scale).max(0.72);
        layout = layout_menu(inner, dc);
    }
    unsafe {
        ReleaseDC(hwnd, dc);
    }
    inner.menu_layout = layout.clone();
    let anchor = inner.caret_rect_or_cursor();
    let (x, y) = clamp_to_work(anchor, 8, layout.width, layout.height);
    update_window_geometry(hwnd, x, y, layout.width, layout.height);
    true
}

pub fn hide_window(hwnd: Option<HWND>) {
    if let Some(hwnd) = hwnd {
        if !hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}
