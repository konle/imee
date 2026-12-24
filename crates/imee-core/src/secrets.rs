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
        #[cfg(target_os = "macos")]
        keychain_delete(file_name);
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
    #[cfg(target_os = "macos")]
    {
        keychain_save(file_name, secret)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = (secret, paths, file_name);
        return Err(ImeeError::Config(
            "当前平台尚未实现系统凭据存储；请在 macOS 或 Windows 上保存密钥。".into(),
        ));
    }
    Ok(())
}

/// Store a secret in the user's login Keychain on macOS. `security` is a
/// system tool present on every macOS installation; secrets never touch disk
/// under the Imee home directory.
#[cfg(target_os = "macos")]
fn keychain_save(file_name: &str, secret: &str) -> Result<()> {
    let status = std::process::Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-a",
            file_name,
            "-s",
            "Imee",
            "-w",
            secret,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| ImeeError::Config(format!("调用 macOS Keychain 失败：{e}")))?;
    if !status.success() {
        return Err(ImeeError::Config(
            "写入 macOS Keychain 失败（请检查钥匙串访问权限）。".into(),
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn keychain_delete(file_name: &str) {
    let _ = std::process::Command::new("/usr/bin/security")
        .args([
            "delete-generic-password",
            "-a",
            file_name,
            "-s",
            "Imee",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(target_os = "macos")]
fn keychain_load(file_name: &str) -> Option<String> {
    let output = std::process::Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-a",
            file_name,
            "-s",
            "Imee",
            "-w",
        ])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let trimmed = text.trim_end_matches(['\r', '\n']).to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Decrypt a saved secret for the current user. A missing, empty, or
/// undecryptable slot returns `None`; callers that must distinguish a damaged
/// credential file from an absent one check the slot's presence separately.
pub(crate) fn load_secret(paths: &AppPaths, file_name: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let _ = paths;
        keychain_load(file_name)
    }
    #[cfg(windows)]
    {
        let cipher = std::fs::read(secret_path(paths, file_name)).ok()?;
        if cipher.is_empty() {
            return None;
        }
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
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = (paths, file_name, std::fs::read(secret_path(paths, file_name)));
        None
    }
}
