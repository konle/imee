#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod rune_ui;
mod theme_preview;

use imee_core::appearance::broadcast_settings_changed;
use imee_core::catalog::Catalog;
use imee_core::client::{ensure_daemon, stop_daemon, try_ping};
use imee_core::config::{AppPaths, Settings};
use imee_core::deploy::{DeployOptions, DeployReport, deploy, load_report};
use imee_core::dictionaries::{SchemaDictionaries, scan_schema_dictionaries};
use imee_core::fonts as imee_fonts;
use imee_core::github_auth::{
    GithubAuthStatus, has_saved_token, load_saved_token, remove_saved_token, save_pat,
};
use imee_core::ipc::{PipeEndpoint, connect_pipe};
use imee_core::protocol::{MenuAction, MenuModel, Request, Response};
use imee_core::runtime::{RimeRuntime, detect_runtime};
#[cfg(windows)]
use imee_core::tsf_install;
use imee_core::upstream::{
    EDITIONS, INPUT_SCHEMES, InstallReport, UpstreamRelease, apply_input_scheme,
    check_upstream_with_token, default_managed_dir, inspect_github_token,
    install_or_update_with_scheme_and_token, load_managed, suggested_scheme,
};
use imee_core::voice_local::{
    ModelInstallReport, VoiceWorkerReply, effective_engine, inspect_model,
    install_sensevoice_model, install_streaming_model, model_dir as selected_voice_model_dir,
    parse_worker_reply,
};
use imee_core::workspace::{SourceInspection, inspect_source};
use rune::{Pixels, TextEdit};
use std::collections::BTreeMap;
use std::path::PathBuf;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

#[cfg(windows)]
fn background_command(cmd: &mut std::process::Command) {
    cmd.creation_flags(0x08000000);
}

#[cfg(not(windows))]
fn background_command(_cmd: &mut std::process::Command) {}

fn platform_exe(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

#[cfg(windows)]
fn input_method_registered() -> bool {
    tsf_install::is_registered()
}

#[cfg(not(windows))]
fn input_method_registered() -> bool {
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    General,
    Library,
    Menus,
    Appearance,
    Voice,
    Ai,
    Diagnostics,
}

enum TaskOutcome {
    Deploy(std::result::Result<(DeployReport, Option<String>), String>),
    Engine(std::result::Result<(), String>),
    Stopped(std::result::Result<bool, String>),
    Registered(std::result::Result<(), String>),
    UpstreamChecked(std::result::Result<UpstreamRelease, String>),
    UpstreamInstalled(std::result::Result<InstallReport, String>),
    GithubTokenChecked(std::result::Result<GithubAuthStatus, String>),
    SchemeApplied(std::result::Result<Vec<String>, String>),
    VoiceModelInstalled(std::result::Result<ModelInstallReport, String>),
    VoiceTested(std::result::Result<VoiceWorkerReply, String>),
}

fn format_quota_reset(seconds: u64) -> String {
    if seconds == 0 {
        "配额即将重置".into()
    } else if seconds < 60 {
        format!("约 {seconds} 秒后重置")
    } else if seconds < 3600 {
        format!("约 {} 分钟后重置", seconds.div_ceil(60))
    } else {
        let hours = seconds / 3600;
        let minutes = (seconds % 3600).div_ceil(60);
        if minutes == 0 {
            format!("约 {hours} 小时后重置")
        } else {
            format!("约 {hours} 小时 {minutes} 分钟后重置")
        }
    }
}

/// Ephemeral HSV palette for one theme color. Nothing here is persisted until
/// the user confirms; the native preview reads `color` as an overlay only.
#[derive(Clone, Debug)]
pub(crate) struct ThemeColorPicker {
    pub field: usize,
    pub color: imee_core::appearance::Rgb,
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

struct App {
    paths: AppPaths,
    settings: Settings,
    path_text: String,
    page: Page,
    inspection: std::result::Result<SourceInspection, String>,
    runtime: std::result::Result<RimeRuntime, String>,
    report: Option<DeployReport>,
    catalog: Option<Catalog>,
    schema_dictionaries: BTreeMap<String, SchemaDictionaries>,
    enabled: Vec<String>,
    ping: Option<(u32, bool, String)>,
    live_menu: Option<MenuModel>,
    /// Dedicated engine connection/session used by the settings menu preview.
    /// Keeping it alive preserves the scheme selected for configuration across
    /// switch edits; a fresh connection per action would fall back to Rime's
    /// remembered schema and edit the wrong scheme.
    menu_client: Option<PipeEndpoint>,
    /// Scheme currently selected in the settings preview session.
    menu_schema: Option<String>,
    task_rx: Option<Receiver<TaskOutcome>>,
    task_label: String,
    toast: Option<(String, bool)>,
    need_inspect: bool,
    tsf_registered: bool,
    font_choices: Vec<String>,
    font_filter: String,
    edition: String,
    scheme: String,
    scheme_touched: bool,
    upstream_release: Option<UpstreamRelease>,
    upstream_error: Option<String>,
    github_token_input: String,
    github_token_saved: bool,
    github_token_status: Option<(String, bool)>,
    preview_font_key: Option<String>,
    preview_font_info: String,
    preview_font_ok: bool,
    preview_font_family: Option<String>,
    font_picker_open: bool,
    theme_editor_open: bool,
    theme_editor_name: TextEdit,
    theme_editor_desc: TextEdit,
    theme_editor_hex: Vec<TextEdit>,
    theme_editor_notice: Option<(String, bool)>,
    pub(crate) theme_picker: Option<ThemeColorPicker>,
    theme_preview: theme_preview::ThemePreview,
    preview_backdrop_pixels: Option<Pixels>,
    preview_backdrop_key: String,
    preview_backdrop_note: Option<String>,
    menu_dirty: bool,
    edition_picker_open: bool,
    scheme_picker_open: bool,
    voice_model_dir_text: String,
    voice_test_result: Option<(String, bool)>,
    recording_hotkey: bool,
    recording_ai_hotkey: u8,
    recording_menu_hotkey: bool,
    hotkey_capture_down: bool,
    ai_api_key_input: String,
    ai_api_key_saved: bool,
    ai_status: Option<(String, bool)>,
    // Rune owns text input through TextEdit. These shadows let the retained
    // configuration/background-task code keep working with its String fields.
    path_edit: TextEdit,
    font_filter_edit: TextEdit,
    github_token_edit: TextEdit,
    voice_model_dir_edit: TextEdit,
    ai_api_key_edit: TextEdit,
    ai_local_url_edit: TextEdit,
    ai_local_model_edit: TextEdit,
    ai_remote_url_edit: TextEdit,
    ai_remote_model_edit: TextEdit,
    voice_input_device_edit: TextEdit,
}

impl App {
    fn new() -> Self {
        Self::new_for(AppPaths::discover())
    }

    /// Construct against an explicit home. Production calls `new()`; headless
    /// agent tests and embedded hosts can isolate every file and pipe here.
    fn new_for(paths: AppPaths) -> Self {
        let settings = paths.load_settings().unwrap_or_default();
        let path_text = settings
            .wanxiang_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let args: Vec<String> = std::env::args().collect();
        let page = args
            .windows(2)
            .find(|w| w[0] == "--page")
            .map(|w| w[1].as_str())
            .unwrap_or("library");
        let initial_page = match page {
            "general" => Page::General,
            "menus" => Page::Menus,
            "appearance" => Page::Appearance,
            "voice" => Page::Voice,
            "ai" => Page::Ai,
            "diagnostics" => Page::Diagnostics,
            _ => Page::Library,
        };
        let initial_managed = settings
            .wanxiang_path
            .as_deref()
            .and_then(|p| load_managed(p).ok().flatten());
        let initial_edition = initial_managed
            .as_ref()
            .map(|m| m.edition.clone())
            .unwrap_or_else(|| "zrm-fuzhu".into());
        let initial_scheme = initial_managed
            .as_ref()
            .and_then(|m| m.scheme.clone())
            .unwrap_or_else(|| suggested_scheme(&initial_edition).to_string());
        let voice_model_dir_text = selected_voice_model_dir(&paths, &settings.voice)
            .display()
            .to_string();
        let ai_api_key_saved = imee_core::ai::load_ai_api_key(&paths).is_some();
        let github_token_saved = has_saved_token(&paths);
        let github_token_status = match load_saved_token(&paths) {
            Err(e) => Some((e.to_string(), false)),
            _ => None,
        };
        let ai_local_url = settings.ai.local_url.clone();
        let ai_local_model = settings.ai.local_model.clone();
        let ai_remote_url = settings.ai.remote_url.clone();
        let ai_remote_model = settings.ai.remote_model.clone();
        let voice_input_device = settings.voice.input_device.clone().unwrap_or_default();
        let mut app = Self {
            paths,
            settings,
            path_text: path_text.clone(),
            page: initial_page,
            inspection: Err("尚未选择目录".into()),
            runtime: Err("尚未检测".into()),
            report: None,
            catalog: None,
            schema_dictionaries: BTreeMap::new(),
            enabled: Vec::new(),
            ping: None,
            live_menu: None,
            menu_client: None,
            menu_schema: None,
            task_rx: None,
            task_label: String::new(),
            toast: None,
            need_inspect: true,
            tsf_registered: input_method_registered(),
            font_choices: imee_fonts::system_font_families(),
            font_filter: String::new(),
            edition: initial_edition,
            scheme: initial_scheme,
            scheme_touched: false,
            upstream_release: None,
            upstream_error: None,
            github_token_input: String::new(),
            github_token_saved,
            github_token_status,
            preview_font_key: None,
            preview_font_info: "正在由 Rune 加载所选字体的真实字体文件…".into(),
            preview_font_ok: true,
            preview_font_family: None,
            font_picker_open: false,
            theme_editor_open: false,
            theme_editor_name: TextEdit::new(""),
            theme_editor_desc: TextEdit::new(""),
            theme_editor_hex: Vec::new(),
            theme_editor_notice: None,
            theme_picker: None,
            theme_preview: theme_preview::ThemePreview::default(),
            preview_backdrop_pixels: None,
            preview_backdrop_key: String::new(),
            preview_backdrop_note: None,
            menu_dirty: false,
            edition_picker_open: false,
            scheme_picker_open: false,
            voice_model_dir_text: voice_model_dir_text.clone(),
            voice_test_result: None,
            recording_hotkey: false,
            recording_ai_hotkey: 0,
            recording_menu_hotkey: false,
            hotkey_capture_down: false,
            ai_api_key_input: String::new(),
            ai_api_key_saved,
            ai_status: None,
            path_edit: TextEdit::new(path_text.clone()),
            font_filter_edit: TextEdit::new(""),
            github_token_edit: TextEdit::new("").secure(),
            voice_model_dir_edit: TextEdit::new(voice_model_dir_text.clone()),
            ai_api_key_edit: TextEdit::new("").secure(),
            ai_local_url_edit: TextEdit::new(ai_local_url),
            ai_local_model_edit: TextEdit::new(ai_local_model),
            ai_remote_url_edit: TextEdit::new(ai_remote_url),
            ai_remote_model_edit: TextEdit::new(ai_remote_model),
            voice_input_device_edit: TextEdit::new(voice_input_device),
        };
        rune_ui::theme_ui::initialize(&mut app);
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        if let Ok(s) = self.paths.load_settings() {
            self.settings = s;
            if let Some(p) = &self.settings.wanxiang_path {
                self.path_text = p.display().to_string();
            }
            self.voice_model_dir_text = selected_voice_model_dir(&self.paths, &self.settings.voice)
                .display()
                .to_string();
            self.ai_api_key_saved = imee_core::ai::load_ai_api_key(&self.paths).is_some();
        }
        self.inspection =
            inspect_source(&PathBuf::from(self.path_text.trim())).map_err(|e| e.to_string());
        self.runtime = detect_runtime(&self.settings, &self.paths).map_err(|e| e.to_string());
        self.catalog = imee_core::deploy::load_catalog_cached(&self.paths).ok();
        self.report = load_report(&self.paths);
        self.ping = try_ping(&self.paths);
        if let Some(c) = &self.catalog {
            if self.enabled.is_empty() {
                self.enabled = self
                    .settings
                    .enabled_schemas
                    .clone()
                    .unwrap_or_else(|| c.default_enabled.clone());
                self.enabled.retain(|id| c.find(id).is_some());
            }
        }
        self.refresh_schema_dictionaries();
        self.refresh_live_menu();
        self.tsf_registered = input_method_registered();
        let token_saved = has_saved_token(&self.paths);
        if token_saved != self.github_token_saved {
            self.github_token_saved = token_saved;
            self.github_token_status = None;
        }
    }

    fn refresh_live_menu(&mut self) {
        self.live_menu = self.fetch_live_menu();
    }

    fn refresh_schema_dictionaries(&mut self) {
        self.schema_dictionaries.clear();
        let root = PathBuf::from(self.path_text.trim().trim_matches('"'));
        let Some(catalog) = self.catalog.clone() else {
            return;
        };
        if !root.is_dir() {
            return;
        }
        let cache = imee_core::dictionaries::extra_dict_cache_dir(&self.paths);
        for schema in &catalog.schemas {
            if let Ok(scan) = scan_schema_dictionaries(&root, &schema.id, &cache) {
                if !scan.optional.is_empty() || !scan.core.is_empty() {
                    self.schema_dictionaries.insert(schema.id.clone(), scan);
                }
            }
        }
    }

    fn toggle_dictionary(&mut self, schema_id: &str, dictionary_id: &str) {
        let Some(scan) = self.schema_dictionaries.get(schema_id) else {
            return;
        };
        let mut selected = imee_core::dictionaries::selected_dictionary_ids(scan, &self.settings);
        if let Some(position) = selected.iter().position(|id| id == dictionary_id) {
            selected.remove(position);
        } else if scan.optional.iter().any(|entry| entry.id == dictionary_id) {
            selected.push(dictionary_id.to_string());
        }
        selected.retain(|id| scan.optional.iter().any(|entry| &entry.id == id));
        selected.sort_by_key(|id| {
            scan.optional
                .iter()
                .position(|entry| &entry.id == id)
                .unwrap_or(usize::MAX)
        });
        self.settings
            .enabled_dictionaries
            .insert(schema_id.to_string(), selected);
        self.menu_dirty = true;
    }

    fn ensure_menu_client(&mut self) -> bool {
        if self.menu_client.is_some() {
            return true;
        }
        let Ok(mut endpoint) = connect_pipe(&self.paths.pipe_name(), Duration::ZERO) else {
            return false;
        };
        match endpoint.request::<_, Response>(&Request::CreateSession) {
            Ok(Response::Session { .. }) => {}
            _ => return false,
        }
        // Re-align a fresh preview session with the scheme selected in the
        // settings page. The selection is scoped to this dedicated session;
        // live TSF sessions keep their own active scheme.
        if let Some(schema) = self.menu_schema.clone() {
            if self.enabled.iter().any(|id| id == &schema) {
                match endpoint.request::<_, Response>(&Request::SelectSchema { id: schema }) {
                    Ok(Response::State(_)) => {}
                    _ => self.menu_schema = None,
                }
            } else {
                self.menu_schema = None;
            }
        }
        self.menu_client = Some(endpoint);
        true
    }

    fn menu_request(&mut self, request: Request) -> std::result::Result<Response, String> {
        if !self.ensure_menu_client() {
            return Err("无法连接 Rime 引擎（请确认引擎正在运行）".into());
        }
        let first = self
            .menu_client
            .as_mut()
            .expect("menu client checked")
            .request::<_, Response>(&request);
        match first {
            Ok(response) => Ok(response),
            Err(_) => {
                // Deploy/restart replaces the engine process and closes the old
                // pipe. Reconnect once and retry with the selected scheme
                // restored by ensure_menu_client.
                self.menu_client = None;
                if !self.ensure_menu_client() {
                    return Err("无法重新连接 Rime 引擎".into());
                }
                self.menu_client
                    .as_mut()
                    .expect("reconnected menu client")
                    .request::<_, Response>(&request)
                    .map_err(|e| e.to_string())
            }
        }
    }

    fn fetch_live_menu(&mut self) -> Option<MenuModel> {
        let response = self.menu_request(Request::GetMenu).ok()?;
        let Response::Menu(mut model) = response else {
            return None;
        };
        // If the preview session fell back to another schema (for example
        // after an engine restart), explicitly switch back to the scheme the
        // user selected in settings, provided it is still enabled.
        if let Some(wanted) = self.menu_schema.clone()
            && wanted != model.schema_id
            && model.schemas.iter().any(|schema| schema.id == wanted)
        {
            if let Ok(Response::Menu(selected)) = self.menu_request(Request::MenuAction {
                action: MenuAction::SelectSchema { id: wanted },
            }) {
                model = selected;
            }
        }
        if self.menu_schema.is_none() || self.menu_schema.as_deref() != Some(model.schema_id.as_str())
        {
            // Keep the current valid selection on first open, but drop a stale
            // selection that is no longer in the enabled schema list.
            if model.schemas.iter().any(|schema| schema.id == model.schema_id) {
                self.menu_schema = Some(model.schema_id.clone());
            } else if let Some(first) = self.enabled.first().cloned() {
                if let Ok(Response::Menu(selected)) = self.menu_request(Request::MenuAction {
                    action: MenuAction::SelectSchema { id: first },
                }) {
                    model = selected;
                    self.menu_schema = Some(model.schema_id.clone());
                }
            }
        }
        Some(model)
    }

    fn start_task(&mut self, label: &str, rx: Receiver<TaskOutcome>) {
        self.task_label = label.to_string();
        self.task_rx = Some(rx);
        self.toast = None;
    }

    fn start_upstream_check(&mut self) {
        let (tx, rx) = channel();
        self.start_task("正在查询 GitHub 官方万象最新稳定版与语法模型…", rx);
        let paths = self.paths.clone();
        std::thread::spawn(move || {
            let result = load_saved_token(&paths)
                .and_then(|token| check_upstream_with_token(token.as_deref()))
                .map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::UpstreamChecked(result));
        });
    }

    fn start_upstream_install(&mut self) {
        let raw = self.path_text.trim().trim_matches('"');
        let target = if raw.is_empty() {
            default_managed_dir(&self.paths.home)
        } else {
            PathBuf::from(raw)
        };
        let edition = self.edition.clone();
        let scheme = self.scheme.clone();
        let paths = self.paths.clone();
        let label = format!(
            "正在从官方仓库下载 {}（基础方案 {}），校验 SHA-256、解包与下载 LTS 语法模型，请保持联网…",
            imee_core::upstream::edition(&edition)
                .map(|e| e.label)
                .unwrap_or("万象"),
            scheme
        );
        let (tx, rx) = channel();
        self.start_task(&label, rx);
        self.upstream_error = None;
        std::thread::spawn(move || {
            let result = load_saved_token(&paths)
                .and_then(|token| {
                    install_or_update_with_scheme_and_token(
                        &target,
                        &edition,
                        &scheme,
                        token.as_deref(),
                    )
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::UpstreamInstalled(result));
        });
    }

    fn save_github_token(&mut self) {
        let raw = self.github_token_input.clone();
        match save_pat(&self.paths, &raw) {
            Ok(()) => {
                self.github_token_input.clear();
                self.github_token_saved = true;
                self.github_token_status = None;
                self.start_github_token_verify();
            }
            Err(e) => {
                self.github_token_status = Some((format!("保存 GitHub 令牌失败：{e}"), false));
                self.toast = Some((format!("保存 GitHub 令牌失败：{e}"), false));
            }
        }
    }

    fn start_github_token_verify(&mut self) {
        let paths = self.paths.clone();
        let (tx, rx) = channel();
        self.start_task("正在验证 GitHub PAT 并读取令牌配额…", rx);
        std::thread::spawn(move || {
            let result = match load_saved_token(&paths) {
                Ok(Some(token)) => inspect_github_token(&token),
                Ok(None) => Err(imee_core::ImeeError::Config(
                    "尚未保存 GitHub 令牌，请先粘贴 PAT 并点击「加密保存并验证」。".into(),
                )),
                Err(e) => Err(e),
            }
            .map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::GithubTokenChecked(result));
        });
    }

    fn delete_github_token(&mut self) {
        match remove_saved_token(&self.paths) {
            Ok(()) => {
                self.github_token_input.clear();
                self.github_token_saved = false;
                let msg = "已删除保存的 GitHub 令牌；后续官方检查将恢复匿名访问（60 次/小时/IP）。";
                self.github_token_status = Some((msg.into(), true));
                self.toast = Some((msg.into(), true));
            }
            Err(e) => {
                let msg = format!("删除 GitHub 令牌失败：{e}");
                self.github_token_status = Some((msg.clone(), false));
                self.toast = Some((msg, false));
            }
        }
    }

    fn start_apply_scheme(&mut self) {
        let raw = self.path_text.trim().trim_matches('"');
        if raw.is_empty() {
            self.toast = Some(("请先选择 Imee 托管的万象目录。".into(), false));
            return;
        }
        let target = PathBuf::from(raw);
        let scheme = self.scheme.clone();
        let (tx, rx) = channel();
        self.start_task(
            &format!("正在为托管目录写入「{scheme}」基础方案规则并保存清单…"),
            rx,
        );
        self.upstream_error = None;
        std::thread::spawn(move || {
            let result = apply_input_scheme(&target, &scheme).map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::SchemeApplied(result));
        });
    }

    fn start_voice_model_install(&mut self) {
        let paths = self.paths.clone();
        // Auto is the recommended path: clicking download acquires the
        // streaming model even when an older SenseVoice installation is
        // currently serving as the compatibility fallback.
        let streaming = self.settings.voice.engine != "sensevoice";
        let target = if streaming {
            self.settings.voice.streaming_model_dir.clone()
        } else {
            self.settings.voice.model_dir.clone()
        };
        let (tx, rx) = channel();
        self.start_task(
            if streaming {
                "正在下载推荐的 X-ASR 流式 Zipformer INT8 模型（约 128 MiB），校验 SHA-256、解包并安装…"
            } else {
                "正在下载 SenseVoice Small INT8 模型（约 155 MiB），校验 SHA-256、解包并安装…"
            },
            rx,
        );
        std::thread::spawn(move || {
            let result = if streaming {
                install_streaming_model(&paths, target.as_deref())
            } else {
                install_sensevoice_model(&paths, target.as_deref())
            }
            .map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::VoiceModelInstalled(result));
        });
    }

    fn start_voice_resident_service(&mut self) {
        let exe = std::env::var_os("IMEE_VOICE_WORKER_EXE")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join(platform_exe("imee-voice-worker"))))
                    .filter(|p| p.is_file())
            });
        let Some(exe) = exe else {
            self.toast = Some(("找不到语音服务程序 imee-voice-worker.exe。".into(), false));
            return;
        };
        let mut command = std::process::Command::new(&exe);
        command
            .arg("serve")
            .arg("--home")
            .arg(&self.paths.home)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        background_command(&mut command);
        match command.spawn() {
            Ok(child) => {
                let message = format!(
                    "已唤醒后台语音服务（启动请求 pid {}）。若已有实例在运行，它会继续复用；首次预热模型约 1 秒。现在可直接按 {}，无需打开候选窗。",
                    child.id(),
                    self.settings.voice.hotkey
                );
                self.voice_test_result = Some((message.clone(), true));
                self.toast = Some((message, true));
            }
            Err(e) => {
                let message = format!("无法启动语音服务：{e}");
                self.voice_test_result = Some((message.clone(), false));
                self.toast = Some((message, false));
            }
        }
    }

    fn start_voice_microphone_test(&mut self) {
        let exe = std::env::var_os("IMEE_VOICE_WORKER_EXE")
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join(platform_exe("imee-voice-worker"))))
                    .filter(|p| p.is_file())
            });
        let Some(exe) = exe else {
            self.toast = Some((
                "找不到 imee-voice-worker.exe；请构建或在 0.4.0 完整安装后重试。".into(),
                false,
            ));
            return;
        };
        let home = self.paths.home.clone();
        let (tx, rx) = channel();
        self.start_task(
            "正在加载模型并监听麦克风；请直接说话，停顿约 0.8 秒后自动识别。Ollama 不参与语音链路。",
            rx,
        );
        self.voice_test_result = None;
        std::thread::spawn(move || {
            let result = (|| -> std::result::Result<VoiceWorkerReply, String> {
                let mut command = std::process::Command::new(&exe);
                command
                    .arg("listen")
                    .arg("--home")
                    .arg(&home)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped());
                background_command(&mut command);
                let output = command
                    .output()
                    .map_err(|e| format!("无法启动 {}：{e}", exe.display()))?;
                parse_worker_reply(&String::from_utf8_lossy(&output.stdout)).map_err(|mut e| {
                    if e.trim().is_empty() {
                        e = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    }
                    e
                })
            })();
            let _ = tx.send(TaskOutcome::VoiceTested(result));
        });
    }

    fn poll_task(&mut self) {
        let Some(rx) = &self.task_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(outcome) => {
                self.task_rx = None;
                match outcome {
                    TaskOutcome::Deploy(result) => match result {
                        Ok((report, engine_note)) => {
                            let mut msg = format!(
                                "部署完成 · 试打「{}」→ {}",
                                report
                                    .probe
                                    .as_ref()
                                    .map(|p| p.sample_input.as_str())
                                    .unwrap_or("-"),
                                report
                                    .probe
                                    .as_ref()
                                    .map(|p| p.candidates.join(" / "))
                                    .unwrap_or_default()
                            );
                            if let Some(note) = engine_note {
                                msg = format!("{msg} · {note}");
                            }
                            self.toast = Some((msg, true));
                            self.need_inspect = true;
                            self.enabled = report.enabled_schemas.clone();
                            self.menu_client = None;
                            self.refresh();
                        }
                        Err(e) => {
                            self.menu_client = None;
                            self.live_menu = None;
                            self.ping = try_ping(&self.paths);
                            self.toast = Some((format!("部署失败：{e}"), false));
                        }
                    },
                    TaskOutcome::Engine(result) => {
                        self.toast = Some(match result {
                            Ok(()) => ("引擎服务已就绪，可以切换输入法开始输入。".into(), true),
                            Err(e) => (format!("引擎启动失败：{e}"), false),
                        });
                        self.menu_client = None;
                        self.ping = try_ping(&self.paths);
                        self.refresh_live_menu();
                    }
                    TaskOutcome::Stopped(result) => {
                        self.toast = Some(match result {
                            Ok(true) => ("引擎服务已停止，会话与词库文件已释放。".into(), true),
                            Ok(false) => ("引擎服务当时未运行。".into(), true),
                            Err(e) => (format!("停止失败：{e}"), false),
                        });
                        self.ping = try_ping(&self.paths);
                        self.menu_client = None;
                        self.live_menu = None;
                    }
                    TaskOutcome::Registered(result) => {
                        self.tsf_registered = input_method_registered();
                        self.toast = Some(match result {
                            Ok(()) => ("已写入当前用户的 TSF 组件注册。系统语言栏的启用请使用随附安装脚本（需要管理员确认）。".into(), true),
                            Err(e) => (format!("TSF 注册失败：{e}"), false),
                        });
                    }
                    TaskOutcome::UpstreamChecked(result) => match result {
                        Ok(release) => {
                            self.toast =
                                Some((format!("官方万象最新稳定版：{}", release.tag), true));
                            self.upstream_release = Some(release);
                            self.upstream_error = None;
                        }
                        Err(e) => {
                            self.upstream_error = Some(e.clone());
                            self.toast = Some((format!("检查官方更新失败：{e}"), false));
                        }
                    },
                    TaskOutcome::UpstreamInstalled(result) => match result {
                        Ok(report) => {
                            let target = report.target.clone();
                            self.path_text = target.display().to_string();
                            self.settings.wanxiang_path = Some(target.clone());
                            if self.paths.save_settings(&self.settings).is_ok() {
                                broadcast_settings_changed();
                            }
                            self.edition = report.edition.clone();
                            self.scheme = report.scheme.clone();
                            self.scheme_touched = false;
                            self.upstream_error = None;
                            self.inspection = inspect_source(&target).map_err(|e| e.to_string());
                            let summary = format!(
                                "官方万象 {}（基础方案 {}）已通过校验：写入 {} 个文件，保留用户修改 {} 个；正交给 Rime 部署…",
                                report.release_tag,
                                report.scheme,
                                report.files_installed + report.files_unchanged,
                                report.user_modified_preserved.len()
                            );
                            self.start_deploy();
                            // start_deploy clears transient toast; keep the
                            // download result visible during deployment.
                            self.toast = Some((summary, true));
                        }
                        Err(e) => {
                            self.upstream_error = Some(e.clone());
                            self.toast = Some((format!("官方万象下载/安装失败：{e}"), false));
                        }
                    },
                    TaskOutcome::GithubTokenChecked(result) => match result {
                        Ok(status) => {
                            let reset = format_quota_reset(status.reset_after_seconds);
                            let (message, ok) = if status.remaining == 0 {
                                (
                                    format!(
                                        "GitHub 已确认令牌有效，但当前令牌配额已用尽（剩余 0/{} 次/小时，{}）。请等待配额重置；令牌仍以加密方式保存。",
                                        status.limit, reset
                                    ),
                                    false,
                                )
                            } else {
                                (
                                    format!(
                                        "令牌有效，GitHub 已确认使用 PAT 鉴权：核心配额 {} 次/小时，当前剩余 {} 次（{}）。之后的官方版本检查（包括下载更新前的版本查询）会使用此令牌配额，不再占匿名 60 次/小时额度。",
                                        status.limit, status.remaining, reset
                                    ),
                                    true,
                                )
                            };
                            self.github_token_status = Some((message.clone(), ok));
                            self.toast = Some((message, ok));
                            self.github_token_saved = has_saved_token(&self.paths);
                        }
                        Err(e) => {
                            let message = format!("令牌已加密保存，但验证未通过：{e}");
                            self.github_token_status = Some((message.clone(), false));
                            self.toast = Some((message, false));
                        }
                    },
                    TaskOutcome::SchemeApplied(result) => match result {
                        Ok(log) => {
                            let target = PathBuf::from(self.path_text.trim());
                            self.upstream_error = None;
                            self.inspection = inspect_source(&target).map_err(|e| e.to_string());
                            let summary = format!(
                                "已把基础方案「{}」写入托管配置（{}）；正在重新部署并验证真实候选…",
                                self.scheme,
                                log.join("，")
                            );
                            self.start_deploy();
                            self.toast = Some((summary, true));
                        }
                        Err(e) => {
                            self.upstream_error = Some(e.clone());
                            self.toast = Some((format!("应用基础方案失败：{e}"), false));
                        }
                    },
                    TaskOutcome::VoiceModelInstalled(result) => match result {
                        Ok(report) => {
                            if report.engine == "streaming" {
                                self.settings.voice.streaming_model_dir =
                                    Some(report.directory.clone());
                                if self.settings.voice.engine == "sensevoice" {
                                    self.settings.voice.engine = "streaming".into();
                                }
                            } else {
                                self.settings.voice.model_dir = Some(report.directory.clone());
                            }
                            self.voice_model_dir_text = report.directory.display().to_string();
                            let _ = self.paths.save_settings(&self.settings);
                            let message = if report.installed {
                                format!(
                                    "{} 模型已下载并通过 SHA-256 校验，安装到 {}",
                                    if report.engine == "streaming" {
                                        "X-ASR 流式 Zipformer INT8"
                                    } else {
                                        "SenseVoice Small INT8"
                                    },
                                    report.directory.display()
                                )
                            } else {
                                format!("本地语音模型已经就绪：{}", report.directory.display())
                            };
                            self.voice_test_result = Some((message.clone(), true));
                            self.toast = Some((message, true));
                        }
                        Err(e) => {
                            let message = format!("语音模型安装失败：{e}");
                            self.voice_test_result = Some((message.clone(), false));
                            self.toast = Some((message, false));
                        }
                    },
                    TaskOutcome::VoiceTested(result) => match result {
                        Ok(reply) => {
                            let summary = format!(
                                "本地语音识别：{}  ·  {} ms 推理 / {} ms 音频（RTF {:.3}），模型加载 {:.0} ms，采集 {:.0} ms，总耗时 {:.0} ms{}",
                                reply.text,
                                reply.inference_ms.unwrap_or_default(),
                                reply.audio_ms.unwrap_or_default(),
                                reply.rtf.unwrap_or_default(),
                                reply.model_load_ms.unwrap_or_default(),
                                reply.capture_ms.unwrap_or_default(),
                                reply.total_ms.unwrap_or_default(),
                                reply
                                    .device
                                    .as_ref()
                                    .map(|d| format!(" · 输入设备 {d}"))
                                    .unwrap_or_default()
                            );
                            self.toast = Some((summary.clone(), true));
                            self.voice_test_result = Some((summary, true));
                        }
                        Err(e) => {
                            let message = format!("本地语音测试失败：{e}");
                            self.toast = Some((message.clone(), false));
                            self.voice_test_result = Some((message, false));
                        }
                    },
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.task_rx = None;
                self.toast = Some(("后台任务意外中断。".into(), false));
            }
        }
    }

    fn start_deploy(&mut self) {
        let raw = self.path_text.trim().trim_matches('"').to_string();
        if raw.is_empty() {
            self.toast = Some(("请先选择万象词库目录。".into(), false));
            return;
        }
        let mut settings = self.settings.clone();
        settings.wanxiang_path = Some(PathBuf::from(&raw));
        let paths = self.paths.clone();
        let enabled = if self.enabled.is_empty() {
            None
        } else {
            Some(self.enabled.clone())
        };
        let (tx, rx) = channel();
        self.start_task("正在由 Rime 部署词库并验证候选…", rx);
        std::thread::spawn(move || {
            let outcome = (|| -> std::result::Result<(DeployReport, Option<String>), String> {
                let deploy_guard = imee_core::instance::DeploymentGuard::acquire(&paths.home)
                    .map_err(|e| format!("无法创建部署锁：{e}"))?
                    .ok_or_else(|| "另一个部署任务正在进行，请稍后再试。".to_string())?;
                stop_daemon(&paths, Duration::from_secs(12)).map_err(|e| e.to_string())?;
                let opts = DeployOptions {
                    enabled_schemas: enabled,
                    persist_settings: true,
                    skip_probe: false,
                    ..Default::default()
                };
                let report = deploy(&paths, &mut settings, &opts).map_err(|e| e.to_string())?;
                drop(deploy_guard);
                let note = match ensure_daemon(&paths, Duration::from_secs(60)) {
                    Ok(()) => None,
                    Err(e) => Some(format!("引擎未启动：{e}")),
                };
                Ok((report, note))
            })();
            let _ = tx.send(TaskOutcome::Deploy(outcome));
        });
    }

    fn start_engine(&mut self) {
        let paths = self.paths.clone();
        let (tx, rx) = channel();
        self.start_task("正在启动 Rime 引擎服务…", rx);
        std::thread::spawn(move || {
            let result = ensure_daemon(&paths, Duration::from_secs(60)).map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::Engine(result));
        });
    }

    fn stop_engine(&mut self) {
        let paths = self.paths.clone();
        let (tx, rx) = channel();
        self.start_task("正在停止引擎服务…", rx);
        std::thread::spawn(move || {
            let result = stop_daemon(&paths, Duration::from_secs(12)).map_err(|e| e.to_string());
            let _ = tx.send(TaskOutcome::Stopped(result));
        });
    }

    fn register_tsf(&mut self) {
        #[cfg(windows)]
        {
            let (tx, rx) = channel();
            self.start_task("正在注册 TSF 组件…", rx);
            std::thread::spawn(move || {
                let dll = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("imee_tsf.dll")))
                    .unwrap_or_else(|| PathBuf::from("imee_tsf.dll"));
                let result = tsf_install::register_tsf(&dll).map_err(|e| e.to_string());
                let _ = tx.send(TaskOutcome::Registered(result));
            });
        }
        #[cfg(not(windows))]
        {
            self.toast = Some((
                "TSF 注册仅适用于 Windows；macOS 请在系统设置中添加 Imee 输入法。".into(),
                false,
            ));
        }
    }

    fn apply_menu_action(&mut self, action: MenuAction) {
        let previous_schema = self.menu_schema.clone();
        let select_schema = match &action {
            MenuAction::SelectSchema { id } => Some(id.clone()),
            _ => None,
        };
        if let Some(id) = &select_schema {
            if !self.enabled.iter().any(|enabled| enabled == id) {
                self.toast = Some((
                    "该方案尚未启用；请先在「启用的输入方案」中勾选并应用。".into(),
                    false,
                ));
                return;
            }
            self.menu_schema = Some(id.clone());
        } else if self.menu_schema.is_none() {
            self.menu_schema = self
                .live_menu
                .as_ref()
                .map(|model| model.schema_id.clone());
        }
        let result = (|| -> std::result::Result<MenuModel, String> {
            match self.menu_request(Request::MenuAction { action })? {
                Response::Menu(model) => Ok(model),
                Response::Error { message } => Err(message),
                _ => Err("引擎返回了意外的响应".into()),
            }
        })();
        match result {
            Ok(model) => {
                self.menu_schema = Some(model.schema_id.clone());
                let schema_name = model.schema_name.clone();
                self.live_menu = Some(model);
                self.ping = try_ping(&self.paths);
                let message = if select_schema.is_some() {
                    format!("已切换到「{schema_name}」的配置；下方显示该方案的开关。")
                } else {
                    "状态已改变并固定保存，切换输入法或重启后仍保留。".into()
                };
                self.toast = Some((message, true));
            }
            Err(e) => {
                if select_schema.is_some() {
                    self.menu_schema = previous_schema;
                }
                self.toast = Some((format!("切换失败：{e}"), false));
            }
        }
    }
}

fn main() {
    rune_ui::run();
}
