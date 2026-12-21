//! Per-user, per-home single-instance guards for background processes.
//!
//! A pid file is only a diagnostic: two processes can both write it before
//! either binds its IPC endpoint. Windows named mutexes close that startup
//! race before a second process opens librime or starts a renderer.

use std::path::Path;

fn home_hash(home: &Path) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in home.to_string_lossy().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub fn singleton_name(kind: &str, home: &Path) -> String {
    format!("Local\\Imee.{kind}.{:016x}", home_hash(home))
}

/// Owns a named mutex for the lifetime of a daemon. `Ok(None)` means another
/// process in this Windows session already owns the same home/kind guard.
#[cfg(windows)]
pub struct InstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for InstanceGuard {}

#[cfg(windows)]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
pub fn acquire_instance(kind: &str, home: &Path) -> std::io::Result<Option<InstanceGuard>> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::PCWSTR;
    let name: Vec<u16> = singleton_name(kind, home)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let handle = match unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) } {
        Ok(handle) => handle,
        Err(error) => {
            return Err(std::io::Error::from_raw_os_error(error.code().0));
        }
    };
    // Read immediately after CreateMutexW, before any other Win32 call.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Ok(None);
    }
    Ok(Some(InstanceGuard { handle }))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn singleton_is_exclusive_until_owner_drops() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let kind = format!("ImeeTest-{}-{stamp}", std::process::id());
        let home = Path::new(r"C:\Imee\Singleton\UnitTest");
        let first = acquire_instance(&kind, home).unwrap().expect("first owner");
        assert!(acquire_instance(&kind, home).unwrap().is_none());
        drop(first);
        assert!(acquire_instance(&kind, home).unwrap().is_some());
    }
}
