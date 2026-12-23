//! Managed candidate-window background assets and shared pixel composition.
//!
//! The same compositor feeds the Rune preview and the native GDI host: local
//! image import, fit/tile geometry, pre-render blur, theme-colour scrim and
//! automatic readability protection therefore cannot drift between them.

use crate::appearance::{BackgroundFit, BackgroundKind, ResolvedBackdrop, Rgb, ThemeSpec};
use crate::config::AppPaths;
use base64::Engine as _;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub const MAX_BACKGROUND_BYTES: u64 = 12 * 1024 * 1024;
pub const MAX_WALLPAPER_BYTES: u64 = 40 * 1024 * 1024;
pub const MAX_SOURCE_SIDE: u32 = 8192;
pub const MAX_PIXELS: u64 = 40_000_000;
pub const MAX_MANAGED_SIDE: u32 = 4096;
pub const PACKAGE_FORMAT: &str = "imee-theme-package";
pub const PACKAGE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BackgroundAssetInfo {
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub average_luminance: f32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct ThemeAsset {
    name: String,
    mime: String,
    data_base64: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct ThemePackage {
    format: String,
    version: u32,
    theme: ThemeSpec,
    #[serde(default)]
    assets: Vec<ThemeAsset>,
}

#[derive(Clone, Debug)]
pub struct RenderedBackdrop {
    pub width: u32,
    pub height: u32,
    /// Opaque RGBA pixels, row-major. Alpha is always 255 so GDI/CPU upload
    /// never depends on premultiplication semantics.
    pub rgba: Vec<u8>,
    pub effective_tint: f32,
}

pub fn backgrounds_dir(paths: &AppPaths) -> PathBuf {
    paths.home.join("themes").join("backgrounds")
}

pub fn managed_background_path(paths: &AppPaths, name: &str) -> Option<PathBuf> {
    let name = crate::appearance::clean_asset_name(name)?;
    let path = backgrounds_dir(paths).join(name);
    path.is_file().then_some(path)
}

fn decode_raster(bytes: &[u8]) -> std::result::Result<DynamicImage, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("无法识别图片格式：{e}"))?;
    let format = reader
        .format()
        .ok_or_else(|| "无法识别图片格式".to_string())?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Bmp
    ) {
        return Err("仅支持 PNG、JPG/JPEG 与 BMP 图片".into());
    }
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("图片尺寸无效：{e}"))?;
    if w == 0
        || h == 0
        || w > MAX_SOURCE_SIDE
        || h > MAX_SOURCE_SIDE
        || u64::from(w) * u64::from(h) > MAX_PIXELS
    {
        return Err(format!(
            "图片尺寸 {w}×{h} 超出安全范围（单边不超过 {MAX_SOURCE_SIDE}，总像素不超过 4000 万）"
        ));
    }
    image::load_from_memory_with_format(bytes, format).map_err(|e| format!("图片解码失败：{e}"))
}

fn mean_luminance(img: &RgbaImage) -> f32 {
    let small = image::imageops::resize(
        img,
        32.min(img.width()),
        32.min(img.height()),
        FilterType::Triangle,
    );
    let mut sum = 0.0f64;
    for pixel in small.pixels() {
        sum += Rgb::new(pixel[0], pixel[1], pixel[2]).luminance() as f64;
    }
    (sum / (small.width() * small.height()).max(1) as f64) as f32
}

fn normalized_png(img: DynamicImage) -> (Vec<u8>, u32, u32, RgbaImage) {
    let mut rgba = img.to_rgba8();
    let side = rgba.width().max(rgba.height());
    if side > MAX_MANAGED_SIDE {
        let scale = MAX_MANAGED_SIDE as f32 / side as f32;
        let nw = ((rgba.width() as f32 * scale).round() as u32).max(1);
        let nh = ((rgba.height() as f32 * scale).round() as u32).max(1);
        rgba = image::imageops::resize(&rgba, nw, nh, FilterType::Lanczos3);
    }
    let (w, h) = (rgba.width(), rgba.height());
    let img = DynamicImage::ImageRgba8(rgba.clone());
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("encoding PNG to memory cannot fail");
    (png, w, h, rgba)
}

fn write_managed_png(paths: &AppPaths, png: &[u8]) -> std::result::Result<(), String> {
    let dir = backgrounds_dir(paths);
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建背景目录：{e}"))?;
    let hash = Sha256::digest(png);
    let name = format!(
        "bg-{}.png",
        hash.iter()
            .take(12)
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let path = dir.join(&name);
    if path.is_file() {
        return Ok(());
    }
    let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&temp, png).map_err(|e| format!("保存背景图失败：{e}"))?;
    std::fs::rename(&temp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("保存背景图失败：{e}")
    })
}

/// Decode, validate, normalize to a bounded PNG and store content-addressed in
/// `<home>/themes/backgrounds`. Identical source images reuse one file.
pub fn import_background(
    source: &Path,
    paths: &AppPaths,
) -> std::result::Result<BackgroundAssetInfo, String> {
    let meta = std::fs::metadata(source).map_err(|e| format!("无法读取背景图：{e}"))?;
    if !meta.is_file() {
        return Err("选择的背景不是文件".into());
    }
    if meta.len() == 0 {
        return Err("背景图为空".into());
    }
    if meta.len() > MAX_BACKGROUND_BYTES {
        return Err(format!(
            "背景图 {:.1} MB，超过 {:.0} MB 上限。请先压缩或缩小图片",
            meta.len() as f32 / 1048576.0,
            MAX_BACKGROUND_BYTES as f32 / 1048576.0
        ));
    }
    let bytes = std::fs::read(source).map_err(|e| format!("读取背景图失败：{e}"))?;
    let decoded = decode_raster(&bytes)?;
    let (png, width, height, rgba) = normalized_png(decoded);
    let luminance = mean_luminance(&rgba);
    write_managed_png(paths, &png)?;
    let hash = Sha256::digest(&png);
    let file_name = format!(
        "bg-{}.png",
        hash.iter()
            .take(12)
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    Ok(BackgroundAssetInfo {
        file_name,
        width,
        height,
        bytes: png.len(),
        average_luminance: luminance,
    })
}

fn read_source_for_render(path: &Path) -> std::result::Result<DynamicImage, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("无法读取背景文件：{e}"))?;
    if meta.len() > MAX_WALLPAPER_BYTES {
        return Err("背景文件过大，已回退到主题底色".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("读取背景文件失败：{e}"))?;
    decode_raster(&bytes)
}

fn blend_rgba_on_bg(target: &mut RgbaImage, overlay: &RgbaImage, dx: i64, dy: i64, opacity: f32) {
    let tw = target.width() as i64;
    let th = target.height() as i64;
    let ow = overlay.width() as i64;
    let oh = overlay.height() as i64;
    let x0 = dx.max(0);
    let y0 = dy.max(0);
    let x1 = (dx + ow).min(tw);
    let y1 = (dy + oh).min(th);
    for y in y0..y1 {
        for x in x0..x1 {
            let src = overlay.get_pixel((x - dx) as u32, (y - dy) as u32);
            let dst = target.get_pixel(x as u32, y as u32);
            let a = src[3] as f32 / 255.0 * opacity.clamp(0.0, 1.0);
            let mix = |s: u8, d: u8| (d as f32 * (1.0 - a) + s as f32 * a).round() as u8;
            target.put_pixel(
                x as u32,
                y as u32,
                image::Rgba([
                    mix(src[0], dst[0]),
                    mix(src[1], dst[1]),
                    mix(src[2], dst[2]),
                    255,
                ]),
            );
        }
    }
}

/// Compose background into opaque pixels. The input is already resolved for
/// policy/fallbacks, so this function is deterministic for both renderers.
pub fn render_backdrop(
    backdrop: &ResolvedBackdrop,
    theme: &ThemeSpec,
    width: u32,
    height: u32,
    scale: f32,
) -> std::result::Result<RenderedBackdrop, String> {
    let width = width.clamp(1, 8192);
    let height = height.clamp(1, 4096);
    let path = match &backdrop.source {
        crate::appearance::BackdropSource::Image(path)
        | crate::appearance::BackdropSource::Wallpaper(path) => path,
        _ => return Err("该背景不是图片材质".into()),
    };
    let source = read_source_for_render(path)?;
    let src = source.to_rgba8();
    let base = Rgb::new(theme.palette.bg.r, theme.palette.bg.g, theme.palette.bg.b);
    let mut canvas =
        RgbaImage::from_pixel(width, height, image::Rgba([base.r, base.g, base.b, 255]));
    let opacity = backdrop.opacity.clamp(0.0, 1.0);
    match backdrop.fit {
        BackgroundFit::Cover => {
            let scale_fit =
                (width as f32 / src.width() as f32).max(height as f32 / src.height() as f32);
            let nw = ((src.width() as f32 * scale_fit).ceil() as u32)
                .max(width)
                .min(width.saturating_mul(4).max(width));
            let nh = ((src.height() as f32 * scale_fit).ceil() as u32)
                .max(height)
                .min(height.saturating_mul(4).max(height));
            let resized = image::imageops::resize(&src, nw, nh, FilterType::Lanczos3);
            let dx = -(((nw - width) / 2) as i64);
            let dy = -(((nh - height) / 2) as i64);
            blend_rgba_on_bg(&mut canvas, &resized, dx, dy, opacity);
        }
        BackgroundFit::Contain => {
            let scale_fit = (width as f32 / src.width() as f32)
                .min(height as f32 / src.height() as f32)
                .min(1.0);
            let nw = ((src.width() as f32 * scale_fit).round() as u32).max(1);
            let nh = ((src.height() as f32 * scale_fit).round() as u32).max(1);
            let resized = image::imageops::resize(&src, nw, nh, FilterType::Lanczos3);
            let dx = ((width as i64 - nw as i64) / 2).max(0);
            let dy = ((height as i64 - nh as i64) / 2).max(0);
            blend_rgba_on_bg(&mut canvas, &resized, dx, dy, opacity);
        }
        BackgroundFit::Tile => {
            // Tile at native pixel size, downscale only if the source cannot fit
            // even one tile in either axis.
            let mut tile = src.clone();
            if tile.width() > width || tile.height() > height {
                let scale_fit =
                    (width as f32 / tile.width() as f32).min(height as f32 / tile.height() as f32);
                let nw = ((tile.width() as f32 * scale_fit).round() as u32).max(1);
                let nh = ((tile.height() as f32 * scale_fit).round() as u32).max(1);
                tile = image::imageops::resize(&tile, nw, nh, FilterType::Triangle);
            }
            let mut y = 0u32;
            while y < height {
                let mut x = 0u32;
                while x < width {
                    blend_rgba_on_bg(&mut canvas, &tile, x as i64, y as i64, opacity);
                    x = x.saturating_add(tile.width().max(1));
                }
                y = y.saturating_add(tile.height().max(1));
            }
        }
    }
    if backdrop.blur > 0.0 {
        let sigma = (backdrop.blur * scale.max(0.5)).clamp(0.1, 64.0);
        canvas = image::imageops::blur(&canvas, sigma);
    }
    let tint_color = backdrop.tint_color;
    let mut effective_tint = backdrop.tint.clamp(0.0, 0.95);
    if backdrop.auto_readability {
        let target = if theme.id == "daylight_hc" { 7.0 } else { 4.5 };
        // Evaluate the worst pixel, not the average. A mean-based scrim left
        // dark stripes readable on average while individual glyphs over those
        // stripes failed contrast. Scan upwards from the configured floor
        // until every composited pixel meets main (4.5:1) and secondary (3:1)
        // text targets. This runs only on cache misses, never per keypress.
        let floor = effective_tint;
        let passes = |t: f32| {
            canvas.pixels().all(|pixel| {
                let composite = Rgb::new(pixel[0], pixel[1], pixel[2]).mix(tint_color, t);
                composite.contrast(theme.palette.text) >= target
                    && composite.contrast(theme.palette.secondary) >= 3.0
            })
        };
        let mut chosen = 0.95;
        if passes(floor) {
            chosen = floor;
        } else {
            let mut step = (floor * 100.0).ceil() as i32 + 1;
            while step <= 95 {
                let t = step as f32 / 100.0;
                if passes(t) {
                    chosen = t;
                    break;
                }
                step += 1;
            }
        }
        effective_tint = effective_tint.max(chosen);
    }
    for pixel in canvas.pixels_mut() {
        let mixed = Rgb::new(pixel[0], pixel[1], pixel[2]).mix(tint_color, effective_tint);
        *pixel = image::Rgba([mixed.r, mixed.g, mixed.b, 255]);
    }
    Ok(RenderedBackdrop {
        width,
        height,
        rgba: canvas.into_raw(),
        effective_tint,
    })
}

/// Preview fallback for the "system acrylic" material: when a desktop wallpaper
/// exists, show a heavily blurred/tinted sample so the settings page communicates
/// the intended soft translucency without pretending it is a live screenshot.
pub fn render_preview_acrylic(
    backdrop: &ResolvedBackdrop,
    theme: &ThemeSpec,
    width: u32,
    height: u32,
    scale: f32,
) -> std::result::Result<RenderedBackdrop, String> {
    let Some(path) = current_wallpaper_path() else {
        return Err("未找到桌面壁纸，预览使用主题实色示意".into());
    };
    let mut sample = backdrop.clone();
    sample.source = crate::appearance::BackdropSource::Wallpaper(path);
    sample.fit = BackgroundFit::Cover;
    sample.blur = backdrop.blur.max(18.0);
    sample.tint = backdrop.tint.max(0.42);
    sample.opacity = 0.90;
    sample.auto_readability = true;
    render_backdrop(&sample, theme, width, height, scale)
}

/// Export current theme and its managed image into one self-contained JSON
/// package (base64 for the single optional background asset).
pub fn export_theme_package(
    theme: &ThemeSpec,
    paths: &AppPaths,
) -> std::result::Result<String, String> {
    let theme = theme.clone().normalized();
    let mut assets = Vec::new();
    if theme.background.kind == BackgroundKind::Image {
        let name = theme
            .background
            .image
            .clone()
            .ok_or_else(|| "背景主题缺少图片资源".to_string())?;
        let path = managed_background_path(paths, &name)
            .ok_or_else(|| format!("背景图片资源不存在：{name}"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("读取背景资源失败：{e}"))?;
        if bytes.len() as u64 > MAX_BACKGROUND_BYTES {
            return Err("背景资源过大，无法导出到单文件主题包".into());
        }
        assets.push(ThemeAsset {
            name,
            mime: "image/png".into(),
            data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        });
    }
    let package = ThemePackage {
        format: PACKAGE_FORMAT.into(),
        version: PACKAGE_VERSION,
        theme,
        assets,
    };
    serde_json::to_string_pretty(&package).map_err(|e| format!("序列化主题包失败：{e}"))
}

/// Import either a new self-contained package or a legacy plain ThemeSpec JSON.
/// Image assets are revalidated, normalized, hashed and copied under the
/// managed directory before the theme is returned.
pub fn import_theme_package(
    json: &str,
    paths: &AppPaths,
) -> std::result::Result<ThemeSpec, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("主题包 JSON 无效：{e}"))?;
    let is_package = value
        .get("format")
        .and_then(|v| v.as_str())
        .map(|f| f == PACKAGE_FORMAT)
        .unwrap_or(false);
    if is_package {
        let package: ThemePackage =
            serde_json::from_value(value).map_err(|e| format!("主题包结构无效：{e}"))?;
        if package.version != PACKAGE_VERSION {
            return Err(format!(
                "不支持的主题包版本 {}；当前只接受版本 {}",
                package.version, PACKAGE_VERSION
            ));
        }
        let mut theme = package.theme.validate_import()?;
        if theme.background.kind == BackgroundKind::Image {
            let name = theme
                .background
                .image
                .clone()
                .ok_or_else(|| "主题包缺少背景图片引用".to_string())?;
            let asset = package
                .assets
                .iter()
                .find(|asset| asset.name == name)
                .ok_or_else(|| "主题包缺少背景图片资源，可能不完整".to_string())?;
            if asset.mime != "image/png" {
                return Err("主题包背景资源不是 PNG 图片".into());
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&asset.data_base64)
                .map_err(|_| "主题包背景图片 base64 无效".to_string())?;
            if bytes.is_empty() || bytes.len() as u64 > MAX_BACKGROUND_BYTES {
                return Err("主题包背景图片为空或超出大小上限".into());
            }
            let decoded = decode_raster(&bytes)?;
            let (png, _, _, _) = normalized_png(decoded);
            let hash = Sha256::digest(&png);
            let file_name = format!(
                "bg-{}.png",
                hash.iter()
                    .take(12)
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            );
            write_managed_png(paths, &png)?;
            theme.background.image = Some(file_name);
        }
        Ok(theme.normalized())
    } else {
        let theme: ThemeSpec =
            serde_json::from_value(value).map_err(|e| format!("主题 JSON 结构无效：{e}"))?;
        let theme = theme.validate_import()?;
        if theme.background.kind == BackgroundKind::Image {
            let available = theme
                .background
                .image
                .as_deref()
                .and_then(|name| managed_background_path(paths, name))
                .is_some();
            if !available {
                return Err(
                    "该主题引用背景图片但文件不存在；请导入包含图片的完整 .imeetheme.json 主题包"
                        .into(),
                );
            }
        }
        Ok(theme)
    }
}

#[cfg(windows)]
fn wallpaper_from_registry() -> Option<PathBuf> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let subkey: Vec<u16> = r"Control Panel\Desktop"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let name: Vec<u16> = "WallPaper"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut bytes = 0u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS || bytes < 2 {
        return None;
    }
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    buffer.truncate((bytes as usize / 2).min(buffer.len()));
    while buffer.last() == Some(&0) {
        buffer.pop();
    }
    let raw = String::from_utf16_lossy(&buffer);
    let expanded = std::env::var("SystemRoot")
        .ok()
        .map(|root| raw.replace("%SystemRoot%", &root))
        .unwrap_or(raw);
    let path = PathBuf::from(expanded.trim().trim_matches('"'));
    path.is_file().then_some(path)
}

/// Current Windows desktop wallpaper path, with the standard compiled copy as
/// fallback when the original file was moved or the desktop uses a theme.
pub fn current_wallpaper_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(path) = wallpaper_from_registry() {
            return Some(path);
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            for name in ["TranscodedWallpaper", "TranscodedWallpaper.jpg"] {
                let path = PathBuf::from(&appdata)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Themes")
                    .join(name);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::{
        SystemAppearance, ThemeBackground, ThemeSettings, builtin_themes, clean_asset_name,
        resolve_theme,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn temp_paths() -> AppPaths {
        let dir = std::env::temp_dir().join(format!(
            "imee-bg-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        AppPaths::new(dir)
    }

    fn png_fixture(w: u32, h: u32, color: [u8; 4]) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "imee-bg-fixture-{}-{}-{w}x{h}.png",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        image::RgbaImage::from_pixel(w, h, image::Rgba(color))
            .save(&path)
            .unwrap();
        path
    }

    fn theme_with_bg(name: &str) -> ThemeSpec {
        let mut theme = builtin_themes()
            .into_iter()
            .find(|t| t.id == "ink")
            .unwrap();
        theme.background = ThemeBackground {
            kind: BackgroundKind::Image,
            image: Some(name.into()),
            ..ThemeBackground::default()
        };
        theme
    }

    #[test]
    fn import_generates_safe_content_addressed_asset_and_deduplicates() {
        let paths = temp_paths();
        let source = png_fixture(120, 80, [20, 60, 180, 255]);
        let info = import_background(&source, &paths).unwrap();
        assert!(info.file_name.starts_with("bg-") && info.file_name.ends_with(".png"));
        assert_eq!((info.width, info.height), (120, 80));
        assert!(info.bytes > 0);
        let target = backgrounds_dir(&paths).join(&info.file_name);
        assert!(target.is_file());
        let info2 = import_background(&source, &paths).unwrap();
        assert_eq!(info.file_name, info2.file_name);
        assert_eq!(
            std::fs::read_dir(backgrounds_dir(&paths)).unwrap().count(),
            1
        );
        assert!(clean_asset_name("../evil.png").is_none());
        let _ = std::fs::remove_dir_all(paths.home);
        let _ = std::fs::remove_file(source);
    }

    #[test]
    fn render_image_respects_fit_opacity_tint_and_auto_readability() {
        let paths = temp_paths();
        let source = png_fixture(200, 100, [245, 245, 245, 255]);
        let info = import_background(&source, &paths).unwrap();
        let mut theme = builtin_themes()
            .into_iter()
            .find(|t| t.id == "midnight")
            .unwrap();
        theme.background = ThemeBackground {
            kind: BackgroundKind::Image,
            image: Some(info.file_name.clone()),
            fit: BackgroundFit::Cover,
            opacity: 1.0,
            blur: 0.0,
            tint: 0.1,
            auto_readability: true,
            ..ThemeBackground::default()
        };
        let mut settings = ThemeSettings::default();
        settings.id = "midnight".into();
        settings.auto_scheme = false;
        let mut resolved = resolve_theme(&settings, SystemAppearance::default());
        resolved.spec = theme;
        let backdrop = crate::appearance::resolve_backdrop(&resolved, &paths);
        assert!(backdrop.is_image_based());
        let rendered = render_backdrop(&backdrop, &resolved.spec, 300, 150, 1.0).unwrap();
        assert_eq!((rendered.width, rendered.height), (300, 150));
        assert!(rendered.effective_tint >= 0.4);
        assert!(rendered.rgba.iter().skip(3).step_by(4).all(|&a| a == 255));
        // White image over a dark theme must be pulled dark enough for light
        // text to retain average contrast >= 4.5:1.
        let pixel = Rgb::new(rendered.rgba[0], rendered.rgba[1], rendered.rgba[2]);
        assert!(pixel.contrast(resolved.spec.palette.text) >= 4.5);
        let _ = std::fs::remove_dir_all(paths.home);
        let _ = std::fs::remove_file(source);
    }

    #[test]
    fn auto_readability_protects_worst_pixel_not_just_the_mean() {
        let paths = temp_paths();
        let source =
            std::env::temp_dir().join(format!("imee-bg-stripes-{}.png", std::process::id()));
        let mut img = image::RgbaImage::from_pixel(200, 100, image::Rgba([250, 250, 250, 255]));
        for y in 0..100 {
            for x in 0..80 {
                img.put_pixel(x, y, image::Rgba([16, 44, 90, 255]));
            }
        }
        img.save(&source).unwrap();
        let info = import_background(&source, &paths).unwrap();
        let mut theme = builtin_themes()
            .into_iter()
            .find(|t| t.id == "ink")
            .unwrap();
        theme.background = ThemeBackground {
            kind: BackgroundKind::Image,
            image: Some(info.file_name),
            opacity: 1.0,
            blur: 0.0,
            tint: 0.1,
            auto_readability: true,
            ..ThemeBackground::default()
        };
        let mut settings = ThemeSettings::default();
        settings.id = "ink".into();
        settings.auto_scheme = false;
        let mut resolved = resolve_theme(&settings, SystemAppearance::default());
        resolved.spec = theme;
        let backdrop = crate::appearance::resolve_backdrop(&resolved, &paths);
        let rendered = render_backdrop(&backdrop, &resolved.spec, 100, 50, 1.0).unwrap();
        assert!(
            rendered.effective_tint >= 0.5,
            "dark stripes require a much stronger scrim than the mean suggested: {}",
            rendered.effective_tint
        );
        for pixel in rendered.rgba.chunks_exact(4) {
            let c = Rgb::new(pixel[0], pixel[1], pixel[2]);
            assert!(c.contrast(resolved.spec.palette.text) >= 4.5);
            assert!(c.contrast(resolved.spec.palette.secondary) >= 3.0);
        }
        let _ = std::fs::remove_dir_all(paths.home);
        let _ = std::fs::remove_file(source);
    }

    #[test]
    fn high_contrast_and_missing_assets_fall_back_to_solid() {
        let paths = temp_paths();
        let mut settings = ThemeSettings::default();
        settings.id = "midnight".into();
        settings.auto_scheme = false;
        settings.force_high_contrast = true;
        let resolved = resolve_theme(&settings, SystemAppearance::default());
        let backdrop = crate::appearance::resolve_backdrop(&resolved, &paths);
        assert!(backdrop.is_solid());
        assert!(backdrop.fallback_reason.is_some());
        settings.force_high_contrast = false;
        let mut theme = resolve_theme(&settings, SystemAppearance::default()).spec;
        theme.background = theme_with_bg("bg-missing.png").background;
        let mut mock = resolved.clone();
        mock.spec = theme;
        let backdrop = crate::appearance::resolve_backdrop(&mock, &paths);
        assert!(backdrop.is_solid());
        let _ = std::fs::remove_dir_all(paths.home);
    }

    #[test]
    fn self_contained_package_roundtrip_carries_and_rehashes_image() {
        let paths = temp_paths();
        let source = png_fixture(64, 48, [40, 130, 90, 255]);
        let info = import_background(&source, &paths).unwrap();
        let theme = theme_with_bg(&info.file_name);
        let json = export_theme_package(&theme, &paths).unwrap();
        assert!(json.contains("imee-theme-package"));
        assert!(json.contains("data_base64"));
        let paths2 = temp_paths();
        let imported = import_theme_package(&json, &paths2).unwrap();
        assert_eq!(imported.background.kind, BackgroundKind::Image);
        let name = imported.background.image.unwrap();
        assert!(managed_background_path(&paths2, &name).is_some());
        // Legacy plain ThemeSpec without embedded image is rejected when the
        // referenced asset is unavailable instead of silently losing it.
        let plain = serde_json::to_string(&theme).unwrap();
        assert!(import_theme_package(&plain, &paths2).is_ok());
        let paths3 = temp_paths();
        assert!(import_theme_package(&plain, &paths3).is_err());
        let _ = std::fs::remove_dir_all(paths.home);
        let _ = std::fs::remove_dir_all(paths2.home);
        let _ = std::fs::remove_dir_all(paths3.home);
        let _ = std::fs::remove_file(source);
    }

    #[test]
    fn malformed_and_oversize_imports_are_rejected() {
        let paths = temp_paths();
        let junk = std::env::temp_dir().join(format!("imee-bg-junk-{}.png", std::process::id()));
        std::fs::write(&junk, b"not an image").unwrap();
        assert!(import_background(&junk, &paths).is_err());
        assert!(import_theme_package("{}", &paths).is_err());
        assert!(import_theme_package("not json", &paths).is_err());
        let _ = std::fs::remove_file(junk);
        let _ = std::fs::remove_dir_all(paths.home);
    }
}
