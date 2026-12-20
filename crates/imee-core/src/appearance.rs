//! Appearance contract shared by the settings GUI and disposable renderers.
//!
//! The TSF shim deliberately does not decide how a palette or font is painted.
//! Renderers own that interpretation and read this global, persisted snapshot.
//! Adding a new appearance option therefore changes the GUI/core settings and
//! the renderer, not code already loaded into application processes.

use crate::config::{AppPaths, Settings};
use crate::error::Result;
use serde::{Deserialize, Serialize};

/// The renderer understands a host-owned appearance snapshot. Older shims do
/// not send this field; new renderers still load the snapshot directly from
/// disk, so this marker is informational and additive.
pub const APPEARANCE_OWNER_RENDERER: u32 = 2;

/// Canonical name of the per-user settings-change broadcast. Windows resolves
/// this exact string to the same registered message number in every process.
pub const SETTINGS_CHANGED_MESSAGE: &str = "Imee.SettingsChanged.v1";

/// Fully normalized, paint-ready appearance values. No filesystem access is
/// needed to compare snapshots; private font loading belongs to the renderer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuntimeAppearance {
    pub palette: String,
    pub candidate_scale: f32,
    pub show_comments: bool,
    pub candidate_font: Option<String>,
    pub candidate_font_path: Option<String>,
}

impl Default for RuntimeAppearance {
    fn default() -> Self {
        Self {
            palette: "ink".into(),
            candidate_scale: 1.0,
            show_comments: true,
            candidate_font: None,
            candidate_font_path: None,
        }
    }
}

impl RuntimeAppearance {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            palette: settings.palette.clone(),
            candidate_scale: settings.candidate_scale,
            show_comments: settings.show_comments,
            candidate_font: settings.candidate_font.clone(),
            candidate_font_path: settings.candidate_font_path.clone(),
        }
        .normalized()
    }

    pub fn normalized(mut self) -> Self {
        self.palette = match self.palette.trim().to_ascii_lowercase().as_str() {
            "midnight" => "midnight",
            "jade" => "jade",
            _ => "ink",
        }
        .into();
        self.candidate_scale = if self.candidate_scale.is_finite() {
            self.candidate_scale.clamp(0.8, 1.6)
        } else {
            1.0
        };
        self.candidate_font = clean_optional(self.candidate_font);
        self.candidate_font_path = clean_optional(self.candidate_font_path);
        self
    }
}

fn clean_optional(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let trimmed = v.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

/// Read the renderer's own global settings. `Ok(None)` means no settings file
/// exists yet; callers may then use defaults or the legacy render fields.
pub fn load_render_appearance(paths: &AppPaths) -> Result<Option<RuntimeAppearance>> {
    if !paths.settings.is_file() {
        return Ok(None);
    }
    Ok(Some(RuntimeAppearance::from_settings(
        &paths.load_settings()?,
    )))
}

#[cfg(windows)]
pub fn settings_changed_message_id() -> u32 {
    let wide: Vec<u16> = SETTINGS_CHANGED_MESSAGE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(windows::core::PCWSTR(
            wide.as_ptr(),
        ))
    }
}

/// Wake every top-level renderer window. The notification carries no data:
/// renderers reload the atomic settings file themselves, so there is no stale
/// or application-specific copy in the message. Returns false if Windows
/// rejected the notification; normal per-key rendering still picks up changes.
#[cfg(windows)]
pub fn broadcast_settings_changed() -> bool {
    let id = settings_changed_message_id();
    if id == 0 {
        return false;
    }
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::PostMessageW(
            windows::Win32::UI::WindowsAndMessaging::HWND_BROADCAST,
            id,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(0),
        )
        .is_ok()
    }
}

#[cfg(not(windows))]
pub fn broadcast_settings_changed() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_appearance_normalizes_and_ignores_unrelated_settings() {
        let mut settings = Settings::default();
        settings.palette = "  MIDNIGHT ".into();
        settings.candidate_scale = 9.0;
        settings.show_comments = false;
        settings.candidate_font = Some("  KaiTi  ".into());
        settings.candidate_font_path = Some("   ".into());
        let a = RuntimeAppearance::from_settings(&settings);
        assert_eq!(a.palette, "midnight");
        assert_eq!(a.candidate_scale, 1.6);
        assert!(!a.show_comments);
        assert_eq!(a.candidate_font.as_deref(), Some("KaiTi"));
        assert_eq!(a.candidate_font_path, None);
        settings.palette = "unknown-future-name".into();
        settings.candidate_scale = f32::NAN;
        let b = RuntimeAppearance::from_settings(&settings);
        assert_eq!(b.palette, "ink");
        assert_eq!(b.candidate_scale, 1.0);
    }

    #[test]
    fn renderer_snapshot_is_loaded_from_disk_independently_of_tsf_state() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path());
        assert_eq!(load_render_appearance(&paths).unwrap(), None);
        let mut settings = Settings::default();
        settings.palette = "jade".into();
        settings.candidate_scale = 1.25;
        settings.candidate_font = Some("霞鹜文楷等宽".into());
        settings.candidate_font_path = Some("D:/Imee/fonts/my-font.ttf".into());
        paths.save_settings(&settings).unwrap();
        let loaded = load_render_appearance(&paths).unwrap().unwrap();
        assert_eq!(loaded, RuntimeAppearance::from_settings(&settings));
    }

    #[cfg(windows)]
    #[test]
    fn settings_broadcast_uses_a_stable_registered_window_message() {
        let a = settings_changed_message_id();
        let b = settings_changed_message_id();
        assert!(a >= 0xC000 && a <= 0xFFFF);
        assert_eq!(a, b);
    }
}
