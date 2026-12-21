//! Per-user health contract between the disposable AI host and the resident
//! tray supervisor. This lives outside TSF: input and rendering never depend
//! on the AI assistant being available.

use crate::config::AppPaths;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const AI_HEALTH_SCHEMA: u32 = 1;
pub const AI_HEALTH_STALE_MS: u64 = 3_000;
pub const AI_HEALTH_FILE: &str = "ai-host-health.json";

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn health_path(paths: &AppPaths) -> PathBuf {
    paths.state.join(AI_HEALTH_FILE)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AiHostHealth {
    pub schema: u32,
    pub pid: u32,
    pub version: String,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    /// Monotonic counter written by the egui/UI thread. It advances only while
    /// the message loop is responsive, independent of hotkey worker state.
    pub ui_seq: u64,
    pub ai_enabled: bool,
    pub hotkey: String,
    pub translate_hotkey: String,
    pub open_registered: bool,
    pub translate_registered: bool,
}

impl Default for AiHostHealth {
    fn default() -> Self {
        Self {
            schema: AI_HEALTH_SCHEMA,
            pid: 0,
            version: String::new(),
            started_at_ms: 0,
            updated_at_ms: 0,
            ui_seq: 0,
            ai_enabled: true,
            hotkey: String::new(),
            translate_hotkey: String::new(),
            open_registered: false,
            translate_registered: false,
        }
    }
}

pub fn write_health(paths: &AppPaths, health: &AiHostHealth) -> std::io::Result<()> {
    std::fs::create_dir_all(&paths.state)?;
    let target = health_path(paths);
    let temp = paths.state.join(format!(
        "ai-host-health.{}.{}.tmp",
        std::process::id(),
        health.ui_seq
    ));
    let bytes = serde_json::to_vec(health).map_err(std::io::Error::other)?;
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, &target).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

pub fn read_health(paths: &AppPaths) -> Option<AiHostHealth> {
    let bytes = std::fs::read(health_path(paths)).ok()?;
    let health: AiHostHealth = serde_json::from_slice(&bytes).ok()?;
    (health.schema == AI_HEALTH_SCHEMA && health.pid != 0).then_some(health)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiHostState {
    Ready,
    Disabled,
    HotkeyConflict(String),
    Starting,
    Unresponsive,
    Stopped,
    Restarting,
}

impl AiHostState {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "就绪".into(),
            Self::Disabled => "已禁用".into(),
            Self::HotkeyConflict(what) => format!("{what} 注册失败（可能被其他程序占用）"),
            Self::Starting => "正在启动".into(),
            Self::Unresponsive => "无响应，准备恢复".into(),
            Self::Stopped => "未运行".into(),
            Self::Restarting => "正在重启".into(),
        }
    }
}

/// Classify a heartbeat without hiding partial failure: a live UI thread with
/// an unavailable hotkey is degraded, not "ready".
pub fn classify(health: Option<&AiHostHealth>, now_ms: u64, starting_grace: bool) -> AiHostState {
    let Some(health) = health else {
        return if starting_grace {
            AiHostState::Starting
        } else {
            AiHostState::Stopped
        };
    };
    if now_ms.saturating_sub(health.updated_at_ms) > AI_HEALTH_STALE_MS {
        return AiHostState::Unresponsive;
    }
    if !health.ai_enabled {
        return AiHostState::Disabled;
    }
    if starting_grace {
        let translate_pending =
            !health.translate_hotkey.trim().is_empty() && !health.translate_registered;
        if !health.open_registered || translate_pending {
            return AiHostState::Starting;
        }
    }
    let mut failed = Vec::new();
    if !health.open_registered {
        failed.push(health.hotkey.as_str());
    }
    if !health.translate_hotkey.trim().is_empty() && !health.translate_registered {
        failed.push(health.translate_hotkey.as_str());
    }
    if !failed.is_empty() {
        return AiHostState::HotkeyConflict(failed.join(" / "));
    }
    AiHostState::Ready
}

#[cfg(test)]
mod tests {
    use super::*;

    fn health() -> AiHostHealth {
        AiHostHealth {
            pid: 42,
            version: "test".into(),
            started_at_ms: 100,
            updated_at_ms: 1_000,
            ui_seq: 9,
            ai_enabled: true,
            hotkey: "Ctrl+Alt+Space".into(),
            translate_hotkey: "Ctrl+Alt+I".into(),
            open_registered: true,
            translate_registered: true,
            ..Default::default()
        }
    }

    #[test]
    fn fresh_fully_registered_host_is_ready() {
        assert_eq!(classify(Some(&health()), 3_500, false), AiHostState::Ready);
        assert_eq!(classify(None, 3_500, true), AiHostState::Starting);
        assert_eq!(classify(None, 3_500, false), AiHostState::Stopped);
    }

    #[test]
    fn stale_heartbeat_is_unresponsive_even_if_process_was_alive() {
        assert_eq!(
            classify(Some(&health()), 1_000 + AI_HEALTH_STALE_MS + 1, false),
            AiHostState::Unresponsive
        );
    }

    #[test]
    fn partial_hotkey_registration_is_not_reported_ready() {
        let mut h = health();
        h.open_registered = false;
        assert_eq!(
            classify(Some(&h), 1_200, false),
            AiHostState::HotkeyConflict("Ctrl+Alt+Space".into())
        );
        h.ai_enabled = false;
        assert_eq!(classify(Some(&h), 1_200, false), AiHostState::Disabled);
    }

    #[test]
    fn health_round_trips_through_the_per_home_state_directory() {
        let root = std::env::temp_dir().join(format!("imee-ai-health-{}", std::process::id()));
        let paths = AppPaths::new(root.clone());
        let mut h = health();
        h.updated_at_ms = now_unix_ms();
        write_health(&paths, &h).unwrap();
        assert_eq!(read_health(&paths), Some(h));
        let _ = std::fs::remove_dir_all(root);
    }
}
