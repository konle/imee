//! Control-plane helpers shared by the CLI, UI and TSF client.

use crate::config::AppPaths;
use crate::error::{ImeeError, Result};
use crate::ipc::connect_pipe;
use crate::protocol::{Request, Response};
use crate::runtime::engine_daemon_path;
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;

/// One synchronous request to a running daemon. A zero timeout makes a single probe.
pub fn rpc(paths: &AppPaths, request: &Request, timeout: Duration) -> Result<Response> {
    let name = paths.pipe_name();
    let mut endpoint = connect_pipe(&name, timeout)
        .map_err(|e| ImeeError::Ipc(format!("无法连接引擎服务（{name}）：{e}")))?;
    endpoint.send(request)?;
    let response: Response = endpoint.recv()?;
    match response {
        Response::Error { message } => Err(ImeeError::Other(message)),
        other => Ok(other),
    }
}

pub fn try_ping(paths: &AppPaths) -> Option<(u32, bool, String)> {
    if let Ok(Response::Pong {
        pid,
        engine_ready,
        notice,
        ..
    }) = rpc(paths, &Request::Ping, Duration::ZERO)
    {
        Some((pid, engine_ready, notice))
    } else {
        None
    }
}

pub fn daemon_engine_path() -> Result<std::path::PathBuf> {
    engine_daemon_path().ok_or_else(|| {
        ImeeError::Other("找不到 imee-engine.exe，请确认它与 Imee 可执行文件位于同一目录。".into())
    })
}

fn ensure_not_deploying(paths: &AppPaths) -> Result<()> {
    if crate::instance::deployment_in_progress(&paths.home)
        .map_err(|e| ImeeError::Other(format!("无法检查部署锁：{e}")))?
    {
        return Err(ImeeError::Other(
            "正在部署 Rime 词库，暂不启动引擎。".into(),
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub fn spawn_daemon(paths: &AppPaths, engine_exe: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    ensure_not_deploying(paths)?;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION,
        STARTUPINFOW,
    };
    // Use CreateProcessW with bInheritHandles = FALSE. Rust's Command on Windows
    // may still let the resident daemon inherit a caller's redirected stdout pipe,
    // which would keep consoles and CI runners waiting until the daemon exits.
    let exe_wide: Vec<u16> = engine_exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut cmd: Vec<u16> = format!(
        "\"{}\" --home \"{}\"",
        engine_exe.display(),
        paths.home.display()
    )
    .encode_utf16()
    .chain(std::iter::once(0))
    .collect();
    let workdir: Vec<u16> = engine_exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        CreateProcessW(
            exe_wide.as_ptr(),
            cmd.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0, // do not inherit any pipes or handles
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
            std::ptr::null(),
            workdir.as_ptr(),
            &startup,
            &mut info,
        )
    };
    if ok == 0 {
        return Err(ImeeError::Ipc(format!(
            "无法启动 {}：{}",
            engine_exe.display(),
            std::io::Error::last_os_error()
        )));
    }
    unsafe {
        CloseHandle(info.hThread);
        CloseHandle(info.hProcess);
    }
    Ok(())
}

#[cfg(unix)]
pub fn spawn_daemon(paths: &AppPaths, engine_exe: &Path) -> Result<()> {
    use std::process::{Command, Stdio};
    ensure_not_deploying(paths)?;
    let mut command = Command::new(engine_exe);
    command
        .arg("--home")
        .arg(&paths.home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| ImeeError::Ipc(format!("无法启动 {}：{e}", engine_exe.display())))
}

/// Start the daemon if it is not already running and wait for a Pong.
pub fn ensure_daemon(paths: &AppPaths, timeout: Duration) -> Result<()> {
    ensure_daemon_with(paths, None, timeout)
}

/// Like `ensure_daemon`, but allows a host such as the TSF DLL to pass the
/// engine beside that DLL. This matters for development hosts whose executable
/// lives in another directory, and for side-by-side application layouts.
pub fn ensure_daemon_with(
    paths: &AppPaths,
    explicit_engine: Option<&Path>,
    timeout: Duration,
) -> Result<()> {
    if try_ping(paths).is_some() {
        return Ok(());
    }
    paths.ensure_dirs()?;
    let exe = match explicit_engine {
        Some(path) if path.is_file() => path.to_path_buf(),
        _ => daemon_engine_path()?,
    };
    spawn_daemon(paths, &exe)?;
    let start = Instant::now();
    loop {
        if let Some((_, ready, _)) = try_ping(paths) {
            if ready {
                return Ok(());
            }
        }
        if start.elapsed() >= timeout {
            return Err(ImeeError::Ipc(format!(
                "引擎服务在 {} 秒内未就绪。请查看日志：{}",
                timeout.as_secs_f32(),
                paths.logs.join("engine.log").display()
            )));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

/// Ask the daemon to finalize librime and wait for its process to exit.
pub fn stop_daemon(paths: &AppPaths, timeout: Duration) -> Result<bool> {
    let Some((pid, _, _)) = try_ping(paths) else {
        return Ok(false);
    };
    let _ = rpc(paths, &Request::Shutdown, Duration::from_secs(1));
    let start = Instant::now();
    loop {
        if try_ping(paths).is_none() {
            return Ok(true);
        }
        if start.elapsed() >= timeout {
            return Err(ImeeError::Ipc(format!(
                "引擎服务 pid={pid} 未在 {} 秒内退出，可能正忙。",
                timeout.as_secs_f32()
            )));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

/// Gracefully flush librime, start a fresh daemon, and report the new process.
/// Callers keep their existing input sessions reconnecting on next use; no
/// Windows sign-out or TSF reload is necessary for an engine-only update.
pub fn restart_daemon(
    paths: &AppPaths,
    stop_timeout: Duration,
    start_timeout: Duration,
) -> Result<(Option<u32>, u32)> {
    restart_daemon_with(paths, None, stop_timeout, start_timeout)
}

/// Graceful restart with an explicit daemon binary supplied by the frontend.
pub fn restart_daemon_with(
    paths: &AppPaths,
    explicit_engine: Option<&Path>,
    stop_timeout: Duration,
    start_timeout: Duration,
) -> Result<(Option<u32>, u32)> {
    let old_pid = try_ping(paths).map(|(pid, _, _)| pid);
    stop_daemon(paths, stop_timeout)?;
    ensure_daemon_with(paths, explicit_engine, start_timeout)?;
    let new_pid = try_ping(paths)
        .map(|(pid, _, _)| pid)
        .ok_or_else(|| ImeeError::Ipc("引擎重启后未能确认新进程就绪。".into()))?;
    Ok((old_pid, new_pid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::DeploymentGuard;

    #[test]
    fn spawn_daemon_refuses_while_deployment_lock_is_held() {
        let home = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(home.path());
        let guard = DeploymentGuard::acquire(home.path())
            .unwrap()
            .expect("deploy guard");
        let error = spawn_daemon(&paths, Path::new("imee-engine.exe"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("正在部署"), "{error}");
        drop(guard);
    }
}
