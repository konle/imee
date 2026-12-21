//! Supervisor for the disposable per-user AI panel process. This stays in the
//! tray, never in TSF: input must remain independent of AI availability.

use imee_core::ai_health::{AI_HEALTH_STALE_MS, AiHostState, classify, now_unix_ms, read_health};
use imee_core::config::AppPaths;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const START_GRACE: Duration = Duration::from_millis(3_500);
const MAX_BACKOFF_MS: u64 = 15_000;

pub struct AiSupervisor {
    paths: AppPaths,
    exe: Option<PathBuf>,
    child: Option<Child>,
    failures: u32,
    retry_at: Option<Instant>,
    started: Instant,
    state: AiHostState,
    last_logged: Option<String>,
    last_kill: Option<Instant>,
}

impl AiSupervisor {
    pub fn new(paths: AppPaths) -> Self {
        let exe = std::env::var_os("IMEE_AI_HOST_EXE")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("imee-ai-host.exe")))
                    .filter(|p| p.is_file())
            });
        let mut supervisor = Self {
            paths,
            exe,
            child: None,
            failures: 0,
            retry_at: None,
            started: Instant::now(),
            state: AiHostState::Starting,
            last_logged: None,
            last_kill: None,
        };
        supervisor.log_if_changed();
        supervisor.tick();
        supervisor
    }

    pub fn status_line(&self) -> String {
        match (&self.state, read_health(&self.paths)) {
            (AiHostState::Ready, Some(h)) => format!(
                "AI 助手：就绪 · 主快捷键 {} · 翻译 {}",
                h.hotkey, h.translate_hotkey
            ),
            (AiHostState::Disabled, _) => "AI 助手：配置已禁用（可在设置中启用）".into(),
            (AiHostState::Starting, _) => "AI 助手：正在启动…".into(),
            (AiHostState::Restarting, _) => "AI 助手：正在重启…".into(),
            (state, _) => format!("AI 助手：{}", state.label()),
        }
    }

    fn backoff(failures: u32) -> Duration {
        let exponent = failures.saturating_sub(1).min(5);
        Duration::from_millis((500u64 << exponent).min(MAX_BACKOFF_MS))
    }

    fn log_if_changed(&mut self) {
        let label = self.status_line();
        if self.last_logged.as_deref() != Some(label.as_str()) {
            crate::log(&self.paths, &label);
            self.last_logged = Some(label);
        }
    }

    fn schedule(&mut self, failures: u32) -> Duration {
        self.failures = failures;
        let delay = Self::backoff(self.failures);
        self.retry_at = Some(Instant::now() + delay);
        delay
    }

    fn spawn(&mut self, show: bool) -> bool {
        let Some(exe) = self.exe.clone() else {
            crate::log(&self.paths, "AI supervisor: imee-ai-host.exe not found");
            let _ = self.schedule(self.failures.saturating_add(1).max(1));
            self.state = AiHostState::Stopped;
            return false;
        };
        let mut command = Command::new(&exe);
        if show {
            command.arg("--show");
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        match command.spawn() {
            Ok(child) => {
                crate::log(
                    &self.paths,
                    &format!(
                        "AI supervisor: spawned imee-ai-host pid={} show={show}",
                        child.id()
                    ),
                );
                self.child = Some(child);
                self.started = Instant::now();
                self.retry_at = None;
                if !show {
                    self.state = AiHostState::Starting;
                }
                true
            }
            Err(error) => {
                let delay = self.schedule(self.failures.saturating_add(1).max(1));
                crate::log(
                    &self.paths,
                    &format!(
                        "AI supervisor: spawn failed: {error}; retry in {} ms",
                        delay.as_millis()
                    ),
                );
                self.state = AiHostState::Stopped;
                false
            }
        }
    }

    fn terminate_pid(pid: u32) -> bool {
        if pid == 0 || pid == std::process::id() || !Self::is_ai_image(pid) {
            return false;
        }
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) else {
                return false;
            };
            let result = TerminateProcess(handle, 0xC0DE_4941).is_ok();
            let _ = CloseHandle(handle);
            result
        }
    }

    fn is_ai_image(pid: u32) -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        };
        use windows::core::PWSTR;
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut buffer = [0u16; 1024];
            let mut length = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                Default::default(),
                PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
            .is_ok();
            let _ = CloseHandle(handle);
            ok && String::from_utf16_lossy(&buffer[..length as usize])
                .to_ascii_lowercase()
                .ends_with("\\imee-ai-host.exe")
        }
    }

    fn running_ai_pids() -> Vec<u32> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        let mut found = Vec::new();
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return found;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let name = String::from_utf16_lossy(
                        &entry.szExeFile[..entry
                            .szExeFile
                            .iter()
                            .position(|c| *c == 0)
                            .unwrap_or(entry.szExeFile.len())],
                    );
                    if name.eq_ignore_ascii_case("imee-ai-host.exe")
                        && entry.th32ProcessID != std::process::id()
                    {
                        found.push(entry.th32ProcessID);
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
        }
        found
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(Some(status)) => {
                    crate::log(
                        &self.paths,
                        &format!("AI supervisor: AI host exited ({status})"),
                    );
                    self.child = None;
                    let delay = self.schedule(self.failures.saturating_add(1).max(1));
                    self.state = AiHostState::Stopped;
                    crate::log(
                        &self.paths,
                        &format!(
                            "AI supervisor: restart scheduled in {} ms",
                            delay.as_millis()
                        ),
                    );
                }
                Ok(None) => {}
                Err(error) => {
                    crate::log(
                        &self.paths,
                        &format!("AI supervisor: try_wait failed: {error}"),
                    );
                }
            }
        }
        let health = read_health(&self.paths);
        let grace = now.duration_since(self.started) < START_GRACE;
        let mut state = classify(health.as_ref(), now_unix_ms(), grace);
        match &state {
            AiHostState::Ready | AiHostState::Disabled => {
                self.failures = 0;
                self.retry_at = None;
            }
            AiHostState::HotkeyConflict(_) => {
                // The panel is alive and useful for manual use. Do not kill it
                // just because a global hotkey is owned by another program.
                self.failures = 0;
                self.retry_at = None;
            }
            AiHostState::Unresponsive => {
                if let Some(h) = &health {
                    let stale = now_unix_ms().saturating_sub(h.updated_at_ms);
                    let can_kill = self
                        .last_kill
                        .map(|at| at.elapsed() > Duration::from_secs(3))
                        .unwrap_or(true);
                    if stale > AI_HEALTH_STALE_MS && can_kill && Self::terminate_pid(h.pid) {
                        crate::log(
                            &self.paths,
                            &format!(
                                "AI supervisor: terminated unresponsive AI host pid={} heartbeat_age_ms={stale}",
                                h.pid
                            ),
                        );
                        self.last_kill = Some(now);
                        if let Some(child) = &mut self.child {
                            let _ = child.wait();
                            self.child = None;
                        }
                        let delay = self.schedule(self.failures.saturating_add(1).max(1));
                        state = AiHostState::Restarting;
                        crate::log(
                            &self.paths,
                            &format!(
                                "AI supervisor: restart scheduled in {} ms",
                                delay.as_millis()
                            ),
                        );
                    }
                }
                if self.child.is_none() && self.retry_at.is_none() {
                    // No fresh heartbeat after the startup grace: an older
                    // Imee AI host without this health protocol may still hold
                    // the per-home mutex. Replace only the verified image.
                    for pid in Self::running_ai_pids() {
                        if Self::terminate_pid(pid) {
                            crate::log(
                                &self.paths,
                                &format!(
                                    "AI supervisor: replaced heartbeat-less AI host pid={pid}"
                                ),
                            );
                        }
                    }
                    let delay = self.schedule(self.failures.saturating_add(1).max(1));
                    state = AiHostState::Restarting;
                    crate::log(
                        &self.paths,
                        &format!(
                            "AI supervisor: restart scheduled in {} ms",
                            delay.as_millis()
                        ),
                    );
                }
            }
            AiHostState::Stopped | AiHostState::Starting | AiHostState::Restarting => {}
        }
        self.state = state;
        let should_start = matches!(
            self.state,
            AiHostState::Stopped
                | AiHostState::Starting
                | AiHostState::Restarting
                | AiHostState::Unresponsive
        );
        if should_start && self.child.is_none() && self.retry_at.map(|at| now >= at).unwrap_or(true)
        {
            self.spawn(false);
        }
        self.log_if_changed();
    }

    pub fn restart(&mut self, show: bool) -> bool {
        crate::log(
            &self.paths,
            &format!("AI supervisor: manual restart requested show={show}"),
        );
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
            self.child = None;
        }
        if let Some(h) = read_health(&self.paths) {
            if Self::terminate_pid(h.pid) {
                crate::log(
                    &self.paths,
                    &format!("AI supervisor: stopped old AI host pid={}", h.pid),
                );
            }
        }
        self.failures = 0;
        self.retry_at = None;
        self.started = Instant::now();
        self.state = AiHostState::Restarting;
        let started = self.spawn(show);
        self.log_if_changed();
        started
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_backoff_is_bounded_and_exponential() {
        assert_eq!(AiSupervisor::backoff(1), Duration::from_millis(500));
        assert_eq!(AiSupervisor::backoff(2), Duration::from_millis(1000));
        assert_eq!(AiSupervisor::backoff(3), Duration::from_millis(2000));
        assert_eq!(AiSupervisor::backoff(10), Duration::from_millis(15_000));
        assert_eq!(AiSupervisor::backoff(100), Duration::from_millis(15_000));
    }
}
