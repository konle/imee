//! Candidate-window font discovery, private-font import and lightweight sfnt
//! family-name extraction (TTF, OTF, TTC/OTC).

use crate::error::{ImeeError, Result};
use std::path::{Path, PathBuf};

fn u16be(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}
fn u32be(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

/// Read the typographic family (name ID 16) or legacy family (name ID 1)
/// from the first face. Pure parser: imported files are never executed.
pub fn font_family_from_bytes(bytes: &[u8]) -> Option<String> {
    let mut font_off = 0usize;
    if bytes.get(0..4) == Some(b"ttcf") {
        font_off = u32be(bytes, 12)? as usize;
    }
    let num_tables = u16be(bytes, font_off + 4)? as usize;
    let mut name_off = None;
    let mut name_len = 0usize;
    for i in 0..num_tables {
        let rec = font_off + 12 + i * 16;
        if bytes.get(rec..rec + 4) == Some(b"name") {
            name_off = Some(u32be(bytes, rec + 8)? as usize);
            name_len = u32be(bytes, rec + 12)? as usize;
            break;
        }
    }
    let base = name_off?;
    let name = bytes.get(base..base.checked_add(name_len)?)?;
    let count = u16be(name, 2)? as usize;
    let strings = u16be(name, 4)? as usize;
    let mut best: Option<(i32, String)> = None;
    for i in 0..count {
        let r = 6 + i * 12;
        let platform = u16be(name, r)?;
        let encoding = u16be(name, r + 2)?;
        let language = u16be(name, r + 4)?;
        let id = u16be(name, r + 6)?;
        if id != 16 && id != 1 {
            continue;
        }
        let len = u16be(name, r + 8)? as usize;
        let off = strings.checked_add(u16be(name, r + 10)? as usize)?;
        let raw = name.get(off..off.checked_add(len)?)?;
        let text = if platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10)) {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else if platform == 1 && encoding == 0 {
            raw.iter().map(|b| *b as char).collect()
        } else {
            continue;
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        // GDI's face-name matching on Windows resolves the English legacy
        // family (name ID 1, en-US), even on a Chinese UI. CJK fonts often also
        // carry a localized typographic ID 16; preferring that made imported
        // fonts silent fallbacks because CreateFontW could not find it.
        let score = if platform == 3 && language == 0x0409 {
            1000 + if id == 1 { 200 } else { 190 }
        } else if platform == 0 {
            500 + if id == 1 { 20 } else { 10 }
        } else if platform == 1 && language == 0 {
            300 + if id == 1 { 20 } else { 10 }
        } else if platform == 3 {
            100 + if id == 16 { 20 } else { 10 }
        } else {
            10
        };
        if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, text));
        }
    }
    best.map(|b| b.1)
}

/// Copy a third-party font into the application's own `fonts/` directory,
/// atomically and without touching the user's original file.
pub fn import_private_font(source: &Path, install_dir: &Path) -> Result<(PathBuf, String)> {
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc") {
        return Err(ImeeError::Other(
            "仅支持 .ttf、.otf、.ttc、.otc 字体文件".into(),
        ));
    }
    let meta =
        std::fs::metadata(source).map_err(|e| ImeeError::Other(format!("无法读取字体：{e}")))?;
    if !meta.is_file() || meta.len() < 64 || meta.len() > 160 * 1024 * 1024 {
        return Err(ImeeError::Other("字体文件为空、无效或超过 160 MiB".into()));
    }
    let bytes =
        std::fs::read(source).map_err(|e| ImeeError::Other(format!("读取字体失败：{e}")))?;
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-font");
    let safe: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let family = font_family_from_bytes(&bytes).ok_or_else(|| {
        ImeeError::Other(
            "无法从字体文件读取字体族名称，文件可能不是有效的 OpenType/TrueType 字体".into(),
        )
    })?;
    let dir = install_dir.join("fonts");
    std::fs::create_dir_all(&dir)
        .map_err(|e| ImeeError::Other(format!("无法创建字体目录 {}：{e}", dir.display())))?;
    let dest = dir.join(format!("{safe}.{ext}"));
    let tmp = dir.join(format!("{safe}.{ext}.tmp"));
    std::fs::write(&tmp, &bytes)
        .map_err(|e| ImeeError::Other(format!("写入字体失败（安装目录可能只读）：{e}")))?;
    if dest.exists() {
        let _ = std::fs::remove_file(&dest);
    }
    std::fs::rename(&tmp, &dest).map_err(|e| ImeeError::Other(format!("保存字体失败：{e}")))?;
    Ok((dest, family))
}

/// Enumerate installed GDI font families for the settings picker.
#[cfg(windows)]
pub fn system_font_families() -> Vec<String> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Gdi::{
        DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
    };
    unsafe extern "system" fn collect(
        lf: *const LOGFONTW,
        _metric: *const TEXTMETRICW,
        _font_type: u32,
        data: LPARAM,
    ) -> i32 {
        unsafe {
            let names = &mut *(data.0 as *mut Vec<String>);
            let end = lf
                .read()
                .lfFaceName
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(32);
            let face = (*lf).lfFaceName;
            let name = String::from_utf16_lossy(&face[..end]);
            if !name.is_empty() && !name.starts_with('@') {
                names.push(name);
            }
        }
        1
    }
    let mut names: Vec<String> = Vec::new();
    unsafe {
        let dc = GetDC(None);
        if !dc.0.is_null() {
            let mut lf = LOGFONTW::default();
            lf.lfCharSet = DEFAULT_CHARSET;
            let _ = EnumFontFamiliesExW(
                dc,
                &lf,
                Some(collect),
                LPARAM((&mut names as *mut Vec<String>) as isize),
                0u32,
            );
            ReleaseDC(None, dc);
        }
    }
    names.sort_by_key(|s| s.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// Map a GDI family name to an installed font file for GUI previews.
/// Checks per-user fonts first (for example LXGW WenKai installed without
/// elevation), then machine-wide fonts. Returns None instead of guessing when
/// the family is absent.
#[cfg(windows)]
pub fn resolve_system_font_file(family: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };
    let family = family.trim();
    if family.is_empty() {
        return None;
    }
    let key_name: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut best: Option<(i32, PathBuf)> = None;
    for root in [
        windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
        windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE,
    ] {
        let mut key: HKEY = std::ptr::null_mut();
        let status = unsafe { RegOpenKeyExW(root, key_name.as_ptr(), 0, KEY_READ, &mut key) };
        if status != 0 {
            continue;
        }
        let mut index = 0u32;
        loop {
            let mut name = [0u16; 512];
            let mut name_len = name.len() as u32;
            let mut kind = 0u32;
            let mut data = [0u16; 2048];
            let mut data_bytes = (data.len() * 2) as u32;
            let status = unsafe {
                RegEnumValueW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null_mut(),
                    &mut kind,
                    data.as_mut_ptr() as *mut u8,
                    &mut data_bytes,
                )
            };
            index += 1;
            if status != 0 {
                break;
            }
            if kind != REG_SZ {
                continue;
            }
            let value_name = String::from_utf16_lossy(&name[..name_len as usize]);
            let value_data =
                String::from_utf16_lossy(&data[..(data_bytes as usize / 2).min(data.len())]);
            let value_data = value_data.trim_matches('\0').trim().trim_matches('"');
            let Some(score) = font_value_score(&value_name, family) else {
                continue;
            };
            let path = PathBuf::from(value_data);
            let path = if path.is_absolute() {
                path
            } else {
                let windir = std::env::var_os("WINDIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
                windir.join("Fonts").join(path)
            };
            if !path.is_file() {
                continue;
            }
            if best.as_ref().map(|(old, _)| score > *old).unwrap_or(true) {
                best = Some((score, path));
            }
        }
        unsafe { RegCloseKey(key) };
    }
    best.map(|(_, path)| path)
}

#[cfg(windows)]
fn font_value_score(value_name: &str, family: &str) -> Option<i32> {
    let cleaned = value_name
        .trim()
        .trim_end_matches(" (TrueType)")
        .trim_end_matches(" (OpenType)")
        .trim();
    let mut best: Option<i32> = None;
    for alias in cleaned.split('&').map(str::trim) {
        let score = if alias.eq_ignore_ascii_case(family) {
            Some(100)
        } else if alias.len() > family.len()
            && alias
                .get(..family.len())
                .map(|prefix| prefix.eq_ignore_ascii_case(family))
                .unwrap_or(false)
            && alias.as_bytes().get(family.len()) == Some(&b' ')
        {
            let style = alias[family.len() + 1..].trim().to_ascii_lowercase();
            Some(match style.as_str() {
                "regular" | "normal" | "book" | "roman" => 95,
                "medium" | "semibold" | "demibold" => 80,
                "light" | "semilight" => 75,
                "bold" | "italic" | "oblique" | "bold italic" => 60,
                _ => 40,
            })
        } else {
            None
        };
        if let Some(score) = score {
            best = Some(best.map_or(score, |old| old.max(score)));
        }
    }
    best
}

#[cfg(not(windows))]
fn font_family_from_file(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head).ok()?;
    let font_off = if &head[0..4] == b"ttcf" {
        let mut off = [0u8; 4];
        file.seek(SeekFrom::Start(12)).ok()?;
        file.read_exact(&mut off).ok()?;
        u32::from_be_bytes(off) as u64
    } else {
        0
    };
    file.seek(SeekFrom::Start(font_off)).ok()?;
    let mut sfnt = [0u8; 12];
    file.read_exact(&mut sfnt).ok()?;
    let num_tables = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
    if num_tables == 0 || num_tables > 512 {
        return None;
    }
    let mut records = vec![0u8; num_tables * 16];
    file.read_exact(&mut records).ok()?;
    let mut name_off = None;
    let mut name_len = 0usize;
    for i in 0..num_tables {
        let rec = &records[i * 16..i * 16 + 16];
        if &rec[0..4] == b"name" {
            name_off = Some(u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]) as u64);
            name_len = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]) as usize;
            break;
        }
    }
    let name_off = name_off?;
    if name_len == 0 || name_len > 8 * 1024 * 1024 {
        return None;
    }
    let mut name_table = vec![0u8; name_len];
    file.seek(SeekFrom::Start(name_off)).ok()?;
    file.read_exact(&mut name_table).ok()?;
    // Re-wrap the name table as a minimal one-table sfnt so the shared parser
    // can be reused for TTF/OTF/TTC faces.
    let mut synthetic = vec![0u8; 12 + 16 + name_len];
    synthetic[4..6].copy_from_slice(&1u16.to_be_bytes());
    synthetic[12..16].copy_from_slice(b"name");
    synthetic[12 + 8..12 + 12].copy_from_slice(&(28u32).to_be_bytes());
    synthetic[12 + 12..12 + 16].copy_from_slice(&(name_len as u32).to_be_bytes());
    synthetic[28..].copy_from_slice(&name_table);
    font_family_from_bytes(&synthetic)
}

#[cfg(not(windows))]
fn system_font_index() -> &'static Vec<(String, PathBuf)> {
    use std::sync::OnceLock;
    static INDEX: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut roots: Vec<PathBuf> = Vec::new();
        roots.push(PathBuf::from("/System/Library/Fonts"));
        roots.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home).join("Library").join("Fonts"));
        }
        roots.push(PathBuf::from("/usr/share/fonts"));
        let mut files = Vec::new();
        fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
            if depth > 3 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, depth + 1, out);
                } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "ttf" | "otf" | "ttc" | "otc"
                    ) {
                        out.push(path);
                    }
                }
            }
        }
        for root in roots {
            walk(&root, 0, &mut files);
        }
        let mut out = Vec::new();
        for file in files {
            if let Some(family) = font_family_from_file(&file) {
                out.push((family, file));
            }
        }
        out
    })
}

#[cfg(not(windows))]
pub fn system_font_families() -> Vec<String> {
    let mut names: Vec<String> = system_font_index()
        .iter()
        .map(|(family, _)| family.clone())
        .collect();
    names.sort_by_key(|s| s.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

#[cfg(not(windows))]
pub fn resolve_system_font_file(family: &str) -> Option<PathBuf> {
    let family = family.trim();
    if family.is_empty() {
        return None;
    }
    system_font_index()
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(family))
        .map(|(_, path)| path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_font_is_rejected_without_panicking() {
        assert_eq!(font_family_from_bytes(b"not-a-font"), None);
        assert_eq!(font_family_from_bytes(&[b't', b't', b'c', b'f']), None);
    }
}
