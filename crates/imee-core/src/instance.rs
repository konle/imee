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

/// Owns an exclusive `flock` on a per-home lock file on Unix platforms.
#[cfg(unix)]
pub struct InstanceGuard {
    _file: std::fs::File,
}

#[cfg(unix)]
pub fn acquire_instance(kind: &str, home: &Path) -> std::io::Result<Option<InstanceGuard>> {
    use std::os::unix::io::AsRawFd;
    let state = home.join("state");
    std::fs::create_dir_all(&state)?;
    let safe_kind: String = kind
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = state.join(format!("{safe_kind}.lock"));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&path)?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::WouldBlock
            || err.raw_os_error() == Some(libc::EAGAIN)
            || err.raw_os_error() == Some(libc::EWOULDBLOCK)
        {
            return Ok(None);
        }
        return Err(err);
    }
    Ok(Some(InstanceGuard { _file: file }))
}

/// Owns the per-home deployment lock for the lifetime of a deployment.
///
/// Held from stopping the old engine through the end of deploy/probe so TSF,
/// tray and UI cannot spawn a second librime process against the same workspace.
pub struct DeploymentGuard {
    _file: std::fs::File,
}

impl DeploymentGuard {
    pub fn acquire(home: &Path) -> std::io::Result<Option<Self>> {
        let state = home.join("state");
        std::fs::create_dir_all(&state)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(state.join("deploy.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(err)) => Err(err),
        }
    }
}

/// True while another live process owns the deployment lock for `home`.
pub fn deployment_in_progress(home: &Path) -> std::io::Result<bool> {
    Ok(DeploymentGuard::acquire(home)?.is_none())
}

#[cfg(test)]
mod deployment_tests {
    use super::*;

    #[test]
    fn deployment_guard_is_exclusive_and_releases_on_drop() {
        let temp = tempfile::tempdir().unwrap();
        assert!(!deployment_in_progress(temp.path()).unwrap());
        let guard = DeploymentGuard::acquire(temp.path())
            .unwrap()
            .expect("first owner");
        assert!(deployment_in_progress(temp.path()).unwrap());
        assert!(DeploymentGuard::acquire(temp.path()).unwrap().is_none());
        drop(guard);
        assert!(!deployment_in_progress(temp.path()).unwrap());
        assert!(DeploymentGuard::acquire(temp.path()).unwrap().is_some());
    }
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
