use crate::error::{ImeeError, IoContext, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// User-editable settings. Stored as pretty JSON in `<home>/settings.json`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Path to the user's Wanxiang (万象) Rime directory. Never modified by Imee.
    pub wanxiang_path: Option<PathBuf>,
    /// Optional explicit librime DLL path. Auto-detected when absent.
    pub engine_path: Option<PathBuf>,
    /// Optional explicit Rime shared-data directory. Auto-detected when absent.
    pub shared_data_dir: Option<PathBuf>,
    /// Enabled schemas, in menu order. `None` means "inherit source default.yaml".
    pub enabled_schemas: Option<Vec<String>>,
    /// Optional dictionaries enabled per schema, keyed by schema id. The values
    /// are stable logical optional-dictionary ids such as `wuzhong`; the
    /// schema's Pro/Lite/Base suffix is resolved at deploy time.
    #[serde(default)]
    pub enabled_dictionaries: BTreeMap<String, Vec<String>>,
    /// Candidate window palette: "ink" (warm paper), "midnight" (dark), "jade" (green).
    pub palette: String,
    /// Full appearance/theme contract. `None` keeps compatibility with 0.14.x
    /// settings files and migrates from `palette` without changing their look.
    pub theme: Option<crate::appearance::ThemeSettings>,
    /// Accent used by the settings app: "auto", "light" or "dark".
    pub appearance: String,
    pub show_comments: bool,
    pub menu_hotkey: String,
    pub candidate_scale: f32,
    /// Candidate-window face family. None means Imee's default Microsoft YaHei UI.
    pub candidate_font: Option<String>,
    /// Absolute path of a privately imported font copied into `<install>\fonts`.
    pub candidate_font_path: Option<String>,
    /// Local, offline speech recognition. Independent of any text LLM.
    pub voice: VoiceSettings,
    /// Cross-module behavior settings shown on the General page.
    pub general: GeneralSettings,
    /// Optional AI writing assistant providers. Independent of ASR.
    pub ai: AiSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GeneralSettings {
    /// When true, CapsLock toggles Chinese/English direct mode
    /// (`good_old_caps_lock: false` in Imee's generated Rime patch).
    pub capslock_switches_ime: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            capslock_switches_ime: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AiSettings {
    pub enabled: bool,
    /// Global hotkey opening the unified AI panel.
    pub hotkey: String,
    /// Optional global hotkey for explicit Chinese/English translation.
    pub translate_hotkey: String,
    /// Opt-in compatibility capture: temporarily use Ctrl+C/clipboard only
    /// when read-only UI Automation cannot obtain the selected text. Default
    /// off because it touches the clipboard and may be blocked by the target.
    pub capture_clipboard_fallback: bool,
    /// "lmstudio" for LM Studio's local OpenAI-compatible server, or "openai" for an
    /// OpenAI-compatible remote official API such as DeepSeek.
    pub provider: String,
    pub local_url: String,
    pub local_model: String,
    pub remote_url: String,
    pub remote_model: String,
    pub temperature: f32,
    pub max_tokens: u32,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: "Ctrl+Alt+Space".into(),
            translate_hotkey: "Ctrl+Alt+I".into(),
            capture_clipboard_fallback: false,
            provider: "lmstudio".into(),
            local_url: "http://127.0.0.1:11434/v1".into(),
            local_model: "google/gemma-4-e4b".into(),
            remote_url: "https://api.deepseek.com".into(),
            remote_model: "deepseek-chat".into(),
            temperature: 0.35,
            max_tokens: 2048,
        }
    }
}

/// Persisted settings for Imee's built-in sherpa-onnx worker. Ollama or other
/// text-generation services are intentionally not part of this voice path.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VoiceSettings {
    pub enabled: bool,
    /// "auto" prefers the streaming model when installed, otherwise uses an
    /// existing SenseVoice installation. "streaming" and "sensevoice" pin one.
    pub engine: String,
    /// Directory for the Wanxiang/X-ASR streaming Zipformer package.
    pub streaming_model_dir: Option<PathBuf>,
    /// Directory containing SenseVoice model.int8.onnx and tokens.txt.
    /// None selects `<Imee home>/models/sense-voice-int8`.
    pub model_dir: Option<PathBuf>,
    /// auto, zh, en, ja, ko or yue (SenseVoice language hints).
    pub language: String,
    /// Punctuation / inverse text normalization supplied by the ASR model.
    pub use_itn: bool,
    pub num_threads: i32,
    pub max_seconds: f32,
    /// Legacy single trailing-silence value kept for settings compatibility.
    pub silence_ms: u32,
    /// Enter a visible "about to submit" grace period after this much silence.
    pub soft_endpoint_ms: u32,
    /// Commit only after this much continuous trailing silence (or hotkey).
    pub endpoint_silence_ms: u32,
    /// Safety limit for one utterance after speech has started.
    pub max_utterance_seconds: f32,
    /// Normalized mono RMS above which a frame is treated as speech.
    pub speech_rms: f32,
    /// None uses the system default input device.
    pub input_device: Option<String>,
    /// Global toggle hotkey owned by the resident voice service.
    pub hotkey: String,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            engine: "auto".into(),
            streaming_model_dir: None,
            model_dir: None,
            language: "auto".into(),
            use_itn: true,
            num_threads: 4,
            max_seconds: 20.0,
            silence_ms: 800,
            soft_endpoint_ms: 650,
            endpoint_silence_ms: 1600,
            max_utterance_seconds: 120.0,
            speech_rms: 0.012,
            input_device: None,
            hotkey: "Ctrl+Alt+V".into(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            wanxiang_path: auto_detect_wanxiang(),
            engine_path: None,
            shared_data_dir: None,
            enabled_schemas: None,
            palette: "ink".into(),
            enabled_dictionaries: BTreeMap::new(),
            theme: Some(crate::appearance::ThemeSettings::default()),
            appearance: "light".into(),
            show_comments: true,
            menu_hotkey: "Control+grave".into(),
            candidate_scale: 1.0,
            candidate_font: None,
            candidate_font_path: None,
            voice: VoiceSettings::default(),
            general: GeneralSettings::default(),
            ai: AiSettings::default(),
        }
    }
}

impl Settings {
    /// Full theme settings including migration from the legacy palette field.
    pub fn effective_theme_settings(&self) -> crate::appearance::ThemeSettings {
        self.theme
            .clone()
            .unwrap_or_else(|| crate::appearance::ThemeSettings::from_legacy_palette(&self.palette))
    }
}

fn auto_detect_wanxiang() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("IMEE_WANXIANG_PATH") {
        if !raw.is_empty() {
            return Some(PathBuf::from(raw));
        }
    }
    let candidate = {
        #[cfg(windows)]
        {
            let roaming = std::env::var_os("APPDATA")?;
            PathBuf::from(roaming).join("Rime")
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME")?;
            PathBuf::from(home).join("Library").join("Rime")
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let home = std::env::var_os("HOME")?;
            PathBuf::from(home).join(".config").join("rime")
        }
    };
    if candidate.join("wanxiang_pro.schema.yaml").is_file()
        || candidate.join("wanxiang.schema.yaml").is_file()
    {
        Some(candidate)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub home: PathBuf,
    pub settings: PathBuf,
    pub workspace: PathBuf,
    pub logs: PathBuf,
    pub state: PathBuf,
    pub catalog: PathBuf,
    pub mirror_manifest: PathBuf,
    /// Durable user-selected Rime/Wanxiang switch states (per schema).
    pub options: PathBuf,
    pub pid_file: PathBuf,
    pub deploy_report: PathBuf,
}

impl AppPaths {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            workspace: home.join("rime"),
            logs: home.join("logs"),
            state: home.join("state"),
            settings: home.join("settings.json"),
            catalog: home.join("state").join("catalog.json"),
            mirror_manifest: home.join("state").join("mirror.json"),
            options: home.join("state").join("options.json"),
            pid_file: home.join("state").join("engine.pid"),
            deploy_report: home.join("state").join("deploy-report.json"),
            home,
        }
    }

    /// Resolve `%IMEE_HOME%`, `%LOCALAPPDATA%\Imee` on Windows, or
    /// `~/Library/Application Support/Imee` on macOS. An explicit environment
    /// override keeps development/test instances isolated from the installed one.
    pub fn discover() -> Self {
        if let Some(raw) = std::env::var_os("IMEE_HOME") {
            if !raw.is_empty() {
                return Self::new(PathBuf::from(raw));
            }
        }
        #[cfg(windows)]
        let base = effective_local_appdata()
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|p| PathBuf::from(p).join("AppData").join("Local"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(target_os = "macos")]
        let base = std::env::var_os("HOME")
            .map(|p| PathBuf::from(p).join("Library").join("Application Support"))
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(all(unix, not(target_os = "macos")))]
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local").join("share"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join("Imee"))
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [&self.home, &self.state, &self.logs] {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        Ok(())
    }

    pub fn load_settings(&self) -> Result<Settings> {
        if !self.settings.is_file() {
            return Ok(Settings::default());
        }
        let text = std::fs::read_to_string(&self.settings).at(&self.settings)?;
        serde_json::from_str(&text)
            .map_err(|e| ImeeError::Config(format!("{}: {e}", self.settings.display())))
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.ensure_dirs()?;
        let body =
            serde_json::to_string_pretty(settings).map_err(|e| ImeeError::Config(e.to_string()))?;
        let tmp = self.settings.with_extension("json.tmp");
        std::fs::write(&tmp, format!("{body}\n")).at(&tmp)?;
        std::fs::rename(&tmp, &self.settings).at(&self.settings)?;
        Ok(())
    }

    fn endpoint_hash(&self) -> u64 {
        let normalized = self.home.to_string_lossy().to_lowercase();
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in normalized.bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }

    /// Per-home local IPC endpoint so test instances never talk to the installed daemon.
    /// Windows uses a named pipe; Unix platforms use a short socket path under the
    /// system temporary directory (macOS `sun_path` is limited to 104 bytes).
    pub fn pipe_name(&self) -> String {
        #[cfg(windows)]
        {
            format!(r"\\.\pipe\imee-engine-{:016x}", self.endpoint_hash())
        }
        #[cfg(unix)]
        {
            format!("/tmp/imee-engine-{:016x}.sock", self.endpoint_hash())
        }
    }

    /// Desktop renderer broker shared by every front-end for this Imee home.
    pub fn render_pipe_name(&self) -> String {
        #[cfg(windows)]
        {
            format!(r"\\.\pipe\imee-render-{:016x}", self.endpoint_hash())
        }
        #[cfg(unix)]
        {
            format!("/tmp/imee-render-{:016x}.sock", self.endpoint_hash())
        }
    }

    pub fn pid(&self) -> Option<u32> {
        std::fs::read_to_string(&self.pid_file)
            .ok()?
            .trim()
            .parse()
            .ok()
    }
}

pub fn settings_path_for(home: &Path) -> PathBuf {
    home.join("settings.json")
}

/// Remove Windows' `\\?\` verbatim prefix for display and storage.
pub fn clean_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path
    }
}

/// Packaged hosts such as Windows 11 SearchHost run TSF servers in an
/// AppContainer whose LOCALAPPDATA points at `...\Packages\<pkg>\AC`.
/// The desktop engine still lives in the signed-in user's real profile, and
/// the pipe name is derived from that directory, so resolve the real path via
/// USERPROFILE (which AppContainer retains) before constructing AppPaths.
#[cfg(windows)]
fn effective_local_appdata() -> Option<PathBuf> {
    resolve_local_appdata(
        std::env::var_os("LOCALAPPDATA"),
        std::env::var_os("USERPROFILE"),
    )
}

#[cfg(any(windows, test))]
fn resolve_local_appdata(
    local: Option<std::ffi::OsString>,
    profile: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let local = PathBuf::from(local?);
    let components: Vec<String> = local
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let redirected =
        components.iter().any(|c| c == "packages") && components.last().is_some_and(|c| c == "ac");
    if redirected {
        if let Some(profile) = profile.filter(|p| !p.is_empty()) {
            return Some(PathBuf::from(profile).join("AppData").join("Local"));
        }
    }
    Some(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_localappdata_resolves_to_desktop_profile() {
        assert_eq!(
            resolve_local_appdata(
                Some(r"C:\Users\alice\AppData\Local\Packages\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\AC".into()),
                Some(r"C:\Users\alice".into()),
            ),
            Some(PathBuf::from(r"C:\Users\alice\AppData\Local"))
        );
        assert_eq!(
            resolve_local_appdata(
                Some(r"C:\Users\alice\AppData\Local".into()),
                Some(r"C:\Users\alice".into()),
            ),
            Some(PathBuf::from(r"C:\Users\alice\AppData\Local"))
        );
        assert_eq!(
            resolve_local_appdata(Some(r"C:\Users\alice\pkg\AC".into()), None),
            Some(PathBuf::from(r"C:\Users\alice\pkg\AC"))
        );
    }
}
