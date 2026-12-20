//! AI configuration helpers. Model transport lives in the replaceable
//! `imee-ai-host` process; credentials never enter settings.json.

use crate::config::AppPaths;
use crate::error::{ImeeError, IoContext, Result};
use std::path::PathBuf;

fn secret_path(paths: &AppPaths) -> PathBuf {
    paths.home.join("secrets").join("ai_api_key.dpapi")
}

/// Encrypt an API key with Windows DPAPI for the current user and store only
/// ciphertext under the Imee home. An empty key removes the stored secret.
pub fn save_ai_api_key(paths: &AppPaths, key: &str) -> Result<()> {
    let path = secret_path(paths);
    if key.is_empty() {
        if path.is_file() {
            std::fs::remove_file(&path).at(&path)?;
        }
        return Ok(());
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::LocalFree;
        use windows::Win32::Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
        };
        let mut input = key.as_bytes().to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &in_blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .map_err(|e| ImeeError::Config(format!("Windows DPAPI 加密失败：{e}")))?;
        let cipher =
            unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
        unsafe {
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(out.pbData as *mut _));
        }
        input.fill(0);
        std::fs::create_dir_all(path.parent().unwrap()).at(path.parent().unwrap())?;
        let tmp = path.with_extension("dpapi.tmp");
        std::fs::write(&tmp, cipher).at(&tmp)?;
        std::fs::rename(&tmp, &path).at(&path)?;
    }
    Ok(())
}

/// Decrypt the current user's API key. Missing or undecryptable credentials
/// return None; callers report a configuration error only when remote AI is used.
pub fn load_ai_api_key(paths: &AppPaths) -> Option<String> {
    let cipher = std::fs::read(secret_path(paths)).ok()?;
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
        unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .ok()?;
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
