//! Per-user secret storage backed by Windows DPAPI.
//!
//! Plaintext credentials are only held in memory while saving or loading. On
//! disk every slot contains DPAPI ciphertext under `%LOCALAPPDATA%\Imee\secrets`.

use crate::config::AppPaths;
use crate::error::{ImeeError, IoContext, Result};
use std::path::PathBuf;

fn secret_path(paths: &AppPaths, file_name: &str) -> PathBuf {
    paths.home.join("secrets").join(file_name)
}

/// Encrypt a secret for the signed-in Windows user and atomically replace the
/// named slot. An empty secret removes the slot.
pub(crate) fn save_secret(paths: &AppPaths, file_name: &str, secret: &str) -> Result<()> {
    debug_assert!(
        !file_name.is_empty()
            && file_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    );
    let path = secret_path(paths, file_name);
    if secret.is_empty() {
        if path.is_file() {
            std::fs::remove_file(&path).at(&path)?;
        }
        let stale_tmp = path.with_extension("dpapi.tmp");
        if stale_tmp.is_file() {
            let _ = std::fs::remove_file(stale_tmp);
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::LocalFree;
        use windows::Win32::Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
        };
        let mut input = secret.as_bytes().to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        let protect = unsafe {
            CryptProtectData(
                &in_blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        input.fill(0);
        protect.map_err(|e| ImeeError::Config(format!("Windows DPAPI 加密失败：{e}")))?;
        let cipher =
            unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
        unsafe {
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(out.pbData as *mut _));
        }
        let parent = path.parent().expect("secret path always has a parent");
        std::fs::create_dir_all(parent).at(parent)?;
        let tmp = path.with_extension("dpapi.tmp");
        std::fs::write(&tmp, cipher).at(&tmp)?;
        if let Err(e) = std::fs::rename(&tmp, &path).at(&path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (secret, paths, file_name);
        return Err(ImeeError::Config(
            "Windows DPAPI 凭据存储仅支持 Windows".into(),
        ));
    }
    Ok(())
}

/// Decrypt a saved secret for the current user. A missing, empty, or
/// undecryptable slot returns `None`; callers that must distinguish a damaged
/// credential file from an absent one check the slot's presence separately.
pub(crate) fn load_secret(paths: &AppPaths, file_name: &str) -> Option<String> {
    let cipher = std::fs::read(secret_path(paths, file_name)).ok()?;
    if cipher.is_empty() {
        return None;
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::LocalFree;
        use windows::Win32::Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
        };
        let mut input = cipher;
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        let opened = unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if opened.is_err() {
            return None;
        }
        let plain = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
        unsafe {
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(out.pbData as *mut _));
        }
        String::from_utf8(plain).ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}
