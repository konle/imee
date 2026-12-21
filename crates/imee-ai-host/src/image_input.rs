//! Clipboard image intake for the AI panel.
//!
//! Screenshots and copied chat images normally arrive as packed DIB/DIBV5
//! (or a registered PNG clipboard format). We decode a private copy while the
//! clipboard is open, normalize oversized captures, and encode a PNG data URL
//! only when the user actually submits a generation request.

use image::{DynamicImage, ImageFormat, RgbaImage, imageops::FilterType};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW,
    HGDIOBJ, ReleaseDC,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::w;

const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const CF_DIBV5: u32 = 17;

const MAX_SIDE: u32 = 4096;
const MAX_PIXELS: u64 = 16_000_000;
const MAX_PNG_BYTES: usize = 20 * 1024 * 1024;

pub const MAX_ATTACHMENTS: usize = 4;

pub struct ClipboardImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

struct ClipboardLock;

impl Drop for ClipboardLock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn open_with_retry() -> Result<ClipboardLock, String> {
    for _ in 0..10 {
        if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            return Ok(ClipboardLock);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    Err("剪贴板正被其他程序占用，请稍后重试。".into())
}

fn clipboard_formats() -> Vec<u32> {
    let mut formats = Vec::new();
    let mut format = unsafe { EnumClipboardFormats(0) };
    while format != 0 && formats.len() < 128 {
        formats.push(format);
        format = unsafe { EnumClipboardFormats(format) };
    }
    formats
}

fn read_hglobal(format: u32) -> Result<Vec<u8>, String> {
    let handle = unsafe { GetClipboardData(format) }
        .map_err(|_| "无法读取剪贴板中的图片数据。".to_string())?;
    let global = HGLOBAL(handle.0);
    let ptr = unsafe { GlobalLock(global) } as *const u8;
    if ptr.is_null() {
        return Err("无法锁定剪贴板中的图片数据。".into());
    }
    let size = unsafe { GlobalSize(global) };
    if size == 0 || size > 256 * 1024 * 1024 {
        unsafe {
            let _ = GlobalUnlock(global);
        }
        return Err("剪贴板图片数据为空或超出大小限制。".into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
    unsafe {
        let _ = GlobalUnlock(global);
    }
    Ok(bytes)
}

fn u16le(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32le(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn masked_channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 255;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    let raw = (value >> shift) & max;
    ((u64::from(raw) * 255 + u64::from(max) / 2) / u64::from(max)) as u8
}

/// Decode an uncompressed 16/24/32-bit packed Windows DIB (BI_RGB or
/// BI_BITFIELDS/BI_ALPHABITFIELDS). This covers clipboard screenshots and
/// images copied from QQ/WeChat/browsers without involving GDI handles.
fn decode_dib(data: &[u8]) -> Result<RgbaImage, String> {
    if data.len() < 40 {
        return Err("剪贴板位图头不完整。".into());
    }
    let header_size = u32le(data, 0).ok_or("剪贴板位图头无效")? as usize;
    if header_size < 40 || header_size > data.len() {
        return Err("剪贴板位图格式不受支持（需要 BITMAPINFOHEADER 或更新版本）。".into());
    }
    let raw_width = u32le(data, 4).ok_or("剪贴板位图宽度无效")? as i32;
    let raw_height = u32le(data, 8).ok_or("剪贴板位图高度无效")? as i32;
    let width = raw_width.unsigned_abs();
    let height = raw_height.unsigned_abs();
    let planes = u16le(data, 12).ok_or("剪贴板位图平面数无效")?;
    let bpp = u16le(data, 14).ok_or("剪贴板位图像素格式无效")?;
    let compression = u32le(data, 16).ok_or("剪贴板位图压缩格式无效")?;
    if width == 0 || height == 0 || width > 32_768 || height > 32_768 || planes != 1 {
        return Err("剪贴板位图尺寸或平面数无效。".into());
    }
    if u64::from(width) * u64::from(height) > 200_000_000 {
        return Err("剪贴板图片过大，无法安全读取。".into());
    }
    let bitfields = matches!(compression, 3 | 6);
    if !(matches!(bpp, 24 | 32) && compression == 0 || matches!(bpp, 16 | 32) && bitfields) {
        return Err(format!(
            "暂不支持这种剪贴板位图编码（{bpp} 位，压缩类型 {compression}）；请复制为 PNG 或截图后重试。"
        ));
    }
    let mut masks = [0u32; 4];
    let mut extra_masks = 0usize;
    if bitfields {
        if header_size >= 52 {
            for (index, mask) in masks.iter_mut().take(3).enumerate() {
                *mask = u32le(data, 40 + index * 4).ok_or("剪贴板位图颜色掩码缺失")?;
            }
            if header_size >= 56 {
                masks[3] = u32le(data, 52).unwrap_or(0);
            }
        } else {
            let count = if compression == 6 { 4 } else { 3 };
            for (index, mask) in masks.iter_mut().take(count).enumerate() {
                *mask = u32le(data, header_size + index * 4).ok_or("剪贴板位图颜色掩码缺失")?;
            }
            extra_masks = count * 4;
        }
    }
    let bytes_per_pixel = usize::from(bpp / 8);
    let stride = ((usize::try_from(width).unwrap() * usize::from(bpp) + 31) / 32) * 4;
    let pixel_offset = header_size
        .checked_add(extra_masks)
        .ok_or("剪贴板位图偏移溢出")?;
    let needed = stride
        .checked_mul(height as usize)
        .and_then(|size| pixel_offset.checked_add(size))
        .ok_or("剪贴板位图大小溢出")?;
    if needed > data.len() {
        return Err("剪贴板位图像素数据不完整。".into());
    }
    let top_down = raw_height < 0;
    let mut rgba =
        vec![0u8; usize::try_from(width).unwrap() * usize::try_from(height).unwrap() * 4];
    let mut any_alpha = false;
    for y in 0..height as usize {
        let source_row = if top_down { y } else { height as usize - 1 - y };
        let row = pixel_offset + source_row * stride;
        for x in 0..width as usize {
            let source = row + x * bytes_per_pixel;
            let (r, g, b, a) = if bpp == 24 {
                (data[source + 2], data[source + 1], data[source], 255)
            } else if bitfields {
                let value = if bpp == 16 {
                    u16::from_le_bytes([data[source], data[source + 1]]) as u32
                } else {
                    u32le(data, source).unwrap_or(0)
                };
                (
                    masked_channel(value, masks[0]),
                    masked_channel(value, masks[1]),
                    masked_channel(value, masks[2]),
                    if masks[3] == 0 {
                        255
                    } else {
                        masked_channel(value, masks[3])
                    },
                )
            } else {
                let alpha = data[source + 3];
                any_alpha |= alpha != 0;
                (data[source + 2], data[source + 1], data[source], alpha)
            };
            let target = (y * width as usize + x) * 4;
            rgba[target] = r;
            rgba[target + 1] = g;
            rgba[target + 2] = b;
            rgba[target + 3] = a;
        }
    }
    // Many GDI screenshots use BI_RGB 32bpp but leave the unused alpha byte
    // at zero. Treat an all-zero alpha plane as opaque rather than invisible.
    if bpp == 32 && !bitfields && !any_alpha {
        for pixel in rgba.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }
    RgbaImage::from_raw(width, height, rgba).ok_or_else(|| "剪贴板位图解码失败。".into())
}

fn normalize(image: DynamicImage) -> Result<ClipboardImage, String> {
    let mut rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err("剪贴板图片没有有效尺寸。".into());
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_SIDE || height > MAX_SIDE || pixels > MAX_PIXELS {
        let side_scale = (MAX_SIDE as f64 / f64::from(width.max(height))).min(1.0);
        let pixel_scale = (MAX_PIXELS as f64 / pixels as f64).sqrt().min(1.0);
        let scale = side_scale.min(pixel_scale);
        let new_width = (f64::from(width) * scale).round().max(1.0) as u32;
        let new_height = (f64::from(height) * scale).round().max(1.0) as u32;
        rgba = image::imageops::resize(&rgba, new_width, new_height, FilterType::Triangle);
    }
    let (width, height) = rgba.dimensions();
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(rgba.clone())
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|error| format!("无法编码剪贴板图片：{error}"))?;
    if png.len() > MAX_PNG_BYTES {
        return Err(format!(
            "图片编码后为 {:.1} MiB，超过单张 20 MiB 限制；请截取更小的区域。",
            png.len() as f64 / 1_048_576.0
        ));
    }
    Ok(ClipboardImage {
        width,
        height,
        rgba: rgba.into_raw(),
        png,
    })
}

fn decode_hbitmap(handle: HANDLE) -> Result<RgbaImage, String> {
    let mut bitmap = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(handle.0),
            i32::try_from(std::mem::size_of::<BITMAP>()).unwrap_or(i32::MAX),
            Some(&mut bitmap as *mut BITMAP as *mut std::ffi::c_void),
        )
    };
    let width = bitmap.bmWidth;
    let height = bitmap.bmHeight;
    if read == 0
        || width <= 0
        || height <= 0
        || width > 32_768
        || height > 32_768
        || u64::from(width as u32) * u64::from(height as u32) > 200_000_000
    {
        return Err("剪贴板 GDI 位图尺寸无效或过大。".into());
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
        biWidth: width,
        biHeight: height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let stride = usize::try_from(width).unwrap_or(0) * 4;
    let mut bgra = vec![0u8; stride * usize::try_from(height).unwrap_or(0)];
    let hdc = unsafe { GetDC(HWND::default()) };
    if hdc.is_invalid() {
        return Err("无法取得 GDI 设备上下文来读取剪贴板位图。".into());
    }
    let lines = unsafe {
        GetDIBits(
            hdc,
            windows::Win32::Graphics::Gdi::HBITMAP(handle.0),
            0,
            height as u32,
            Some(bgra.as_mut_ptr() as *mut std::ffi::c_void),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    unsafe {
        ReleaseDC(HWND::default(), hdc);
    }
    if lines == 0 {
        return Err("无法把剪贴板 GDI 位图转换为像素。".into());
    }
    // GDI bitmaps do not carry a trustworthy alpha channel here. Ask for a
    // top-down opaque 32-bit DIB and discard the reserved alpha byte.
    let mut rgba = vec![0u8; bgra.len()];
    for (source, target) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        target[0] = source[2];
        target[1] = source[1];
        target[2] = source[0];
        target[3] = 255;
    }
    RgbaImage::from_raw(width as u32, height as u32, rgba)
        .ok_or_else(|| "剪贴板 GDI 位图转换失败。".into())
}

fn first_image_file(hdrop: HDROP) -> Option<PathBuf> {
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    for index in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, index, None) } as usize;
        if len == 0 || len > 32_768 {
            continue;
        }
        let mut buffer = vec![0u16; len + 1];
        let copied = unsafe { DragQueryFileW(hdrop, index, Some(&mut buffer)) } as usize;
        if copied == 0 {
            continue;
        }
        buffer.truncate(copied);
        let path = PathBuf::from(String::from_utf16_lossy(&buffer));
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase);
        if matches!(extension.as_deref(), Some("png" | "jpg" | "jpeg")) {
            return Some(path);
        }
    }
    None
}

/// Read one image from the current clipboard without modifying it.
pub fn read_clipboard_image() -> Result<ClipboardImage, String> {
    let _lock = open_with_retry()?;
    let formats = clipboard_formats();
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    let decoded = if png_format != 0 && formats.contains(&png_format) {
        let bytes = read_hglobal(png_format)?;
        image::load_from_memory_with_format(&bytes, ImageFormat::Png)
            .map_err(|error| format!("剪贴板 PNG 图片解码失败：{error}"))
    } else if formats.contains(&CF_DIBV5) {
        match read_hglobal(CF_DIBV5).and_then(|bytes| decode_dib(&bytes)) {
            Ok(image) => Ok(DynamicImage::ImageRgba8(image)),
            Err(error) if formats.contains(&CF_DIB) => read_hglobal(CF_DIB)
                .and_then(|bytes| decode_dib(&bytes))
                .map(DynamicImage::ImageRgba8)
                .map_err(|_| error),
            Err(error) => Err(error),
        }
    } else if formats.contains(&CF_DIB) {
        read_hglobal(CF_DIB)
            .and_then(|bytes| decode_dib(&bytes))
            .map(DynamicImage::ImageRgba8)
    } else if formats.contains(&CF_HDROP) {
        let handle = unsafe { GetClipboardData(CF_HDROP) }
            .map_err(|_| "无法读取剪贴板图片文件。".to_string())?;
        let path = first_image_file(HDROP(handle.0))
            .ok_or_else(|| "剪贴板中的文件不是支持的 PNG／JPEG 图片。".to_string())?;
        let reader = image::ImageReader::open(&path)
            .map_err(|error| format!("无法打开图片文件：{error}"))?
            .with_guessed_format()
            .map_err(|error| format!("无法识别图片格式：{error}"))?;
        reader
            .decode()
            .map_err(|error| format!("图片文件解码失败：{error}"))
    } else if formats.contains(&CF_BITMAP) {
        let handle = unsafe { GetClipboardData(CF_BITMAP) }
            .map_err(|_| "无法读取剪贴板 GDI 位图。".to_string())?;
        decode_hbitmap(handle).map(DynamicImage::ImageRgba8)
    } else {
        return Err("剪贴板里没有图片。请先截图，或复制一张图片后再粘贴。".into());
    }?;
    normalize(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dib_32(width: i32, height: i32, top_down: bool, pixels: &[[u8; 4]]) -> Vec<u8> {
        let mut out = vec![0u8; 40];
        out[0..4].copy_from_slice(&40u32.to_le_bytes());
        out[4..8].copy_from_slice(&width.to_le_bytes());
        let raw_height = if top_down { -height } else { height };
        out[8..12].copy_from_slice(&raw_height.to_le_bytes());
        out[12..14].copy_from_slice(&1u16.to_le_bytes());
        out[14..16].copy_from_slice(&32u16.to_le_bytes());
        for pixel in pixels {
            out.extend_from_slice(pixel);
        }
        out
    }

    #[test]
    fn bottom_up_32bit_dib_flips_rows_and_treats_zero_alpha_as_opaque() {
        // Stored bottom row first: bottom=blue, top=red. DIB order is BGRA.
        let bytes = dib_32(1, 2, false, &[[255, 0, 0, 0], [0, 0, 255, 0]]);
        let image = decode_dib(&bytes).unwrap();
        assert_eq!(image.dimensions(), (1, 2));
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(0, 1).0, [0, 0, 255, 255]);
    }

    #[test]
    fn top_down_dib_preserves_real_alpha() {
        let bytes = dib_32(2, 1, true, &[[10, 20, 30, 255], [40, 50, 60, 128]]);
        let image = decode_dib(&bytes).unwrap();
        assert_eq!(image.get_pixel(0, 0).0, [30, 20, 10, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [60, 50, 40, 128]);
    }

    #[test]
    fn png_encoding_round_trips_pixels_and_dimensions() {
        let rgba = RgbaImage::from_pixel(3, 2, image::Rgba([12, 34, 56, 255]));
        let prepared = normalize(DynamicImage::ImageRgba8(rgba)).unwrap();
        assert_eq!((prepared.width, prepared.height), (3, 2));
        assert_eq!(&prepared.png[..8], b"\x89PNG\r\n\x1a\n");
        let decoded = image::load_from_memory(&prepared.png).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (3, 2));
        assert_eq!(decoded.get_pixel(2, 1).0, [12, 34, 56, 255]);
    }
}
