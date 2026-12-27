//! Native GDI candidate window and YAML-generated status menu.
//! Both are non-activating topmost tool windows painted by the TSF UI thread.

use crate::UiState;
use imee_core::appearance::{
    BackdropSource, BrandMode, CandidateDensity, CandidateLayoutMode, CommentLayout,
    ResolvedBackdrop, ResolvedTheme, Rgb, SelectionStyle, ThemeStyle,
};
use imee_core::background::RenderedBackdrop;
use imee_core::protocol::EngineSnapshot;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMNCRP_USEWINDOWSTYLE, DWMWA_NCRENDERING_POLICY,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreateRectRgn, CreateRoundRectRgn,
    CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetStockObject, GetTextExtentPoint32W, HALFTONE, HDC, HFONT, HGDIOBJ, HRGN, InvalidateRect,
    NULL_BRUSH, NULL_PEN, PAINTSTRUCT, PS_SOLID, ReleaseDC, RestoreDC, RoundRect, SRCCOPY, SaveDC,
    SelectClipRgn, SelectObject, SetBkMode, SetStretchBltMode, SetTextColor, SetWindowRgn,
    StretchDIBits, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, GWL_EXSTYLE, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, HMENU, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE,
    RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WNDCLASSEXW, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCSTR, PCWSTR, w};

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

impl Palette {
    /// Exact paint tokens from the shared appearance contract. Both the
    /// candidate renderer and the status menu read this, so a theme switch
    /// updates every native surface together.
    pub fn from_theme(theme: &ResolvedTheme) -> Self {
        let p = &theme.spec.palette;
        Self {
            bg: colorref(p.bg),
            surface: colorref(p.surface),
            highlight: colorref(p.highlight),
            accent: colorref(p.accent),
            on_accent: colorref(p.on_accent),
            text: colorref(p.text),
            secondary: colorref(p.secondary),
            muted: colorref(p.muted),
            border: colorref(p.border),
        }
    }
}

/// Paint-ready optional role colours. Resolved by imee-core so the GDI host
/// and Rune preview share the same fallback rules for every selection style.
#[derive(Clone, Copy, Debug)]
struct CandidatePalette {
    preedit_text: COLORREF,
    preedit_highlight_text: COLORREF,
    preedit_highlight_background: COLORREF,
    candidate_text: COLORREF,
    label: COLORREF,
    comment: COLORREF,
    selected_candidate_text: COLORREF,
    selected_label: COLORREF,
    selected_comment: COLORREF,
    selection_border: COLORREF,
    selection_mark: COLORREF,
    previous_page: COLORREF,
    next_page: COLORREF,
}

impl CandidatePalette {
    fn from_theme(theme: &ResolvedTheme) -> Self {
        let roles = theme.role_colors();
        Self {
            preedit_text: colorref(roles.preedit_text),
            preedit_highlight_text: colorref(roles.preedit_highlight_text),
            preedit_highlight_background: colorref(roles.preedit_highlight_background),
            candidate_text: colorref(roles.candidate_text),
            label: colorref(roles.label),
            comment: colorref(roles.comment),
            selected_candidate_text: colorref(roles.selected_candidate_text),
            selected_label: colorref(roles.selected_label),
            selected_comment: colorref(roles.selected_comment),
            selection_border: colorref(roles.selection_border),
            selection_mark: colorref(roles.selection_mark),
            previous_page: colorref(roles.previous_page),
            next_page: colorref(roles.next_page),
        }
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

fn colorref(c: Rgb) -> COLORREF {
    rgb(c.r, c.g, c.b)
}

/// Legacy palette table for callers that do not have a resolved theme yet.
/// The resolved theme is authoritative everywhere in this host; this remains
/// as a stable compatibility fallback for older shims and tests.
#[allow(dead_code)]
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

/// The status menu keeps its existing rounded geometry; only the candidate
/// window follows the theme's shape tokens.
const MENU_RADIUS: i32 = 10;
const HINT_TEXT: &str = "↑↓ 选择 · 空格上屏 · Esc 取消";

#[derive(Clone, Default)]
pub struct CandidateLayout {
    pub width: i32,
    pub height: i32,
    pub header_h: i32,
    pub rows: Vec<Vec<RECT>>,
    pub footer: Option<FooterLayout>,
}

/// Geometry for the optional pagination/hint footer. Footer bands are never
/// part of `rows`, so candidate hit-testing can never resolve to a footer cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FooterLayout {
    pub top: i32,
    pub height: i32,
    pub prev: Option<RECT>,
    pub page: Option<RECT>,
    pub next: Option<RECT>,
    pub hints: Option<RECT>,
    pub prev_enabled: bool,
    pub next_enabled: bool,
    pub page_no: usize,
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

/// Pixel geometry derived from the resolved theme and global candidate scale.
///
/// Keeping this as a pure function makes the density/typography/shape mapping
/// unit-testable without GDI. Default `ink` + comfortable + scale 1.0 matches
/// the pre-theme geometry (46px header, 48/64px rows, 16px panel padding).
#[derive(Clone, Copy, Debug, PartialEq)]
struct CandidateMetrics {
    scale: f32,
    pad_x: i32,
    header_h: i32,
    top_gap: i32,
    row_h: i32,
    row_h_comment: i32,
    gap: i32,
    bottom_pad: i32,
    cell_pad_left: i32,
    cell_pad_right: i32,
    cell_chrome: i32,
    label_gap: i32,
    comment_gap: i32,
    label_top: i32,
    text_top_plain: i32,
    text_top_comment: i32,
    text_bottom_comment: i32,
    comment_top: i32,
    comment_bottom: i32,
    underline_inset: i32,
    footer_gap: i32,
    footer_h: i32,
    footer_hint_gap: i32,
    pagination_gap: i32,
    badge_gap: i32,
    badge_pad_x: i32,
    badge_h: i32,
    badge_radius: i32,
    accent_bar_x: i32,
    accent_bar_w: i32,
    accent_bar_h: i32,
    preedit_left: i32,
    preedit_right_gap: i32,
    panel_radius: i32,
    cell_radius: i32,
    border_w: i32,
    min_width: i32,
    min_cell_width: i32,
    min_text_width: i32,
    shadow_strength: f32,
}

fn candidate_metrics(theme: &ResolvedTheme, scale: f32) -> CandidateMetrics {
    let s = if scale.is_finite() {
        scale.clamp(0.8, 1.6)
    } else {
        1.0
    };
    let px = |v: f32| (v * s).round() as i32;
    let t = &theme.spec.typography;
    let compact = theme.density == CandidateDensity::Compact;
    let (
        pad_l,
        top_gap_l,
        gap_l,
        bottom_pad_l,
        cell_left_l,
        cell_right_l,
        cell_chrome_l,
        label_gap_l,
        comment_gap_l,
        label_top_l,
        text_top_plain_l,
        footer_gap_l,
        footer_hint_gap_l,
        pagination_gap_l,
        badge_gap_l,
        badge_pad_x_l,
        underline_inset_l,
        min_width_l,
        min_cell_l,
        min_text_l,
    ) = if compact {
        (
            12.0, 3.0, 1.0, 6.0, 9.0, 8.0, 21.0, 4.0, 4.0, 5.0, 3.0, 2.0, 10.0, 6.0, 12.0, 9.0,
            6.0, 300.0, 76.0, 64.0,
        )
    } else {
        (
            16.0, 6.0, 2.0, 8.0, 12.0, 10.0, 26.0, 5.0, 6.0, 8.0, 5.0, 4.0, 16.0, 8.0, 16.0, 12.0,
            8.0, 340.0, 86.0, 72.0,
        )
    };
    let badge_h_l = if compact {
        (t.badge_size * 1.65 + 2.0).max(19.0)
    } else {
        (t.badge_size * 1.9 + 2.0).max(24.0)
    };
    let header_h_l = if compact {
        (t.preedit_size * 1.55 + 9.0).max(badge_h_l + 8.0).max(36.0)
    } else {
        (t.preedit_size * 1.75 + 12.0)
            .max(badge_h_l + 12.0)
            .max(46.0)
    };
    let row_h_l = if compact {
        (t.candidate_size * 1.4 + 6.0).max(38.0)
    } else {
        (t.candidate_size * 1.6 + 12.0).max(48.0)
    };
    let text_top_comment_l = if compact { 2.0 } else { 4.0 };
    let text_h_comment_l = if compact {
        (t.candidate_size * 1.25).max(28.0)
    } else {
        (t.candidate_size * 1.6).max(34.0)
    };
    let comment_gap_y_l = if compact { 1.0 } else { 2.0 };
    let comment_top_l = text_top_comment_l + text_h_comment_l + comment_gap_y_l;
    let comment_h_l = if compact {
        (t.comment_size * 1.35).max(16.0)
    } else {
        (t.comment_size * 1.55).max(19.0)
    };
    let comment_bottom_l = comment_top_l + comment_h_l;
    let row_h_comment_l = if compact {
        (comment_bottom_l + 2.0).max(48.0)
    } else {
        (comment_bottom_l + 3.0).max(64.0)
    };
    let footer_h_l = if compact {
        (t.label_size * 1.55 + 6.0)
            .max(t.comment_size * 1.45 + 6.0)
            .max(24.0)
    } else {
        (t.label_size * 1.9 + 8.0)
            .max(t.comment_size * 1.8 + 8.0)
            .max(32.0)
    };
    let shape = &theme.spec.shape;
    // High-contrast palettes rely on a visibly heavier outline even though the
    // curated daylight_hc theme shares the classic 1px shape token.
    let border_logical = if theme.high_contrast {
        shape.border_width.max(2.0)
    } else {
        shape.border_width
    };
    let cell_radius = px(shape.cell_radius).max(0);
    CandidateMetrics {
        scale: s,
        pad_x: px(pad_l),
        header_h: px(header_h_l),
        top_gap: px(top_gap_l),
        row_h: px(row_h_l),
        row_h_comment: px(row_h_comment_l),
        gap: px(gap_l),
        bottom_pad: px(bottom_pad_l),
        cell_pad_left: px(cell_left_l),
        cell_pad_right: px(cell_right_l),
        cell_chrome: px(cell_chrome_l),
        label_gap: px(label_gap_l),
        comment_gap: px(comment_gap_l),
        label_top: px(label_top_l),
        text_top_plain: px(text_top_plain_l),
        text_top_comment: px(text_top_comment_l),
        text_bottom_comment: px(text_top_comment_l + text_h_comment_l),
        comment_top: px(comment_top_l),
        comment_bottom: px(comment_bottom_l),
        underline_inset: px(underline_inset_l),
        footer_gap: px(footer_gap_l),
        footer_h: px(footer_h_l),
        footer_hint_gap: px(footer_hint_gap_l),
        pagination_gap: px(pagination_gap_l),
        badge_gap: px(badge_gap_l),
        badge_pad_x: px(badge_pad_x_l),
        badge_h: px(badge_h_l),
        badge_radius: px(7.0).min(cell_radius),
        accent_bar_x: px(pad_l) + px(2.0),
        accent_bar_w: px(3.0).max(2),
        accent_bar_h: px(t.preedit_size * 1.25).max(2),
        preedit_left: px(pad_l) + px(12.0),
        preedit_right_gap: px(10.0),
        panel_radius: px(shape.radius).max(0),
        cell_radius,
        border_w: if border_logical > 0.0 {
            px(border_logical).max(1)
        } else {
            0
        },
        min_width: px(min_width_l),
        min_cell_width: px(min_cell_l),
        min_text_width: px(min_text_l),
        shadow_strength: shape.shadow_strength,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MeasuredCandidate {
    label_w: i32,
    text_w: i32,
    comment_w: i32,
    has_comment: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CellPlan {
    width: i32,
    label_w: i32,
    text_w: i32,
    comment_w: i32,
    has_comment: bool,
    inline_comment: bool,
    label_gap: i32,
}

/// Decide one candidate cell's width and text/comment budget. Pure so the
/// label, inline-comment and below-comment policies are unit-testable.
fn size_candidate_cell(
    theme: &ResolvedTheme,
    metrics: &CandidateMetrics,
    m: &MeasuredCandidate,
    max_inner: i32,
) -> CellPlan {
    let max_inner = max_inner.max(1);
    let label_w = if theme.show_labels { m.label_w } else { 0 };
    let label_gap = if theme.show_labels {
        metrics.label_gap
    } else {
        0
    };
    let text_cap = (max_inner - metrics.cell_chrome - label_w - label_gap)
        .max(metrics.min_text_width)
        .max(1);
    let inline = theme.comment_layout == CommentLayout::Inline && m.has_comment;
    let (text_w, comment_w) = if inline && m.comment_w > 0 {
        let budget = (text_cap - metrics.comment_gap).max(0);
        if m.text_w + m.comment_w <= budget {
            (m.text_w, m.comment_w)
        } else {
            // Keep the word readable first, reserve at most half of the line
            // for its annotation, then give any spare room back to the comment.
            let comment_w = m.comment_w.min(budget / 2);
            let text_w = m.text_w.min(budget - comment_w);
            let spare = budget - comment_w - text_w;
            (text_w, (comment_w + spare).min(m.comment_w))
        }
    } else if theme.comment_layout == CommentLayout::Below && m.has_comment {
        (m.text_w.min(text_cap), m.comment_w.min(text_cap))
    } else {
        (m.text_w.min(text_cap), 0)
    };
    let comment_present = m.has_comment && comment_w > 0;
    let body = if inline && comment_present {
        text_w + metrics.comment_gap + comment_w
    } else if theme.comment_layout == CommentLayout::Below && comment_present {
        text_w.max(comment_w)
    } else {
        text_w
    };
    let width = (label_w + label_gap + body + metrics.cell_chrome)
        .max(metrics.min_cell_width)
        .min(max_inner);
    CellPlan {
        width,
        label_w,
        text_w,
        comment_w,
        has_comment: m.has_comment,
        inline_comment: inline && comment_present,
        label_gap,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RowPlan {
    /// Per row: `(candidate_index, x_offset_from_content_left)`, row-major.
    rows: Vec<Vec<(usize, i32)>>,
    row_widths: Vec<i32>,
    widest: i32,
}

fn row_plan_from_groups(cells: &[CellPlan], groups: &[&[usize]]) -> RowPlan {
    let mut plan = RowPlan::default();
    for group in groups {
        let mut row = Vec::with_capacity(group.len());
        let mut x = 0;
        for &i in *group {
            row.push((i, x));
            x += cells[i].width;
        }
        plan.widest = plan.widest.max(x);
        plan.row_widths.push(x);
        plan.rows.push(row);
    }
    plan
}

/// Lay out candidates according to `theme.layout`.
///
/// * `Horizontal`: the historical flow wrap.
/// * `TwoRow`: ceil(n/2) candidates in the first row, the rest in the second,
///   falling back to flow when the balanced columns do not fit.
/// * `Vertical`: one candidate per row, all cells as wide as the widest one.
///
/// Rows are always filled row-major with consecutive indices, which is what
/// `CandidateLayout::hit` relies on for click mapping.
fn plan_candidate_rows(
    mode: CandidateLayoutMode,
    cells: &mut [CellPlan],
    max_inner: i32,
) -> RowPlan {
    let n = cells.len();
    let max_inner = max_inner.max(1);
    if n == 0 {
        return RowPlan::default();
    }
    if mode == CandidateLayoutMode::Vertical {
        let widest = cells
            .iter()
            .map(|c| c.width)
            .max()
            .unwrap_or(0)
            .min(max_inner);
        for cell in cells.iter_mut() {
            cell.width = widest;
        }
        let groups: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
        let refs: Vec<&[usize]> = groups.iter().map(Vec::as_slice).collect();
        return row_plan_from_groups(cells, &refs);
    }
    if mode == CandidateLayoutMode::TwoRow && n >= 2 {
        let first = n.div_ceil(2);
        let indices: Vec<usize> = (0..n).collect();
        let two = row_plan_from_groups(cells, &[&indices[..first], &indices[first..]]);
        if two.row_widths.iter().all(|&width| width <= max_inner) {
            return two;
        }
        // Balanced columns do not fit; fall through to the horizontal flow,
        // which wraps whole cells instead of clipping them.
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut current_w = 0;
    for (i, cell) in cells.iter().enumerate() {
        let w = cell.width;
        if !current.is_empty() && current_w + w > max_inner {
            groups.push(std::mem::take(&mut current));
            current_w = 0;
        }
        current.push(i);
        current_w += w;
    }
    if !current.is_empty() {
        groups.push(current);
    }
    let refs: Vec<&[usize]> = groups.iter().map(Vec::as_slice).collect();
    row_plan_from_groups(cells, &refs)
}

fn badge_visible(brand: BrandMode, page_no: usize) -> bool {
    match brand {
        BrandMode::Always => true,
        BrandMode::FirstPage => page_no == 0,
        BrandMode::Hidden => false,
    }
}

fn footer_page_state(page_no: usize, is_last_page: bool) -> (bool, bool) {
    (page_no > 0, !is_last_page)
}

/// Fallback window opacity for an Acrylic background on a non-Glass theme
/// (a Classic theme whose background.kind was switched to Acrylic). Built-in
/// Glass themes keep their own `shape.backdrop_opacity` (0.86).
const ACRYLIC_FALLBACK_OPACITY: f32 = 0.86;

/// Fixed render size for the blurred-wallpaper Acrylic fallback. Unlike real
/// image backdrops (which are rendered at the exact candidate size), this
/// preview sample is stretched to the panel so it can stay cached while
/// candidate widths change from key to key.
const ACRYLIC_PREVIEW_WIDTH: u32 = 512;
const ACRYLIC_PREVIEW_HEIGHT: u32 = 256;

/// `WINDOWCOMPOSITIONATTRIB` value for `ACCENT_POLICY`.
const WCA_ACCENT_POLICY: i32 = 19;
/// `ACCENT_STATE` values understood by `SetWindowCompositionAttribute`.
const ACCENT_DISABLED: i32 = 0;
const ACCENT_ENABLE_BLURBEHIND: i32 = 3;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: i32 = 4;

/// Undocumented user32 `ACCENT_POLICY` (Win10 1803+ / Win11). Kept private and
/// only passed through a dynamically resolved function pointer so the host
/// still runs if the export disappears.
#[repr(C)]
struct AccentPolicy {
    accent_state: i32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: i32,
    pv_data: *mut c_void,
    cb_data: usize,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackdropPaintMode {
    Solid,
    Image,
    Acrylic,
}

/// What the host actually paints for the resolved backdrop.
///
/// The core resolver already turns high-contrast/graphics-unavailable Acrylic
/// into `Solid`; the extra checks here are defensive (and make the policy pure
/// and testable). Opaque image backgrounds remain allowed when the user only
/// disabled transparency effects (RDP / IMEE_REDUCE_EFFECTS).
fn backdrop_paint_mode(backdrop: &ResolvedBackdrop, theme: &ResolvedTheme) -> BackdropPaintMode {
    match &backdrop.source {
        BackdropSource::Image(_) | BackdropSource::Wallpaper(_) if !theme.high_contrast => {
            BackdropPaintMode::Image
        }
        BackdropSource::Acrylic if theme.transparency_allowed && !theme.high_contrast => {
            BackdropPaintMode::Acrylic
        }
        _ => BackdropPaintMode::Solid,
    }
}

/// Alpha for the Acrylic fallback when no blurred wallpaper sample could be
/// rendered (no wallpaper / decode failure): layered translucent theme colour.
/// Glass themes keep their tuned `shape.backdrop_opacity`; other styles use the
/// soft-glass default. Fully opaque (`1.0`) means no layered window.
fn acrylic_window_alpha(theme: &ResolvedTheme) -> Option<u8> {
    if !theme.transparency_allowed || theme.high_contrast {
        return None;
    }
    let opacity = if theme.spec.style == ThemeStyle::Glass {
        theme.spec.shape.backdrop_opacity.clamp(0.65, 1.0)
    } else {
        ACRYLIC_FALLBACK_OPACITY
    };
    let alpha = (opacity * 255.0).round() as u8;
    (alpha < 255).then_some(alpha)
}

/// Whole-window alpha for candidate painting.
///
/// Acrylic has two mutually exclusive fallbacks:
/// * `preview_available == true`: the blurred wallpaper sample was rendered and
///   is painted as an **opaque** background (`None`, `WS_EX_LAYERED` removed).
///   Layering it as well would double-expose the live desktop behind the sample.
/// * `preview_available == false`: no wallpaper/sample, so use layered alpha
///   over the flat theme colour (`Some`).
///
/// Solid/Image backdrops, high contrast and reduced-transparency states are
/// always opaque.
fn window_alpha_for(
    backdrop: &ResolvedBackdrop,
    theme: &ResolvedTheme,
    preview_available: bool,
) -> Option<u8> {
    match backdrop_paint_mode(backdrop, theme) {
        BackdropPaintMode::Acrylic if !preview_available => acrylic_window_alpha(theme),
        _ => None,
    }
}

/// Native DWM accent state for an Acrylic backdrop. `gradient_color` is
/// `0xAABBGGRR` as required by `ACCENT_POLICY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AcrylicAccent {
    state: i32,
    gradient_color: u32,
}

fn acrylic_accent_plan(
    backdrop: &ResolvedBackdrop,
    theme: &ResolvedTheme,
    preview_available: bool,
) -> Option<AcrylicAccent> {
    // Native accent is only relevant for the layered fallback; an opaque
    // blurred-wallpaper sample paints over it and needs no DWM accent.
    if window_alpha_for(backdrop, theme, preview_available).is_none() {
        return None;
    }
    // Keep the DWM tint light so the blur stays visible through the layered
    // window, but never zero: some Win10 builds render acrylic black at zero.
    let tint = backdrop.tint.clamp(0.0, 0.95);
    let alpha = ((tint * 0.75).clamp(0.10, 0.55) * 255.0).round() as u32;
    let c = backdrop.tint_color;
    let gradient_color = (alpha << 24) | ((c.b as u32) << 16) | ((c.g as u32) << 8) | c.r as u32;
    Some(AcrylicAccent {
        state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
        gradient_color,
    })
}

/// Cached candidate backdrop pixels for the current window size/theme. The key
/// covers the source file identity (path + modified + size), every compositor
/// input, the theme's paint colours, and the target size/scale. `rendered=None`
/// records a solid fallback (or a failed decode) so it is not retried on every
/// paint/frame.
#[derive(Clone)]
pub struct CandidateBackdropCache {
    pub key: String,
    pub rendered: Option<RenderedBackdrop>,
    pub error: Option<String>,
}

fn backdrop_path_signature(path: &std::path::Path) -> String {
    match std::fs::metadata(path) {
        Ok(meta) => {
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| format!("{}.{}", d.as_secs(), d.subsec_nanos()))
                .unwrap_or_else(|| "0".into());
            format!("{}|{}|{}", path.display(), meta.len(), modified)
        }
        Err(_) => format!("{}|missing", path.display()),
    }
}

fn backdrop_source_signature(backdrop: &ResolvedBackdrop) -> String {
    match &backdrop.source {
        BackdropSource::Solid => "solid".into(),
        BackdropSource::Acrylic => "acrylic".into(),
        BackdropSource::Image(path) => format!("image:{}", backdrop_path_signature(path)),
        BackdropSource::Wallpaper(path) => format!("wallpaper:{}", backdrop_path_signature(path)),
    }
}

/// Stable cache key for the rendered candidate background. Pure except for the
/// file metadata lookup used to notice replaced/edited assets.
fn candidate_backdrop_key(
    backdrop: &ResolvedBackdrop,
    theme: &ResolvedTheme,
    width: i32,
    height: i32,
    scale: f32,
) -> String {
    let p = &theme.spec.palette;
    let tc = backdrop.tint_color;
    format!(
        "{}|fit={}|opacity={:.4}|blur={:.4}|tint={:.4}|tint_color={:02x}{:02x}{:02x}|auto={}|theme={}/{}|bg={:02x}{:02x}{:02x}|text={:02x}{:02x}{:02x}|w={}|h={}|s={:.4}",
        backdrop_source_signature(backdrop),
        backdrop.fit.as_str(),
        backdrop.opacity,
        backdrop.blur,
        backdrop.tint,
        tc.r,
        tc.g,
        tc.b,
        backdrop.auto_readability,
        theme.selected_id,
        theme.spec.id,
        p.bg.r,
        p.bg.g,
        p.bg.b,
        p.text.r,
        p.text.g,
        p.text.b,
        width,
        height,
        scale,
    )
}

/// Cache key selection matching the render strategy: Image/Wallpaper backdrops
/// are rendered at the exact window size and scale, while the Acrylic
/// blurred-wallpaper fallback is rendered once at its fixed preview size and
/// stretched to any panel size (so candidate width changes keep the cache).
fn candidate_backdrop_cache_key(
    backdrop: &ResolvedBackdrop,
    theme: &ResolvedTheme,
    width: i32,
    height: i32,
    scale: f32,
) -> String {
    match backdrop_paint_mode(backdrop, theme) {
        BackdropPaintMode::Acrylic => {
            // The fallback samples the current desktop wallpaper even though
            // the resolved source is Acrylic, so track that file's identity too.
            let wallpaper = imee_core::background::current_wallpaper_path()
                .map(|path| backdrop_path_signature(&path))
                .unwrap_or_else(|| "none".into());
            format!(
                "{}|wallpaper={}",
                candidate_backdrop_key(
                    backdrop,
                    theme,
                    ACRYLIC_PREVIEW_WIDTH as i32,
                    ACRYLIC_PREVIEW_HEIGHT as i32,
                    1.0,
                ),
                wallpaper
            )
        }
        _ => candidate_backdrop_key(backdrop, theme, width, height, scale),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FooterFit {
    show_hints: bool,
    content_w: i32,
}

/// Fit pagination and hints into the footer's inner width. Pagination wins when
/// both cannot fit; the hint gap shrinks once before hints are dropped. With no
/// pagination the hint alone may be ellipsized but stays visible.
fn fit_footer(
    pagination: bool,
    show_hints: bool,
    pag_w: i32,
    hint_w: i32,
    footer_inner: i32,
    hint_gap: i32,
    min_gap: i32,
) -> FooterFit {
    let footer_inner = footer_inner.max(1);
    if !show_hints {
        return FooterFit {
            show_hints: false,
            content_w: if pagination { pag_w } else { 0 },
        };
    }
    if pagination {
        if pag_w + hint_gap + hint_w <= footer_inner {
            FooterFit {
                show_hints: true,
                content_w: pag_w + hint_gap + hint_w,
            }
        } else if pag_w + min_gap + hint_w <= footer_inner {
            FooterFit {
                show_hints: true,
                content_w: pag_w + min_gap + hint_w,
            }
        } else {
            FooterFit {
                show_hints: false,
                content_w: pag_w,
            }
        }
    } else {
        FooterFit {
            show_hints: true,
            content_w: hint_w.min(footer_inner),
        }
    }
}

/// Fill uses only the selection plate; every other style adds an accent shape
/// and a stronger weight so selection never rests on colour alone.
fn selection_uses_strong(style: SelectionStyle) -> bool {
    !matches!(style, SelectionStyle::Fill)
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
    candidate_strong: HFONT,
    symbol: HFONT,
    symbol_strong: HFONT,
    emoji: HFONT,
    emoji_strong: HFONT,
    preedit: HFONT,
    label: HFONT,
    comment: HFONT,
    badge: HFONT,
    hint: HFONT,
    title: HFONT,
    strong: HFONT,
    row: HFONT,
    tiny: HFONT,
}

/// GDI font height in pixels from a logical typography token.
fn font_px(size: f32, scale: f32) -> i32 {
    -((size * scale).round().max(8.0) as i32)
}

impl Fonts {
    /// Default menu font set. Menus intentionally keep their existing sizes
    /// and weights; only the candidate surface follows theme typography.
    unsafe fn new(_dc: HDC, s: f32, chosen_family: Option<&str>) -> Self {
        let px = |v: f32| font_px(v, s);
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
            candidate_strong: make(px(22.0), 800, chosen),
            symbol: make(px(22.0), 600, symbol_face),
            symbol_strong: make(px(22.0), 800, symbol_face),
            emoji: make(px(22.0), 500, emoji_face),
            emoji_strong: make(px(22.0), 700, emoji_face),
            preedit: make(px(16.0), 600, chosen),
            label: make(px(12.0), 700, seg),
            comment: make(px(12.5), 400, chosen),
            badge: make(px(11.5), 600, chosen),
            hint: make(px(11.0), 500, seg),
            title: make(px(20.0), 700, chosen),
            strong: make(px(14.5), 700, chosen),
            row: make(px(14.0), 500, chosen),
            tiny: make(px(11.0), 500, seg),
        }
    }

    /// Candidate font set from `spec.typography` with the global candidate
    /// scale applied. The user-selected candidate family still applies to the
    /// candidate/preedit/comment/badge faces; labels, hints and the symbol /
    /// emoji fallback faces keep their dedicated families.
    unsafe fn new_themed(
        _dc: HDC,
        s: f32,
        chosen_family: Option<&str>,
        theme: &ResolvedTheme,
    ) -> Self {
        let px = |v: f32| font_px(v, s);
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
        let t = &theme.spec.typography;
        let candidate_weight = i32::from(t.candidate_weight.clamp(300, 800));
        let strong_weight = (candidate_weight + 200).min(800);
        let preedit_weight = i32::from(t.preedit_weight.clamp(300, 800));
        let comment_weight = i32::from(t.comment_weight.clamp(300, 700));
        Self {
            candidate: make(px(t.candidate_size), candidate_weight, chosen),
            candidate_strong: make(px(t.candidate_size), strong_weight, chosen),
            symbol: make(px(t.candidate_size), candidate_weight, symbol_face),
            symbol_strong: make(px(t.candidate_size), strong_weight, symbol_face),
            emoji: make(px(t.candidate_size), 500, emoji_face),
            emoji_strong: make(px(t.candidate_size), 700, emoji_face),
            preedit: make(px(t.preedit_size), preedit_weight, chosen),
            label: make(px(t.label_size), 700, seg),
            comment: make(px(t.comment_size), comment_weight, chosen),
            badge: make(px(t.badge_size), 600, chosen),
            hint: make(px(t.comment_size), comment_weight, seg),
            title: make(px(20.0), 700, chosen),
            strong: make(px(14.5), 700, chosen),
            row: make(px(14.0), 500, chosen),
            tiny: make(px(11.0), 500, seg),
        }
    }

    unsafe fn delete(&self) {
        for f in [
            self.candidate,
            self.candidate_strong,
            self.symbol,
            self.symbol_strong,
            self.emoji,
            self.emoji_strong,
            self.preedit,
            self.label,
            self.comment,
            self.badge,
            self.hint,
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

/// librime reports composition selection offsets as UTF-8 byte positions.
/// Only a non-empty, in-bounds range on character boundaries is highlighted;
/// malformed or absent ranges fall back to the plain preedit unchanged.
fn preedit_highlight_range(text: &str, sel_start: usize, sel_end: usize) -> Option<(usize, usize)> {
    (sel_start < sel_end
        && sel_end <= text.len()
        && text.is_char_boundary(sel_start)
        && text.is_char_boundary(sel_end))
    .then_some((sel_start, sel_end))
}

/// Draw the header preedit with an optional highlighted selection span. GDI
/// has no rich-text layout, so the measured prefix/selection/suffix are drawn
/// left-to-right on the same baseline with a themed rounded plate behind the
/// selected bytes. Text after the right edge is clipped by its draw rect.
unsafe fn draw_preedit(
    dc: HDC,
    font: HFONT,
    mut rect: RECT,
    header_h: i32,
    metrics: &CandidateMetrics,
    text: &str,
    highlight: Option<(usize, usize)>,
    colors: &CandidatePalette,
) {
    unsafe {
        let (start, end) = highlight.unwrap_or((0, 0));
        let Some(selected) = (start < end).then(|| text.get(start..end)).flatten() else {
            draw_text(
                dc,
                font,
                colors.preedit_text,
                rect,
                text,
                F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
            );
            return;
        };
        let available = rect.right - rect.left;
        let (before, after) = (&text[..start], &text[end..]);
        let before_w = measure(dc, font, before);
        let selected_w = measure(dc, font, selected);
        // Preserve the familiar ellipsis when the highlighted range is entirely
        // past the visible header width.
        if available <= 0 || selected_w <= 0 || before_w >= available {
            draw_text(
                dc,
                font,
                colors.preedit_text,
                rect,
                text,
                F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
            );
            return;
        }
        let pad_x = ((4.0 * metrics.scale).round() as i32).max(1);
        let plate_h = (metrics.accent_bar_h + (8.0 * metrics.scale).round() as i32)
            .min((header_h - 2).max(1))
            .max(1);
        let plate_top = ((header_h - plate_h) / 2).max(0);
        let selected_left = rect.left + before_w;
        let plate_left = (selected_left - pad_x).max(rect.left);
        let plate_right = (selected_left + selected_w + pad_x).min(rect.right);
        if plate_right > plate_left {
            fill_round(
                dc,
                RECT {
                    left: plate_left,
                    top: plate_top,
                    right: plate_right,
                    bottom: plate_top + plate_h,
                },
                metrics.badge_radius.clamp(0, plate_h / 2),
                colors.preedit_highlight_background,
            );
        }
        rect.right = rect.right.max(rect.left);
        let draw_segment = |x: i32, color: COLORREF, segment: &str| {
            if segment.is_empty() || x >= rect.right {
                return;
            }
            let segment_rect = RECT {
                left: x,
                right: rect.right,
                ..rect
            };
            draw_text(
                dc,
                font,
                color,
                segment_rect,
                segment,
                F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX,
            );
        };
        draw_segment(rect.left, colors.preedit_text, before);
        draw_segment(selected_left, colors.preedit_highlight_text, selected);
        draw_segment(selected_left + selected_w, colors.preedit_text, after);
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

/// Rounded outline used by the Outline selection style. The caller insets the
/// rect so the stroked border stays inside the candidate cell.
unsafe fn stroke_round(dc: HDC, rect: RECT, radius: i32, width: i32, color: COLORREF) {
    if width <= 0 || rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color);
        let old_pen = SelectObject(dc, HGDIOBJ(pen.0));
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let _ = RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius * 2,
            radius * 2,
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

/// A low-opacity wash derived from the theme's highlight/surface colour. Used
/// by Outline / LeftBar / Underline so they read as lighter than Fill without
/// introducing hard-coded colours. `towards_bg` is 0.0 (highlight) .. 1.0 (bg).
fn themed_subtle(theme: &ResolvedTheme, towards_bg: f32) -> COLORREF {
    let p = &theme.spec.palette;
    colorref(p.highlight.mix(p.bg, towards_bg))
}

/// Draw the pre-rendered opaque backdrop inside the panel's rounded interior.
/// `RenderedBackdrop.rgba` is opaque RGBA while a 32bpp `BI_RGB` DIB expects
/// BGRA bytes. The clip region uses the panel radius inset by the border width,
/// so the theme border stays visible and pixels cannot leak past rounded edges.
unsafe fn paint_backdrop_pixels(
    dc: HDC,
    rendered: &RenderedBackdrop,
    w: i32,
    h: i32,
    inset: i32,
    radius: i32,
) {
    unsafe {
        if w <= 0 || h <= 0 || rendered.width == 0 || rendered.height == 0 {
            return;
        }
        let src_w = rendered.width as i32;
        let src_h = rendered.height as i32;
        let src_expected = (rendered.width as usize)
            .saturating_mul(rendered.height as usize)
            .saturating_mul(4);
        if rendered.rgba.len() != src_expected {
            return;
        }
        if w - inset <= inset || h - inset <= inset {
            return;
        }
        let mut bgra = vec![0u8; src_expected];
        for (src, dst) in rendered.rgba.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = src_w;
        info.bmiHeader.biHeight = -src_h; // top-down DIB
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        info.bmiHeader.biSizeImage = src_expected as u32;
        let saved = SaveDC(dc);
        let clip = if radius > 0 {
            CreateRoundRectRgn(inset, inset, w - inset, h - inset, radius * 2, radius * 2)
        } else {
            CreateRectRgn(inset, inset, w - inset, h - inset)
        };
        if !clip.0.is_null() {
            let _ = SelectClipRgn(dc, clip);
            // Covers both 1:1 image backdrops and the fixed-size blurred
            // Acrylic wallpaper fallback, which is stretched to the panel.
            let _ = SetStretchBltMode(dc, HALFTONE);
            let _ = StretchDIBits(
                dc,
                0,
                0,
                w,
                h,
                0,
                0,
                src_w,
                src_h,
                Some(bgra.as_ptr() as *const c_void),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let _ = SelectClipRgn(dc, HRGN(ptr::null_mut()));
            let _ = DeleteObject(HGDIOBJ(clip.0));
        }
        if saved != 0 {
            let _ = RestoreDC(dc, saved);
        }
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

/// Selected text uses a heavier face for every non-Fill selection style so
/// emphasis is never conveyed by accent colour alone. Symbol/emoji fallback
/// logic stays identical to the normal candidate font.
fn styled_candidate_font(fonts: &Fonts, text: &str, strong: bool) -> HFONT {
    if is_emoji_text(text) {
        if strong {
            fonts.emoji_strong
        } else {
            fonts.emoji
        }
    } else if is_symbol_text(text) {
        if strong {
            fonts.symbol_strong
        } else {
            fonts.symbol
        }
    } else if strong {
        fonts.candidate_strong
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

/// Clip a popup to the resolved panel radius. Radius 0 (Pixel style) gives a
/// hard rectangular region.
unsafe fn apply_window_region(hwnd: HWND, w: i32, h: i32, radius: i32) {
    unsafe {
        let rgn = if radius > 0 {
            CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2)
        } else {
            CreateRectRgn(0, 0, w + 1, h + 1)
        };
        if !rgn.0.is_null() {
            let _ = SetWindowRgn(hwnd, rgn, true);
        }
    }
}

/// Apply DWM's corner preference for the theme radius. `shadow` is only passed
/// for candidate windows: the GDI host never claims a custom blurred shadow.
/// A zero `shadow_strength` asks DWM to skip non-client rendering, removing the
/// system popup shadow (and any stray Win11 frame); non-zero keeps the existing
/// class-level `CS_DROPSHADOW` shadow. The rounded region still follows the
/// shape token in either case.
unsafe fn apply_window_frame_style(hwnd: HWND, radius: i32, shadow: Option<f32>) {
    unsafe {
        let pref = if radius > 0 {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
        if let Some(strength) = shadow {
            let policy = if strength > 0.02 {
                DWMNCRP_USEWINDOWSTYLE
            } else {
                DWMNCRP_DISABLED
            };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                &policy as *const _ as *const c_void,
                size_of::<i32>() as u32,
            );
        }
    }
}

fn create_popup(
    class: PCWSTR,
    title: PCWSTR,
    w: i32,
    h: i32,
    proc_: WNDPROC,
    weak: &Weak<RefCell<UiState>>,
    radius: i32,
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
        store_weak(hwnd, weak);
        apply_window_frame_style(hwnd, radius, None);
        apply_window_region(hwnd, w, h, radius);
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

unsafe fn paint_surface(inner: &UiState, dc: HDC, w: i32, h: i32, is_menu: bool) {
    unsafe {
        // Candidate background/border follow the resolved shape tokens
        // (radius, border width); the status menu keeps its 10px radius and 1px
        // edge but uses the same resolved palette.
        let (pal, radius, border_w) = if is_menu {
            (inner.palette, MENU_RADIUS, 1)
        } else {
            let metrics = candidate_metrics(&inner.theme, inner.candidate_scale);
            (inner.palette, metrics.panel_radius, metrics.border_w)
        };
        let inner_radius = if is_menu {
            MENU_RADIUS
        } else {
            (radius - border_w).max(0)
        };
        let rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        if border_w > 0 {
            fill_solid(dc, rc, pal.border);
            fill_round(
                dc,
                RECT {
                    left: border_w,
                    top: border_w,
                    right: (w - border_w).max(border_w + 1),
                    bottom: (h - border_w).max(border_w + 1),
                },
                inner_radius,
                pal.bg,
            );
        } else {
            fill_round(dc, rc, radius, pal.bg);
        }
        if !is_menu {
            // The pre-rendered backdrop already includes opacity, tint and
            // readability scrim from the shared compositor. Draw it above the
            // flat theme colour and below every header/candidate/footer item,
            // clipped to the rounded panel interior so the border stays intact.
            if let Some(rendered) = inner
                .candidate_backdrop
                .as_ref()
                .and_then(|cache| cache.rendered.as_ref())
            {
                paint_backdrop_pixels(dc, rendered, w, h, border_w, inner_radius);
            }
        }
        if is_menu {
            paint_menu(inner, dc, w, h);
        } else {
            paint_candidates(inner, dc, w, h);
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
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
            return;
        };
        // A synchronous WM_PAINT can arrive while the owning key handler still
        // holds the RefCell borrow. Leave the region invalid; the message loop
        // will deliver WM_PAINT again once the borrow is released.
        let Ok(inner) = full.try_borrow() else {
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
            return;
        };
        paint_surface(&inner, mem, w, h, is_menu);
        let _ = BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        drop(inner);
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem);
        let _ = EndPaint(hwnd, &ps);
    }
}

/// Lay out one page of Rime candidates inside the available work-area width.
///
/// The resolved theme drives layout mode, density, label/brand visibility,
/// comment layout, footer content and shape. Candidate text is still measured
/// in full and allowed to grow to the monitor's usable width; shorter
/// candidates wrap onto additional rows around a wide sentence instead of
/// stealing its space.
pub fn layout_candidate(inner: &UiState, dc: HDC, available_width: i32) -> CandidateLayout {
    let snap: &EngineSnapshot = &inner.snapshot;
    // One user-controlled physical-pixel scale for every application. The
    // host remains PMv2-aware so coordinates stay physical and GDI is crisp,
    // but Windows' display-DPI multiplier is deliberately not applied here:
    // the same global setting must produce the same candidate geometry under
    // Chromium/Electron and native Win32 hosts.
    let theme = &inner.theme;
    let s = inner.candidate_scale.clamp(0.8, 1.6);
    let metrics = candidate_metrics(theme, s);
    unsafe {
        let fonts = Fonts::new_themed(dc, s, inner.candidate_font.as_deref(), theme);
        let max_w = available_width.max((240.0 * s) as i32);
        let min_w = metrics.min_width.min(max_w);
        let max_inner = (max_w - metrics.pad_x * 2).max(1);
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
        let page_no = snap.menu.as_ref().map(|m| m.page_no).unwrap_or(0);
        let show_badge = badge_visible(theme.brand, page_no);
        let badge_w = if show_badge {
            measure(dc, fonts.badge, &badge_text) + metrics.badge_pad_x * 2
        } else {
            0
        };
        let preedit = snap
            .composition
            .as_ref()
            .map(|c| c.preedit.clone())
            .unwrap_or_else(|| snap.input.clone());
        let preedit_w = measure(dc, fonts.preedit, &preedit) + (60.0 * s) as i32;
        let header_need = metrics.pad_x * 2
            + preedit_w
            + if show_badge {
                badge_w + metrics.badge_gap
            } else {
                0
            };

        let mut measured: Vec<MeasuredCandidate> = Vec::new();
        let mut any_comment = false;
        if let Some(menu) = &snap.menu {
            for (i, c) in menu.candidates.iter().enumerate() {
                let label_w = if theme.show_labels {
                    measure(dc, fonts.label, &display_label(&c.label, i))
                } else {
                    0
                };
                // Non-Fill selections draw the highlighted word with a heavier
                // face; measure that face for every cell so moving the selection
                // cannot change the planned width or clip the bold glyphs.
                let text_font = if selection_uses_strong(theme.selection) {
                    styled_candidate_font(&fonts, &c.text, true)
                } else {
                    candidate_font(&fonts, &c.text)
                };
                let text_w = measure(dc, text_font, &c.text);
                let comment = clean_comment(&c.comment);
                let has_comment = inner.show_comments && !comment.is_empty();
                if has_comment {
                    any_comment = true;
                }
                let comment_w = if has_comment {
                    measure(dc, fonts.comment, &comment)
                } else {
                    0
                };
                measured.push(MeasuredCandidate {
                    label_w,
                    text_w,
                    comment_w,
                    has_comment,
                });
            }
        }
        // Below-comment pages reserve the taller two-band row for every
        // candidate so baselines never jump between annotated and plain items.
        let below_comments =
            inner.show_comments && theme.comment_layout == CommentLayout::Below && any_comment;
        let row_h = if below_comments {
            metrics.row_h_comment
        } else {
            metrics.row_h
        };
        let mut cells: Vec<CellPlan> = measured
            .iter()
            .map(|m| size_candidate_cell(theme, &metrics, m, max_inner))
            .collect();
        let plan = plan_candidate_rows(theme.layout, &mut cells, max_inner);
        let widest_row = metrics.pad_x * 2 + plan.widest;

        // Footer: pagination and/or hints. Width grows to fit the footer; when
        // the page is too narrow for both, pagination keeps priority.
        let menu = snap.menu.as_ref();
        let pagination = theme.show_pagination && menu.is_some();
        let (prev_ok, next_ok) =
            footer_page_state(page_no, menu.map(|m| m.is_last_page).unwrap_or(true));
        let prev_enabled = pagination && prev_ok;
        let next_enabled = pagination && next_ok;
        let page_text = format!("第 {} 页", page_no + 1);
        let (prev_w, page_w, next_w) = if pagination {
            (
                measure(dc, fonts.label, "‹").max((8.0 * s) as i32),
                // Small horizontal slack: the label face is Segoe UI and CJK
                // glyphs come through GDI font linking, whose measured width
                // can differ by a pixel from the drawn fallback.
                measure(dc, fonts.label, &page_text) + (8.0 * s) as i32,
                measure(dc, fonts.label, "›").max((8.0 * s) as i32),
            )
        } else {
            (0, 0, 0)
        };
        let pag_w = if pagination {
            prev_w + metrics.pagination_gap + page_w + metrics.pagination_gap + next_w
        } else {
            0
        };
        let hint_w = if theme.show_hints {
            measure(dc, fonts.hint, HINT_TEXT)
        } else {
            0
        };
        let footer_inner = (max_w - metrics.pad_x * 2).max(1);
        let fit = fit_footer(
            pagination,
            theme.show_hints,
            pag_w,
            hint_w,
            footer_inner,
            metrics.footer_hint_gap,
            metrics.pagination_gap,
        );
        let show_hint_rect = fit.show_hints;
        let has_footer = pagination || show_hint_rect;
        let footer_need = metrics.pad_x * 2 + fit.content_w;

        // A vertical list sizes its panel from the widest item (plus any
        // header/footer need) rather than the horizontal minimum width.
        let base_w = if theme.layout == CandidateLayoutMode::Vertical {
            0
        } else {
            min_w
        };
        let width = base_w
            .max(widest_row)
            .max(header_need.min(max_w))
            .max(footer_need.min(max_w))
            .max(metrics.pad_x * 2)
            .min(max_w)
            .max(base_w.min(max_w));
        // Center the candidate block when the header/footer/min width makes the
        // panel wider than the widest row.
        let inset = if widest_row < width {
            ((width - widest_row) / 2).max(0)
        } else {
            0
        };
        let mut rows: Vec<Vec<RECT>> = Vec::with_capacity(plan.rows.len());
        let mut y = metrics.header_h + metrics.top_gap;
        for row in &plan.rows {
            let mut rects = Vec::with_capacity(row.len());
            for &(idx, offset) in row {
                let x = inset + metrics.pad_x + offset;
                rects.push(RECT {
                    left: x,
                    top: y,
                    right: x + cells[idx].width,
                    bottom: y + row_h,
                });
            }
            rows.push(rects);
            y += row_h + metrics.gap;
        }
        let content_bottom = if rows.is_empty() {
            metrics.header_h
        } else {
            y - metrics.gap
        };
        let mut footer = None;
        let height = if has_footer {
            let footer_top = content_bottom + metrics.footer_gap;
            let text_top = footer_top + 1;
            let text_bottom = footer_top + metrics.footer_h;
            let mut f = FooterLayout {
                top: footer_top,
                height: metrics.footer_h,
                prev_enabled,
                next_enabled,
                page_no,
                ..Default::default()
            };
            if pagination {
                let mut x = metrics.pad_x;
                f.prev = Some(RECT {
                    left: x,
                    top: text_top,
                    right: x + prev_w,
                    bottom: text_bottom,
                });
                x += prev_w + metrics.pagination_gap;
                f.page = Some(RECT {
                    left: x,
                    top: text_top,
                    right: x + page_w,
                    bottom: text_bottom,
                });
                x += page_w + metrics.pagination_gap;
                f.next = Some(RECT {
                    left: x,
                    top: text_top,
                    right: x + next_w,
                    bottom: text_bottom,
                });
            }
            if show_hint_rect {
                let hw = hint_w.min(footer_inner).max(0);
                let right = width - metrics.pad_x;
                f.hints = Some(RECT {
                    left: right - hw,
                    top: text_top,
                    right,
                    bottom: text_bottom,
                });
            }
            footer = Some(f);
            footer_top + metrics.footer_h
        } else if rows.is_empty() {
            metrics.header_h + metrics.top_gap
        } else {
            content_bottom + metrics.bottom_pad
        };
        layout.width = width;
        layout.height = height;
        layout.header_h = metrics.header_h;
        layout.rows = rows;
        layout.footer = footer;
        fonts.delete();
        layout
    }
}

unsafe fn paint_candidates(inner: &UiState, dc: HDC, w: i32, h: i32) {
    unsafe {
        let s = inner.candidate_scale.clamp(0.8, 1.6);
        let theme = inner.theme.clone();
        let pal = inner.palette;
        let show_comments = inner.show_comments;
        let layout = inner.candidate_layout.clone();
        let snap = inner.snapshot.clone();
        let fonts = Fonts::new_themed(dc, s, inner.candidate_font.as_deref(), &theme);
        let roles = CandidatePalette::from_theme(&theme);
        let metrics = candidate_metrics(&theme, s);
        let divider = theme.spec.shape.divider;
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
        let page_no = snap.menu.as_ref().map(|m| m.page_no).unwrap_or(0);
        let show_badge = badge_visible(theme.brand, page_no);
        let badge_text = format!("{} · {}", schema_name, mode);
        let badge_w = if show_badge {
            measure(dc, fonts.badge, &badge_text) + metrics.badge_pad_x * 2
        } else {
            0
        };
        let bar_top = ((layout.header_h - metrics.accent_bar_h) / 2).max(0);
        let bar = RECT {
            left: metrics.accent_bar_x,
            top: bar_top,
            right: metrics.accent_bar_x + metrics.accent_bar_w,
            bottom: bar_top + metrics.accent_bar_h,
        };
        let bar_radius = if metrics.cell_radius > 0 {
            (metrics.accent_bar_w / 2).max(1)
        } else {
            0
        };
        fill_round(dc, bar, bar_radius, pal.accent);
        let badge_top = ((layout.header_h - metrics.badge_h) / 2).max(0);
        let badge_rect = RECT {
            left: w - metrics.pad_x - badge_w,
            top: badge_top,
            right: w - metrics.pad_x,
            bottom: badge_top + metrics.badge_h,
        };
        if show_badge {
            fill_round(dc, badge_rect, metrics.badge_radius, pal.surface);
            draw_text(
                dc,
                fonts.badge,
                pal.accent,
                badge_rect,
                &badge_text,
                F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
            );
        }
        let preedit = snap
            .composition
            .as_ref()
            .map(|c| c.preedit.clone())
            .unwrap_or_else(|| snap.input.clone());
        let preedit_highlight = snap
            .composition
            .as_ref()
            .and_then(|c| preedit_highlight_range(&c.preedit, c.sel_start, c.sel_end));
        let preedit_rect = RECT {
            left: metrics.preedit_left,
            top: 0,
            right: if show_badge {
                badge_rect.left - metrics.preedit_right_gap
            } else {
                w - metrics.pad_x
            },
            bottom: layout.header_h,
        };
        draw_preedit(
            dc,
            fonts.preedit,
            preedit_rect,
            layout.header_h,
            &metrics,
            &preedit,
            preedit_highlight,
            &roles,
        );
        if divider && !layout.rows.is_empty() {
            fill_solid(
                dc,
                RECT {
                    left: metrics.pad_x,
                    top: layout.header_h - 1,
                    right: w - metrics.pad_x,
                    bottom: layout.header_h,
                },
                pal.border,
            );
        }
        if let Some(menu) = &snap.menu {
            let any_comment = show_comments
                && menu
                    .candidates
                    .iter()
                    .any(|c| !clean_comment(&c.comment).is_empty());
            let below_comments = any_comment && theme.comment_layout == CommentLayout::Below;
            let inline_comments = any_comment && theme.comment_layout == CommentLayout::Inline;
            let outline_w = ((1.5 * s).round() as i32).max(1);
            let left_bar_w = (3.0 * s).round().max(2.0) as i32;
            let underline_h = (2.0 * s).round().max(1.0) as i32;
            let strong_selected = selection_uses_strong(theme.selection);
            let mut idx = 0usize;
            for row in &layout.rows {
                for rect in row {
                    let Some(c) = menu.candidates.get(idx) else {
                        idx += 1;
                        continue;
                    };
                    let hi = idx == menu.highlighted;
                    let label = if theme.show_labels {
                        display_label(&c.label, idx)
                    } else {
                        String::new()
                    };
                    let label_w = if theme.show_labels {
                        measure(dc, fonts.label, &label)
                    } else {
                        0
                    };
                    let text_x = rect.left
                        + metrics.cell_pad_left
                        + label_w
                        + if theme.show_labels {
                            metrics.label_gap
                        } else {
                            0
                        };
                    let text_right = rect.right - metrics.cell_pad_right;
                    let text_strong = hi && strong_selected;
                    let text_font = styled_candidate_font(&fonts, &c.text, text_strong);
                    let text_color = if hi {
                        roles.selected_candidate_text
                    } else {
                        roles.candidate_text
                    };
                    let comment = clean_comment(&c.comment);
                    let has_comment = show_comments && !comment.is_empty();

                    // Selection chrome before the glyphs. Fill uses the plate;
                    // Outline/LeftBar add a border/bar; Underline adds a line
                    // after text; Minimal uses weight/accent only.
                    if hi {
                        match theme.selection {
                            SelectionStyle::Fill => {
                                fill_round(dc, *rect, metrics.cell_radius, pal.highlight)
                            }
                            SelectionStyle::Outline => {
                                fill_round(
                                    dc,
                                    *rect,
                                    metrics.cell_radius,
                                    themed_subtle(&theme, 0.68),
                                );
                                let inset = (outline_w / 2).max(1);
                                let border_rect = RECT {
                                    left: rect.left + inset,
                                    top: rect.top + inset,
                                    right: rect.right - inset,
                                    bottom: rect.bottom - inset,
                                };
                                stroke_round(
                                    dc,
                                    border_rect,
                                    (metrics.cell_radius - inset).max(0),
                                    outline_w,
                                    roles.selection_border,
                                );
                            }
                            SelectionStyle::LeftBar => {
                                fill_round(
                                    dc,
                                    *rect,
                                    metrics.cell_radius,
                                    themed_subtle(&theme, 0.58),
                                );
                                let bar_left =
                                    rect.left + (metrics.cell_pad_left - left_bar_w - 2).max(2);
                                let bar_inset_y = (7.0 * s).round() as i32;
                                let bar_rect = RECT {
                                    left: bar_left,
                                    top: rect.top + bar_inset_y,
                                    right: bar_left + left_bar_w,
                                    bottom: rect.bottom - bar_inset_y,
                                };
                                fill_round(
                                    dc,
                                    bar_rect,
                                    (left_bar_w / 2).max(1),
                                    roles.selection_mark,
                                );
                            }
                            SelectionStyle::Underline => {
                                fill_round(
                                    dc,
                                    *rect,
                                    metrics.cell_radius,
                                    themed_subtle(&theme, 0.86),
                                );
                            }
                            SelectionStyle::Minimal => {}
                        }
                    }
                    if theme.show_labels {
                        let lr = RECT {
                            left: rect.left + metrics.cell_pad_left,
                            top: rect.top + metrics.label_top,
                            right: rect.right,
                            bottom: rect.bottom,
                        };
                        draw_text(
                            dc,
                            fonts.label,
                            if hi {
                                roles.selected_label
                            } else {
                                roles.label
                            },
                            lr,
                            &label,
                            F_SINGLE | F_LEFT | F_NOPREFIX,
                        );
                    }
                    let tr = RECT {
                        left: text_x,
                        top: rect.top
                            + if below_comments {
                                metrics.text_top_comment
                            } else {
                                metrics.text_top_plain
                            },
                        right: text_right,
                        bottom: if below_comments {
                            rect.top + metrics.text_bottom_comment
                        } else {
                            rect.bottom
                        },
                    };
                    draw_text(
                        dc,
                        text_font,
                        text_color,
                        tr,
                        &c.text,
                        F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
                    );
                    if inline_comments {
                        if has_comment {
                            let measured_text = measure(dc, text_font, &c.text);
                            let comment_left =
                                (text_x + measured_text + metrics.comment_gap).min(text_right);
                            let cr = RECT {
                                left: comment_left,
                                top: tr.top,
                                right: text_right,
                                bottom: tr.bottom,
                            };
                            if cr.right - cr.left >= (8.0 * s).round() as i32 {
                                draw_text(
                                    dc,
                                    fonts.comment,
                                    if hi {
                                        roles.selected_comment
                                    } else {
                                        roles.comment
                                    },
                                    cr,
                                    &comment,
                                    F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
                                );
                            }
                        }
                    } else if below_comments && has_comment {
                        let cr = RECT {
                            left: text_x,
                            top: rect.top + metrics.comment_top,
                            right: text_right,
                            bottom: rect.top + metrics.comment_bottom,
                        };
                        draw_text(
                            dc,
                            fonts.comment,
                            if hi {
                                roles.selected_comment
                            } else {
                                roles.comment
                            },
                            cr,
                            &comment,
                            F_SINGLE | F_VCENTER | F_LEFT | F_NOPREFIX | F_END_ELLIPSIS,
                        );
                    }
                    if hi && theme.selection == SelectionStyle::Underline {
                        let measured_text = measure(dc, text_font, &c.text);
                        let ux2 = (text_x + measured_text)
                            .max(text_x + (4.0 * s).round() as i32)
                            .min(text_right);
                        let uy = if below_comments {
                            rect.top + metrics.text_bottom_comment - (2.0 * s).round() as i32
                        } else {
                            rect.bottom - metrics.underline_inset
                        };
                        let uy = uy.max(rect.top).min(rect.bottom - underline_h);
                        fill_solid(
                            dc,
                            RECT {
                                left: text_x,
                                top: uy,
                                right: ux2,
                                bottom: uy + underline_h,
                            },
                            roles.selection_mark,
                        );
                    }
                    idx += 1;
                }
            }
        }
        if let Some(footer) = &layout.footer {
            if divider {
                fill_solid(
                    dc,
                    RECT {
                        left: metrics.pad_x,
                        top: footer.top,
                        right: w - metrics.pad_x,
                        bottom: footer.top + 1,
                    },
                    pal.border,
                );
            }
            if let Some(r) = footer.prev {
                draw_text(
                    dc,
                    fonts.label,
                    if footer.prev_enabled {
                        roles.previous_page
                    } else {
                        pal.muted
                    },
                    r,
                    "‹",
                    F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
                );
            }
            if let Some(r) = footer.page {
                draw_text(
                    dc,
                    fonts.label,
                    pal.secondary,
                    r,
                    &format!("第 {} 页", footer.page_no + 1),
                    F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
                );
            }
            if let Some(r) = footer.next {
                draw_text(
                    dc,
                    fonts.label,
                    if footer.next_enabled {
                        roles.next_page
                    } else {
                        pal.muted
                    },
                    r,
                    "›",
                    F_SINGLE | F_VCENTER | F_CENTER | F_NOPREFIX,
                );
            }
            if let Some(r) = footer.hints {
                draw_text(
                    dc,
                    fonts.hint,
                    pal.secondary,
                    r,
                    HINT_TEXT,
                    F_SINGLE | F_VCENTER | F_RIGHT | F_NOPREFIX | F_END_ELLIPSIS,
                );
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

unsafe fn paint_menu(inner: &UiState, dc: HDC, uiw: i32, _h: i32) {
    unsafe {
        let s = inner.candidate_scale.clamp(0.85, 1.25).min(1.05);
        let model = inner.menu.clone();
        let layout = inner.menu_layout.clone();
        let pal = inner.palette;
        let selected = inner.menu_selected;
        let fonts = Fonts::new(dc, s * 1.06, inner.candidate_font.as_deref());
        let Some(model) = model else {
            fonts.delete();
            return;
        };
        let width = uiw.max(layout.width);
        let pad = (20.0 * s).round() as i32;
    // Brand motif: three rising accent bars, a quiet nod to the "@" in Imee's Rime roots.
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
            "IMEE · 状态菜单",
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

fn update_window_geometry(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, radius: i32) {
    unsafe {
        apply_window_region(hwnd, w, h, radius);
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

/// Remove `WS_EX_LAYERED` and flush the frame style. Used both when leaving a
/// glass theme and as an opaque fallback if the layered attribute is rejected.
unsafe fn drop_layered_style(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as usize;
        if ex & WS_EX_LAYERED.0 as usize == 0 {
            return;
        }
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            (ex & !(WS_EX_LAYERED.0 as usize)) as isize,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_NOOWNERZORDER
                | SWP_FRAMECHANGED,
        );
    }
}

/// Render (or reuse) the candidate backdrop pixels. Image/Wallpaper backdrops
/// are rendered at the exact window width/height and candidate scale; the
/// Acrylic fallback is a fixed-size blurred wallpaper sample stretched to the
/// panel and cached across width changes, so typing does not re-decode or
/// re-blur the wallpaper whenever candidate widths differ. A failed decode is
/// cached too, so a broken asset falls back to the theme colour without
/// retrying every frame.
fn refresh_candidate_backdrop(inner: &mut UiState, width: i32, height: i32, scale: f32) {
    let mode = backdrop_paint_mode(&inner.backdrop, &inner.theme);
    let key = candidate_backdrop_cache_key(&inner.backdrop, &inner.theme, width, height, scale);
    if inner
        .candidate_backdrop
        .as_ref()
        .is_some_and(|cache| cache.key == key)
    {
        return;
    }
    let width = width.max(1);
    let height = height.max(1);
    let (rendered, error) = match mode {
        BackdropPaintMode::Solid => (None, None),
        BackdropPaintMode::Image => match imee_core::background::render_backdrop(
            &inner.backdrop,
            &inner.theme.spec,
            width as u32,
            height as u32,
            scale,
        ) {
            Ok(pixels) => (Some(pixels), None),
            Err(reason) => {
                crate::broker_log(
                    &inner.paths,
                    &format!("candidate background fallback to solid: {reason}"),
                );
                (None, Some(reason))
            }
        },
        BackdropPaintMode::Acrylic => match imee_core::background::render_preview_acrylic(
            &inner.backdrop,
            &inner.theme.spec,
            ACRYLIC_PREVIEW_WIDTH,
            ACRYLIC_PREVIEW_HEIGHT,
            1.0,
        ) {
            Ok(pixels) => (Some(pixels), None),
            Err(reason) => {
                // No wallpaper available: layered alpha over the flat theme
                // colour still provides the soft-glass fallback.
                crate::broker_log(
                    &inner.paths,
                    &format!("candidate acrylic preview fallback to layered colour: {reason}"),
                );
                (None, Some(reason))
            }
        },
    };
    inner.candidate_backdrop = Some(CandidateBackdropCache {
        key,
        rendered,
        error,
    });
}

/// Dynamically resolve and call `SetWindowCompositionAttribute` from user32.
/// Returns false when the undocumented export is missing or the call is
/// rejected; the caller keeps the layered-alpha fallback.
unsafe fn set_window_composition_accent(hwnd: HWND, state: i32, gradient_color: u32) -> bool {
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return false;
        };
        if user32.0.is_null() {
            return false;
        }
        let Some(addr) = GetProcAddress(user32, PCSTR(b"SetWindowCompositionAttribute\0".as_ptr()))
        else {
            return false;
        };
        let func: SetWindowCompositionAttributeFn = std::mem::transmute(addr);
        let mut policy = AccentPolicy {
            accent_state: state,
            accent_flags: 0,
            gradient_color,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: &mut policy as *mut _ as *mut c_void,
            cb_data: size_of::<AccentPolicy>(),
        };
        func(hwnd, &mut data) != 0
    }
}

/// Apply (or clear) the native DWM accent policy. Native acrylic is opt-in via
/// `IMEE_NATIVE_ACRYLIC`: on Windows 11 build 26300 the undocumented
/// `ACCENT_ENABLE_ACRYLICBLURBEHIND` (and blur-behind) path made the GDI client
/// content invisible, with or without a layered window. The default path is
/// therefore layered alpha + the blurred-wallpaper fallback, and `None` always
/// clears any accent so switching to Solid/Image cannot leave a tint behind.
unsafe fn apply_candidate_accent(hwnd: HWND, plan: Option<AcrylicAccent>) {
    unsafe {
        match plan {
            Some(plan) => {
                if !set_window_composition_accent(hwnd, plan.state, plan.gradient_color) {
                    // Try the older blur-behind accent before giving up;
                    // WS_EX_LAYERED alpha still keeps a soft glass effect.
                    let _ = set_window_composition_accent(
                        hwnd,
                        ACCENT_ENABLE_BLURBEHIND,
                        plan.gradient_color,
                    );
                }
            }
            None => {
                let _ = set_window_composition_accent(hwnd, ACCENT_DISABLED, 0);
            }
        }
    }
}

/// Only the Acrylic fallback without a wallpaper sample uses a whole-window
/// alpha through `WS_EX_LAYERED`. A rendered wallpaper sample is painted opaque
/// (no layered window), and Solid/Image backgrounds and the status menu stay
/// fully opaque too. When leaving the layered fallback, alpha is reset to 255
/// before the style is removed so a failed update cannot leave a translucent
/// window behind.
unsafe fn apply_candidate_alpha(
    hwnd: HWND,
    backdrop: &ResolvedBackdrop,
    theme: &ResolvedTheme,
    preview_available: bool,
) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as usize;
        let layered = ex & WS_EX_LAYERED.0 as usize != 0;
        match window_alpha_for(backdrop, theme, preview_available) {
            Some(alpha) => {
                if !layered {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | WS_EX_LAYERED.0 as usize) as isize);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_NOZORDER
                            | SWP_NOACTIVATE
                            | SWP_NOOWNERZORDER
                            | SWP_FRAMECHANGED,
                    );
                }
                if SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA).is_err() {
                    // A layered window without attributes may not paint at all;
                    // fall back to the opaque appearance instead of risking an
                    // invisible candidate popup.
                    drop_layered_style(hwnd);
                }
            }
            None => {
                if layered {
                    // Fully opaque first, then drop the layered style.
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                    drop_layered_style(hwnd);
                }
            }
        }
    }
}

/// Update layout, place under the caret (flipping above when near the screen edge) and show.
pub fn show_candidate_window(inner: &mut UiState) -> bool {
    let s = inner.candidate_scale.clamp(0.8, 1.6);
    let radius = candidate_metrics(&inner.theme, s).panel_radius;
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
                radius,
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
    refresh_candidate_backdrop(inner, layout.width, layout.height, s);
    // A successfully rendered Acrylic wallpaper sample is painted opaque; only
    // its absence falls back to layered alpha over the flat theme colour.
    let preview_available = inner
        .candidate_backdrop
        .as_ref()
        .is_some_and(|cache| cache.rendered.is_some());
    let (x, y) = if let Some(dock) = inner.preview_dock {
        place_preview_in_dock(dock, layout.width, layout.height, work)
    } else {
        clamp_to_work(anchor, 6, layout.width, layout.height)
    };
    // Native DWM acrylic is opt-in: on the current Win11 build the undocumented
    // accent path hid the GDI client content. The default path never touches
    // SetWindowCompositionAttribute; it paints the opaque blurred-wallpaper
    // sample, or layered alpha when no sample is available.
    let native_acrylic = std::env::var_os("IMEE_NATIVE_ACRYLIC").is_some();
    unsafe {
        apply_candidate_alpha(hwnd, &inner.backdrop, &inner.theme, preview_available);
        if native_acrylic {
            apply_candidate_accent(
                hwnd,
                acrylic_accent_plan(&inner.backdrop, &inner.theme, preview_available),
            );
        }
        apply_window_frame_style(hwnd, radius, Some(inner.theme.spec.shape.shadow_strength));
    }
    update_window_geometry(hwnd, x, y, layout.width, layout.height, radius);
    true
}

/// Centre a finished candidate layout in the settings-owned preview stage.
/// If the real popup is wider than the reserved stage, keep its right edge on
/// the stage so it grows left into the content margin rather than covering the
/// preview rail heading or extending past the settings window. The result is
/// clamped to the same monitor work area as a real candidate. This function
/// only chooses coordinates; the pixels still come from the shared draw path.
fn place_preview_in_dock(dock: RECT, w: i32, h: i32, work: RECT) -> (i32, i32) {
    let dw = (dock.right - dock.left).max(1);
    let dh = (dock.bottom - dock.top).max(1);
    let mut x = if w <= dw {
        dock.left + (dw - w) / 2
    } else {
        dock.right - w
    };
    let mut y = if h <= dh {
        dock.top + (dh - h) / 2
    } else {
        dock.top
    };
    let min_x = work.left + 8;
    let max_x = (work.right - w - 8).max(min_x);
    x = x.clamp(min_x, max_x);
    let min_y = work.top + 8;
    let max_y = (work.bottom - h - 8).max(min_y);
    y = y.clamp(min_y, max_y);
    (x, y)
}

/// Paint the exact same candidate layout into a top-down 32-bpp DIB for the
/// TSF-owned presenter. Layout, anchor policy, theme and GDI painting remain
/// in this disposable renderer; TSF receives only geometry and pixels.
pub struct PresenterFrame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub radius: i32,
    pub pixels: Vec<u8>,
}

pub fn render_candidate_frame(inner: &mut UiState) -> Option<PresenterFrame> {
    let s = inner.candidate_scale.clamp(0.8, 1.6);
    let radius = candidate_metrics(&inner.theme, s).panel_radius;
    let caret = inner.caret_rect();
    let anchor = (caret.left, caret.bottom);
    let work = work_area_for(anchor, (0, 0));
    let available_width = (work.right - work.left - 16).max(240);
    let null_hwnd = HWND(ptr::null_mut());
    let screen = unsafe { GetDC(null_hwnd) };
    let layout = layout_candidate(inner, screen, available_width);
    unsafe {
        ReleaseDC(null_hwnd, screen);
    }
    if layout.width <= 0 || layout.height <= 0 {
        return None;
    }
    inner.candidate_layout = layout.clone();
    refresh_candidate_backdrop(inner, layout.width, layout.height, s);
    let (x, y) = if let Some(dock) = inner.preview_dock {
        place_preview_in_dock(dock, layout.width, layout.height, work)
    } else {
        clamp_to_work(anchor, 6, layout.width, layout.height)
    };
    let width = layout.width;
    let height = layout.height;
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = width;
    // Negative height keeps the DIB top-down so the TSF presenter can pass
    // the copied bytes straight to StretchDIBits.
    bmi.bmiHeader.biHeight = -height;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut bits: *mut c_void = ptr::null_mut();
    let screen = unsafe { GetDC(null_hwnd) };
    let mem = unsafe { CreateCompatibleDC(screen) };
    let bitmap = match unsafe {
        CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
    } {
        Ok(bitmap) if !bits.is_null() => bitmap,
        _ => {
            unsafe {
                let _ = DeleteDC(mem);
                ReleaseDC(null_hwnd, screen);
            }
            return None;
        }
    };
    let old = unsafe { SelectObject(mem, HGDIOBJ(bitmap.0)) };
    unsafe {
        paint_surface(inner, mem, width, height, false);
    }
    let len = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    let mut pixels = vec![0u8; len];
    unsafe {
        ptr::copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), len);
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem);
        ReleaseDC(null_hwnd, screen);
    }
    Some(PresenterFrame {
        x,
        y,
        width,
        height,
        radius,
        pixels,
    })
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
                MENU_RADIUS,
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
    update_window_geometry(hwnd, x, y, layout.width, layout.height, MENU_RADIUS);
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

#[cfg(test)]
mod tests {
    use super::*;
    use imee_core::appearance::{
        BackgroundFit, BackgroundKind, SystemAppearance, ThemeBackground, ThemeSettings,
        resolve_backdrop, resolve_theme,
    };
    use imee_core::config::AppPaths;
    use std::path::PathBuf;

    fn resolved(id: &str) -> ResolvedTheme {
        let mut settings = ThemeSettings::default();
        settings.id = id.into();
        settings.auto_scheme = false;
        resolve_theme(&settings, SystemAppearance::default())
    }

    fn with_settings(mut settings: ThemeSettings) -> ResolvedTheme {
        settings.auto_scheme = false;
        resolve_theme(&settings, SystemAppearance::default())
    }

    fn test_paths(tag: &str) -> AppPaths {
        let dir = std::env::temp_dir().join(format!("imee-host-bg-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        AppPaths::new(dir)
    }

    fn image_backdrop(path: PathBuf, theme: &ResolvedTheme) -> ResolvedBackdrop {
        ResolvedBackdrop {
            source: BackdropSource::Image(path),
            fit: BackgroundFit::Cover,
            opacity: 0.82,
            blur: 0.0,
            tint: 0.58,
            tint_color: theme.spec.palette.bg,
            auto_readability: true,
            fallback_reason: None,
        }
    }

    fn row_counts(plan: &RowPlan) -> Vec<usize> {
        plan.rows.iter().map(Vec::len).collect()
    }

    fn row_indices(plan: &RowPlan, row: usize) -> Vec<usize> {
        plan.rows[row].iter().map(|(index, _)| *index).collect()
    }

    fn cell(width: i32) -> CellPlan {
        CellPlan {
            width,
            ..Default::default()
        }
    }

    #[test]
    fn comfortable_default_geometry_keeps_pre_theme_baseline() {
        let m = candidate_metrics(&resolved("ink"), 1.0);
        // Existing comfortable geometry: 46px header, 48/64px rows, 16px pad.
        assert_eq!(m.header_h, 46);
        assert_eq!(m.row_h, 48);
        assert_eq!(m.row_h_comment, 64);
        assert_eq!(m.pad_x, 16);
        assert_eq!(m.cell_chrome, 26);
        assert_eq!(m.label_gap, 5);
        assert_eq!(m.gap, 2);
        assert_eq!(m.top_gap, 6);
        assert_eq!(m.bottom_pad, 8);
        // Two comment bands keep the old 4/39 and 41/61 offsets.
        assert_eq!(m.text_top_comment, 4);
        assert_eq!(m.text_bottom_comment, 39);
        assert_eq!(m.comment_top, 41);
        assert_eq!(m.comment_bottom, 61);
        assert_eq!(m.footer_h, 32);
        assert_eq!(m.panel_radius, 11);
        assert_eq!(m.cell_radius, 10);
        assert_eq!(m.border_w, 1);
        assert_eq!(m.accent_bar_h, 20);
    }

    #[test]
    fn compact_density_reduces_header_rows_gap_and_padding() {
        let comfortable = candidate_metrics(&resolved("ink"), 1.0);
        let mut settings = ThemeSettings::default();
        settings.id = "ink".into();
        settings.density = "compact".into();
        let compact = candidate_metrics(&with_settings(settings), 1.0);
        assert!(compact.header_h < comfortable.header_h);
        assert!(compact.row_h < comfortable.row_h);
        assert!(compact.row_h_comment < comfortable.row_h_comment);
        assert!(compact.top_gap < comfortable.top_gap);
        assert!(compact.gap < comfortable.gap);
        assert!(compact.pad_x < comfortable.pad_x);
        assert!(compact.cell_chrome < comfortable.cell_chrome);
        assert!(compact.footer_h < comfortable.footer_h);
        // Typography is density-independent.
        assert_eq!(compact.accent_bar_h, comfortable.accent_bar_h);
        assert_eq!(compact.header_h, 36);
        assert_eq!(compact.row_h, 38);
        assert_eq!(compact.row_h_comment, 50);
    }

    #[test]
    fn geometry_and_fonts_respect_global_candidate_scale() {
        let theme = resolved("ink");
        let base = candidate_metrics(&theme, 1.0);
        let scaled = candidate_metrics(&theme, 1.25);
        for (small, large) in [
            (base.header_h, scaled.header_h),
            (base.row_h, scaled.row_h),
            (base.row_h_comment, scaled.row_h_comment),
            (base.pad_x, scaled.pad_x),
            (base.cell_chrome, scaled.cell_chrome),
            (base.footer_h, scaled.footer_h),
            (base.panel_radius, scaled.panel_radius),
            (base.cell_pad_left, scaled.cell_pad_left),
        ] {
            assert!(large > small, "{small} -> {large}");
        }
        assert_eq!(base.cell_pad_left, 12);
        assert_eq!(scaled.cell_pad_left, 15);
        assert_eq!(base.row_h, 48);
        assert_eq!(scaled.row_h, 60);
        assert_eq!(candidate_metrics(&theme, 1.6).border_w, 2);
        // Out-of-range scales clamp instead of producing invisible geometry.
        assert_eq!(
            candidate_metrics(&theme, 99.0),
            candidate_metrics(&theme, 1.6)
        );
        assert_eq!(
            candidate_metrics(&theme, f32::NAN),
            candidate_metrics(&theme, 1.0)
        );
        // Font pixel heights use the same global scale and an 8px floor.
        assert_eq!(font_px(22.0, 1.0), -22);
        assert_eq!(font_px(22.0, 1.25), -28);
        assert_eq!(font_px(4.0, 1.0), -8);
    }

    #[test]
    fn shape_tokens_drive_radius_and_border_style() {
        let pixel = candidate_metrics(&resolved("pixel"), 1.0);
        assert_eq!(pixel.panel_radius, 0);
        assert_eq!(pixel.cell_radius, 0);
        assert_eq!(pixel.border_w, 2);
        assert_eq!(pixel.badge_radius, 0);
        assert_eq!(pixel.shadow_strength, 0.0);

        let glass = candidate_metrics(&resolved("frosted"), 1.0);
        assert_eq!(glass.panel_radius, 14);
        assert_eq!(glass.cell_radius, 10);
        assert!(glass.shadow_strength > 0.0);

        let classic = candidate_metrics(&resolved("ink"), 1.0);
        assert_eq!(classic.panel_radius, 11);
        assert_eq!(classic.cell_radius, 10);
        assert_eq!(classic.border_w, 1);
    }

    #[test]
    fn every_builtin_theme_has_sane_metrics_at_scale_extremes() {
        for spec in imee_core::appearance::builtin_themes() {
            let mut settings = ThemeSettings::default();
            settings.id = spec.id.clone();
            let theme = with_settings(settings);
            for scale in [0.8, 1.0, 1.6] {
                let m = candidate_metrics(&theme, scale);
                assert!(m.header_h > 0 && m.row_h > 0, "{} @{scale}", spec.id);
                assert!(m.row_h_comment >= m.row_h, "{} @{scale}", spec.id);
                assert!(m.footer_h > 0 && m.badge_h > 0, "{} @{scale}", spec.id);
                assert!(m.accent_bar_h > 0, "{} @{scale}", spec.id);
                assert!(
                    m.panel_radius >= 0 && m.cell_radius >= 0,
                    "{} @{scale}",
                    spec.id
                );
                assert!(m.border_w >= 1, "{} @{scale}", spec.id);
                assert!(
                    m.text_bottom_comment > m.text_top_comment,
                    "{} @{scale}",
                    spec.id
                );
                assert!(
                    m.comment_top >= m.text_bottom_comment,
                    "{} @{scale}",
                    spec.id
                );
                assert!(m.comment_bottom <= m.row_h_comment, "{} @{scale}", spec.id);
                assert!(m.underline_inset + 1 <= m.row_h, "{} @{scale}", spec.id);
            }
        }
    }

    #[test]
    fn high_contrast_uses_a_heavier_panel_border() {
        let mut settings = ThemeSettings::default();
        settings.id = "ink".into();
        settings.force_high_contrast = true;
        let hc = with_settings(settings);
        assert!(hc.high_contrast);
        assert_eq!(hc.selected_id, "daylight_hc");
        assert!(candidate_metrics(&hc, 1.0).border_w >= 2);
    }

    #[test]
    fn acrylic_policy_and_native_plan_follow_the_resolved_backdrop() {
        let paths = test_paths("acrylic-policy");
        let mut settings = ThemeSettings::default();
        settings.id = "frosted".into();
        settings.auto_scheme = false;
        let theme = resolve_theme(&settings, SystemAppearance::default());
        let backdrop = resolve_backdrop(&theme, &paths);
        assert!(backdrop.is_acrylic());
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Acrylic
        );
        // With a rendered wallpaper sample the panel is opaque: layering it as
        // well would double-expose the live desktop behind the blurred sample.
        assert_eq!(window_alpha_for(&backdrop, &theme, true), None);
        assert_eq!(acrylic_accent_plan(&backdrop, &theme, true), None);
        // Only without a sample does layered alpha take over (0.86 * 255).
        assert_eq!(window_alpha_for(&backdrop, &theme, false), Some(219));
        let plan = acrylic_accent_plan(&backdrop, &theme, false).expect("native acrylic plan");
        assert_eq!(plan.state, ACCENT_ENABLE_ACRYLICBLURBEHIND);
        assert_eq!((plan.gradient_color >> 24) as u8, 57); // tint 0.30 * 0.75
        let p = &theme.spec.palette;
        assert_eq!((plan.gradient_color & 0xff) as u8, p.bg.r);
        assert_eq!(((plan.gradient_color >> 8) & 0xff) as u8, p.bg.g);
        assert_eq!(((plan.gradient_color >> 16) & 0xff) as u8, p.bg.b);

        let mut reduced = SystemAppearance::default();
        reduced.reduce_transparency = true;
        let theme_r = resolve_theme(&settings, reduced);
        let backdrop_r = resolve_backdrop(&theme_r, &paths);
        assert!(backdrop_r.is_solid());
        assert_eq!(
            backdrop_paint_mode(&backdrop_r, &theme_r),
            BackdropPaintMode::Solid
        );
        assert_eq!(window_alpha_for(&backdrop_r, &theme_r, false), None);
        assert_eq!(acrylic_accent_plan(&backdrop_r, &theme_r, false), None);

        let mut high_contrast = SystemAppearance::default();
        high_contrast.high_contrast = true;
        let theme_hc = resolve_theme(&settings, high_contrast);
        let backdrop_hc = resolve_backdrop(&theme_hc, &paths);
        assert!(backdrop_hc.is_solid());
        assert_eq!(window_alpha_for(&backdrop_hc, &theme_hc, false), None);
        assert_eq!(acrylic_accent_plan(&backdrop_hc, &theme_hc, false), None);

        let ink = resolved("ink");
        let ink_backdrop = resolve_backdrop(&ink, &paths);
        assert!(ink_backdrop.is_solid());
        assert_eq!(window_alpha_for(&ink_backdrop, &ink, false), None);
        assert_eq!(acrylic_accent_plan(&ink_backdrop, &ink, false), None);

        // A Classic theme switched to Acrylic still gets the soft-glass alpha.
        let mut classic_acrylic = resolved("ink");
        classic_acrylic.spec.background = ThemeBackground::acrylic();
        let ca_backdrop = resolve_backdrop(&classic_acrylic, &paths);
        assert!(ca_backdrop.is_acrylic());
        assert_eq!(
            backdrop_paint_mode(&ca_backdrop, &classic_acrylic),
            BackdropPaintMode::Acrylic
        );
        assert_eq!(window_alpha_for(&ca_backdrop, &classic_acrylic, true), None);
        assert_eq!(
            window_alpha_for(&ca_backdrop, &classic_acrylic, false),
            Some(219)
        );
        assert_eq!(
            acrylic_accent_plan(&ca_backdrop, &classic_acrylic, false)
                .unwrap()
                .state,
            ACCENT_ENABLE_ACRYLICBLURBEHIND
        );
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn custom_glass_theme_with_solid_background_stays_opaque() {
        let paths = test_paths("glass-solid");
        let mut theme = resolved("frosted");
        // Built-in Glass themes ship background.kind=Acrylic; a custom Glass
        // theme may deliberately choose Solid and must get no layered alpha.
        theme.spec.background = ThemeBackground::default();
        assert_eq!(theme.spec.background.kind, BackgroundKind::Solid);
        let backdrop = resolve_backdrop(&theme, &paths);
        assert!(backdrop.is_solid());
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Solid
        );
        assert_eq!(window_alpha_for(&backdrop, &theme, true), None);
        assert_eq!(window_alpha_for(&backdrop, &theme, false), None);
        assert_eq!(acrylic_accent_plan(&backdrop, &theme, true), None);
        assert_eq!(acrylic_accent_plan(&backdrop, &theme, false), None);
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn resolve_backdrop_falls_back_for_missing_image_assets() {
        let paths = test_paths("missing-image");
        let mut theme = resolved("ink");
        theme.spec.background = ThemeBackground {
            kind: BackgroundKind::Image,
            image: Some("does-not-exist.png".into()),
            fit: BackgroundFit::Cover,
            opacity: 0.9,
            blur: 0.0,
            tint: 0.3,
            tint_color: None,
            auto_readability: true,
        };
        let backdrop = resolve_backdrop(&theme, &paths);
        assert!(backdrop.is_solid());
        assert!(backdrop.fallback_reason.is_some());
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Solid
        );
        assert_eq!(window_alpha_for(&backdrop, &theme, false), None);
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn backdrop_cache_key_strategy_matches_render_mode() {
        let paths = test_paths("cache-strategy");
        let mut settings = ThemeSettings::default();
        settings.id = "frosted".into();
        settings.auto_scheme = false;
        let theme = resolve_theme(&settings, SystemAppearance::default());
        let acrylic = resolve_backdrop(&theme, &paths);
        assert!(acrylic.is_acrylic());
        let small = candidate_backdrop_cache_key(&acrylic, &theme, 420, 180, 1.0);
        let larger = candidate_backdrop_cache_key(&acrylic, &theme, 700, 260, 1.25);
        // The blurred wallpaper fallback is a fixed-size preview, so panel size
        // and scale changes reuse the cache; a theme change still invalidates.
        assert_eq!(small, larger);
        let mut night = theme.clone();
        night.selected_id = "frosted_night".into();
        night.spec.palette.bg = Rgb::new(1, 2, 3);
        assert_ne!(
            small,
            candidate_backdrop_cache_key(&acrylic, &night, 420, 180, 1.0)
        );

        // Real image backdrops are rendered at the exact panel size + scale.
        let ink = resolved("ink");
        let image = image_backdrop(PathBuf::from("x.png"), &ink);
        let image_key = candidate_backdrop_cache_key(&image, &ink, 420, 180, 1.0);
        assert_ne!(
            image_key,
            candidate_backdrop_cache_key(&image, &ink, 421, 180, 1.0)
        );
        assert_ne!(
            image_key,
            candidate_backdrop_cache_key(&image, &ink, 420, 181, 1.0)
        );
        assert_ne!(
            image_key,
            candidate_backdrop_cache_key(&image, &ink, 420, 180, 1.25)
        );
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn image_backdrops_stay_opaque_images_except_in_high_contrast() {
        let mut theme = resolved("ink");
        let backdrop = image_backdrop(PathBuf::from("x.png"), &theme);
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Image
        );
        assert_eq!(window_alpha_for(&backdrop, &theme, true), None);
        assert_eq!(acrylic_accent_plan(&backdrop, &theme, true), None);
        assert_eq!(window_alpha_for(&backdrop, &theme, false), None);
        assert_eq!(acrylic_accent_plan(&backdrop, &theme, false), None);

        // RDP / reduced transparency keeps the opaque (already composited) image.
        theme.transparency_allowed = false;
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Image
        );
        assert_eq!(window_alpha_for(&backdrop, &theme, false), None);

        // High contrast always falls back to the solid theme colour.
        theme.high_contrast = true;
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Solid
        );

        theme.high_contrast = false;
        let solid = ResolvedBackdrop {
            source: BackdropSource::Solid,
            ..backdrop
        };
        assert_eq!(
            backdrop_paint_mode(&solid, &theme),
            BackdropPaintMode::Solid
        );
    }

    #[test]
    fn backdrop_cache_key_tracks_source_tokens_theme_and_size() {
        let paths = test_paths("cache-key");
        let bg_dir = paths.home.join("themes").join("backgrounds");
        std::fs::create_dir_all(&bg_dir).unwrap();
        let image = bg_dir.join("bg-test.png");
        std::fs::write(&image, b"first").unwrap();
        let theme = resolved("ink");
        let base = image_backdrop(image.clone(), &theme);
        let key = candidate_backdrop_key(&base, &theme, 420, 180, 1.0);
        assert_eq!(key, candidate_backdrop_key(&base, &theme, 420, 180, 1.0));
        assert_ne!(key, candidate_backdrop_key(&base, &theme, 421, 180, 1.0));
        assert_ne!(key, candidate_backdrop_key(&base, &theme, 420, 181, 1.0));
        assert_ne!(key, candidate_backdrop_key(&base, &theme, 420, 180, 1.25));

        let variants: Vec<ResolvedBackdrop> = vec![
            ResolvedBackdrop {
                fit: BackgroundFit::Tile,
                ..base.clone()
            },
            ResolvedBackdrop {
                fit: BackgroundFit::Contain,
                ..base.clone()
            },
            ResolvedBackdrop {
                opacity: 0.5,
                ..base.clone()
            },
            ResolvedBackdrop {
                blur: 4.0,
                ..base.clone()
            },
            ResolvedBackdrop {
                tint: 0.3,
                ..base.clone()
            },
            ResolvedBackdrop {
                tint_color: Rgb::new(1, 2, 3),
                ..base.clone()
            },
            ResolvedBackdrop {
                auto_readability: false,
                ..base.clone()
            },
            ResolvedBackdrop {
                source: BackdropSource::Image(bg_dir.join("other.png")),
                ..base.clone()
            },
        ];
        for variant in &variants {
            assert_ne!(key, candidate_backdrop_key(variant, &theme, 420, 180, 1.0));
        }

        let mut jade = theme.clone();
        jade.selected_id = "jade".into();
        assert_ne!(key, candidate_backdrop_key(&base, &jade, 420, 180, 1.0));
        let mut bg_changed = theme.clone();
        bg_changed.spec.palette.bg = Rgb::new(1, 2, 3);
        assert_ne!(
            key,
            candidate_backdrop_key(&base, &bg_changed, 420, 180, 1.0)
        );
        let mut text_changed = theme.clone();
        text_changed.spec.palette.text = Rgb::new(3, 2, 1);
        assert_ne!(
            key,
            candidate_backdrop_key(&base, &text_changed, 420, 180, 1.0)
        );

        // A replaced/edited asset invalidates the key via size + mtime.
        std::fs::write(&image, b"second-longer").unwrap();
        assert_ne!(key, candidate_backdrop_key(&base, &theme, 420, 180, 1.0));
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn image_backdrop_renders_through_the_shared_compositor() {
        // 2x2 red PNG.
        const TINY_PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00,
            0x00, 0xfd, 0xd4, 0x9a, 0x73, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0x3c, 0x21, 0xa7, 0xc1, 0xc0, 0xc0, 0xc0, 0xc4, 0x00, 0x06, 0x00, 0x0d,
            0x72, 0x01, 0x12, 0x41, 0x5a, 0x23, 0x35, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
            0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let paths = test_paths("render");
        let bg_dir = paths.home.join("themes").join("backgrounds");
        std::fs::create_dir_all(&bg_dir).unwrap();
        std::fs::write(bg_dir.join("bg-test.png"), TINY_PNG).unwrap();
        let mut theme = resolved("ink");
        theme.spec.background = ThemeBackground {
            kind: BackgroundKind::Image,
            image: Some("bg-test.png".into()),
            fit: BackgroundFit::Cover,
            opacity: 0.82,
            blur: 0.0,
            tint: 0.58,
            tint_color: None,
            auto_readability: true,
        };
        let backdrop = resolve_backdrop(&theme, &paths);
        assert!(backdrop.is_image_based());
        assert_eq!(
            backdrop_paint_mode(&backdrop, &theme),
            BackdropPaintMode::Image
        );
        // The host calls the exact same core compositor for every fit mode; the
        // resulting RGBA is opaque and matches the target size for DIB upload.
        for fit in [
            BackgroundFit::Cover,
            BackgroundFit::Contain,
            BackgroundFit::Tile,
        ] {
            let mut sample = backdrop.clone();
            sample.fit = fit;
            let rendered =
                imee_core::background::render_backdrop(&sample, &theme.spec, 40, 24, 1.0)
                    .expect("shared compositor renders the managed image");
            assert_eq!((rendered.width, rendered.height), (40, 24));
            assert_eq!(rendered.rgba.len(), 40 * 24 * 4);
            assert!(rendered.rgba.chunks_exact(4).all(|px| px[3] == 255));
        }
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn brand_mode_controls_badge_visibility_per_page() {
        assert!(badge_visible(BrandMode::Always, 4));
        assert!(badge_visible(BrandMode::FirstPage, 0));
        assert!(!badge_visible(BrandMode::FirstPage, 1));
        assert!(!badge_visible(BrandMode::Hidden, 0));
    }

    #[test]
    fn cell_sizing_handles_labels_inline_and_below_comments() {
        let theme = resolved("ink");
        let m = candidate_metrics(&theme, 1.0);
        let measured = MeasuredCandidate {
            label_w: 18,
            text_w: 120,
            comment_w: 60,
            has_comment: true,
        };
        let below = size_candidate_cell(&theme, &m, &measured, 500);
        assert_eq!(below.label_w, 18);
        assert_eq!(below.label_gap, 5);
        assert_eq!(below.text_w, 120);
        assert_eq!(below.comment_w, 60);
        assert_eq!(below.width, 18 + 5 + 120 + 26);

        let mut inline_theme = theme.clone();
        inline_theme.comment_layout = CommentLayout::Inline;
        let inline = size_candidate_cell(&inline_theme, &m, &measured, 500);
        assert!(inline.inline_comment);
        assert_eq!(inline.width, 18 + 5 + 120 + 6 + 60 + 26);

        let mut no_labels = theme.clone();
        no_labels.show_labels = false;
        let hidden_labels = size_candidate_cell(&no_labels, &m, &measured, 500);
        assert_eq!(hidden_labels.label_w, 0);
        assert_eq!(hidden_labels.label_gap, 0);
        assert_eq!(hidden_labels.width, 120 + 26);

        let without_comment = MeasuredCandidate {
            comment_w: 0,
            has_comment: false,
            ..measured
        };
        let plain = size_candidate_cell(&theme, &m, &without_comment, 500);
        assert_eq!(plain.comment_w, 0);
        assert_eq!(plain.width, 18 + 5 + 120 + 26);

        // Long inline candidates stay bounded and still reserve some comment.
        let long = MeasuredCandidate {
            label_w: 0,
            text_w: 400,
            comment_w: 200,
            has_comment: true,
        };
        let mut inline_no_labels = inline_theme.clone();
        inline_no_labels.show_labels = false;
        let bounded = size_candidate_cell(&inline_no_labels, &m, &long, 500);
        assert!(bounded.width <= 500);
        assert!(bounded.text_w > 0);
        assert!(bounded.comment_w > 0);
        assert_eq!(bounded.text_w + m.comment_gap + bounded.comment_w, 500 - 26);
    }

    #[test]
    fn horizontal_layout_wraps_whole_candidates() {
        let mut cells = vec![cell(200), cell(200), cell(100), cell(100)];
        let plan = plan_candidate_rows(CandidateLayoutMode::Horizontal, &mut cells, 350);
        assert_eq!(row_counts(&plan), vec![1, 2, 1]);
        assert_eq!(row_indices(&plan, 1), vec![1, 2]);
        assert_eq!(row_indices(&plan, 2), vec![3]);
        let flat: Vec<usize> = plan.rows.iter().flatten().map(|(i, _)| *i).collect();
        assert_eq!(flat, vec![0, 1, 2, 3]);
        assert!(plan.row_widths.iter().all(|&w| w <= 350));
    }

    #[test]
    fn two_row_layout_balances_and_falls_back_to_flow() {
        let mut cells = vec![cell(100), cell(110), cell(90), cell(120), cell(80)];
        let plan = plan_candidate_rows(CandidateLayoutMode::TwoRow, &mut cells, 400);
        assert_eq!(row_counts(&plan), vec![3, 2]);
        assert_eq!(row_indices(&plan, 0), vec![0, 1, 2]);
        assert_eq!(row_indices(&plan, 1), vec![3, 4]);
        assert_eq!(plan.rows[0][2].1, 210);
        assert_eq!(plan.rows[1][1].1, 120);
        assert_eq!(plan.row_widths, vec![300, 200]);
        assert_eq!(plan.widest, 300);
        let flat: Vec<usize> = plan.rows.iter().flatten().map(|(i, _)| *i).collect();
        assert_eq!(flat, vec![0, 1, 2, 3, 4]);

        let mut wide = vec![cell(300), cell(300), cell(300)];
        let flow = plan_candidate_rows(CandidateLayoutMode::TwoRow, &mut wide, 400);
        assert_eq!(row_counts(&flow), vec![1, 1, 1]);
        assert!(flow.row_widths.iter().all(|&w| w <= 400));

        let mut even = vec![cell(210), cell(180), cell(240)];
        let two = plan_candidate_rows(CandidateLayoutMode::TwoRow, &mut even, 400);
        // ceil(3/2) = 2 in the first row: 210 + 180 fits, 240 in the second.
        assert_eq!(row_counts(&two), vec![2, 1]);
    }

    #[test]
    fn vertical_layout_uses_one_row_per_candidate_and_widest_cell() {
        let mut cells = vec![cell(80), cell(150), cell(100)];
        let plan = plan_candidate_rows(CandidateLayoutMode::Vertical, &mut cells, 400);
        assert_eq!(row_counts(&plan), vec![1, 1, 1]);
        assert_eq!(row_indices(&plan, 2), vec![2]);
        assert!(cells.iter().all(|c| c.width == 150));
        assert_eq!(plan.widest, 150);
        assert_eq!(plan.rows[1][0].1, 0);
        let flat: Vec<usize> = plan.rows.iter().flatten().map(|(i, _)| *i).collect();
        assert_eq!(flat, vec![0, 1, 2]);

        let mut narrow = vec![cell(80), cell(300), cell(100)];
        let capped = plan_candidate_rows(CandidateLayoutMode::Vertical, &mut narrow, 200);
        assert!(narrow.iter().all(|c| c.width == 200));
        assert_eq!(capped.widest, 200);
    }

    #[test]
    fn hit_test_maps_row_major_cells_and_ignores_footer() {
        let layout = CandidateLayout {
            width: 300,
            height: 200,
            header_h: 40,
            rows: vec![
                vec![
                    RECT {
                        left: 10,
                        top: 50,
                        right: 110,
                        bottom: 90,
                    },
                    RECT {
                        left: 110,
                        top: 50,
                        right: 210,
                        bottom: 90,
                    },
                ],
                vec![
                    RECT {
                        left: 10,
                        top: 92,
                        right: 110,
                        bottom: 132,
                    },
                    RECT {
                        left: 110,
                        top: 92,
                        right: 210,
                        bottom: 132,
                    },
                ],
            ],
            footer: Some(FooterLayout {
                top: 160,
                height: 30,
                ..Default::default()
            }),
        };
        assert_eq!(layout.hit(15, 55), Some(0));
        assert_eq!(layout.hit(150, 55), Some(1));
        assert_eq!(layout.hit(15, 100), Some(2));
        assert_eq!(layout.hit(150, 100), Some(3));
        // Footer space is not a candidate row and must not resolve to a click.
        assert_eq!(layout.hit(150, 169), None);
        assert_eq!(layout.hit(5, 5), None);
    }

    #[test]
    fn footer_pagination_flags_are_derived_from_page_state() {
        assert_eq!(footer_page_state(0, false), (false, true));
        assert_eq!(footer_page_state(0, true), (false, false));
        assert_eq!(footer_page_state(2, false), (true, true));
        assert_eq!(footer_page_state(2, true), (true, false));
    }

    #[test]
    fn footer_fit_keeps_pagination_when_hints_do_not_fit() {
        let wide = fit_footer(true, true, 80, 160, 300, 16, 8);
        assert!(wide.show_hints);
        assert_eq!(wide.content_w, 80 + 16 + 160);
        let tight = fit_footer(true, true, 80, 205, 300, 16, 8);
        assert!(tight.show_hints);
        assert_eq!(tight.content_w, 80 + 8 + 205);
        let too_wide = fit_footer(true, true, 80, 300, 300, 16, 8);
        assert!(!too_wide.show_hints);
        assert_eq!(too_wide.content_w, 80);
        let only_hints = fit_footer(false, true, 0, 500, 300, 16, 8);
        assert!(only_hints.show_hints);
        assert_eq!(only_hints.content_w, 300);
        let none = fit_footer(false, false, 0, 0, 300, 16, 8);
        assert!(!none.show_hints);
        assert_eq!(none.content_w, 0);
    }

    #[test]
    fn non_fill_selections_add_weight_beyond_colour() {
        assert!(!selection_uses_strong(SelectionStyle::Fill));
        for style in [
            SelectionStyle::Outline,
            SelectionStyle::LeftBar,
            SelectionStyle::Underline,
            SelectionStyle::Minimal,
        ] {
            assert!(selection_uses_strong(style));
        }
    }

    #[test]
    fn subtle_selection_wash_stays_within_theme_palette() {
        let theme = resolved("ink");
        assert_eq!(
            themed_subtle(&theme, 0.0),
            colorref(theme.spec.palette.highlight)
        );
        assert_eq!(themed_subtle(&theme, 1.0), colorref(theme.spec.palette.bg));
    }

    #[test]
    fn palette_matches_resolved_theme_tokens() {
        let theme = resolved("midnight");
        let palette = Palette::from_theme(&theme);
        assert_eq!(palette.bg, colorref(theme.spec.palette.bg));
        assert_eq!(palette.surface, colorref(theme.spec.palette.surface));
        assert_eq!(palette.highlight, colorref(theme.spec.palette.highlight));
        assert_eq!(palette.accent, colorref(theme.spec.palette.accent));
        assert_eq!(palette.on_accent, colorref(theme.spec.palette.on_accent));
        assert_eq!(palette.text, colorref(theme.spec.palette.text));
        assert_eq!(palette.secondary, colorref(theme.spec.palette.secondary));
        assert_eq!(palette.muted, colorref(theme.spec.palette.muted));
        assert_eq!(palette.border, colorref(theme.spec.palette.border));
        assert_ne!(palette.bg, colorref(resolved("ink").spec.palette.bg));
    }

    #[test]
    fn preedit_highlight_range_is_bounds_and_utf8_boundary_checked() {
        assert_eq!(preedit_highlight_range("wan xiang", 0, 3), Some((0, 3)));
        assert_eq!(preedit_highlight_range("wan xiang", 4, 9), Some((4, 9)));
        // Chinese preview text is multi-byte; librime offsets are UTF-8 bytes.
        let mixed = "万xiang";
        assert_eq!(&mixed[3..6], "xia");
        assert_eq!(preedit_highlight_range(mixed, 3, 6), Some((3, 6)));
        assert_eq!(preedit_highlight_range(mixed, 1, 4), None);
        assert_eq!(preedit_highlight_range("wan", 2, 2), None);
        assert_eq!(preedit_highlight_range("wan", 3, 2), None);
        assert_eq!(preedit_highlight_range("wan", 0, 4), None);
        assert_eq!(preedit_highlight_range("", 0, 0), None);
    }

    #[test]
    fn candidate_palette_maps_every_optional_role_override() {
        let mut theme = resolved("ink");
        theme.selection = SelectionStyle::Outline;
        let defaults = CandidatePalette::from_theme(&theme);
        assert_eq!(defaults.preedit_text, colorref(theme.spec.palette.text));
        assert_eq!(
            defaults.selected_candidate_text,
            colorref(theme.spec.palette.accent)
        );
        assert_eq!(defaults.selected_label, colorref(theme.spec.palette.accent));
        assert_eq!(defaults.comment, colorref(theme.spec.palette.secondary));

        let colors = [
            Rgb::new(1, 2, 3),
            Rgb::new(4, 5, 6),
            Rgb::new(7, 8, 9),
            Rgb::new(10, 11, 12),
            Rgb::new(13, 14, 15),
            Rgb::new(16, 17, 18),
            Rgb::new(19, 20, 21),
            Rgb::new(22, 23, 24),
            Rgb::new(25, 26, 27),
            Rgb::new(28, 29, 30),
            Rgb::new(31, 32, 33),
            Rgb::new(34, 35, 36),
            Rgb::new(37, 38, 39),
        ];
        theme.spec.roles.preedit_text = Some(colors[0]);
        theme.spec.roles.preedit_highlight_text = Some(colors[1]);
        theme.spec.roles.preedit_highlight_background = Some(colors[2]);
        theme.spec.roles.candidate_text = Some(colors[3]);
        theme.spec.roles.label = Some(colors[4]);
        theme.spec.roles.comment = Some(colors[5]);
        theme.spec.roles.selected_candidate_text = Some(colors[6]);
        theme.spec.roles.selected_label = Some(colors[7]);
        theme.spec.roles.selected_comment = Some(colors[8]);
        theme.spec.roles.selection_border = Some(colors[9]);
        theme.spec.roles.selection_mark = Some(colors[10]);
        theme.spec.roles.previous_page = Some(colors[11]);
        theme.spec.roles.next_page = Some(colors[12]);
        let actual = CandidatePalette::from_theme(&theme);
        for (expected, observed) in colors.iter().zip([
            actual.preedit_text,
            actual.preedit_highlight_text,
            actual.preedit_highlight_background,
            actual.candidate_text,
            actual.label,
            actual.comment,
            actual.selected_candidate_text,
            actual.selected_label,
            actual.selected_comment,
            actual.selection_border,
            actual.selection_mark,
            actual.previous_page,
            actual.next_page,
        ]) {
            assert_eq!(colorref(*expected), observed);
        }
    }

    #[test]
    fn native_preview_is_centred_in_its_dock_and_clamped_to_the_monitor() {
        let dock = RECT {
            left: 1100,
            top: 180,
            right: 1528,
            bottom: 430,
        };
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // Normal case: centre both axes inside the reserved right-hand stage.
        assert_eq!(
            place_preview_in_dock(dock, 300, 120, work),
            (1164, 245)
        );
        // Wide real candidate: keep the right edge docked and grow left.
        assert_eq!(
            place_preview_in_dock(dock, 500, 120, work),
            (1028, 245)
        );
        // A monitor edge wins over the dock; the popup is never off-screen.
        let edge_work = RECT {
            left: 0,
            top: 0,
            right: 1300,
            bottom: 360,
        };
        assert_eq!(
            place_preview_in_dock(dock, 500, 260, edge_work),
            (792, 92)
        );
    }
}
