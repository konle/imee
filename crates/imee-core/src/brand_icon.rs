//! Branded, mode-aware Imee icons rendered in memory with GDI.
//!
//! Both the notification-area fallback and the native TSF language-bar item
//! use these handles. No external image decoder, embedded binary blob, or
//! assumption about the process working directory is needed.

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, FillRect, HGDIOBJ, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CopyIcon, CreateIconIndirect, DestroyIcon, HICON, ICONINFO,
};
use windows::core::w;

pub const ICON_PX: i32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrandMode {
    /// Chinese/composition mode: warm vermilion tile with 「中」.
    Chinese,
    /// Direct English/ASCII mode: ink blue tile with 「英」.
    English,
    /// Engine/session not ready: neutral slate with an「I」brand monogram.
    Inactive,
}

impl BrandMode {
    pub fn from_engine(ready: bool, ascii_mode: bool) -> Self {
        if !ready {
            Self::Inactive
        } else if ascii_mode {
            Self::English
        } else {
            Self::Chinese
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Chinese => "中",
            Self::English => "英",
            Self::Inactive => "I",
        }
    }

    /// COLORREF is 0x00BBGGRR.
    fn background(self) -> COLORREF {
        match self {
            Self::Chinese => COLORREF(0x002E_57E6),  // #E6572E vermilion
            Self::English => COLORREF(0x008A_5F1D),  // #1D5F8A ink blue
            Self::Inactive => COLORREF(0x007A_6B5F), // muted slate
        }
    }
}

/// Owned HICON. Keep this alive while it is returned from
/// `ITfLangBarItemButton::GetIcon` or registered in the tray.
pub struct OwnedBrandIcon {
    pub handle: HICON,
}

impl Drop for OwnedBrandIcon {
    fn drop(&mut self) {
        if !self.handle.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.handle);
            }
        }
    }
}

/// Render a crisp 32px opaque rounded-looking brand tile with a white glyph.
/// The returned icon is owned by the caller and must not be destroyed while
/// the shell is displaying it.
pub fn render(mode: BrandMode) -> Option<OwnedBrandIcon> {
    unsafe {
        let screen = CreateCompatibleDC(None);
        if screen.0.is_null() {
            return None;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_PX,
            biHeight: -ICON_PX, // top-down BGRA
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: (ICON_PX * ICON_PX * 4) as u32,
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let color = match CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) if !bits.is_null() => bitmap,
            _ => {
                let _ = DeleteDC(screen);
                return None;
            }
        };
        let old = SelectObject(screen, HGDIOBJ(color.0));
        let brush = CreateSolidBrush(mode.background());
        let full = RECT {
            left: 0,
            top: 0,
            right: ICON_PX,
            bottom: ICON_PX,
        };
        FillRect(screen, &full, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));

        let font = CreateFontW(
            -24,
            0,
            0,
            0,
            700,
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
        let old_font = if !font.0.is_null() {
            SelectObject(screen, HGDIOBJ(font.0))
        } else {
            HGDIOBJ(std::ptr::null_mut())
        };
        SetBkMode(screen, TRANSPARENT);
        SetTextColor(screen, COLORREF(0x00FF_FFFF));
        let mut text: Vec<u16> = mode.glyph().encode_utf16().collect();
        let mut text_rect = RECT {
            left: 0,
            top: 0,
            right: ICON_PX,
            bottom: ICON_PX,
        };
        DrawTextW(
            screen,
            &mut text,
            &mut text_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        let _ = windows::Win32::Graphics::Gdi::GdiFlush();
        // GDI leaves the alpha byte undefined. The tile is intentionally
        // opaque, so make every BGRA pixel fully opaque for the shell's
        // 32-bit alpha icon path.
        let bytes =
            std::slice::from_raw_parts_mut(bits as *mut u8, (ICON_PX * ICON_PX * 4) as usize);
        for pixel in bytes.chunks_exact_mut(4) {
            pixel[3] = 255;
        }

        if !old_font.0.is_null() {
            SelectObject(screen, old_font);
        }
        if !font.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        SelectObject(screen, old);
        let _ = DeleteDC(screen);

        // A zero AND-mask means every pixel is opaque. Supply initialized
        // storage explicitly: CreateBitmap's contents are undefined when
        // lpBits is null.
        let mask_bits = [0u8; (ICON_PX * ICON_PX / 8) as usize];
        let mask = CreateBitmap(
            ICON_PX,
            ICON_PX,
            1,
            1,
            Some(mask_bits.as_ptr() as *const core::ffi::c_void),
        );
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let result = CreateIconIndirect(&info);
        let _ = DeleteObject(HGDIOBJ(mask.0));
        let _ = DeleteObject(HGDIOBJ(color.0));
        result.ok().map(|handle| OwnedBrandIcon { handle })
    }
}

/// Three reusable icons for a long-lived tray/language-bar item.
pub struct BrandIconSet {
    chinese: Option<OwnedBrandIcon>,
    english: Option<OwnedBrandIcon>,
    inactive: Option<OwnedBrandIcon>,
}

impl BrandIconSet {
    pub fn new() -> Self {
        Self {
            chinese: render(BrandMode::Chinese),
            english: render(BrandMode::English),
            inactive: render(BrandMode::Inactive),
        }
    }

    pub fn handle(&self, mode: BrandMode) -> Option<HICON> {
        let icon = match mode {
            BrandMode::Chinese => &self.chinese,
            BrandMode::English => &self.english,
            BrandMode::Inactive => &self.inactive,
        };
        icon.as_ref().map(|icon| icon.handle)
    }

    pub fn is_complete(&self) -> bool {
        self.chinese.is_some() && self.english.is_some() && self.inactive.is_some()
    }

    /// `ITfLangBarItemButton::GetIcon` transfers ownership of a fresh HICON to
    /// the shell. Never return the long-lived tray cache itself: copy it so
    /// the caller may DestroyIcon without invalidating our handle.
    pub fn copy_handle(&self, mode: BrandMode) -> Option<HICON> {
        self.handle(mode)
            .and_then(|handle| unsafe { CopyIcon(handle) }.ok())
            .filter(|handle| !handle.0.is_null())
    }
}

impl Default for BrandIconSet {
    fn default() -> Self {
        Self::new()
    }
}

// Keep the unused imports checked as part of the Windows GDI surface.
#[allow(dead_code)]
fn _assert_types() {
    let _: HINSTANCE = HINSTANCE::default();
    let _: HWND = HWND::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_snapshot_maps_to_distinct_brand_modes() {
        assert_eq!(BrandMode::from_engine(false, false), BrandMode::Inactive);
        assert_eq!(BrandMode::from_engine(false, true), BrandMode::Inactive);
        assert_eq!(BrandMode::from_engine(true, false), BrandMode::Chinese);
        assert_eq!(BrandMode::from_engine(true, true), BrandMode::English);
        assert_ne!(
            BrandMode::Chinese.background(),
            BrandMode::English.background()
        );
    }

    #[test]
    fn branded_icons_can_be_created_copied_and_destroyed() {
        let icons = BrandIconSet::new();
        assert!(icons.is_complete(), "GDI icon creation should succeed");
        for mode in [BrandMode::Chinese, BrandMode::English, BrandMode::Inactive] {
            let original = icons.handle(mode).unwrap();
            let copy = icons.copy_handle(mode).unwrap();
            assert!(!original.0.is_null());
            assert!(!copy.0.is_null());
            assert_ne!(original.0, copy.0, "GetIcon must receive an owned copy");
            // The shell destroys its copy; the cached original must stay valid.
            unsafe {
                let _ = DestroyIcon(copy);
            }
            let second = icons.copy_handle(mode).unwrap();
            assert!(!second.0.is_null());
            unsafe {
                let _ = DestroyIcon(second);
            }
        }
    }
}
