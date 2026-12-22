#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Align, Color32, FontId, Frame, Layout, Margin, RichText, Stroke, Vec2};
use imee_core::appearance::broadcast_settings_changed;
use imee_core::catalog::Catalog;
use imee_core::client::{ensure_daemon, stop_daemon, try_ping};
use imee_core::config::{AppPaths, Settings};
use imee_core::deploy::{DeployOptions, DeployReport, deploy, load_report};
use imee_core::fonts as imee_fonts;
use imee_core::github_auth::{
    GithubAuthStatus, has_saved_token, load_saved_token, remove_saved_token, save_pat,
};
use imee_core::ipc::connect_pipe;
use imee_core::protocol::{MenuAction, MenuModel, Request, Response};
use imee_core::runtime::{RimeRuntime, detect_runtime};
use imee_core::tsf_install;
use imee_core::upstream::{
    EDITIONS, INPUT_SCHEMES, InstallReport, UpstreamRelease, apply_input_scheme,
    check_upstream_with_token, default_managed_dir, inspect_github_token,
    install_or_update_with_scheme_and_token, load_managed, suggested_scheme, update_status,
};
use imee_core::voice_local::{
    ModelInstallReport, VoiceWorkerReply, effective_engine, inspect_model,
    install_sensevoice_model, install_streaming_model, model_dir as selected_voice_model_dir,
    parse_worker_reply,
};
use imee_core::workspace::{SourceInspection, inspect_source};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const BG: Color32 = Color32::from_rgb(247, 243, 236);
const CARD: Color32 = Color32::from_rgb(255, 253, 249);
const NAVY: Color32 = Color32::from_rgb(29, 34, 42);
const NAVY_SOFT: Color32 = Color32::from_rgb(45, 52, 63);
const INK: Color32 = Color32::from_rgb(42, 37, 33);
const MUTED: Color32 = Color32::from_rgb(122, 112, 102);
const ACCENT: Color32 = Color32::from_rgb(165, 82, 45);
const ACCENT_SOFT: Color32 = Color32::from_rgb(247, 232, 220);
const GREEN: Color32 = Color32::from_rgb(28, 126, 91);
const GREEN_SOFT: Color32 = Color32::from_rgb(226, 243, 235);
const AMBER: Color32 = Color32::from_rgb(158, 104, 23);
const AMBER_SOFT: Color32 = Color32::from_rgb(253, 242, 220);
const RED: Color32 = Color32::from_rgb(176, 56, 48);
const RED_SOFT: Color32 = Color32::from_rgb(251, 232, 228);
const LINE: Color32 = Color32::from_rgb(230, 221, 208);

#[derive(Clone, Copy, PartialEq, Eq)]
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

struct App {
    paths: AppPaths,
    settings: Settings,
    path_text: String,
    page: Page,
    inspection: std::result::Result<SourceInspection, String>,
    runtime: std::result::Result<RimeRuntime, String>,
    report: Option<DeployReport>,
    catalog: Option<Catalog>,
    enabled: Vec<String>,
    ping: Option<(u32, bool, String)>,
    live_menu: Option<MenuModel>,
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
    voice_model_dir_text: String,
    voice_test_result: Option<(String, bool)>,
    recording_hotkey: bool,
    recording_ai_hotkey: u8,
    ai_api_key_input: String,
    ai_api_key_saved: bool,
    ai_status: Option<(String, bool)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        let paths = AppPaths::discover();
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
        let mut app = Self {
            paths,
            settings,
            path_text,
            page: initial_page,
            inspection: Err("尚未选择目录".into()),
            runtime: Err("尚未检测".into()),
            report: None,
            catalog: None,
            enabled: Vec::new(),
            ping: None,
            live_menu: None,
            task_rx: None,
            task_label: String::new(),
            toast: None,
            need_inspect: true,
            tsf_registered: tsf_install::is_registered(),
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
            preview_font_info: "正在解析所选字体的真实字体文件…".into(),
            preview_font_ok: true,
            voice_model_dir_text,
            voice_test_result: None,
            recording_hotkey: false,
            recording_ai_hotkey: 0,
            ai_api_key_input: String::new(),
            ai_api_key_saved,
            ai_status: None,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.paths = AppPaths::discover();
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
        self.refresh_live_menu();
        self.tsf_registered = tsf_install::is_registered();
        let token_saved = has_saved_token(&self.paths);
        if token_saved != self.github_token_saved {
            self.github_token_saved = token_saved;
            self.github_token_status = None;
        }
    }

    fn refresh_live_menu(&mut self) {
        self.live_menu = fetch_live_menu(&self.paths);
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
                    .and_then(|p| p.parent().map(|d| d.join("imee-voice-worker.exe")))
                    .filter(|p| p.is_file())
            });
        let Some(exe) = exe else {
            self.toast = Some(("找不到语音服务程序 imee-voice-worker.exe。".into(), false));
            return;
        };
        match std::process::Command::new(&exe)
            .arg("serve")
            .arg("--home")
            .arg(&self.paths.home)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
        {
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
                    .and_then(|p| p.parent().map(|d| d.join("imee-voice-worker.exe")))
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
                let output = std::process::Command::new(&exe)
                    .arg("listen")
                    .arg("--home")
                    .arg(&home)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .creation_flags(0x08000000)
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

    /// Load the actual selected face into an egui-specific preview family.
    /// Navigation and controls keep the bundled UI font; only mock candidate
    /// text requests `imee-preview-user`.
    fn sync_preview_font(&mut self, ctx: &egui::Context) -> bool {
        let selected = self
            .settings
            .candidate_font
            .clone()
            .filter(|s| !s.trim().is_empty());
        let private = self
            .settings
            .candidate_font_path
            .clone()
            .filter(|s| !s.trim().is_empty());
        let family = selected
            .clone()
            .unwrap_or_else(|| "Microsoft YaHei UI".into());
        let key = match &private {
            Some(path) => format!("private:{path}"),
            None => format!("system:{family}"),
        };
        if self.preview_font_key.as_deref() == Some(key.as_str()) {
            return false;
        }
        self.preview_font_key = Some(key);
        let loaded = if let Some(path) = private {
            let kept = path.clone();
            std::fs::read(&path)
                .map(|bytes| (bytes, kept))
                .map_err(|e| format!("无法读取私有字体 {path}：{e}"))
        } else {
            imee_core::fonts::resolve_system_font_file(&family)
                .ok_or_else(|| "系统字体注册表里没有对应的普通字重文件".to_string())
                .and_then(|path| {
                    std::fs::read(&path)
                        .map(|bytes| (bytes, path.display().to_string()))
                        .map_err(|e| format!("无法读取 {}：{e}", path.display()))
                })
        };
        match loaded {
            Ok((bytes, path)) => {
                install_preview_font(ctx, Some(bytes));
                self.preview_font_ok = true;
                self.preview_font_info = format!("预览字体：{family} · {path}");
            }
            Err(reason) => {
                install_preview_font(ctx, None);
                self.preview_font_ok = false;
                self.preview_font_info =
                    format!("预览字体：{family} 暂不可用（{reason}），候选文字已回退到界面字体。");
            }
        }
        true
    }

    fn poll_task(&mut self, ctx: &egui::Context) {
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
                            self.refresh();
                        }
                        Err(e) => self.toast = Some((format!("部署失败：{e}"), false)),
                    },
                    TaskOutcome::Engine(result) => {
                        self.toast = Some(match result {
                            Ok(()) => ("引擎服务已就绪，可以切换输入法开始输入。".into(), true),
                            Err(e) => (format!("引擎启动失败：{e}"), false),
                        });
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
                        self.live_menu = None;
                    }
                    TaskOutcome::Registered(result) => {
                        self.tsf_registered = tsf_install::is_registered();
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
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(120))
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.task_rx = None;
                self.toast = Some(("后台任务意外中断。".into(), false));
            }
        }
    }

    fn upstream_card(&mut self, ui: &mut egui::Ui) {
        let path = PathBuf::from(self.path_text.trim().trim_matches('"'));
        let managed = load_managed(&path).ok().flatten();
        let latest = self.upstream_release.clone();
        let status = match &latest {
            Some(release) if managed.is_some() => update_status(&path, release).ok().flatten(),
            _ => None,
        };
        let busy = self.task_rx.is_some();
        let info = imee_core::upstream::edition(&self.edition);
        let installed_scheme = managed.as_ref().and_then(|m| m.scheme.clone());
        let scheme_mismatch =
            managed.is_some() && installed_scheme.as_deref() != Some(self.scheme.as_str());
        let mut action = 0u8;
        Self::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("官方万象词库 · 下载与更新")
                        .color(INK)
                        .size(15.0)
                        .strong(),
                );
                if managed.is_some() {
                    ui.label(
                        RichText::new(" Imee 托管 ")
                            .color(GREEN)
                            .size(11.0)
                            .strong(),
                    );
                }
            });
            ui.label(
                RichText::new("唯一上游：github.com/amzxyz/rime-wanxiang 官方 GitHub Releases。下载到上方指定的配置目录；首次安装会同时取得必装的 LTS 语法模型。Imee 校验官方 SHA-256 后才解包，不运行包内脚本。")
                    .color(MUTED)
                    .size(11.5),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("wanxiang_official_edition")
                    .selected_text(info.map(|e| e.label).unwrap_or("选择官方发行版本"))
                    .width(270.0)
                    .show_ui(ui, |ui| {
                        for e in EDITIONS {
                            if ui
                                .selectable_label(
                                    self.edition == e.id,
                                    format!("{}  —  {}", e.label, e.detail),
                                )
                                .clicked()
                            {
                                self.edition = e.id.to_string();
                                if !self.scheme_touched {
                                    self.scheme = suggested_scheme(e.id).to_string();
                                }
                            }
                        }
                    });
                ui.label(RichText::new("基础方案").color(MUTED).size(11.5));
                egui::ComboBox::from_id_salt("wanxiang_base_scheme")
                    .selected_text(if self.scheme == "小鹤双拼" {
                        "小鹤双拼（flypy）".to_string()
                    } else {
                        self.scheme.clone()
                    })
                    .width(145.0)
                    .show_ui(ui, |ui| {
                        for &scheme in INPUT_SCHEMES {
                            if ui.selectable_label(self.scheme == scheme, scheme).clicked() {
                                self.scheme = scheme.to_string();
                                self.scheme_touched = true;
                            }
                        }
                    });
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("使用默认托管目录").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    action = 3;
                }
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("检查官方最新版本").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    action = 1;
                }
                let install_label = if managed.is_some() {
                    "从官方下载更新"
                } else {
                    "从官方下载并安装"
                };
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(
                            RichText::new(install_label)
                                .color(Color32::from_rgb(255, 250, 244))
                                .strong(),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    action = 2;
                }
                if managed.is_some() {
                    let apply_label = if scheme_mismatch {
                        "仅应用基础方案到本地"
                    } else {
                        "重新应用基础方案"
                    };
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(RichText::new(apply_label).color(INK))
                                .fill(Color32::from_rgb(239, 233, 224))
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        action = 4;
                    }
                }
            });
            if let Some(e) = info {
                ui.label(
                    RichText::new(format!("{}：{}", e.label, e.detail))
                        .color(MUTED)
                        .size(11.5),
                );
            }
            ui.label(
                RichText::new("建议先用「使用默认托管目录」或「浏览文件夹…」选择一个新目录。已有个人配置（例如 AppData\\Roaming\\Rime）不会被覆盖；Imee 托管目录更新时会保留你改过的官方文件，其余官方文件升级到新版本。")
                    .color(MUTED)
                    .size(11.0),
            );
            if let Some(m) = &managed {
                ui.add_space(5.0);
                ui.label(
                    RichText::new(format!(
                        "已安装：{} · {} · 基础方案：{} · 发布于 {} · 语法模型 {}（{:.1} MiB）",
                        imee_core::upstream::edition(&m.edition)
                            .map(|e| e.label)
                            .unwrap_or("万象"),
                        m.release_tag,
                        m.scheme.as_deref().unwrap_or("尚未初始化（0.1.9 旧配置）"),
                        m.published_at.get(0..10).unwrap_or(&m.published_at),
                        m.grammar_tag,
                        m.grammar_size as f64 / 1048576.0
                    ))
                    .color(GREEN)
                    .size(12.0),
                );
            }
            if scheme_mismatch {
                ui.label(
                    RichText::new(format!(
                        "当前选择的「{}」尚未写入此托管目录。点击「仅应用基础方案到本地」：不联网、不重新下载，只修改 custom 配置中的基础拼音/双拼映射并自动重新部署；也可直接点官方下载更新。",
                        self.scheme
                    ))
                    .color(ACCENT)
                    .size(11.5)
                    .strong(),
                );
            }
            ui.label(
                RichText::new("注意：官方 Pro 包名中的「自然码/小鹤/万象辅助」指辅助码词库；官方完整包默认基础映射是自然码。小鹤双拼必须把「基础方案」设为小鹤双拼并应用：此时 给/gei = gw，挂/gua = gx；自然码则是 给 = gz，挂 = gw。")
                    .color(MUTED)
                    .size(11.0),
            );
            ui.add_space(9.0);
            let token_saved = self.github_token_saved;
            let token_verify_failed = self
                .github_token_status
                .as_ref()
                .is_some_and(|(_, ok)| !*ok);
            let verify_running = busy && self.task_label.contains("GitHub PAT");
            let (state_color, state_text) = if token_saved && verify_running {
                (ACCENT, "● 令牌已保存 · 正在向 GitHub 验证…")
            } else if token_saved && token_verify_failed {
                (AMBER, "● 令牌已保存 · 上次在线验证未通过")
            } else if token_saved {
                (GREEN, "● 已启用 PAT 鉴权 · 加密已保存")
            } else {
                (AMBER, "● 当前匿名访问 · 60 次/小时/IP，共享出口容易限流")
            };
            Frame::NONE
                .fill(Color32::from_rgb(249, 245, 238))
                .stroke(Stroke::new(1.0_f32, LINE))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("GitHub 访问令牌（Personal Access Token）")
                                .color(INK)
                                .size(13.0)
                                .strong(),
                        );
                        ui.label(RichText::new(state_text).color(state_color).size(11.5).strong());
                    });
                    ui.label(
                        RichText::new("公司共享出口 IP 的匿名额度（每小时 60 次）很容易被同事或 NAT 用完。保存 PAT 后，检查官方版本时会自动携带令牌鉴权，改用你的令牌配额（GitHub 通常为 5,000 次/小时）；下载更新前的版本查询也使用令牌，公开资产由官方 CDN 提供、不占 API 配额，从而避开匿名限流。")
                            .color(MUTED)
                            .size(11.0),
                    );
                    ui.add_space(5.0);
                    let mut save_clicked = false;
                    let mut verify_clicked = false;
                    let mut delete_clicked = false;
                    ui.horizontal_wrapped(|ui| {
                        let input = ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut self.github_token_input)
                                .password(true)
                                .font(FontId::monospace(12.5))
                                .desired_width(330.0)
                                .hint_text(if token_saved {
                                    "已保存令牌；输入新 PAT 可替换（隐藏显示）"
                                } else {
                                    "粘贴 ghp_… 或 github_pat_…（隐藏显示）"
                                }),
                        );
                        let save_label = if token_saved {
                            "保存新令牌并验证"
                        } else {
                            "加密保存并验证"
                        };
                        let can_save = !busy && !self.github_token_input.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new(
                                    RichText::new(save_label)
                                        .color(Color32::from_rgb(255, 250, 244))
                                        .size(12.0)
                                        .strong(),
                                )
                                .fill(ACCENT)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                            || (can_save
                                && input.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        {
                            save_clicked = true;
                        }
                        if token_saved
                            && ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(RichText::new("重新验证").color(INK).size(12.0))
                                        .fill(Color32::from_rgb(239, 233, 224))
                                        .stroke(Stroke::NONE),
                                )
                                .clicked()
                        {
                            verify_clicked = true;
                        }
                        if token_saved
                            && ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(
                                        RichText::new("删除令牌").color(RED).size(12.0),
                                    )
                                    .fill(RED_SOFT)
                                    .stroke(Stroke::NONE),
                                )
                                .clicked()
                        {
                            delete_clicked = true;
                        }
                    });
                    if save_clicked {
                        action = 5;
                    } else if verify_clicked {
                        action = 6;
                    } else if delete_clicked {
                        action = 7;
                    }
                    if verify_running {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("正在向 GitHub 验证令牌并读取认证配额（只读检查）…")
                                    .color(ACCENT)
                                    .size(11.5),
                            );
                        });
                    }
                    if let Some((message, ok)) = &self.github_token_status {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(message)
                                .color(if *ok { GREEN } else { RED })
                                .size(11.5),
                        );
                    }
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new("安全：令牌使用 Windows DPAPI 加密保存（仅当前 Windows 用户可解密），只通过标准输入交给 curl 并仅发送到 https://api.github.com；不写入 settings.json、不写日志、不出现在命令行参数或安装包中。")
                            .color(MUTED)
                            .size(10.5),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("权限只需公开仓库只读：Fine-grained 可在 GitHub 创建时选择 Public repositories (read-only) 或只选 amzxyz 两个仓库并授予 Contents: Read-only；经典 PAT 无需勾选任何 scope。")
                                .color(MUTED)
                                .size(10.5),
                        );
                        ui.hyperlink_to(
                            RichText::new("打开 GitHub 令牌管理 ↗").color(ACCENT).size(10.5),
                            "https://github.com/settings/personal-access-tokens",
                        );
                    });
                });
            ui.add_space(5.0);
            if let Some(release) = &latest {
                ui.label(
                    RichText::new(format!(
                        "官方最新稳定版：{} · 发布于 {} · 必装 LTS 语法模型 {:.1} MiB（已校验 SHA-256）",
                        release.tag,
                        release.published_at.get(0..10).unwrap_or(&release.published_at),
                        release.grammar.size as f64 / 1048576.0
                    ))
                    .color(NAVY)
                    .size(12.0),
                );
                if let Some(s) = &status {
                    if s.update_available {
                        ui.label(
                            RichText::new(format!("发现更新：{}", s.reasons.join("；")))
                                .color(ACCENT)
                                .size(12.0)
                                .strong(),
                        );
                    } else {
                        ui.label(
                            RichText::new("已安装版本与官方最新版及语法模型摘要一致，无需更新。")
                                .color(GREEN)
                                .size(12.0),
                        );
                    }
                }
            }
            if busy
                && (self.task_label.contains("官方")
                    || self.task_label.contains("基础方案")
                    || self.task_label.contains("托管目录"))
            {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&self.task_label).color(ACCENT).size(12.0));
                });
            }
            if let Some(e) = &self.upstream_error {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("官方源：{e}")).color(RED).size(11.5));
            }
        });
        match action {
            1 => self.start_upstream_check(),
            2 => self.start_upstream_install(),
            4 => self.start_apply_scheme(),
            5 => self.save_github_token(),
            6 => self.start_github_token_verify(),
            7 => self.delete_github_token(),
            3 => {
                let dir = default_managed_dir(&self.paths.home);
                self.path_text = dir.display().to_string();
                self.inspection = inspect_source(&dir).map_err(|e| e.to_string());
                self.need_inspect = false;
                self.toast = Some((
                    format!(
                        "已选择默认托管目录 {}。可检查官方版本或直接下载安装。",
                        dir.display()
                    ),
                    true,
                ));
            }
            _ => {}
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
                stop_daemon(&paths, Duration::from_secs(12)).map_err(|e| e.to_string())?;
                let opts = DeployOptions {
                    enabled_schemas: enabled,
                    persist_settings: true,
                    skip_probe: false,
                    ..Default::default()
                };
                let report = deploy(&paths, &mut settings, &opts).map_err(|e| e.to_string())?;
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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("imee_sidebar")
            .exact_size(228.0)
            .frame(
                Frame::NONE
                    .fill(NAVY)
                    .inner_margin(Margin::symmetric(20, 26)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        rect.center(),
                        18.0,
                        Color32::from_rgb(226, 141, 86),
                    );
                    ui.painter().text(
                        rect.center() + Vec2::new(0.0, -1.0),
                        egui::Align2::CENTER_CENTER,
                        "i",
                        FontId::proportional(25.0),
                        Color32::from_rgb(38, 29, 25),
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("imee")
                                .color(Color32::from_rgb(255, 247, 238))
                                .size(25.0)
                                .strong(),
                        );
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("万象输入法  ·  RIME POWERED")
                        .color(Color32::from_rgb(162, 158, 152))
                        .size(10.5),
                );
                ui.add_space(34.0);
                let entries = [
                    (Page::General, "通用设置", "01"),
                    (Page::Library, "万象词库", "02"),
                    (Page::Menus, "方案与菜单", "03"),
                    (Page::Appearance, "外观与交互", "04"),
                    (Page::Voice, "语音输入", "05"),
                    (Page::Ai, "AI 输入", "06"),
                    (Page::Diagnostics, "运行诊断", "07"),
                ];
                for (page, title, num) in entries {
                    let active = self.page == page;
                    let fill = if active {
                        Color32::from_rgb(55, 52, 50)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let color = if active {
                        Color32::from_rgb(255, 232, 207)
                    } else {
                        Color32::from_rgb(186, 186, 181)
                    };
                    let button = egui::Button::new(
                        RichText::new(format!("{num}   {title}"))
                            .color(color)
                            .size(14.5),
                    )
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .min_size(Vec2::new(188.0, 42.0));
                    if ui.add(button).clicked() {
                        self.page = page;
                        if page == Page::Menus || page == Page::Diagnostics {
                            self.refresh_live_menu();
                        }
                    }
                    ui.add_space(4.0);
                }
                let remaining = ui.available_height();
                ui.add_space((remaining - 150.0).max(16.0));
                let running = self.ping.is_some();
                Frame::NONE
                    .fill(NAVY_SOFT)
                    .inner_margin(Margin::same(13))
                    .show(ui, |ui| {
                        ui.set_width(158.0);
                        ui.horizontal(|ui| {
                            ui.painter().circle_filled(
                                ui.cursor().min + Vec2::new(5.0, 10.0),
                                4.0,
                                if running {
                                    Color32::from_rgb(100, 208, 159)
                                } else {
                                    Color32::from_rgb(151, 145, 138)
                                },
                            );
                            ui.add_space(15.0);
                            ui.label(
                                RichText::new(if running {
                                    "Rime 引擎运行中"
                                } else {
                                    "Rime 引擎已停止"
                                })
                                .color(Color32::from_rgb(230, 228, 222))
                                .size(12.5),
                            );
                        });
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(format!("Imee v{}  ·  librime", imee_core::VERSION))
                                .color(Color32::from_rgb(141, 145, 150))
                                .size(10.5),
                        );
                    });
            });
    }

    fn header(&self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).color(INK).size(28.0).strong());
                ui.add_space(4.0);
                ui.label(RichText::new(subtitle).color(MUTED).size(13.5));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (txt, fill, fg) = match self.ping {
                    Some((_, true, _)) => ("● 引擎在线".to_string(), GREEN_SOFT, GREEN),
                    Some((_, false, _)) => ("● 引擎未就绪".to_string(), AMBER_SOFT, AMBER),
                    None => (
                        "○ 引擎未启动".to_string(),
                        Color32::from_rgb(234, 229, 220),
                        MUTED,
                    ),
                };
                Frame::NONE
                    .fill(fill)
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.label(RichText::new(txt).color(fg).size(12.5).strong());
                    });
            });
        });
        ui.add_space(20.0);
    }

    fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
        Frame::NONE
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, LINE))
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                add_contents(ui);
            });
    }

    fn library_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "连接你的万象词库",
            "使用本机已有方案（只读），或从万象官方仓库下载到指定目录并在这里检查更新。Imee 不会改动已有个人词库，也不会干扰官方小狼毫。",
        );
        Self::card(ui, |ui| {
            ui.label(RichText::new("万象词库路径").color(INK).size(14.5).strong());
            ui.add_space(3.0);
            ui.label(
                RichText::new(
                    "指向直接包含 wanxiang_pro.schema.yaml、default.yaml、dicts/ 与 lua/ 的目录。",
                )
                .color(MUTED)
                .size(12.0),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.path_text)
                    .font(FontId::monospace(13.5))
                    .text_color(INK)
                    .desired_width(ui.available_width() - 210.0)
                    .margin(Margin::symmetric(10, 10))
                    .hint_text("例如 C:\\Users\\你的名字\\AppData\\Roaming\\Rime");
                let resp = ui.add(edit);
                if resp.changed() {
                    self.need_inspect = true;
                    self.toast = None;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    || (self.need_inspect && self.path_text != self.inspection_path())
                {
                    self.need_inspect = false;
                    self.inspection = inspect_source(&PathBuf::from(self.path_text.trim()))
                        .map_err(|e| e.to_string());
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("  浏览文件夹…  ")
                                .color(Color32::from_rgb(250, 248, 242))
                                .size(13.0),
                        )
                        .fill(Color32::from_rgb(66, 59, 54))
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(140.0, 36.0)),
                    )
                    .clicked()
                {
                    let mut dialog = rfd::FileDialog::new().set_title("选择万象词库根目录");
                    if let Some(existing) = PathBuf::from(self.path_text.trim()).parent() {
                        if existing.is_dir() {
                            dialog = dialog.set_directory(existing);
                        }
                    }
                    if let Some(folder) = dialog.pick_folder() {
                        self.path_text = folder.display().to_string();
                        self.inspection = inspect_source(&folder).map_err(|e| e.to_string());
                        self.toast = None;
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("重新检测").color(MUTED).size(11.5))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    self.inspection = inspect_source(&PathBuf::from(self.path_text.trim()))
                        .map_err(|e| e.to_string());
                    self.need_inspect = false;
                }
                if self.path_text != self.default_hint() && !self.path_text.is_empty() {
                    ui.label(RichText::new("● 手动指定").color(ACCENT).size(11.5));
                } else if !self.path_text.is_empty() {
                    ui.label(
                        RichText::new("● 自动检测到本机万象配置")
                            .color(MUTED)
                            .size(11.5),
                    );
                }
            });
        });
        ui.add_space(14.0);
        self.upstream_card(ui);
        ui.add_space(14.0);
        let target_path = PathBuf::from(self.path_text.trim().trim_matches('"'));
        let empty_target = target_path.is_dir()
            && std::fs::read_dir(&target_path)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(false);
        match &self.inspection {
            Ok(info) if info.valid => self.inspection_card(ui, info.clone()),
            Ok(_) if empty_target => {
                Frame::NONE
                    .fill(AMBER_SOFT)
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("○  空目录，等待安装万象词库")
                                .color(AMBER)
                                .size(15.0)
                                .strong(),
                        );
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(format!(
                                "{} 目前是空目录。点击上方「从官方下载并安装」后，Imee 会先下载并校验官方方案包及语法模型，全部通过后才写入这里并自动部署。",
                                target_path.display()
                            ))
                            .color(INK)
                            .size(12.5),
                        );
                        ui.label(
                            RichText::new("空目录是首次安装的正常状态，不是配置错误。若下载失败，这里会保持为空，不会留下半成品；修复网络后直接重试即可，无需更换目录。")
                                .color(MUTED)
                                .size(12.0),
                        );
                    });
            }
            Ok(info) => {
                let errors = info.errors.clone();
                self.problem_card(ui, "无法使用这个目录", &errors);
            }
            Err(e) => {
                self.problem_card(ui, "尚未找到万象词库", &[e.clone()]);
            }
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let busy = self.task_rx.is_some();
            let can_deploy = !busy && matches!(&self.inspection, Ok(info) if info.valid);
            let button = egui::Button::new(
                RichText::new(if busy && self.task_label.contains("部署") {
                    "  正在部署并验证…  "
                } else {
                    "  部署并启用输入  →  "
                })
                .color(Color32::from_rgb(255, 250, 244))
                .size(14.5)
                .strong(),
            )
            .fill(if can_deploy {
                ACCENT
            } else {
                Color32::from_rgb(190, 158, 142)
            })
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(218.0, 42.0));
            if ui.add_enabled(can_deploy, button).clicked() {
                self.start_deploy();
            }
            ui.add_space(8.0);
            if busy {
                ui.spinner();
                ui.label(RichText::new(&self.task_label).color(MUTED).size(12.5));
            } else if let Ok(info) = &self.inspection {
                if info.valid {
                    ui.label(
                        RichText::new(
                            "部署 = 生成工作副本 → 写入方案菜单补丁 → librime 编译 → 真实试打",
                        )
                        .color(MUTED)
                        .size(12.0),
                    );
                }
            }
        });
        ui.add_space(12.0);
        if let Some((msg, ok)) = &self.toast {
            Self::banner(ui, msg, *ok, false);
        }
        if let Some(report) = &self.report {
            if report.success {
                ui.add_space(10.0);
                self.success_card(ui, report.clone());
            }
        }
    }

    fn inspection_path(&self) -> String {
        // Sentinel used only to make the inline condition readable.
        String::new()
    }

    fn default_hint(&self) -> String {
        std::env::var("APPDATA")
            .map(|p| PathBuf::from(p).join("Rime").display().to_string())
            .unwrap_or_default()
    }

    fn problem_card(&self, ui: &mut egui::Ui, title: &str, lines: &[String]) {
        Frame::NONE.fill(RED_SOFT).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("×  {title}")).color(RED).size(15.0).strong());
            ui.add_space(5.0);
            for line in lines { ui.label(RichText::new(line).color(Color32::from_rgb(126, 57, 50)).size(12.5)); }
            ui.add_space(4.0);
            ui.label(RichText::new("提示：可以从 amzxyz/rime-wanxiang 发布页重新完整解压，确保方案、dicts/、lua/、opencc/ 与 .gram 语法模型位于同一层。").color(MUTED).size(12.0));
        });
    }

    fn banner(ui: &mut egui::Ui, msg: &str, ok: bool, soft: bool) {
        let (fill, fg) = if ok {
            (GREEN_SOFT, GREEN)
        } else {
            (RED_SOFT, RED)
        };
        Frame::NONE
            .fill(fill)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("{}{msg}", if ok { "" } else { "提示  " }))
                        .color(fg)
                        .size(if soft { 12.0 } else { 13.0 }),
                );
            });
    }

    fn inspection_card(&self, ui: &mut egui::Ui, info: SourceInspection) {
        Self::card(ui, |ui| {
            ui.horizontal(|ui| {
                Frame::NONE
                    .fill(GREEN_SOFT)
                    .inner_margin(Margin::symmetric(9, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new("已识别").color(GREEN).size(12.0).strong());
                    });
                ui.label(
                    RichText::new(format!("{}  ·  {}", info.kind, info.edition))
                        .color(INK)
                        .size(16.0)
                        .strong(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} 个 Rime 方案", info.counts.schema_files))
                            .color(MUTED)
                            .size(12.0),
                    );
                });
            });
            ui.add_space(14.0);
            let kpis = [
                (
                    format!("{}", info.counts.schema_files),
                    "方案文件".to_string(),
                    "schema.yaml".to_string(),
                ),
                (
                    format!("{}", info.counts.dict_files),
                    "词库文件".to_string(),
                    format!("{:.1} MiB", info.counts.dict_bytes as f64 / 1048576.0),
                ),
                (
                    format!("{}", info.counts.lua_files),
                    "Lua 脚本".to_string(),
                    if info.counts.has_lua_dir {
                        "lua/ 已就绪".into()
                    } else {
                        "未发现 lua/".into()
                    },
                ),
                (
                    format!("{:.0}", info.counts.grammar_bytes as f64 / 1048576.0),
                    "MiB 语法模型".to_string(),
                    info.counts
                        .grammar_names
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "未发现 .gram".into()),
                ),
            ];
            ui.columns(4, |cols| {
                for (i, (value, label, hint)) in kpis.iter().enumerate() {
                    let col_width = cols[i].available_width() - 10.0;
                    Frame::NONE
                        .fill(BG)
                        .inner_margin(Margin::symmetric(13, 11))
                        .show(&mut cols[i], |ui| {
                            ui.set_min_width(col_width);
                            ui.label(RichText::new(value).color(INK).size(23.0).strong());
                            ui.label(RichText::new(label).color(INK).size(12.5));
                            ui.add_space(2.0);
                            ui.label(RichText::new(hint).color(MUTED).size(10.5));
                        });
                }
            });
            ui.add_space(14.0);
            ui.label(RichText::new("已发现方案").color(MUTED).size(11.5).strong());
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                for s in &info.schemas {
                    let primary = s.role == "primary";
                    Frame::NONE
                        .fill(if primary { ACCENT_SOFT } else { BG })
                        .inner_margin(Margin::symmetric(9, 5))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}  {}",
                                    s.name,
                                    if s.switches > 0 {
                                        format!("· {} 组开关", s.switches)
                                    } else {
                                        String::new()
                                    }
                                ))
                                .color(if primary { ACCENT } else { MUTED })
                                .size(11.5),
                            );
                        });
                }
            });
            if info.is_wanxiang {
                ui.add_space(14.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("兼容性").color(MUTED).size(11.5).strong());
                    ui.add_space(2.0);
                    let _ = ui.add(egui::Label::new(
                        RichText::new("· 原生 Rime 语法").color(GREEN).size(11.5),
                    ));
                    let _ = ui.add(egui::Label::new(
                        RichText::new("· 递归 __include / __patch")
                            .color(GREEN)
                            .size(11.5),
                    ));
                    let _ = ui.add(egui::Label::new(
                        RichText::new("· Lua 扩展")
                            .color(if info.counts.lua_files > 0 {
                                GREEN
                            } else {
                                AMBER
                            })
                            .size(11.5),
                    ));
                    let _ = ui.add(egui::Label::new(
                        RichText::new("· 语法模型")
                            .color(if info.counts.grammar_files > 0 {
                                GREEN
                            } else {
                                AMBER
                            })
                            .size(11.5),
                    ));
                });
            }
        });
        ui.add_space(10.0);
        for warning in &info.warnings {
            Frame::NONE
                .fill(AMBER_SOFT)
                .inner_margin(Margin::symmetric(14, 9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("提示  {warning}"))
                            .color(AMBER)
                            .size(12.0),
                    );
                });
            ui.add_space(4.0);
        }
        ui.add_space(4.0);
        Frame::NONE.fill(Color32::from_rgb(242, 237, 228)).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("词库保护  Imee 只读取你手动指定的目录；所有编译产物、用户词库与菜单补丁都写入 Imee 自己的数据目录。同卷大文件使用硬链接，不重复占用磁盘。").color(MUTED).size(11.5));
        });
    }

    fn success_card(&self, ui: &mut egui::Ui, report: DeployReport) {
        Self::card(ui, |ui| {
            ui.horizontal(|ui| {
                Frame::NONE
                    .fill(GREEN_SOFT)
                    .inner_margin(Margin::symmetric(9, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new("部署成功").color(GREEN).size(12.0).strong());
                    });
                ui.label(
                    RichText::new(format!(
                        "耗时 {:.1} 秒  ·  librime {}",
                        report.duration_ms as f64 / 1000.0,
                        report
                            .probe
                            .as_ref()
                            .map(|p| p.version.as_str())
                            .unwrap_or("-")
                    ))
                    .color(MUTED)
                    .size(12.0),
                );
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(probe) = &report.probe {
                    ui.label(
                        RichText::new(format!("实时试打  {}", probe.sample_input))
                            .color(MUTED)
                            .size(12.0),
                    );
                    ui.add_space(4.0);
                    for (i, cand) in probe.candidates.iter().enumerate() {
                        let first = i == 0;
                        Frame::NONE
                            .fill(if first { ACCENT } else { BG })
                            .inner_margin(Margin::symmetric(11, 6))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{}. {}", i + 1, cand))
                                        .color(if first {
                                            Color32::from_rgb(255, 248, 240)
                                        } else {
                                            INK
                                        })
                                        .size(if first { 16.0 } else { 13.5 })
                                        .strong(),
                                );
                            });
                    }
                    ui.add_space(8.0);
                    let lua_color = if probe.lua_loaded { GREEN } else { AMBER };
                    Frame::NONE
                        .fill(if probe.lua_loaded {
                            GREEN_SOFT
                        } else {
                            AMBER_SOFT
                        })
                        .inner_margin(Margin::symmetric(9, 5))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(if probe.lua_loaded {
                                    "Lua 正常 · /wx 有响应"
                                } else {
                                    "Lua 未确认"
                                })
                                .color(lua_color)
                                .size(11.5)
                                .strong(),
                            );
                        });
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(7.0);
            ui.label(
                RichText::new(format!(
                    "已启用：{}  ·  镜像 {} 个文件（复用 {}，硬链接 {}，复制 {}）",
                    report.enabled_schemas.join("、"),
                    report.mirror.total_files,
                    report.mirror.reused_files,
                    report.mirror.linked_files,
                    report.mirror.copied_files
                ))
                .color(MUTED)
                .size(12.0),
            );
            if let Some(menu) = &self.live_menu {
                ui.label(RichText::new(format!("实时菜单：{} 个方案入口 · {} 组方案开关由 YAML 生成  ·  按 Ctrl+` 或右键候选窗呼出", menu.schemas.len(), menu.switches.len())).color(GREEN).size(12.0));
            }
        });
    }

    fn menus_page(&mut self, ui: &mut egui::Ui) {
        self.header(ui, "方案与菜单，由 YAML 驱动", "菜单直接读取万象方案的 switches 与 schema_list，并展示 Rime 的真实开关状态；不再依赖官方前端是否替你生成。");
        let Some(catalog) = self.catalog.clone() else {
            Self::banner(
                ui,
                "还没有菜单目录。请先在「万象词库」中完成一次部署。",
                false,
                false,
            );
            return;
        };
        let busy = self.task_rx.is_some();
        let mut changed = false;
        Self::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("启用方案与菜单顺序").color(INK).size(15.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("勾选后会写入 default.custom.yaml 的 patch.schema_list，其他自定义补丁保持不变").color(MUTED).size(11.0));
                });
            });
            ui.add_space(10.0);
            for s in &catalog.schemas {
                let pos = self.enabled.iter().position(|id| id == &s.id);
                let enabled = pos.is_some();
                Frame::NONE
                    .fill(if enabled { ACCENT_SOFT } else { BG })
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let mut checked = enabled;
                            if ui
                                .add_enabled(!busy, egui::Checkbox::without_text(&mut checked))
                                .changed()
                            {
                                changed = true;
                                if checked {
                                    self.enabled.push(s.id.clone());
                                } else {
                                    self.enabled.retain(|id| id != &s.id);
                                }
                            }
                            ui.add_space(3.0);
                            ui.label(RichText::new(&s.name).color(INK).size(14.0).strong());
                            ui.label(RichText::new(&s.id).color(MUTED).size(11.5).monospace());
                            let role = if s.role == "primary" {
                                "主方案"
                            } else {
                                "组件方案 · 可独立启用"
                            };
                            Frame::NONE
                                .fill(CARD)
                                .inner_margin(Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(role).color(MUTED).size(10.5));
                                });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if !s.switches.is_empty() {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} 组开关  ·  {}",
                                            s.switches.len(),
                                            if s.source == "compiled" {
                                                "Rime 已编译"
                                            } else {
                                                "源 YAML"
                                            }
                                        ))
                                        .color(if enabled { ACCENT } else { MUTED })
                                        .size(11.5),
                                    );
                                }
                                if enabled {
                                    if pos.unwrap_or(0) > 0
                                        && !busy
                                        && ui
                                            .add(egui::Button::new("↑").small())
                                            .on_hover_text("在菜单中上移")
                                            .clicked()
                                    {
                                        let p = pos.unwrap_or(0);
                                        self.enabled.swap(p - 1, p);
                                        changed = true;
                                    }
                                    if ui.add(egui::Button::new("移除").small()).clicked() {
                                        self.enabled.retain(|id| id != &s.id);
                                        changed = true;
                                    }
                                }
                            });
                        });
                    });
                ui.add_space(5.0);
            }
            ui.add_space(9.0);
            ui.horizontal(|ui| {
                let button = egui::Button::new(
                    RichText::new("  应用方案并重启引擎  ")
                        .color(Color32::from_rgb(255, 250, 244))
                        .size(13.5)
                        .strong(),
                )
                .fill(if self.enabled.is_empty() || busy {
                    Color32::from_rgb(190, 158, 142)
                } else {
                    ACCENT
                })
                .stroke(Stroke::NONE)
                .min_size(Vec2::new(190.0, 38.0));
                if ui
                    .add_enabled(!busy && !self.enabled.is_empty(), button)
                    .clicked()
                {
                    self.start_deploy();
                }
                if changed {
                    ui.label(RichText::new("有尚未应用的更改").color(AMBER).size(12.0));
                }
                if busy {
                    ui.spinner();
                    ui.label(RichText::new(&self.task_label).color(MUTED).size(12.0));
                }
            });
        });
        ui.add_space(16.0);
        let live = self.live_menu.is_some();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if live {
                    "实时状态面板 · 可直接点击切换"
                } else {
                    "离线样式预览"
                })
                .color(INK)
                .size(15.0)
                .strong(),
            );
            Frame::NONE
                .fill(if live { GREEN_SOFT } else { AMBER_SOFT })
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(if live {
                            "点击即写入固定状态，切回 Imee 后生效"
                        } else {
                            "离线预览 · 启动引擎后显示实时状态"
                        })
                        .color(if live { GREEN } else { AMBER })
                        .size(10.5),
                    );
                });
        });
        ui.add_space(8.0);
        let model = self.preview_menu(&catalog);
        if let Some(action) = self.menu_preview(ui, &model, live) {
            self.apply_menu_action(action);
        }
        ui.add_space(16.0);
        Self::card(ui, |ui| {
            ui.label(
                RichText::new("在 Imee 输入法里使用菜单")
                    .color(INK)
                    .size(14.5)
                    .strong(),
            );
            ui.add_space(6.0);
            for (key, text) in [
                (
                    "Ctrl + `",
                    "呼出 / 收起万象状态面板（由方案 switcher.hotkeys 与 Imee 接管）",
                ),
                ("右键候选窗", "在任意应用里打开同一份动态菜单"),
                (
                    "Ctrl+T 等",
                    "菜单右侧标出的快捷键来自万象 YAML（如 Ctrl+T 提示、Ctrl+A 辅助、Ctrl+Shift+4 简繁），输入出现候选时由真实 Rime 切换并自动记住",
                ),
                ("↑ ↓  /  Enter", "选择方案或循环切换开关；左右键切换选项组"),
                ("鼠标点击", "直接点选开关的具体状态，候选文字支持点击上屏"),
                (
                    "自动固化",
                    "所选状态存入 state\\options.json；切换其他输入法或重启后自动恢复，即使方案为开关声明了 reset",
                ),
                ("Esc", "关闭菜单，回到输入状态"),
            ] {
                ui.horizontal(|ui| {
                    Frame::NONE
                        .fill(BG)
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(key)
                                    .color(ACCENT)
                                    .size(11.5)
                                    .monospace()
                                    .strong(),
                            );
                        });
                    ui.label(RichText::new(text).color(MUTED).size(12.0));
                });
                ui.add_space(3.0);
            }
        });
    }

    fn preview_menu(&self, catalog: &Catalog) -> MenuModel {
        if let Some(m) = &self.live_menu {
            return m.clone();
        }
        let active = self
            .enabled
            .first()
            .and_then(|id| catalog.find(id))
            .or_else(|| catalog.schemas.first());
        let (sid, sname) = active
            .map(|s| (s.id.clone(), s.name.clone()))
            .unwrap_or_default();
        let shortcut_schema = active;
        let switches = active
            .map(|s| s.switches.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(|sw| {
                let labels = sw.labels();
                let active = sw.reset.unwrap_or(0).min(labels.len().saturating_sub(1));
                imee_core::protocol::OptionState {
                    name: sw.name.clone(),
                    options: if sw.options.is_empty() {
                        vec![sw.name.clone().unwrap_or_default()]
                    } else {
                        sw.options.clone()
                    },
                    active_label: labels.get(active).cloned().unwrap_or_default(),
                    values: (0..labels.len()).map(|i| i == active).collect(),
                    shortcut: shortcut_schema
                        .and_then(|s| s.shortcuts.get(&sw.id()))
                        .cloned(),
                    labels,
                    active,
                }
            })
            .collect();
        MenuModel {
            title: "「万象状态面板」".into(),
            caption: "「万象状态面板」".into(),
            engine_ready: true,
            schema_id: sid.clone(),
            schema_name: sname,
            schemas: self
                .enabled
                .iter()
                .filter_map(|id| catalog.find(id))
                .map(|s| imee_core::protocol::SchemaMenuEntry {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    description: s.summary(),
                    role: s.role.clone(),
                    active: s.id == sid,
                })
                .collect(),
            switches,
            hotkey: self.settings.menu_hotkey.clone(),
            notice: String::new(),
        }
    }

    fn apply_menu_action(&mut self, action: MenuAction) {
        let result = (|| -> std::result::Result<MenuModel, String> {
            let mut endpoint =
                connect_pipe(&self.paths.pipe_name(), Duration::ZERO).map_err(|e| e.to_string())?;
            let _: Response = endpoint
                .request(&Request::CreateSession)
                .map_err(|e| e.to_string())?;
            match endpoint
                .request::<_, Response>(&Request::MenuAction { action })
                .map_err(|e| e.to_string())?
            {
                Response::Menu(model) => Ok(model),
                Response::Error { message } => Err(message),
                _ => Err("引擎返回了意外的响应".into()),
            }
        })();
        match result {
            Ok(model) => {
                self.live_menu = Some(model);
                self.ping = try_ping(&self.paths);
                self.toast = Some((
                    "状态已改变并固定保存，切换输入法或重启后仍保留。".into(),
                    true,
                ));
            }
            Err(e) => self.toast = Some((format!("切换开关失败：{e}"), false)),
        }
    }

    fn menu_preview(&self, ui: &mut egui::Ui, model: &MenuModel, live: bool) -> Option<MenuAction> {
        let mut action = None;
        let paper = Color32::from_rgb(250, 247, 241);
        let bg = Color32::from_rgb(239, 232, 221);
        let text = Color32::from_rgb(45, 38, 33);
        let muted = Color32::from_rgb(121, 108, 97);
        Frame::NONE
            .fill(paper)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(222, 211, 196)))
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&model.title).color(text).size(21.0).strong());
                        ui.label(
                            RichText::new(format!(
                                "Imee · 由 Rime YAML 实时生成 · 状态自动保存 · {}",
                                model.hotkey
                            ))
                            .color(muted)
                            .size(10.5),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} 个方案  ·  {} 组开关",
                                model.schemas.len(),
                                model.switches.len()
                            ))
                            .color(muted)
                            .size(10.5),
                        );
                    });
                });
                ui.add_space(11.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(RichText::new("输入方案").color(muted).size(10.5).strong());
                for s in &model.schemas {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(14.0, 17.0), egui::Sense::hover());
                        let c = rect.center();
                        ui.painter()
                            .circle_filled(c, 5.0, if s.active { ACCENT } else { muted });
                        if s.active {
                            ui.painter().circle_filled(c, 2.0, paper);
                        }
                        ui.label(RichText::new(&s.name).color(text).size(13.0).strong());
                        ui.label(RichText::new(&s.id).color(muted).size(10.0));
                    });
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "方案开关  ·  {} 组，来自 schema.yaml 的 switches",
                        model.switches.len()
                    ))
                    .color(muted)
                    .size(10.5)
                    .strong(),
                );
                ui.add_space(5.0);
                for (switch_index, sw) in model.switches.iter().enumerate() {
                    ui.horizontal(|ui| {
                        for (i, label) in sw.labels.iter().enumerate() {
                            let active = i == sw.active;
                            let text = RichText::new(label)
                                .color(if active {
                                    Color32::from_rgb(255, 250, 244)
                                } else {
                                    muted
                                })
                                .size(if active { 12.5 } else { 11.5 })
                                .strong();
                            let button = egui::Button::new(text)
                                .fill(if active { ACCENT } else { paper })
                                .stroke(Stroke::new(1.0_f32, if active { ACCENT } else { LINE }))
                                .min_size(Vec2::new(44.0, 27.0));
                            let response = ui.add_enabled(live, button).on_hover_text(if live {
                                "点击切换，并持久保存到 Imee"
                            } else {
                                "启动引擎后可直接点击切换"
                            });
                            if response.clicked() && live && !active {
                                action = Some(MenuAction::SetSwitch {
                                    index: switch_index,
                                    state: i,
                                });
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let id = sw.name.clone().unwrap_or_else(|| sw.options.join("|"));
                            ui.label(RichText::new(id).color(muted).size(9.5).monospace());
                            if let Some(shortcut) = &sw.shortcut {
                                ui.label(RichText::new(shortcut).color(ACCENT).size(10.5).strong());
                            }
                        });
                    });
                }
                ui.add_space(8.0);
                ui.separator();
                ui.label(
                    RichText::new("↑↓ 选择    Enter 切换    Esc 关闭")
                        .color(muted)
                        .size(10.5),
                );
                if !live {
                    ui.label(
                        RichText::new(
                            "这是未连接引擎时的样式示意；启动引擎后此处变为可点击的实时状态。",
                        )
                        .color(AMBER)
                        .size(10.0),
                    );
                }
                let _ = (bg, text);
            });
        action
    }

    fn appearance_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "外观与交互",
            "候选窗与状态菜单使用同一套配色。设置会保存到当前用户的 Imee 配置中。",
        );
        let mut changed = false;
        Self::card(ui, |ui| {
            ui.label(RichText::new("候选窗配色").color(INK).size(15.0).strong());
            ui.add_space(10.0);
            ui.columns(3, |cols| {
                let choices = [
                    (
                        "ink",
                        "宣纸 · Ink",
                        "暖白纸感，朱砂强调",
                        Color32::from_rgb(250, 247, 241),
                        ACCENT,
                        Color32::from_rgb(45, 38, 33),
                    ),
                    (
                        "midnight",
                        "午夜 · Midnight",
                        "深色界面，琥珀高亮",
                        Color32::from_rgb(24, 27, 35),
                        Color32::from_rgb(242, 181, 92),
                        Color32::from_rgb(245, 242, 233),
                    ),
                    (
                        "jade",
                        "青瓷 · Jade",
                        "浅青底色，松石绿强调",
                        Color32::from_rgb(243, 249, 246),
                        Color32::from_rgb(24, 128, 99),
                        Color32::from_rgb(24, 50, 43),
                    ),
                ];
                for (i, (key, title, sub, bg, accent, text)) in choices.iter().enumerate() {
                    let selected = self.settings.palette == *key;
                    let col_width = cols[i].available_width() - 26.0;
                    let resp = Frame::NONE
                        .fill(CARD)
                        .stroke(Stroke::new(
                            if selected { 2.0_f32 } else { 1.0_f32 },
                            if selected { *accent } else { LINE },
                        ))
                        .inner_margin(Margin::same(13))
                        .show(&mut cols[i], |ui| {
                            ui.set_width(col_width);
                            ui.horizontal(|ui| {
                                Frame::NONE.fill(*bg).inner_margin(Margin::same(7)).show(
                                    ui,
                                    |ui| {
                                        ui.label(
                                            RichText::new("1. 万象")
                                                .color(*text)
                                                .size(14.0)
                                                .strong(),
                                        );
                                    },
                                );
                                ui.label(
                                    RichText::new(if selected { "● 已选择" } else { "" })
                                        .color(*accent)
                                        .size(12.0),
                                );
                            });
                            ui.add_space(7.0);
                            ui.label(RichText::new(*title).color(INK).size(13.5).strong());
                            ui.label(RichText::new(*sub).color(MUTED).size(11.0));
                        })
                        .response;
                    if resp.interact(egui::Sense::click()).clicked() {
                        self.settings.palette = key.to_string();
                        changed = true;
                    }
                }
            });
            ui.add_space(18.0);
            ui.label(
                RichText::new("候选窗大小（所有窗口统一）")
                    .color(INK)
                    .size(14.0)
                    .strong(),
            );
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.candidate_scale, 0.8..=1.4)
                        .step_by(0.05)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                )
                .changed()
            {
                changed = true;
            }
            ui.label(
                RichText::new("100% 为统一的紧凑物理像素基准（正文 22px、注释 12.5px）；这里只使用你的全局缩放，不再因某个窗口是 150% DPI 而隐性放大。调整保存后，正在显示的独立候选窗会立即按相同比例重排，其余已迁移窗口共享同一设置。")
                    .color(MUTED)
                    .size(11.0),
            );
            ui.add_space(6.0);
            ui.checkbox(
                &mut self.settings.show_comments,
                RichText::new("在候选中显示万象注释（读音、辅助码等由方案返回的 comment）")
                    .color(INK)
                    .size(13.0),
            );
            if ui.input(|i| i.pointer.any_click()) {
                changed = true;
            }
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(RichText::new("候选窗字体").color(INK).size(14.0).strong());
            ui.label(
                RichText::new("从系统已安装字体选择，或导入第三方字体。导入会把字体文件复制到 Imee 安装目录的 fonts\\，原文件不变；不会安装到系统字体目录。设置即时持久化，当前可见候选窗立即由独立宿主重绘。")
                    .color(MUTED)
                    .size(11.0),
            );
            ui.add_space(5.0);
            let current_face = self
                .settings
                .candidate_font
                .clone()
                .unwrap_or_else(|| "Microsoft YaHei UI（默认）".into());
            let choices = self.font_choices.clone();
            let mut picked: Option<Option<(String, Option<String>)>> = None;
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("candidate_font_picker")
                    .selected_text(current_face)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                self.settings.candidate_font.is_none(),
                                "Microsoft YaHei UI（默认）",
                            )
                            .clicked()
                        {
                            picked = Some(None);
                        }
                        let needle = self.font_filter.to_lowercase();
                        for family in &choices {
                            if !needle.is_empty() && !family.to_lowercase().contains(&needle) {
                                continue;
                            }
                            let selected = self.settings.candidate_font.as_deref()
                                == Some(family.as_str())
                                && self.settings.candidate_font_path.is_none();
                            if ui.selectable_label(selected, family).clicked() {
                                picked = Some(Some((family.clone(), None)));
                            }
                        }
                    });
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.font_filter)
                            .hint_text("查找系统字体…")
                            .desired_width(150.0),
                    )
                    .changed()
                {}
                if ui
                    .add(
                        egui::Button::new(RichText::new("从字体文件导入…").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("选择要复制到 Imee 的字体文件")
                        .add_filter("OpenType / TrueType 字体", &["ttf", "otf", "ttc", "otc"])
                        .pick_file()
                    {
                        let install_dir = std::env::current_exe()
                            .ok()
                            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                            .unwrap_or_else(|| self.paths.home.clone());
                        match imee_fonts::import_private_font(&path, &install_dir) {
                            Ok((dest, family)) => {
                                if !self.font_choices.iter().any(|f| f == &family) {
                                    self.font_choices.push(family.clone());
                                }
                                self.toast = Some((
                                    format!(
                                        "已复制字体「{family}」到 {}；当前可见候选窗会立即重绘。",
                                        dest.display()
                                    ),
                                    true,
                                ));
                                picked = Some(Some((family, Some(dest.display().to_string()))));
                            }
                            Err(e) => self.toast = Some((format!("导入字体失败：{e}"), false)),
                        }
                    }
                }
            });
            if let Some(choice) = picked {
                match choice {
                    None => {
                        self.settings.candidate_font = None;
                        self.settings.candidate_font_path = None;
                    }
                    Some((family, path)) => {
                        self.settings.candidate_font = Some(family);
                        self.settings.candidate_font_path = path;
                    }
                }
                changed = true;
            }
            if let (Some(family), Some(path)) = (
                &self.settings.candidate_font,
                &self.settings.candidate_font_path,
            ) {
                ui.label(
                    RichText::new(format!("当前第三方字体：{family}  ·  {path}"))
                        .color(ACCENT)
                        .size(11.0),
                );
            }
            ui.add_space(10.0);
            ui.label(RichText::new("菜单快捷键").color(INK).size(13.5).strong());
            ui.horizontal(|ui| {
                Frame::NONE
                    .fill(BG)
                    .inner_margin(Margin::symmetric(9, 5))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Control+grave")
                                .color(ACCENT)
                                .size(12.0)
                                .monospace()
                                .strong(),
                        );
                    });
                ui.label(
                    RichText::new("即 Ctrl + `；也可随时右键候选窗打开菜单。")
                        .color(MUTED)
                        .size(11.5),
                );
            });
        });
        if changed {
            if self.paths.save_settings(&self.settings).is_ok() {
                // Renderers reload the atomic file themselves. This message is
                // only a wake-up, so even an old shim need not understand any
                // newly added appearance fields for an idle popup to repaint.
                broadcast_settings_changed();
            }
        }
        ui.add_space(14.0);
        Self::card(ui, |ui| {
            ui.label(RichText::new("输入体验预览").color(INK).size(14.5).strong());
            ui.add_space(8.0);
            let (bg, accent, text, highlight) = match self.settings.palette.as_str() {
                "midnight" => (
                    Color32::from_rgb(24, 27, 35),
                    Color32::from_rgb(242, 181, 92),
                    Color32::from_rgb(245, 242, 233),
                    Color32::from_rgb(46, 54, 72),
                ),
                "jade" => (
                    Color32::from_rgb(243, 249, 246),
                    Color32::from_rgb(24, 128, 99),
                    Color32::from_rgb(24, 50, 43),
                    Color32::from_rgb(212, 235, 223),
                ),
                _ => (
                    Color32::from_rgb(250, 247, 241),
                    ACCENT,
                    Color32::from_rgb(45, 38, 33),
                    Color32::from_rgb(235, 225, 210),
                ),
            };
            let scale = self.settings.candidate_scale.max(0.8);
            Frame::NONE
                .fill(bg)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("wan xiang")
                                .color(text)
                                .size(15.0 * scale)
                                .font(FontId::new(15.0 * scale, preview_font_family()))
                                .strong(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            Frame::NONE
                                .fill(highlight)
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("万象拼音PRO · 中文")
                                            .color(accent)
                                            .size(10.5 * scale)
                                            .font(FontId::new(10.5 * scale, preview_font_family()))
                                            .strong(),
                                    );
                                });
                        });
                    });
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        for (i, (word, comment)) in [
                            ("万象", "wan xiang"),
                            ("万象更新", "更新"),
                            ("输入法", "ru fu fa"),
                            ("词库", "ci ku"),
                        ]
                        .iter()
                        .enumerate()
                        {
                            Frame::NONE
                                .fill(if i == 0 {
                                    highlight
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .inner_margin(Margin::symmetric(11, 6))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("{}.", i + 1))
                                                    .color(accent)
                                                    .size(11.0 * scale)
                                                    .strong(),
                                            );
                                            ui.label(
                                                RichText::new(*word)
                                                    .color(text)
                                                    .size(20.0 * scale)
                                                    .font(FontId::new(
                                                        20.0 * scale,
                                                        preview_font_family(),
                                                    ))
                                                    .strong(),
                                            );
                                        });
                                        if self.settings.show_comments {
                                            ui.label(
                                                RichText::new(*comment)
                                                    .color(if i == 0 {
                                                        accent
                                                    } else {
                                                        Color32::from_rgb(143, 134, 121)
                                                    })
                                                    .size(10.5 * scale)
                                                    .font(FontId::new(
                                                        10.5 * scale,
                                                        preview_font_family(),
                                                    )),
                                            );
                                        }
                                    });
                                });
                        }
                    });
                });
            ui.add_space(7.0);
            ui.label(
                RichText::new(&self.preview_font_info)
                    .color(if self.preview_font_ok { GREEN } else { AMBER })
                    .size(11.5),
            );
            ui.label(RichText::new("提示：候选预览直接加载上方选择的真实字体文件；界面导航仍使用清晰的固定 UI 字体。配色、大小、注释与字体保存在统一设置中，独立宿主自行读取并在保存后重绘可见候选窗。仍加载旧内嵌渲染器的程序需正常重启一次完成迁移。").color(MUTED).size(11.5));
        });
    }

    fn general_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "通用设置",
            "跨模块行为集中管理：每个设置项都有稳定标识、默认值与明确的生效方式。",
        );
        let mut changed = false;
        let mut wake_voice = false;
        let mut wake_ai = false;
        Self::card(ui, |ui| {
            ui.label(RichText::new("输入行为").color(INK).size(15.0).strong());
            ui.add_space(4.0);
            changed |= ui
                .checkbox(
                    &mut self.settings.general.capslock_switches_ime,
                    RichText::new("使用 CapsLock 切换中英文")
                        .color(INK)
                        .size(14.0),
                )
                .changed();
            ui.label(
                RichText::new("开启（推荐）：每次按 CapsLock 在中文和英文直输间切换，对应 Rime 的 good_old_caps_lock: false。关闭：CapsLock 只控制大写，Shift 负责中英文切换。修改后由 Imee 自己生成托管补丁并重新部署，已打开的应用由引擎热加载，无需重装或重开应用。")
                    .color(MUTED)
                    .size(11.5),
            );
            ui.add_space(5.0);
            ui.label(
                RichText::new(format!(
                    "当前托管补丁：ascii_composer/good_old_caps_lock = {}",
                    !self.settings.general.capslock_switches_ime
                ))
                .color(ACCENT)
                .size(11.5)
                .monospace(),
            );
        });
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            ui.label(
                RichText::new("后台助手与快捷键总览")
                    .color(INK)
                    .size(15.0)
                    .strong(),
            );
            ui.label(RichText::new(format!(
                "语音听写：{}  ·  直接提交最终转写\n统一 AI 面板：{}  ·  文字和语音均可作为输入\n中英翻译：{}  ·  明确动作入口",
                self.settings.voice.hotkey, self.settings.ai.hotkey, self.settings.ai.translate_hotkey
            )).color(INK).size(12.5));
            ui.label(
                RichText::new(
                    "各快捷键在所属的语音输入／AI 输入页修改；本页只做统一总览，避免重复保存。",
                )
                .color(MUTED)
                .size(11.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("唤醒/预热语音服务").clicked() {
                    wake_voice = true;
                }
                if ui.button("启动/显示 AI 面板").clicked() {
                    wake_ai = true;
                }
            });
        });
        if changed {
            let _ = self.paths.save_settings(&self.settings);
            broadcast_settings_changed();
            self.start_deploy();
        }
        if wake_voice {
            self.start_voice_resident_service();
        }
        if wake_ai {
            self.launch_ai_panel();
        }
        if let Some((msg, ok)) = &self.ai_status {
            ui.add_space(10.0);
            Self::banner(ui, msg, *ok, false);
        }
        if self.task_rx.is_some() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(&self.task_label).color(ACCENT).size(12.0));
            });
        }
    }

    fn launch_ai_panel(&mut self) {
        unsafe {
            if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
                None,
                windows::core::w!("Imee AI"),
            ) {
                if !hwnd.0.is_null() {
                    let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                        hwnd,
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
                    self.ai_status = Some(("已显示常驻 AI 面板。".into(), true));
                    return;
                }
            }
        }
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("imee-ai-host.exe")));
        let Some(exe) = exe.filter(|p| p.is_file()) else {
            self.ai_status = Some((
                "找不到 imee-ai-host.exe；请使用完整 0.6.0 安装包。".into(),
                false,
            ));
            return;
        };
        match std::process::Command::new(&exe)
            .arg("--show")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
        {
            Ok(child) => {
                self.ai_status = Some((
                    format!(
                        "已启动 AI 面板（pid {}）。按 Esc 隐藏，{} 可再次呼出。",
                        child.id(),
                        self.settings.ai.hotkey
                    ),
                    true,
                ));
            }
            Err(e) => self.ai_status = Some((format!("无法启动 AI 面板：{e}"), false)),
        }
    }

    fn ai_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "AI 写作助手",
            "统一 AI 面板 · 供应商中立 · 默认本地 LM Studio，也可明确配置 DeepSeek 等官方 API。AI 与本地语音识别彼此独立。",
        );
        let mut changed = false;
        let mut save_key = false;
        let mut delete_key = false;
        let mut launch = false;
        let mut wake_service = false;
        Self::card(ui, |ui| {
            changed |= ui
                .checkbox(
                    &mut self.settings.ai.enabled,
                    RichText::new("启用 AI 写作助手（独立于语音输入）")
                        .color(INK)
                        .size(14.0),
                )
                .changed();
            ui.label(RichText::new("按 AI 主快捷键打开一个可聚焦的文字面板：可以直接打字、粘贴原文或让语音填入指令；也可以点明确动作。结果先流式预览，确认后才走稳定提交协议。没有配置或关闭 AI 不影响 Rime 正常打字和本地听写。").color(MUTED).size(11.5));
            changed |= ui
                .checkbox(
                    &mut self.settings.ai.capture_clipboard_fallback,
                    RichText::new("兼容捕获：只读 UI Automation 读不到选区时，允许临时模拟 Ctrl+C 并恢复纯文本剪贴板")
                        .color(INK)
                        .size(13.5),
                )
                .changed();
            ui.label(RichText::new("默认关闭。启用后仅对非受保护的普通选区生效；若原剪贴板含图片、文件或富文本格式则拒绝覆盖，遇到密码/受保护控件始终不读取。捕获的过程与结果会写入 ai-host 诊断状态，不记录正文。").color(MUTED).size(11.0));
            ui.add_space(8.0);
            for (which, title, value) in [
                (
                    1u8,
                    "AI 主快捷键（打开统一面板）",
                    self.settings.ai.hotkey.clone(),
                ),
                (
                    2u8,
                    "明确翻译快捷键（中英互译）",
                    self.settings.ai.translate_hotkey.clone(),
                ),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).color(INK).size(13.5).strong());
                    let label = if self.recording_ai_hotkey == which {
                        "请按 Ctrl / Alt / Shift + 键…（Esc 放弃）"
                    } else {
                        value.as_str()
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(label).color(ACCENT).strong())
                                .fill(ACCENT_SOFT)
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        self.recording_ai_hotkey = which;
                    }
                    if self.recording_ai_hotkey == which {
                        for event in ui.ctx().input(|i| i.events.clone()) {
                            if let egui::Event::Key {
                                key,
                                pressed: true,
                                repeat: false,
                                modifiers,
                                ..
                            } = event
                            {
                                if key == egui::Key::Escape {
                                    self.recording_ai_hotkey = 0;
                                    break;
                                }
                                if let Some(label) = hotkey_label(key, &modifiers) {
                                    if which == 1 {
                                        self.settings.ai.hotkey = label;
                                    } else {
                                        self.settings.ai.translate_hotkey = label;
                                    }
                                    self.recording_ai_hotkey = 0;
                                    changed = true;
                                    break;
                                }
                            }
                        }
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("启动/显示 AI 面板").clicked() {
                    launch = true;
                }
                if ui.button("唤醒后台语音服务").clicked() {
                    wake_service = true;
                }
            });
        });
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            ui.label(
                RichText::new("模型供应商与路由")
                    .color(INK)
                    .size(15.0)
                    .strong(),
            );
            ui.label(RichText::new("默认本地 LM Studio（OpenAI 兼容本机接口）；只有你在这里选择远程官方 API 并配置凭据后，AI 结果请求才会发送到该远程地址。远程失败不会偷偷回退到另一个厂商。").color(MUTED).size(11.5));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("当前供应商").color(INK).size(13.0));
                egui::ComboBox::from_id_salt("imee_ai_provider")
                    .selected_text(if self.settings.ai.provider == "lmstudio" {
                        "LM Studio 本地（OpenAI 兼容 API）"
                    } else {
                        "OpenAI 兼容远程官方 API"
                    })
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(
                                &mut self.settings.ai.provider,
                                "lmstudio".into(),
                                "LM Studio 本地（OpenAI 兼容 API）",
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut self.settings.ai.provider,
                                "openai".into(),
                                "OpenAI 兼容远程官方 API（如 DeepSeek）",
                            )
                            .changed();
                    });
            });
            if self.settings.ai.provider == "lmstudio" {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("LM Studio API 地址").color(INK));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.ai.local_url)
                                .desired_width(360.0),
                        )
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("本地模型 ID").color(INK));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.ai.local_model)
                                .desired_width(360.0)
                                .hint_text(
                                    "例如 google/gemma-4-e4b；填写 LM Studio 已加载/可用的模型 ID",
                                ),
                        )
                        .changed();
                });
                ui.label(RichText::new("默认 http://127.0.0.1:11434/v1（本机已确认可用的 LM Studio OpenAI 兼容服务），模型 ID 可在 LM Studio 的 Developer / Local Server 页面查看。Imee 只通过本机 HTTP 发送本次明确请求；LM Studio 不参与语音识别。").color(MUTED).size(11.0));
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("API Base URL").color(INK));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.ai.remote_url)
                                .desired_width(390.0),
                        )
                        .changed();
                });
                ui.label(RichText::new("DeepSeek 官方默认 https://api.deepseek.com（OpenAI 兼容 /chat/completions）。也可填写其他兼容官方服务地址。").color(MUTED).size(11.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("远程模型 ID").color(INK));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.ai.remote_model)
                                .desired_width(390.0)
                                .hint_text("例如 deepseek-chat"),
                        )
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("API Key").color(INK));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ai_api_key_input)
                            .password(true)
                            .desired_width(300.0)
                            .hint_text(if self.ai_api_key_saved {
                                "已通过 Windows DPAPI 加密保存；留空保持不变"
                            } else {
                                "粘贴官方 API Key；不会写入 settings.json"
                            }),
                    );
                    if ui.button("加密保存 Key").clicked() {
                        save_key = true;
                    }
                    if self.ai_api_key_saved && ui.button("删除已保存 Key").clicked() {
                        delete_key = true;
                    }
                });
                ui.label(RichText::new(if self.ai_api_key_saved { "凭据状态：已加密保存（仅当前 Windows 用户可解密，不写日志、不显示明文）。" } else { "凭据状态：未保存。远程请求会在 AI 面板显示认证错误，不会自动改用其他供应商。" }).color(if self.ai_api_key_saved { GREEN } else { AMBER }).size(11.5));
            }
            ui.add_space(6.0);
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.ai.temperature, 0.0..=1.2)
                        .text("生成温度（越低越稳定）"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.ai.max_tokens, 256..=8192)
                        .step_by(256.0)
                        .text("最大输出 Token"),
                )
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            ui.label(
                RichText::new("统一入口与明确动作")
                    .color(INK)
                    .size(15.0)
                    .strong(),
            );
            ui.label(RichText::new(format!("一个 AI 主入口 + 可选明确动作键：\n• {} 打开统一面板，可直接打字、粘贴、语音或选择动作。\n• {} 明确进入中英翻译：选中中文默认译为英文，选中英文默认译为中文；未选中时在面板输入原文。\n• 润色、精简、更正式、生成回复、解释／问答、整理结构、续写均在面板内一键选择，无需写提示词。\n• 改写类动作预览后替换原文；生成回复只插入草稿、绝不自动发送；解释默认作为信息卡复制，不改原文。", self.settings.ai.hotkey, self.settings.ai.translate_hotkey)).color(INK).size(12.0));
            ui.label(RichText::new("AI 与语音输出统一经目标寻址的稳定提交协议：原生 TSF 文档或 Imee 应用内输入框确认写入后才报告成功；没有原生接收器的目标只尝试明确标注的兼容键入，不声称已确认写入。模型适配器不能直接操作 TSF、窗口或剪贴板提交。").color(MUTED).size(11.0));
            if let Some((msg, ok)) = &self.ai_status {
                ui.add_space(6.0);
                Self::banner(ui, msg, *ok, false);
            }
        });
        if save_key {
            let key = self.ai_api_key_input.trim().to_string();
            if key.is_empty() {
                self.ai_status = Some(("请输入 API Key；如需保留现有凭据请留空。".into(), false));
            } else {
                match imee_core::ai::save_ai_api_key(&self.paths, &key) {
                    Ok(()) => {
                        self.ai_api_key_input.clear();
                        self.ai_api_key_saved = true;
                        self.ai_status =
                            Some(("API Key 已通过 Windows DPAPI 加密保存。".into(), true));
                    }
                    Err(e) => self.ai_status = Some((format!("保存凭据失败：{e}"), false)),
                }
            }
        }
        if delete_key {
            match imee_core::ai::save_ai_api_key(&self.paths, "") {
                Ok(()) => {
                    self.ai_api_key_input.clear();
                    self.ai_api_key_saved = false;
                    self.ai_status = Some(("已删除保存的 API Key。".into(), true));
                }
                Err(e) => self.ai_status = Some((format!("删除凭据失败：{e}"), false)),
            }
        }
        if changed && self.paths.save_settings(&self.settings).is_ok() {
            broadcast_settings_changed();
        }
        if launch {
            self.launch_ai_panel();
        }
        if wake_service {
            self.start_voice_resident_service();
        }
    }

    fn voice_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "本地离线语音输入",
            "常驻 Rust worker · X-ASR 流式 Zipformer（推荐）与 SenseVoice 双引擎 · 本地离线识别。",
        );
        let busy = self.task_rx.is_some();
        let mut changed = false;
        let mut install_clicked = false;
        let mut test_clicked = false;
        let mut service_clicked = false;
        Self::card(ui, |ui| {
            if ui
                .checkbox(
                    &mut self.settings.voice.enabled,
                    RichText::new("启用 Imee 候选菜单中的本地离线语音输入")
                        .color(INK)
                        .size(13.5),
                )
                .changed()
            {
                changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("全局语音快捷键")
                        .color(INK)
                        .size(13.5)
                        .strong(),
                );
                let label = if self.recording_hotkey {
                    "请按下 Ctrl / Alt / Shift + 键…（Esc 放弃）"
                } else {
                    self.settings.voice.hotkey.as_str()
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).color(ACCENT).strong())
                            .fill(ACCENT_SOFT)
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    self.recording_hotkey = true;
                }
                if self.recording_hotkey {
                    let events = ui.ctx().input(|i| i.events.clone());
                    for event in events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } = event
                        {
                            if key == egui::Key::Escape {
                                self.recording_hotkey = false;
                                break;
                            }
                            if let Some(label) = hotkey_label(key, &modifiers) {
                                self.settings.voice.hotkey = label;
                                self.recording_hotkey = false;
                                changed = true;
                                break;
                            }
                        }
                    }
                }
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("唤醒/预热后台语音服务").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    service_clicked = true;
                }
            });
            ui.label(
                RichText::new("常驻服务拥有全局热键和底部悬浮麦克风窗：按快捷键开始，直接说话即可流式显示草稿。默认采用软／硬两级停顿：短暂换气只显示“即将提交”，继续说话会接着识别；持续静音达到硬阈值才最终提交。再按一次热键可立即提交，Esc 或悬浮窗 × 取消。语音完全本地离线，不调用云端或 Ollama。")
                    .color(MUTED)
                    .size(11.5),
            );
            ui.add_space(12.0);
            ui.label(RichText::new("语音识别引擎").color(INK).size(14.0).strong());
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("imee_voice_engine")
                    .selected_text(match self.settings.voice.engine.as_str() {
                        "streaming" => "X-ASR 流式 Zipformer INT8（推荐）",
                        "sensevoice" => "SenseVoice Small INT8（兼容回退）",
                        _ => "自动（优先流式，已有 SenseVoice 时兼容）",
                    })
                    .width(380.0)
                    .show_ui(ui, |ui| {
                        for (id, label) in [
                            ("auto", "自动（推荐流式；已有 SenseVoice 自动兼容）"),
                            ("streaming", "X-ASR 流式 Zipformer INT8（推荐）"),
                            ("sensevoice", "SenseVoice Small INT8（兼容回退）"),
                        ] {
                            if ui
                                .selectable_label(self.settings.voice.engine == id, label)
                                .clicked()
                                && self.settings.voice.engine != id
                            {
                                self.settings.voice.engine = id.into();
                                self.voice_model_dir_text =
                                    selected_voice_model_dir(&self.paths, &self.settings.voice)
                                        .display()
                                        .to_string();
                                changed = true;
                            }
                        }
                    });
                ui.label(
                    RichText::new(format!(
                        "当前实际使用：{}",
                        if effective_engine(&self.paths, &self.settings.voice) == "streaming" {
                            "X-ASR 流式 Zipformer"
                        } else {
                            "SenseVoice 离线整段"
                        }
                    ))
                    .color(ACCENT)
                    .size(12.0),
                );
            });
            ui.label(RichText::new("本地模型目录").color(INK).size(14.0).strong());
            ui.label(
                RichText::new("流式模型需要 encoder.int8.onnx、decoder.onnx、joiner.int8.onnx 与 tokens.txt；SenseVoice 需要 model.int8.onnx 与 tokens.txt。留空使用 Imee\\models 下的对应默认目录；模型不随安装包分发，仅点击下方按钮后从官方地址按固定大小和 SHA-256 下载。")
                    .color(MUTED)
                    .size(11.0),
            );
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.voice_model_dir_text)
                            .font(FontId::monospace(13.0))
                            .text_color(INK)
                            .desired_width(ui.available_width() - 330.0)
                            .hint_text("留空 = Imee\\models 下的默认目录"),
                    )
                    .changed()
                {
                    let raw = self.voice_model_dir_text.trim().trim_matches('"');
                    let value = (!raw.is_empty()).then(|| PathBuf::from(raw));
                    if effective_engine(&self.paths, &self.settings.voice) == "streaming" {
                        self.settings.voice.streaming_model_dir = value;
                    } else {
                        self.settings.voice.model_dir = value;
                    }
                    changed = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("浏览模型目录…").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    let start = {
                        let raw = self.voice_model_dir_text.trim();
                        let candidate = PathBuf::from(raw);
                        if candidate.is_dir() {
                            candidate
                        } else {
                            self.paths.home.clone()
                        }
                    };
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("选择包含所选语音引擎模型文件的目录")
                        .set_directory(start)
                        .pick_folder()
                    {
                        self.voice_model_dir_text = dir.display().to_string();
                        if effective_engine(&self.paths, &self.settings.voice) == "streaming" {
                            self.settings.voice.streaming_model_dir = Some(dir);
                        } else {
                            self.settings.voice.model_dir = Some(dir);
                        }
                        changed = true;
                    }
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("默认目录").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    if effective_engine(&self.paths, &self.settings.voice) == "streaming" {
                        self.settings.voice.streaming_model_dir = None;
                    } else {
                        self.settings.voice.model_dir = None;
                    }
                    self.voice_model_dir_text =
                        selected_voice_model_dir(&self.paths, &self.settings.voice)
                            .display()
                            .to_string();
                    changed = true;
                }
            });
            ui.add_space(12.0);
            ui.label(
                RichText::new("识别与录音参数")
                    .color(INK)
                    .size(14.0)
                    .strong(),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("语言提示（仅 SenseVoice）")
                        .color(INK)
                        .size(13.0),
                );
                let current = match self.settings.voice.language.as_str() {
                    "zh" => "中文（普通话）",
                    "en" => "英语",
                    "ja" => "日语",
                    "ko" => "韩语",
                    "yue" => "粤语",
                    _ => "自动检测",
                };
                egui::ComboBox::from_id_salt("imee_voice_language")
                    .selected_text(current)
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for (id, label) in [
                            ("auto", "自动检测"),
                            ("zh", "中文（普通话）"),
                            ("en", "英语"),
                            ("ja", "日语"),
                            ("ko", "韩语"),
                            ("yue", "粤语"),
                        ] {
                            if ui
                                .selectable_label(self.settings.voice.language == id, label)
                                .clicked()
                                && self.settings.voice.language != id
                            {
                                self.settings.voice.language = id.into();
                                changed = true;
                            }
                        }
                    });
                if ui
                    .checkbox(
                        &mut self.settings.voice.use_itn,
                        RichText::new("SenseVoice 标点与数字规整（ITN）")
                            .color(INK)
                            .size(12.5),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.voice.num_threads, 1..=16)
                        .text("CPU 推理线程数"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.voice.max_seconds, 4.0..=60.0)
                        .step_by(1.0)
                        .integer()
                        .custom_formatter(|v, _| format!("{:.0} 秒", v))
                        .text("等待开口时间上限（无人声则结束）"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.voice.soft_endpoint_ms, 200..=3000)
                        .step_by(50.0)
                        .custom_formatter(|v, _| format!("{:.0} ms", v))
                        .text("软停顿：进入“即将提交”，继续说话可接着输入"),
                )
                .changed()
            {
                changed = true;
            }
            if self.settings.voice.endpoint_silence_ms <= self.settings.voice.soft_endpoint_ms + 200
            {
                self.settings.voice.endpoint_silence_ms =
                    self.settings.voice.soft_endpoint_ms + 250;
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.voice.endpoint_silence_ms, 500..=5000)
                        .step_by(50.0)
                        .custom_formatter(|v, _| format!("{:.0} ms", v))
                        .text("硬停顿：持续静音多久才自动提交"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.voice.max_utterance_seconds, 20.0..=300.0)
                        .step_by(5.0)
                        .integer()
                        .custom_formatter(|v, _| format!("{:.0} 秒", v))
                        .text("单段最长时长安全上限（建议保持 ≥120 秒）"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.settings.voice.speech_rms, 0.002..=0.08)
                        .logarithmic(true)
                        .step_by(0.001)
                        .custom_formatter(|v, _| format!("{:.3}", v))
                        .text("人声检测能量阈值（越小越灵敏）"),
                )
                .changed()
            {
                changed = true;
            }
            let mut device = self.settings.voice.input_device.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new("麦克风设备名").color(INK).size(13.0));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut device)
                            .desired_width(420.0)
                            .hint_text(
                                "留空 = Windows 默认输入设备；也可填系统声音设置中的设备名称",
                            ),
                    )
                    .changed()
                {
                    self.settings.voice.input_device =
                        (!device.trim().is_empty()).then(|| device.trim().to_string());
                    changed = true;
                }
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(
                            RichText::new(if self.settings.voice.engine != "sensevoice" {
                                "下载并安装推荐的 X-ASR 流式 Zipformer INT8 模型（约 128 MiB）"
                            } else {
                                "下载并安装 SenseVoice Small INT8 模型（约 155 MiB）"
                            })
                            .color(Color32::from_rgb(255, 250, 244))
                            .strong(),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    install_clicked = true;
                }
                if ui
                    .add_enabled(
                        !busy
                            && self.settings.voice.enabled
                            && inspect_model(&self.paths, &self.settings.voice).ready,
                        egui::Button::new(RichText::new("测试麦克风识别（本地）").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    test_clicked = true;
                }
            });
        });
        if changed && self.paths.save_settings(&self.settings).is_ok() {
            broadcast_settings_changed();
        }
        if service_clicked {
            self.start_voice_resident_service();
        }
        ui.add_space(12.0);
        let status = inspect_model(&self.paths, &self.settings.voice);
        Self::card(ui, |ui| {
            ui.label(
                RichText::new("模型状态与链路")
                    .color(INK)
                    .size(14.5)
                    .strong(),
            );
            ui.add_space(5.0);
            Self::banner(ui, &status.message, status.ready, true);
            if status.ready {
                if let (Some(model), Some(tokens)) = (&status.model, &status.tokens) {
                    ui.label(
                        RichText::new(format!(
                            "模型：{}（{:.1} MiB）  ·  词表：{}",
                            model.display(),
                            std::fs::metadata(model)
                                .map(|m| m.len() as f64 / 1048576.0)
                                .unwrap_or_default(),
                            tokens.display()
                        ))
                        .color(MUTED)
                        .size(11.0),
                    );
                }
            }
            if status.engine == "streaming" {
                ui.label(
                    RichText::new("推荐流式引擎：Wanxiang／X-ASR 480 ms streaming Zipformer transducer（zh-en-punct INT8，2026-06-05）。官方归档 133,895,136 字节，固定 SHA-256；解包约 169 MiB。上游 X-ASR 采用 Apache-2.0，归档 README 将文件归属于 Gilgamesh-J/X-ASR；模型不随 Imee 安装包分发，仅在用户点击后从万象官方 CNB Release 下载。").color(MUTED).size(11.0),
                );
                ui.label(
                    RichText::new("流式推理在常驻 Rust imee-voice-worker.exe 的 CPU 线程增量解码：cpal→WASAPI 采集、单声道重采样到 16 kHz，边说边更新悬浮窗草稿。软停顿只提示即将提交，继续说话不会断开；硬停顿或再次按热键才最终提交一次。音频不上传云端。").color(MUTED).size(11.0),
                );
            } else {
                ui.label(
                    RichText::new("兼容引擎：官方 SenseVoice Small INT8（tar.bz2 155.5 MiB，固定 SHA-256；解包 model.int8.onnx 约 228 MiB）。权重许可见官方包内 LICENSE／FunASR 链接；Imee 不内置权重。已有 SenseVoice 模型会继续可用，也可切换到推荐流式引擎下载新模型。").color(MUTED).size(11.0),
                );
                ui.label(
                    RichText::new("离线整段推理：录音时累计重识别作为草稿，最终再解码完整缓冲。默认的软／硬两级停顿与继续说话保护同样适用于此引擎；音频不上传云端。").color(MUTED).size(11.0),
                );
            }
            if busy {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&self.task_label).color(ACCENT).size(12.0));
                });
            }
            if let Some((msg, ok)) = &self.voice_test_result {
                ui.add_space(6.0);
                Self::banner(ui, msg, *ok, false);
            }
        });
        if install_clicked {
            self.start_voice_model_install();
        }
        if test_clicked {
            self.start_voice_microphone_test();
        }
    }

    fn diagnostics_page(&mut self, ui: &mut egui::Ui) {
        self.header(
            ui,
            "运行诊断",
            "检查词库来源、运行时、工作区、引擎和 TSF 注册。所有信息都来自真实文件与进程。",
        );
        let busy = self.task_rx.is_some();
        Self::card(ui, |ui| {
            ui.label(RichText::new("引擎服务").color(INK).size(15.0).strong());
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let start = egui::Button::new(
                    RichText::new("启动引擎").color(Color32::from_rgb(255, 250, 244)),
                )
                .fill(ACCENT)
                .stroke(Stroke::NONE);
                if ui.add_enabled(!busy, start).clicked() {
                    self.start_engine();
                }
                let stop = egui::Button::new(RichText::new("停止引擎").color(INK))
                    .fill(Color32::from_rgb(239, 233, 224))
                    .stroke(Stroke::NONE);
                if ui.add_enabled(!busy && self.ping.is_some(), stop).clicked() {
                    self.stop_engine();
                }
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("刷新状态").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    self.refresh();
                    self.toast = Some(("状态已刷新。".into(), true));
                }
                if busy {
                    ui.spinner();
                    ui.label(RichText::new(&self.task_label).color(MUTED).size(12.0));
                }
            });
            ui.add_space(10.0);
            match &self.ping {
                Some((pid, ready, _)) => Self::banner(
                    ui,
                    &format!(
                        "Rime 引擎在线 · pid {pid} · {}",
                        if *ready {
                            "可接收输入"
                        } else {
                            "尚未就绪"
                        }
                    ),
                    *ready,
                    true,
                ),
                None => Self::banner(
                    ui,
                    "引擎服务未运行。部署成功后会自动启动，也可以点击「启动引擎」。",
                    false,
                    true,
                ),
            }
        });
        ui.add_space(12.0);
        if let Some((msg, ok)) = &self.toast {
            Self::banner(ui, msg, *ok, false);
            ui.add_space(12.0);
        }
        Self::card(ui, |ui| {
            ui.label(RichText::new("配置与运行时").color(INK).size(15.0).strong());
            ui.add_space(8.0);
            for (name, value) in [
                ("配置目录", self.paths.home.display().to_string()),
                ("设置文件", self.paths.settings.display().to_string()),
                (
                    "只读镜像 / 工作区",
                    self.paths.workspace.display().to_string(),
                ),
                ("日志目录", self.paths.logs.display().to_string()),
                ("万象来源", self.path_text.clone()),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).color(MUTED).size(12.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(value).color(INK).size(12.0).monospace(),
                            )
                            .wrap(),
                        );
                    });
                });
                ui.add_space(4.0);
            }
            ui.separator();
            ui.add_space(6.0);
            match &self.runtime {
                Ok(rt) => {
                    ui.label(
                        RichText::new(format!("rime.dll 正常 · {}", rt.dll.display()))
                            .color(GREEN)
                            .size(12.0),
                    );
                    ui.label(
                        RichText::new(format!("共享数据 · {}", rt.shared_data_dir.display()))
                            .color(GREEN)
                            .size(12.0),
                    );
                }
                Err(e) => {
                    ui.label(RichText::new(format!("× {e}")).color(RED).size(12.0));
                }
            }
        });
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            ui.label(RichText::new("最近一次部署").color(INK).size(15.0).strong());
            ui.add_space(8.0);
            match &self.report {
                Some(r) => {
                    Self::banner(
                        ui,
                        &format!(
                            "{} · {} ms · 方案 {}",
                            if r.success {
                                "部署成功"
                            } else {
                                "部署失败"
                            },
                            r.duration_ms,
                            r.enabled_schemas.join(", ")
                        ),
                        r.success,
                        true,
                    );
                    if let Some(p) = &r.probe {
                        ui.label(
                            RichText::new(format!(
                                "试打「{}」→ {} · 选项 {} 组 · Lua {}",
                                p.sample_input,
                                p.candidates.join(" / "),
                                p.option_labels.len(),
                                if p.lua_loaded {
                                    "已加载"
                                } else {
                                    "未确认"
                                }
                            ))
                            .color(MUTED)
                            .size(12.0),
                        );
                    }
                    for w in &r.warnings {
                        ui.label(RichText::new(format!("提示：{w}")).color(AMBER).size(11.5));
                    }
                    for e in &r.errors {
                        ui.label(RichText::new(e).color(RED).size(11.0).monospace());
                    }
                    if !r.log_files.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "Rime 日志：{} 个文件已保存在日志目录。",
                                r.log_files.len()
                            ))
                            .color(MUTED)
                            .size(11.5),
                        );
                    }
                }
                None => {
                    ui.label(RichText::new("还没有部署记录。").color(MUTED).size(12.5));
                }
            }
        });
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            ui.label(
                RichText::new("TSF 输入法组件与文件夹")
                    .color(INK)
                    .size(15.0)
                    .strong(),
            );
            ui.add_space(8.0);
            let status = if self.tsf_registered {
                "HKCU COM 注册存在 · 可用"
            } else {
                "尚未注册 Imee TSF 组件"
            };
            ui.label(
                RichText::new(status)
                    .color(if self.tsf_registered { GREEN } else { AMBER })
                    .size(12.5),
            );
            ui.label(RichText::new("系统托盘/语言栏启用由安装脚本（管理员）完成；本机用户级 COM 注册可通过下方按钮或命令行执行。").color(MUTED).size(11.5));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(RichText::new("注册当前用户 TSF 组件").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    self.register_tsf();
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("打开配置目录").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(&self.paths.home)
                        .spawn();
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("打开日志目录").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(&self.paths.logs)
                        .spawn();
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("打开万象源目录").color(INK))
                            .fill(Color32::from_rgb(239, 233, 224))
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(self.path_text.trim())
                        .spawn();
                }
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if self.sync_preview_font(ctx) {
            // egui binds new font definitions at the beginning of the next
            // pass. Defer this frame rather than laying out with an unbound
            // preview family in the same pass that installed it.
            ctx.request_repaint();
            return;
        }
        self.poll_task(ctx);
        // Pick up external changes (CLI deployment or palette saved on an earlier frame).
        if self.need_inspect && self.task_rx.is_none() {
            self.need_inspect = false;
            self.inspection =
                inspect_source(&PathBuf::from(self.path_text.trim())).map_err(|e| e.to_string());
        }
        self.sidebar(ui);
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(32, 28)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.page {
                            Page::General => self.general_page(ui),
                            Page::Library => self.library_page(ui),
                            Page::Menus => self.menus_page(ui),
                            Page::Appearance => self.appearance_page(ui),
                            Page::Voice => self.voice_page(ui),
                            Page::Ai => self.ai_page(ui),
                            Page::Diagnostics => self.diagnostics_page(ui),
                        }
                        ui.add_space(24.0);
                    });
            });
    }
}

fn ui_font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (key, path) in [
        ("yahei", r"C:\Windows\Fonts\msyh.ttc"),
        ("yahei-bold", r"C:\Windows\Fonts\msyhbd.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                key.to_string(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push(key.to_string());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push(key.to_string());
        }
    }
    fonts
}

fn preview_font_family() -> egui::FontFamily {
    egui::FontFamily::Name(std::sync::Arc::from("imee-preview-user"))
}

/// Install the real user face as an extra egui family for the candidate mockup.
/// If loading failed, the family still exists and transparently falls back to
/// the normal UI fonts, so rendering never requests an unknown family.
fn install_preview_font(ctx: &egui::Context, bytes: Option<Vec<u8>>) {
    let mut fonts = ui_font_definitions();
    let mut chain: Vec<String> = Vec::new();
    if let Some(bytes) = bytes {
        fonts.font_data.insert(
            "imee-preview-user".into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        chain.push("imee-preview-user".into());
    }
    if let Some(fallback) = fonts.families.get(&egui::FontFamily::Proportional) {
        for name in fallback {
            if !chain.contains(name) {
                chain.push(name.clone());
            }
        }
    }
    fonts.families.insert(preview_font_family(), chain);
    ctx.set_fonts(fonts);
}

fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(ui_font_definitions());
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(239, 233, 224);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(230, 220, 205);
    style.visuals.widgets.active.bg_fill = ACCENT_SOFT;
    style.visuals.selection.bg_fill = ACCENT;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.override_text_color = Some(INK);
    ctx.set_global_style(style);
}

fn hotkey_label(key: egui::Key, modifiers: &egui::Modifiers) -> Option<String> {
    use egui::Key;
    let token = match key {
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::Space => "Space",
        _ => return None,
    };
    let mut parts = Vec::new();
    if modifiers.ctrl || modifiers.command {
        parts.push("Ctrl");
    }
    if modifiers.alt {
        parts.push("Alt");
    }
    if modifiers.shift {
        parts.push("Shift");
    }
    if parts.is_empty() && !token.starts_with('F') {
        return None;
    }
    parts.push(token);
    let text = parts.join("+");
    imee_core::voice_service::parse_hotkey(&text).map(|s| s.display())
}

fn fetch_live_menu(paths: &AppPaths) -> Option<MenuModel> {
    let mut endpoint = connect_pipe(&paths.pipe_name(), Duration::ZERO).ok()?;
    let response: Response = endpoint.request(&Request::CreateSession).ok()?;
    if !matches!(response, Response::Session { .. }) {
        return None;
    }
    match endpoint.request::<_, Response>(&Request::GetMenu).ok()? {
        Response::Menu(model) => Some(model),
        _ => None,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([920.0, 620.0])
            .with_title("Imee · 万象输入法"),
        ..Default::default()
    };
    eframe::run_native(
        "Imee · 万象输入法",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
