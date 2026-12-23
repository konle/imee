//! Rune view layer for the Imee settings application.
//!
//! The configuration, deployment, voice and update logic stays in `main.rs`;
//! this module owns only presentation and event wiring. Rune's retained `El`
//! tree and `TextEdit` models replace the former immediate-mode egui view.

use super::*;
use rune::{
    AppSpec, Color, Cx, Drag, El, Family, KeyEvent, Phase, ScrollSpec, TextStyle, Tx, col, el, row,
    text, text_input,
};

fn c(hex: &str) -> Color {
    rune::hex(hex).expect("static GUI color")
}
fn bg() -> Color {
    c("#f7f3ec")
}
fn card() -> Color {
    c("#fffdf9")
}
fn navy() -> Color {
    c("#1d222a")
}
fn navy_soft() -> Color {
    c("#2d343f")
}
fn ink() -> Color {
    c("#2a2521")
}
fn muted() -> Color {
    c("#7a7066")
}
fn accent() -> Color {
    c("#a5522d")
}
fn accent_soft() -> Color {
    c("#f7e8dc")
}
fn green() -> Color {
    c("#1c7e5b")
}
fn green_soft() -> Color {
    c("#e2f3eb")
}
fn amber() -> Color {
    c("#9e6817")
}
fn amber_soft() -> Color {
    c("#fdf2dc")
}
fn red() -> Color {
    c("#b03830")
}
fn red_soft() -> Color {
    c("#fbe8e4")
}
fn line() -> Color {
    c("#e6ddd0")
}
fn white() -> Color {
    c("#fffaf4")
}
fn secondary_bg() -> Color {
    c("#efe8de")
}
fn grey() -> Color {
    c("#97918a")
}

fn label_style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn slider_ratio(value: f32, min: f32, max: f32, logarithmic: bool) -> f32 {
    let value = value.clamp(min, max);
    let ratio = if logarithmic {
        (value / min).ln() / (max / min).ln()
    } else {
        (value - min) / (max - min)
    };
    ratio.clamp(0.0, 1.0)
}

fn slider_value_at(x: f32, width: f32, min: f32, max: f32, logarithmic: bool) -> f32 {
    let t = if width > 0.0 {
        (x / width).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if logarithmic {
        min * (max / min).powf(t)
    } else {
        min + (max - min) * t
    }
}

fn quantize_slider(raw: f32, min: f32, max: f32, step: f32) -> f32 {
    let steps = ((raw.clamp(min, max) - min) / step).round();
    let rounded = ((min + steps * step).clamp(min, max) * 1000.0).round() / 1000.0;
    rounded
}

/// Native Rune draggable slider: pointer track jump/drag, Escape cancels and
/// restores the gesture's starting value, and keyboard/AT use `on_step` /
/// `on_set_value` with real slider semantics. Every change is persisted by the
/// caller's `apply` + broadcast path.
fn slider_control(
    key: &'static str,
    label: &'static str,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    logarithmic: bool,
    display: String,
    apply: fn(&mut App, f32),
) -> El {
    let ratio = slider_ratio(value, min, max, logarithmic);
    let commit = move |s: &mut App, raw: f32| {
        apply(s, quantize_slider(raw, min, max, step));
        s.save_and_broadcast();
    };
    let step_apply = move |s: &mut App, steps: i32, _tx: &mut Tx| {
        commit(s, value + steps as f32 * step);
    };
    let set_apply = move |s: &mut App, raw: f64, _tx: &mut Tx| {
        commit(s, raw as f32);
    };
    let drag_apply = move |s: &mut App, drag: &mut Drag, tx: &mut Tx| match drag.phase {
        Phase::Down => {
            drag.data = value;
            commit(s, slider_value_at(drag.x, drag.w, min, max, logarithmic));
            tx.instant();
        }
        Phase::Move => {
            commit(s, slider_value_at(drag.x, drag.w, min, max, logarithmic));
            tx.instant();
        }
        Phase::Up => {
            if drag.cancelled() {
                apply(s, drag.data);
            } else {
                commit(s, slider_value_at(drag.x, drag.w, min, max, logarithmic));
            }
            s.save_and_broadcast();
            tx.instant();
        }
    };
    let track = row()
        .w_full()
        .h(8.0)
        .gap(0.0)
        .radius(4.0)
        .fill(line())
        .child(
            el().grow(ratio.max(0.001))
                .h(8.0)
                .radius(4.0)
                .fill(accent()),
        )
        .child(
            el().grow((1.0 - ratio).max(0.001))
                .h(8.0)
                .radius(4.0)
                .fill(line()),
        );
    col()
        .key(format!("{key}-field"))
        .w_full()
        .gap(4.0)
        .child(
            text(label.to_string())
                .font(label_style(12.5, 500.0))
                .color(ink()),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(
                    el().key(key)
                        .role("slider")
                        .label(label.to_string())
                        .a11y_value(display.clone())
                        .range_value(value as f64, min as f64, max as f64)
                        .range_step(step as f64)
                        .grow(1.0)
                        .min_w(120.0)
                        .h(28.0)
                        .px(2.0)
                        .py(10.0)
                        .on_drag(drag_apply)
                        .on_step(step_apply)
                        .on_set_value(set_apply)
                        .child(track),
                )
                .child(
                    text(display)
                        .key(format!("{key}-value"))
                        .font(label_style(12.5, 650.0))
                        .color(accent())
                        .w(92.0),
                ),
        )
}

fn set_candidate_scale(s: &mut App, value: f32) {
    s.settings.candidate_scale = value;
}
fn set_voice_threads(s: &mut App, value: f32) {
    s.settings.voice.num_threads = (value.round() as i32).clamp(1, 16);
}
fn set_voice_max_seconds(s: &mut App, value: f32) {
    s.settings.voice.max_seconds = value;
}
fn set_voice_soft_endpoint(s: &mut App, value: f32) {
    let soft = value.round() as u32;
    s.settings.voice.soft_endpoint_ms = soft;
    // Keep at least 250 ms between "about to submit" and hard commit.
    if s.settings.voice.endpoint_silence_ms <= soft.saturating_add(200) {
        s.settings.voice.endpoint_silence_ms = soft + 250;
    }
}
fn set_voice_endpoint(s: &mut App, value: f32) {
    s.settings.voice.endpoint_silence_ms = value.round() as u32;
}
fn set_voice_max_utterance(s: &mut App, value: f32) {
    s.settings.voice.max_utterance_seconds = value;
}
fn set_voice_speech_rms(s: &mut App, value: f32) {
    s.settings.voice.speech_rms = value;
}
fn set_ai_temperature(s: &mut App, value: f32) {
    s.settings.ai.temperature = value;
}
fn set_ai_max_tokens(s: &mut App, value: f32) {
    s.settings.ai.max_tokens = (value.round() as u32).clamp(256, 8192);
}

impl App {
    /// Copy Rune's edited text models into the String fields consumed by the
    /// retained configuration code. Called from every editor's input handler.
    pub(super) fn sync_backing_from_edits(&mut self) {
        self.path_text = self.path_edit.text.clone();
        self.font_filter = self.font_filter_edit.text.clone();
        self.github_token_input = self.github_token_edit.text.clone();
        self.voice_model_dir_text = self.voice_model_dir_edit.text.clone();
        self.ai_api_key_input = self.ai_api_key_edit.text.clone();
        self.settings.ai.local_url = self.ai_local_url_edit.text.clone();
        self.settings.ai.local_model = self.ai_local_model_edit.text.clone();
        self.settings.ai.remote_url = self.ai_remote_url_edit.text.clone();
        self.settings.ai.remote_model = self.ai_remote_model_edit.text.clone();
        let input_device = self.voice_input_device_edit.text.trim();
        self.settings.voice.input_device =
            (!input_device.is_empty()).then(|| input_device.to_string());
    }

    /// Background tasks and file pickers update the original String fields.
    /// Refresh a Rune editor only when its backing value changed externally.
    pub(super) fn sync_shadows_after_tasks(&mut self) {
        fn sync(edit: &mut TextEdit, value: &str) {
            if edit.text != value {
                edit.replace_text(value.to_owned());
            }
        }
        sync(&mut self.path_edit, &self.path_text);
        sync(&mut self.font_filter_edit, &self.font_filter);
        sync(&mut self.github_token_edit, &self.github_token_input);
        sync(&mut self.voice_model_dir_edit, &self.voice_model_dir_text);
        sync(&mut self.ai_api_key_edit, &self.ai_api_key_input);
        sync(&mut self.ai_local_url_edit, &self.settings.ai.local_url);
        sync(&mut self.ai_local_model_edit, &self.settings.ai.local_model);
        sync(&mut self.ai_remote_url_edit, &self.settings.ai.remote_url);
        sync(
            &mut self.ai_remote_model_edit,
            &self.settings.ai.remote_model,
        );
        let input_device = self.settings.voice.input_device.clone().unwrap_or_default();
        sync(&mut self.voice_input_device_edit, &input_device);
    }

    pub(super) fn save_and_broadcast(&mut self) {
        if self.paths.save_settings(&self.settings).is_ok() {
            broadcast_settings_changed();
        }
    }

    pub(super) fn save_broadcast_and_deploy(&mut self) {
        self.save_and_broadcast();
        self.start_deploy();
    }

    fn inspect_current_path(&mut self) {
        self.path_text = self.path_edit.text.clone();
        self.inspection = inspect_source(&PathBuf::from(self.path_text.trim().trim_matches('"')))
            .map_err(|e| e.to_string());
    }

    pub(super) fn launch_ai_panel(&mut self) {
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
            self.ai_status = Some(("找不到 imee-ai-host.exe；请使用完整安装包。".into(), false));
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
}

/// Load the actual selected face for the candidate preview. System faces are
/// resolved to a real font file for the status line and requested by family
/// name from Rune's system-font collection. Private imported faces are read
/// from disk and registered at runtime with `Tx::add_font`; navigation and
/// controls keep the normal UI font because only preview text uses this family.
fn sync_preview_font(s: &mut App, tx: &mut Tx) -> bool {
    let selected = s
        .settings
        .candidate_font
        .clone()
        .filter(|name| !name.trim().is_empty());
    let private = s
        .settings
        .candidate_font_path
        .clone()
        .filter(|path| !path.trim().is_empty());
    let family = selected
        .clone()
        .unwrap_or_else(|| "Microsoft YaHei UI".into());
    let key = match &private {
        Some(path) => format!("private:{path}"),
        None => format!("system:{family}"),
    };
    if s.preview_font_key.as_deref() == Some(key.as_str()) {
        return false;
    }
    s.preview_font_key = Some(key);
    if let Some(path) = private {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let names = tx.add_font(bytes);
                let registered = names
                    .iter()
                    .find(|name| name.as_str() == family.as_str())
                    .or_else(|| names.first())
                    .cloned();
                if let Some(registered) = registered {
                    s.preview_font_family = Some(registered.clone());
                    s.preview_font_ok = true;
                    s.preview_font_info = format!("预览字体：{registered} · {path}");
                } else {
                    s.preview_font_family = None;
                    s.preview_font_ok = false;
                    s.preview_font_info = format!(
                        "预览字体：{family} 暂不可用（字体文件中没有可用的字体族），候选文字已回退到界面字体。"
                    );
                }
            }
            Err(error) => {
                s.preview_font_family = None;
                s.preview_font_ok = false;
                s.preview_font_info = format!(
                    "预览字体：{family} 暂不可用（无法读取私有字体 {path}：{error}），候选文字已回退到界面字体。"
                );
            }
        }
    } else {
        match imee_fonts::resolve_system_font_file(&family) {
            Some(path) => {
                s.preview_font_family = Some(family.clone());
                s.preview_font_ok = true;
                s.preview_font_info = format!("预览字体：{family} · {}", path.display());
            }
            None => {
                let reason = "系统字体注册表里没有对应的普通字重文件";
                s.preview_font_family = None;
                s.preview_font_ok = false;
                s.preview_font_info =
                    format!("预览字体：{family} 暂不可用（{reason}），候选文字已回退到界面字体。");
            }
        }
    }
    true
}

fn rune_poll(s: &mut App, _now: f64, tx: &mut Tx) -> bool {
    let mut dirty = sync_preview_font(s, tx);
    let was_busy = s.task_rx.is_some();
    s.poll_task();
    s.sync_shadows_after_tasks();
    let busy = s.task_rx.is_some();
    dirty |= was_busy && !busy;
    if s.need_inspect && !busy {
        s.need_inspect = false;
        s.path_text = s.path_edit.text.clone();
        s.inspection = inspect_source(&PathBuf::from(s.path_text.trim().trim_matches('"')))
            .map_err(|e| e.to_string());
        dirty = true;
    }
    if busy {
        tx.wake_after(Duration::from_millis(120));
    }
    dirty
}

/// Translate a Rune key-down into the egui recorder's restricted shortcut
/// grammar: A-Z, 0-9, F1-F12 and Space; non-function keys need a modifier.
fn rune_hotkey_label(ev: &KeyEvent) -> Option<String> {
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    let (token, function_key) = match &ev.key {
        rune::Key::Command(ch) if ch.is_ascii_alphanumeric() => {
            (ch.to_ascii_uppercase().to_string(), false)
        }
        rune::Key::Text(text) => match text.as_str() {
            " " => ("Space".to_string(), false),
            value => {
                let mut chars = value.chars();
                let ch = chars.next()?;
                if chars.next().is_some() || !ch.is_ascii_alphanumeric() {
                    return None;
                }
                (ch.to_ascii_uppercase().to_string(), false)
            }
        },
        rune::Key::Function(number) if (1..=12).contains(number) => (format!("F{number}"), true),
        _ => return None,
    };
    let mut parts: Vec<&str> = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if ev.mods.alt {
        parts.push("Alt");
    }
    if ev.mods.shift {
        parts.push("Shift");
    }
    if parts.is_empty() && !function_key {
        return None;
    }
    parts.push(&token);
    imee_core::voice_service::parse_hotkey(&parts.join("+")).map(|hotkey| hotkey.display())
}

fn on_key_capture(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.recording_hotkey || s.recording_ai_hotkey != 0 {
        if ev.key == rune::Key::Escape {
            s.recording_hotkey = false;
            s.recording_ai_hotkey = 0;
            tx.request_poll();
            return true;
        }
        if s.hotkey_capture_down {
            return true;
        }
        s.hotkey_capture_down = true;
        if let Some(label) = rune_hotkey_label(ev) {
            if s.recording_hotkey {
                s.settings.voice.hotkey = label;
            } else if s.recording_ai_hotkey == 1 {
                s.settings.ai.hotkey = label;
            } else {
                s.settings.ai.translate_hotkey = label;
            }
            s.recording_hotkey = false;
            s.recording_ai_hotkey = 0;
            s.save_and_broadcast();
            tx.request_poll();
        }
        return true;
    }
    false
}

fn on_key_up_capture(s: &mut App, _ev: &KeyEvent, _tx: &mut Tx) -> bool {
    s.hotkey_capture_down = false;
    false
}

fn button(key: impl Into<String>, label: impl Into<String>) -> El {
    let key: String = key.into();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .press_on_return()
        .w_fit()
        .px(13.0)
        .py(7.0)
        .radius(8.0)
        .fill(secondary_bg())
        .hover(line())
        .press(accent_soft())
        .child(
            text(label.into())
                .font(label_style(13.0, 500.0))
                .color(ink()),
        )
}

fn primary(key: impl Into<String>, label: impl Into<String>) -> El {
    let key: String = key.into();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .press_on_return()
        .w_fit()
        .px(14.0)
        .py(8.0)
        .radius(8.0)
        .fill(accent())
        .hover(c("#8f4627"))
        .press(c("#7a3c21"))
        .child(
            text(label.into())
                .font(label_style(13.0, 600.0))
                .color(white()),
        )
}

fn danger(key: impl Into<String>, label: impl Into<String>) -> El {
    let key: String = key.into();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .press_on_return()
        .w_fit()
        .px(13.0)
        .py(7.0)
        .radius(8.0)
        .fill(red_soft())
        .hover(c("#f5d5cf"))
        .press(c("#ecc4bd"))
        .child(
            text(label.into())
                .font(label_style(13.0, 500.0))
                .color(red()),
        )
}

fn choice(key: impl Into<String>, label: impl Into<String>, selected: bool) -> El {
    let key: String = key.into();
    let label = label.into();
    let base = row()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .w_fit()
        .px(12.0)
        .py(6.0)
        .radius(7.0);
    if selected {
        base.fill(accent())
            .hover(c("#8f4627"))
            .press(c("#7a3c21"))
            .child(text(label).font(label_style(12.5, 600.0)).color(white()))
    } else {
        base.fill(c("#efe9e0"))
            .hover(c("#e4d8ca"))
            .press(accent_soft())
            .child(text(label).font(label_style(12.5, 500.0)).color(ink()))
    }
}

fn check(key: impl Into<String>, label: impl Into<String>, checked: bool) -> El {
    let key: String = key.into();
    let label: String = label.into();
    let tick = if checked {
        el().size(19.0, 19.0)
            .radius(5.0)
            .fill(accent())
            .border(1.0, accent())
            .center()
            .child(text("✓").font(label_style(13.0, 700.0)).color(white()))
    } else {
        el().size(19.0, 19.0)
            .radius(5.0)
            .fill(card())
            .border(1.5, c("#bfae9a"))
    };
    row()
        .key(key)
        .role("checkbox")
        .label(label.clone())
        .checked(checked)
        .focusable(true)
        .w_full()
        .gap(10.0)
        .items_center()
        .child(tick)
        .child(
            text(label)
                .font(label_style(14.0, 500.0))
                .color(ink())
                .grow(1.0)
                .shrink()
                .wrap(),
        )
}

fn panel(inner: El) -> El {
    col()
        .w_full()
        .padding(20.0)
        .gap(10.0)
        .radius(12.0)
        .fill(card())
        .border(1.0, line())
        .child(inner)
}

fn section(title: &'static str) -> El {
    text(title).font(label_style(15.0, 650.0)).color(ink())
}

fn hint(value: impl Into<String>) -> El {
    text(value.into())
        .font(label_style(12.0, 400.0))
        .color(muted())
        .w_full()
        .wrap()
}

fn banner(msg: &str, ok: bool, soft: bool) -> El {
    let (background, foreground, border) = if ok {
        if soft {
            (green_soft(), green(), c("#b9decb"))
        } else {
            (c("#d6eee2"), green(), c("#9ed4ba"))
        }
    } else if soft {
        (amber_soft(), amber(), c("#efd5a1"))
    } else {
        (red_soft(), red(), c("#e8b8b0"))
    };
    col()
        .w_full()
        .padding(12.0)
        .radius(8.0)
        .fill(background)
        .border(1.0, border)
        .child(
            text(msg.to_string())
                .font(label_style(12.5, 500.0))
                .color(foreground)
                .w_full()
                .wrap()
                .selectable(true),
        )
}

fn page_header(title: &'static str, subtitle: &'static str, running: bool) -> El {
    let (status, bgc, fg) = if running {
        ("● 引擎在线", green_soft(), green())
    } else {
        ("● 引擎未启动", amber_soft(), amber())
    };
    row()
        .w_full()
        .gap(16.0)
        .items_start()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(5.0)
                .child(text(title).font(label_style(30.0, 700.0)).color(ink()))
                .child(
                    text(subtitle)
                        .font(label_style(14.0, 400.0))
                        .color(muted())
                        .w_full()
                        .wrap(),
                ),
        )
        .child(
            row()
                .w_fit()
                .px(14.0)
                .py(10.0)
                .radius(8.0)
                .fill(bgc)
                .child(text(status).font(label_style(13.0, 550.0)).color(fg)),
        )
}

fn sync_input(s: &mut App, _tx: &mut Tx) {
    s.sync_backing_from_edits();
}

fn nav(page: Page, number: &'static str, label: &'static str, selected: bool) -> El {
    row()
        .key(format!("nav-{number}"))
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .w_full()
        .gap(14.0)
        .items_center()
        .px(16.0)
        .py(12.0)
        .radius(9.0)
        .fill(if selected { navy_soft() } else { navy() })
        .hover(navy_soft())
        .press(c("#3b4452"))
        .child(
            text(number)
                .font(label_style(13.0, 500.0))
                .color(if selected { c("#f0b48a") } else { c("#9aa3ae") }),
        )
        .child(
            text(label)
                .font(label_style(17.0, if selected { 600.0 } else { 450.0 }))
                .color(if selected { white() } else { c("#c8cdd4") }),
        )
        .on_press(move |s: &mut App, _tx: &mut Tx| {
            s.page = page;
            if matches!(page, Page::Menus | Page::Diagnostics) {
                s.refresh_live_menu();
            }
        })
}

fn sidebar(s: &App) -> El {
    let running = s.ping.is_some();
    let mark = row()
        .size(44.0, 44.0)
        .radius(22.0)
        .fill(accent())
        .center()
        .child(text("i").font(label_style(27.0, 600.0)).color(white()));
    let brand = row().w_full().gap(12.0).items_center().child(mark).child(
        col()
            .gap(2.0)
            .child(text("imee").font(label_style(27.0, 550.0)).color(white()))
            .child(
                text("万象输入法 · RIME POWERED")
                    .font(label_style(11.5, 450.0))
                    .color(c("#aeb5bd")),
            ),
    );
    let navs = col()
        .w_full()
        .gap(5.0)
        .child(nav(
            Page::General,
            "01",
            "通用设置",
            s.page == Page::General,
        ))
        .child(nav(
            Page::Library,
            "02",
            "万象词库",
            s.page == Page::Library,
        ))
        .child(nav(Page::Menus, "03", "方案与菜单", s.page == Page::Menus))
        .child(nav(
            Page::Appearance,
            "04",
            "外观与交互",
            s.page == Page::Appearance,
        ))
        .child(nav(Page::Voice, "05", "语音输入", s.page == Page::Voice))
        .child(nav(Page::Ai, "06", "AI 输入", s.page == Page::Ai))
        .child(nav(
            Page::Diagnostics,
            "07",
            "运行诊断",
            s.page == Page::Diagnostics,
        ));
    let footer = col()
        .w_full()
        .gap(5.0)
        .padding(13.0)
        .radius(5.0)
        .fill(navy_soft())
        .child(
            row()
                .gap(9.0)
                .items_center()
                .child(el().size(9.0, 9.0).radius(5.0).fill(if running {
                    c("#64d09f")
                } else {
                    grey()
                }))
                .child(
                    text(if running {
                        "Rime 引擎运行中"
                    } else {
                        "Rime 引擎已停止"
                    })
                    .font(label_style(12.5, 500.0))
                    .color(c("#e6e4de")),
                ),
        )
        .child(
            text(format!("Imee v{} · librime", imee_core::VERSION))
                .font(label_style(10.5, 400.0))
                .color(c("#8d9196")),
        );
    col()
        .key("settings-sidebar")
        .w(250.0)
        .h_full()
        .padding(20.0)
        .gap(12.0)
        .fill(navy())
        .child(brand)
        .child(el().h(16.0))
        .child(navs)
        .child(el().grow(1.0))
        .child(footer)
}

fn general_page(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let mut body = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "通用设置",
            "跨模块行为集中管理：每个设置项都有稳定标识、默认值与明确的生效方式。",
            s.ping.is_some(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(9.0)
                .child(section("输入行为"))
                .child(
                    check(
                        "general-capslock",
                        "使用 CapsLock 切换中英文",
                        s.settings.general.capslock_switches_ime,
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.settings.general.capslock_switches_ime =
                            !s.settings.general.capslock_switches_ime;
                        s.save_broadcast_and_deploy();
                    }),
                )
                .child(hint("开启（推荐）：每次按 CapsLock 在中文和英文直输间切换，对应 Rime 的 good_old_caps_lock: false。关闭：CapsLock 只控制大写，Shift 负责中英文切换。修改后由 Imee 生成托管补丁并重新部署。"))
                .child(
                    text(format!(
                        "当前托管补丁：ascii_composer/good_old_caps_lock = {}",
                        !s.settings.general.capslock_switches_ime
                    ))
                    .font(label_style(12.0, 500.0).mono())
                    .color(accent()),
                ),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(9.0)
                .child(section("后台助手与快捷键总览"))
                .child(
                    text(format!(
                        "语音听写：{}  ·  直接提交最终转写\n统一 AI 面板：{}  ·  文字和语音均可作为输入\n中英翻译：{}  ·  明确动作入口",
                        s.settings.voice.hotkey, s.settings.ai.hotkey, s.settings.ai.translate_hotkey
                    ))
                    .font(label_style(13.0, 450.0))
                    .color(ink())
                    .wrap(),
                )
                .child(hint("各快捷键在所属的语音输入／AI 输入页修改；本页只做统一总览，避免重复保存。"))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .child(
                            button("general-wake-voice", "唤醒/预热语音服务")
                                .on_press(|s: &mut App, _tx: &mut Tx| {
                                    s.start_voice_resident_service()
                                }),
                        )
                        .child(
                            button("general-show-ai", "启动/显示 AI 面板")
                                .on_press(|s: &mut App, _tx: &mut Tx| s.launch_ai_panel()),
                        ),
                ),
        ));
    if let Some((message, ok)) = &s.ai_status {
        body = body.child(banner(message, *ok, false));
    }
    if busy {
        body = body.child(
            text(s.task_label.clone())
                .font(label_style(12.0, 500.0))
                .color(accent()),
        );
    }
    body
}

fn library_page(s: &App) -> El {
    let running = s.ping.is_some();
    let busy = s.task_rx.is_some();
    let mut body = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "万象词库",
            "只读检查词库来源，部署到 Imee 自己的隔离镜像，再用真实 Rime 试打验证。源目录永不修改。",
            running,
        ))
        .child(panel(
            col()
                .w_full()
                .gap(9.0)
                .child(section("万象来源目录"))
                .child(
                    text_input(&s.path_edit, label_style(14.0, 400.0))
                        .key("library-path")
                        .label("万象词库目录")
                        .w_full()
                        .h(40.0)
                        .single_line()
                        .padding(10.0)
                        .radius(8.0)
                        .fill(c("#fbf8f3"))
                        .color(ink())
                        .placeholder("选择或粘贴万象词库根目录…", muted())
                        .caret_color(accent())
                        .on_edit(|s: &mut App| &mut s.path_edit)
                        .on_input_change(sync_input),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .child(button("library-browse", "选择文件夹…").on_press(
                            |s: &mut App, _tx: &mut Tx| {
                                let existing =
                                    PathBuf::from(s.path_text.trim().trim_matches('"'));
                                let mut dialog = rfd::FileDialog::new().set_title("选择万象词库目录");
                                if existing.is_dir() {
                                    dialog = dialog.set_directory(&existing);
                                }
                                if let Some(folder) = dialog.pick_folder() {
                                    s.path_text = folder.display().to_string();
                                    s.path_edit = TextEdit::new(s.path_text.clone());
                                    s.inspect_current_path();
                                }
                            },
                        ))
                        .child(
                            button("library-inspect", "重新检查来源").on_press(
                                |s: &mut App, _tx: &mut Tx| {
                                    s.inspect_current_path();
                                    s.refresh();
                                    s.toast = Some(("已重新检查来源与运行时。".into(), true));
                                },
                            ),
                        ),
                ),
        ));
    match &s.inspection {
        Ok(info) if info.valid => {
            let counts = &info.counts;
            body = body.child(panel(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(section("来源检查"))
                    .child(banner(
                        &format!("已识别 {} · {}", info.kind, info.edition),
                        info.ready,
                        true,
                    ))
                    .child(
                        text(format!(
                            "方案 {} 个  ·  词库 {} 个（{:.1} MiB）  ·  Lua {} 个  ·  语法模型 {} 个{}  ·  总计 {:.1} MiB",
                            info.schemas.len(),
                            counts.dict_files,
                            counts.dict_bytes as f64 / 1048576.0,
                            counts.lua_files,
                            counts.grammar_files,
                            if counts.grammar_files > 0 { "（已就绪）" } else { "（未找到）" },
                            counts.total_source_bytes as f64 / 1048576.0,
                        ))
                        .font(label_style(13.0, 450.0))
                        .color(ink())
                        .wrap(),
                    )
                    .child(hint(info.warnings.join(" · ")))
                ,
            ));
        }
        Ok(info) => {
            let mut details = info.errors.join("\n");
            if details.is_empty() {
                details = "目录尚未就绪，请检查路径或补充语法模型。".into();
            }
            body = body.child(panel(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(section("来源检查"))
                    .child(banner(&format!("还不能部署：{}", details), false, true))
                    .child(hint(format!("当前路径：{}", s.path_text))),
            ));
        }
        Err(error) => {
            body = body.child(panel(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(section("来源检查"))
                    .child(banner(error, false, true)),
            ));
        }
    }
    let mut actions = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .child(
            primary("library-deploy", "部署到隔离工作区并验证")
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_deploy()),
        )
        .child(
            button("library-start", "启动引擎")
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_engine()),
        )
        .child(
            button("library-stop", "停止引擎")
                .on_press(|s: &mut App, _tx: &mut Tx| s.stop_engine()),
        )
        .child(
            button("library-register", "注册 TSF 组件")
                .on_press(|s: &mut App, _tx: &mut Tx| s.register_tsf()),
        )
        .child(
            button("library-refresh", "刷新状态").on_press(|s: &mut App, _tx: &mut Tx| {
                s.refresh();
                s.toast = Some(("状态已刷新。".into(), true));
            }),
        );
    body = body.child(panel(
        col()
            .w_full()
            .gap(9.0)
            .child(section("部署与引擎"))
            .child(hint(format!(
                "Rime 运行库：{} · {}",
                if s.runtime.is_ok() {
                    "已就绪"
                } else {
                    "不可用"
                },
                if running {
                    "引擎在线"
                } else {
                    "引擎未运行"
                }
            )))
            .child(actions),
    ));
    if busy {
        body = body.child(banner(&s.task_label, true, true));
    }
    if let Some(report) = &s.report {
        let probe = report
            .probe
            .as_ref()
            .map(|p| format!("试打「{}」→ {}", p.sample_input, p.candidates.join(" / ")))
            .unwrap_or_else(|| "未包含试打结果".into());
        body = body.child(panel(
            col()
                .w_full()
                .gap(8.0)
                .child(section("最近一次部署"))
                .child(banner(
                    &format!(
                        "{} · {} ms · 方案 {}",
                        if report.success {
                            "部署成功"
                        } else {
                            "部署失败"
                        },
                        report.duration_ms,
                        report.enabled_schemas.join(", ")
                    ),
                    report.success,
                    false,
                ))
                .child(hint(probe)),
        ));
    }
    // Official upstream management.
    let mut upstream = col()
        .w_full()
        .gap(9.0)
        .child(section("官方万象下载与更新"))
        .child(hint(
            "从万象官方 Release 校验并安装托管版本；保留用户修改，不覆盖只读原始目录。",
        ));
    let mut editions = row().w_full().gap(7.0).flex_wrap();
    for edition in EDITIONS {
        let id = edition.id.to_string();
        let selected = s.edition == id;
        editions = editions.child(
            choice(format!("edition-{id}"), edition.label, selected).on_press(
                move |s: &mut App, _tx: &mut Tx| {
                    s.edition = id.clone();
                    s.scheme_touched = false;
                    s.scheme = suggested_scheme(&s.edition).to_string();
                    s.upstream_error = None;
                },
            ),
        );
    }
    upstream = upstream.child(editions).child(hint(format!(
        "基础方案：{} · {}",
        s.scheme,
        INPUT_SCHEMES.join(" / ")
    )));
    let upstream_buttons = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .child(
            button("upstream-check", "检查官方最新版")
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_upstream_check()),
        )
        .child(
            primary("upstream-install", "下载 / 安装所选版本")
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_upstream_install()),
        );
    upstream = upstream.child(upstream_buttons);
    if let Some(release) = &s.upstream_release {
        upstream = upstream.child(banner(
            &format!(
                "官方万象最新稳定版：{}（{}）",
                release.tag,
                release
                    .published_at
                    .get(0..10)
                    .unwrap_or(&release.published_at)
            ),
            true,
            true,
        ));
    }
    if let Some(error) = &s.upstream_error {
        upstream = upstream.child(banner(error, false, true));
    }
    upstream = upstream
        .child(hint(
            "GitHub 令牌（可选，DPAPI 加密保存在当前 Windows 用户下；不会写入设置或日志）",
        ))
        .child(
            text_input(&s.github_token_edit, label_style(13.5, 400.0))
                .key("github-token")
                .label("GitHub Personal Access Token")
                .w_full()
                .h(38.0)
                .single_line()
                .padding(10.0)
                .radius(8.0)
                .fill(c("#fbf8f3"))
                .color(ink())
                .placeholder("github_pat_… 或 ghp_…（可选）", muted())
                .caret_color(accent())
                .on_edit(|s: &mut App| &mut s.github_token_edit)
                .on_input_change(sync_input),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(button("github-save", "保存并验证令牌").on_press(
                    |s: &mut App, _tx: &mut Tx| {
                        s.sync_backing_from_edits();
                        s.save_github_token();
                        s.sync_shadows_after_tasks();
                    },
                ))
                .child(
                    button("github-verify", "验证已保存令牌")
                        .on_press(|s: &mut App, _tx: &mut Tx| s.start_github_token_verify()),
                )
                .child(danger("github-delete", "删除令牌").on_press(
                    |s: &mut App, _tx: &mut Tx| {
                        s.delete_github_token();
                        s.sync_shadows_after_tasks();
                    },
                )),
        )
        .child(hint(format!(
            "凭据状态：{}",
            if s.github_token_saved {
                "已加密保存"
            } else {
                "未保存"
            }
        )));
    if let Some((message, ok)) = &s.github_token_status {
        upstream = upstream.child(banner(message, *ok, true));
    }
    body.child(panel(upstream))
}

fn menus_page(s: &App) -> El {
    let mut body = col().w_full().gap(14.0).child(page_header(
        "方案与菜单",
        "启用输入方案，并直接操作 Imee 候选窗的实时状态面板。",
        s.ping.is_some(),
    ));
    if let Some(model) = &s.live_menu {
        let mut live = col()
            .w_full()
            .gap(9.0)
            .child(section("实时状态面板 · 可直接点击切换"))
            .child(banner(
                if model.engine_ready {
                    "点击即写入固定状态，切回 Imee 后生效"
                } else {
                    "引擎尚未就绪"
                },
                model.engine_ready,
                true,
            ))
            .child(
                text(format!("{} · {}", model.title, model.schema_name))
                    .font(label_style(14.0, 600.0))
                    .color(ink()),
            );
        let mut schemas = row().w_full().gap(7.0).flex_wrap();
        for entry in &model.schemas {
            if entry.role == "component" {
                continue;
            }
            let id = entry.id.clone();
            schemas = schemas.child(
                choice(
                    format!("live-schema-{}", entry.id),
                    entry.name.clone(),
                    entry.active,
                )
                .on_press(move |s: &mut App, _tx: &mut Tx| {
                    s.apply_menu_action(MenuAction::SelectSchema { id: id.clone() })
                }),
            );
        }
        live = live.child(schemas);
        for (index, switch) in model.switches.iter().enumerate() {
            let name = switch.active_label.clone();
            let mut choices = row().w_full().gap(6.0).flex_wrap();
            for (state, label) in switch.labels.iter().enumerate() {
                let selected = switch.active == state;
                choices = choices.child(
                    choice(format!("switch-{index}-{state}"), label.clone(), selected).on_press(
                        move |s: &mut App, _tx: &mut Tx| {
                            s.apply_menu_action(MenuAction::SetSwitch { index, state })
                        },
                    ),
                );
            }
            let mut line = row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(
                    text(name)
                        .font(label_style(13.0, 550.0))
                        .color(ink())
                        .w(140.0),
                )
                .child(choices);
            if let Some(shortcut) = &switch.shortcut {
                line = line.child(
                    text(shortcut.clone())
                        .font(label_style(11.5, 500.0).mono())
                        .color(muted()),
                );
            }
            live = live.child(line);
        }
        body = body.child(panel(live));
    } else {
        body = body.child(panel(
            col()
                .w_full()
                .gap(8.0)
                .child(section("实时状态面板"))
                .child(banner("离线预览 · 启动引擎后显示实时状态", false, true))
                .child(hint(
                    "在下方选择要启用的输入方案；启动 Rime 后再回到本页即可直接切换状态。",
                )),
        ));
    }
    if let Some(catalog) = &s.catalog {
        let mut list = col()
            .w_full()
            .gap(8.0)
            .child(section("启用的输入方案"))
            .child(hint(
                "改变启用列表后，点击「保存并重新部署」生成新的 Rime 方案菜单。",
            ));
        for schema in &catalog.schemas {
            if schema.role == "component" {
                continue;
            }
            let id = schema.id.clone();
            let enabled = s.enabled.contains(&schema.id);
            let mut row_el = row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(
                    el().w(150.0).child(
                        text(schema.name.clone())
                            .font(label_style(13.5, 550.0))
                            .color(ink()),
                    ),
                )
                .child(
                    text(schema.description.clone())
                        .font(label_style(12.0, 400.0))
                        .color(muted())
                        .grow(1.0)
                        .shrink()
                        .wrap(),
                );
            row_el = row_el.child(
                choice(
                    format!("schema-toggle-{}", schema.id),
                    if enabled {
                        "● 已启用"
                    } else {
                        "○ 未启用"
                    },
                    enabled,
                )
                .on_press(move |s: &mut App, _tx: &mut Tx| {
                    if s.enabled.contains(&id) {
                        s.enabled.retain(|item| item != &id);
                    } else {
                        s.enabled.push(id.clone());
                    }
                    s.settings.enabled_schemas = Some(s.enabled.clone());
                    s.save_and_broadcast();
                }),
            );
            list = list.child(row_el);
        }
        list = list.child(row().gap(8.0).child(
            primary("menus-save-deploy", "保存并重新部署").on_press(|s: &mut App, _tx: &mut Tx| {
                s.settings.enabled_schemas = Some(s.enabled.clone());
                s.save_and_broadcast();
                s.start_deploy();
            }),
        ));
        body = body.child(panel(list));
    } else {
        body = body.child(panel(
            col()
                .w_full()
                .gap(8.0)
                .child(section("输入方案目录"))
                .child(banner(
                    "尚未加载方案目录，请先在「万象词库」部署或刷新状态。",
                    false,
                    true,
                )),
        ));
    }
    body.child(panel(
        col()
            .key("menus-usage")
            .w_full()
            .gap(7.0)
            .child(section("在 Imee 输入法里使用菜单"))
            .child(hint(format!("Ctrl + ` 呼出 / 收起万象状态面板（当前绑定 {}）；右键候选窗或按 Ctrl+T 等方案快捷键由真实 Rime 切换并自动记住。↑ ↓ / Enter 选择，左右键切换选项组，Esc 关闭。所选状态存入 state/options.json，切换输入法或重启后自动恢复。", s.settings.menu_hotkey))),
    ))
}

fn palette_card(
    key: &'static str,
    title: &'static str,
    sub: &'static str,
    preview_bg: Color,
    preview_accent: Color,
    preview_text: Color,
    selected: bool,
) -> El {
    let sample = row()
        .w_fit()
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .fill(preview_bg)
        .child(
            text("1. 万象")
                .font(label_style(14.0, 650.0))
                .color(preview_text),
        );
    let mut card_el = col()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .press_on_return()
        .grow(1.0)
        .gap(7.0)
        .padding(13.0)
        .radius(10.0)
        .fill(if selected { c("#fffaf2") } else { card() })
        .border(
            if selected { 2.0 } else { 1.0 },
            if selected { preview_accent } else { line() },
        )
        .child(
            row().gap(8.0).items_center().child(sample).child(
                text(if selected { "● 已选择" } else { "" })
                    .font(label_style(12.0, 550.0))
                    .color(preview_accent),
            ),
        )
        .child(text(title).font(label_style(13.5, 650.0)).color(ink()))
        .child(text(sub).font(label_style(11.5, 400.0)).color(muted()));
    card_el = card_el.on_press(move |s: &mut App, _tx: &mut Tx| {
        s.settings.palette = key.trim_start_matches("palette-").to_string();
        s.save_and_broadcast();
    });
    card_el
}

fn appearance_page(s: &App) -> El {
    let palette = s.settings.palette.as_str();
    let palettes = row()
        .w_full()
        .gap(10.0)
        .child(palette_card(
            "palette-ink",
            "宣纸 · Ink",
            "暖白纸感，朱砂强调",
            c("#faf7f1"),
            accent(),
            c("#2d2621"),
            palette == "ink",
        ))
        .child(palette_card(
            "palette-midnight",
            "午夜 · Midnight",
            "深色界面，琥珀高亮",
            c("#181b23"),
            c("#f2b55c"),
            c("#f5f2e9"),
            palette == "midnight",
        ))
        .child(palette_card(
            "palette-jade",
            "青瓷 · Jade",
            "浅青底色，松石绿强调",
            c("#f3f9f6"),
            c("#188063"),
            c("#18322b"),
            palette == "jade",
        ));
    let mut theme_choices = row().w_full().gap(7.0).flex_wrap();
    for (id, label) in [("auto", "跟随系统"), ("light", "浅色"), ("dark", "深色")] {
        let selected = s.settings.appearance == id;
        theme_choices =
            theme_choices.child(choice(format!("theme-{id}"), label, selected).on_press(
                move |s: &mut App, _tx: &mut Tx| {
                    s.settings.appearance = id.to_string();
                    s.save_and_broadcast();
                },
            ));
    }
    let scale = s.settings.candidate_scale;
    let scale_row = slider_control(
        "scale-slider",
        "候选窗大小（所有窗口统一） · 80%–140%，步进 5%",
        scale,
        0.8,
        1.4,
        0.05,
        false,
        format!("{:.0}%", scale * 100.0),
        set_candidate_scale,
    );
    // The mock candidate uses the real selected face. The controls and page
    // chrome keep Inter / the UI sans family.
    let preview_family = s
        .preview_font_family
        .as_deref()
        .and_then(Family::try_intern)
        .unwrap_or(Family::Sans);
    let preview_style =
        move |size: f32, weight: f32| TextStyle::new(size, weight).family(preview_family);
    let (preview_bg, preview_accent, preview_text, preview_highlight) = match palette {
        "midnight" => (c("#181b23"), c("#f2b55c"), c("#f5f2e9"), c("#2e3648")),
        "jade" => (c("#f3f9f6"), c("#188063"), c("#18322b"), c("#d4ebdf")),
        _ => (c("#faf7f1"), accent(), c("#2d2621"), c("#ebe1d2")),
    };
    let candidate_scale = scale.max(0.8);
    let mut candidates = row().gap(2.0);
    for (index, (word, comment)) in [
        ("万象", "wan xiang"),
        ("万象更新", "更新"),
        ("输入法", "ru fu fa"),
        ("词库", "ci ku"),
    ]
    .iter()
    .enumerate()
    {
        let mut candidate = col()
            .key(format!("preview-candidate-{index}"))
            .gap(1.0)
            .px(10.0)
            .py(5.0)
            .radius(6.0)
            .fill(if index == 0 {
                preview_highlight
            } else {
                Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }
            })
            .child(
                row()
                    .gap(4.0)
                    .items_center()
                    .child(
                        text(format!("{}.", index + 1))
                            .font(preview_style(11.0 * candidate_scale, 700.0))
                            .color(preview_accent),
                    )
                    .child(
                        text(*word)
                            .font(preview_style(20.0 * candidate_scale, 650.0))
                            .color(preview_text),
                    ),
            );
        if s.settings.show_comments {
            candidate = candidate.child(
                text(*comment)
                    .font(preview_style(10.5 * candidate_scale, 400.0))
                    .color(if index == 0 {
                        preview_accent
                    } else {
                        c("#8f8679")
                    }),
            );
        }
        candidates = candidates.child(candidate);
    }
    let preview = col()
        .key("candidate-preview")
        .w_full()
        .gap(7.0)
        .px(16.0)
        .py(12.0)
        .radius(6.0)
        .fill(preview_bg)
        .border(1.0, line())
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    text("wan xiang")
                        .key("preview-composition")
                        .font(preview_style(15.0 * candidate_scale, 650.0))
                        .color(preview_text),
                )
                .child(
                    row()
                        .w_fit()
                        .px(8.0)
                        .py(3.0)
                        .radius(4.0)
                        .fill(preview_highlight)
                        .child(
                            text("万象拼音PRO · 中文")
                                .font(preview_style(10.5 * candidate_scale, 650.0))
                                .color(preview_accent),
                        ),
                ),
        )
        .child(candidates);
    let current_face = s
        .settings
        .candidate_font
        .clone()
        .unwrap_or_else(|| "Microsoft YaHei UI（默认）".into());
    let needle = s.font_filter.trim().to_lowercase();
    let matching_fonts: Vec<&String> = s
        .font_choices
        .iter()
        .filter(|family| needle.is_empty() || family.to_lowercase().contains(&needle))
        .collect();
    let font_picker_toggle = button(
        "font-picker-toggle",
        format!(
            "{}  {}",
            current_face,
            if s.font_picker_open { "▴" } else { "▾" }
        ),
    )
    .on_press(|s: &mut App, _tx: &mut Tx| s.font_picker_open = !s.font_picker_open);
    let font_picker = if s.font_picker_open {
        let mut list = col()
            .key("font-picker-list")
            .w_full()
            .max_w(560.0)
            .max_h(230.0)
            .padding(7.0)
            .gap(3.0)
            .radius(9.0)
            .fill(c("#fbf6ee"))
            .border(1.0, line())
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        list = list.child(
            choice(
                "font-choice-default",
                "Microsoft YaHei UI（默认）",
                s.settings.candidate_font.is_none() && s.settings.candidate_font_path.is_none(),
            )
            .on_press(|s: &mut App, _tx: &mut Tx| {
                s.settings.candidate_font = None;
                s.settings.candidate_font_path = None;
                s.font_picker_open = false;
                s.save_and_broadcast();
            }),
        );
        for (index, family) in matching_fonts.iter().enumerate() {
            let selected = s.settings.candidate_font.as_deref() == Some(family.as_str())
                && s.settings.candidate_font_path.is_none();
            let family_pick = (*family).clone();
            list = list.child(
                choice(format!("font-choice-{index}"), (*family).clone(), selected).on_press(
                    move |s: &mut App, _tx: &mut Tx| {
                        s.settings.candidate_font = Some(family_pick.clone());
                        s.settings.candidate_font_path = None;
                        s.font_picker_open = false;
                        s.save_and_broadcast();
                    },
                ),
            );
        }
        list
    } else {
        el().h(0.0)
    };
    let private_label = match (&s.settings.candidate_font, &s.settings.candidate_font_path) {
        (Some(family), Some(path)) => Some(format!("当前第三方字体：{family}  ·  {path}")),
        _ => None,
    };
    let mut font_card = col()
        .w_full()
        .gap(9.0)
        .child(section("候选窗字体"))
        .child(hint("从系统已安装字体选择，或导入第三方字体。导入会把字体文件复制到 Imee 安装目录的 fonts\\，原文件不变；不会安装到系统字体目录。设置即时持久化，当前可见候选窗立即由独立宿主重绘。"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(font_picker_toggle)
                .child(
                    text_input(&s.font_filter_edit, label_style(13.5, 400.0))
                        .key("font-filter")
                        .label("查找系统字体")
                        .w(180.0)
                        .h(36.0)
                        .single_line()
                        .padding(9.0)
                        .radius(8.0)
                        .fill(c("#fbf8f3"))
                        .color(ink())
                        .placeholder("查找系统字体…", muted())
                        .on_edit(|s: &mut App| &mut s.font_filter_edit)
                        .on_input_change(sync_input),
                )
                .child(button("font-import", "从字体文件导入…").on_press(
                    |s: &mut App, _tx: &mut Tx| {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("选择要复制到 Imee 的字体文件")
                            .add_filter("OpenType / TrueType 字体", &["ttf", "otf", "ttc", "otc"])
                            .pick_file()
                        {
                            let install_dir = std::env::current_exe()
                                .ok()
                                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                                .unwrap_or_else(|| s.paths.home.clone());
                            match imee_fonts::import_private_font(&path, &install_dir) {
                                Ok((dest, family)) => {
                                    if !s.font_choices.iter().any(|known| known == &family) {
                                        s.font_choices.push(family.clone());
                                    }
                                    s.toast = Some((
                                        format!(
                                            "已复制字体「{family}」到 {}；当前可见候选窗会立即重绘。",
                                            dest.display()
                                        ),
                                        true,
                                    ));
                                    s.settings.candidate_font = Some(family);
                                    s.settings.candidate_font_path = Some(dest.display().to_string());
                                    s.font_picker_open = false;
                                    s.save_and_broadcast();
                                }
                                Err(error) => {
                                    s.toast = Some((format!("导入字体失败：{error}"), false));
                                }
                            }
                        }
                    },
                )),
        );
    if !matching_fonts.is_empty() || needle.is_empty() {
        font_card = font_card.child(font_picker);
    } else {
        font_card = font_card.child(hint(format!("没有匹配「{}」的系统字体。", s.font_filter)));
    }
    if let Some(label) = private_label {
        font_card = font_card.child(
            text(label)
                .font(label_style(11.0, 550.0))
                .color(accent())
                .wrap(),
        );
    }
    font_card = font_card.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(
                row().w_fit().px(9.0).py(5.0).radius(4.0).fill(bg()).child(
                    text("Control+grave")
                        .font(label_style(12.0, 650.0).mono())
                        .color(accent()),
                ),
            )
            .child(
                text("即 Ctrl + `；也可随时右键候选窗打开菜单。")
                    .font(label_style(11.5, 400.0))
                    .color(muted()),
            ),
    );
    let mut content = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "外观与交互",
            "候选窗与状态菜单使用同一套配色。设置会保存到当前用户的 Imee 配置中，并由独立宿主读取重绘。",
            s.ping.is_some(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(10.0)
                .child(section("候选窗配色"))
                .child(palettes)
                .child(section("设置应用外观"))
                .child(theme_choices)
                .child(el().h(4.0))
                .child(section("候选窗大小（所有窗口统一）"))
                .child(scale_row)
                .child(hint("100% 为统一的紧凑物理像素基准（正文 22px、注释 12.5px）；这里只使用你的全局缩放，不再因某个窗口是 150% DPI 而隐性放大。调整保存后，正在显示的独立候选窗会立即按相同比例重排，其余已迁移窗口共享同一设置。"))
                .child(
                    check("show-comments", "在候选中显示万象注释（读音、辅助码等由方案返回的 comment）", s.settings.show_comments).on_press(|s: &mut App, _tx: &mut Tx| {
                        s.settings.show_comments = !s.settings.show_comments;
                        s.save_and_broadcast();
                    }),
                ),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(9.0)
                .child(section("输入体验预览"))
                .child(preview)
                .child(
                    text(s.preview_font_info.clone())
                        .key("preview-font-info")
                        .font(label_style(11.5, 450.0))
                        .color(if s.preview_font_ok { green() } else { amber() })
                        .w_full()
                        .wrap(),
                )
                .child(hint("提示：候选预览直接加载上方选择的真实字体文件；界面导航仍使用清晰的固定 UI 字体。配色、大小、注释与字体保存在统一设置中，独立宿主自行读取并在保存后重绘可见候选窗。仍加载旧内嵌渲染器的程序需正常重启一次完成迁移。")),
        ));
    content.child(panel(font_card))
}

fn persist_voice_model_dir(s: &mut App) {
    let raw = s
        .voice_model_dir_edit
        .text
        .trim()
        .trim_matches('"')
        .trim()
        .to_string();
    let directory = (!raw.is_empty()).then(|| PathBuf::from(raw));
    if effective_engine(&s.paths, &s.settings.voice) == "streaming" {
        s.settings.voice.streaming_model_dir = directory;
    } else {
        s.settings.voice.model_dir = directory;
    }
}

fn voice_model_dir_changed(s: &mut App, _tx: &mut Tx) {
    s.voice_model_dir_text = s.voice_model_dir_edit.text.clone();
    persist_voice_model_dir(s);
    s.save_and_broadcast();
}

fn voice_input_device_changed(s: &mut App, _tx: &mut Tx) {
    s.sync_backing_from_edits();
    s.save_and_broadcast();
}

fn voice_page(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let engine = s.settings.voice.engine.as_str();
    let actual = if effective_engine(&s.paths, &s.settings.voice) == "streaming" {
        "X-ASR 流式 Zipformer"
    } else {
        "SenseVoice 离线整段"
    };
    let status = inspect_model(&s.paths, &s.settings.voice);
    let mut engines = row().w_full().gap(7.0).flex_wrap();
    for (id, label) in [
        ("auto", "自动（推荐流式；已有 SenseVoice 自动兼容）"),
        ("streaming", "X-ASR 流式 Zipformer INT8（推荐）"),
        ("sensevoice", "SenseVoice Small INT8（兼容回退）"),
    ] {
        engines = engines.child(
            choice(format!("voice-engine-{id}"), label, engine == id).on_press(
                move |s: &mut App, _tx: &mut Tx| {
                    if s.settings.voice.engine == id {
                        return;
                    }
                    s.settings.voice.engine = id.to_string();
                    s.voice_model_dir_text = selected_voice_model_dir(&s.paths, &s.settings.voice)
                        .display()
                        .to_string();
                    s.save_and_broadcast();
                    s.sync_shadows_after_tasks();
                },
            ),
        );
    }
    let hotkey_label = if s.recording_hotkey {
        "请按下 Ctrl / Alt / Shift + 键…（Esc 放弃）"
    } else {
        s.settings.voice.hotkey.as_str()
    };
    let hotkey_row = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .items_center()
        .child(
            text("全局语音快捷键")
                .font(label_style(13.5, 650.0))
                .color(ink()),
        )
        .child(
            button("voice-hotkey-record", hotkey_label)
                .fill(accent_soft())
                .child(
                    el().key("voice-hotkey-capture-state")
                        .size(0.0, 0.0)
                        .a11y_value(if s.recording_hotkey {
                            "recording"
                        } else {
                            "idle"
                        }),
                )
                .on_press(|s: &mut App, _tx: &mut Tx| {
                    s.recording_hotkey = true;
                    s.recording_ai_hotkey = 0;
                    s.hotkey_capture_down = false;
                }),
        )
        .child(
            button("voice-wake", "唤醒/预热后台语音服务")
                .disabled(busy)
                .opacity(if busy { 0.45 } else { 1.0 })
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_voice_resident_service()),
        );
    let mut models = col().w_full().gap(9.0).child(section("语音识别引擎"));
    models = models
        .child(engines)
        .child(text("本地模型目录").font(label_style(13.0, 650.0)).color(ink()))
        .child(hint("流式模型目录需要 encoder.int8.onnx、decoder.onnx、joiner.int8.onnx、tokens.txt；SenseVoice 目录需要 model.int8.onnx 与 tokens.txt。留空使用 Imee\\models 下的默认目录；模型不随安装包分发，下载时会校验固定大小与 SHA-256。"))
        .child(
            text_input(&s.voice_model_dir_edit, label_style(13.0, 400.0).mono())
                .key("voice-model-dir")
                .label("本地模型目录")
                .w_full()
                .h(38.0)
                .single_line()
                .padding(10.0)
                .radius(8.0)
                .fill(c("#fbf8f3"))
                .color(ink())
                .placeholder("留空 = Imee\\models 下的默认目录", muted())
                .on_edit(|s: &mut App| &mut s.voice_model_dir_edit)
                .on_input_change(voice_model_dir_changed),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(button("voice-browse-model-dir", "浏览模型目录…").disabled(busy).on_press(
                    |s: &mut App, _tx: &mut Tx| {
                        let current = PathBuf::from(
                            s.voice_model_dir_edit.text.trim().trim_matches('"'),
                        );
                        let start = if current.is_dir() {
                            current
                        } else {
                            s.paths.home.clone()
                        };
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("选择包含所选语音引擎模型文件的目录")
                            .set_directory(start)
                            .pick_folder()
                        {
                            let text = path.display().to_string();
                            s.voice_model_dir_edit.replace_text(text.clone());
                            s.voice_model_dir_text = text;
                            persist_voice_model_dir(s);
                            s.save_and_broadcast();
                        }
                    },
                ))
                .child(button("voice-default-model-dir", "默认目录").disabled(busy).on_press(
                    |s: &mut App, _tx: &mut Tx| {
                        if effective_engine(&s.paths, &s.settings.voice) == "streaming" {
                            s.settings.voice.streaming_model_dir = None;
                        } else {
                            s.settings.voice.model_dir = None;
                        }
                        s.voice_model_dir_text = selected_voice_model_dir(&s.paths, &s.settings.voice)
                            .display()
                            .to_string();
                        s.sync_shadows_after_tasks();
                        s.save_and_broadcast();
                    },
                )),
        );
    let install_label = if s.settings.voice.engine == "sensevoice" {
        "下载并安装 SenseVoice Small INT8 模型（约 155 MiB）"
    } else {
        "下载并安装推荐的 X-ASR 流式 Zipformer INT8 模型（约 128 MiB）"
    };
    let can_test = !busy && s.settings.voice.enabled && status.ready;
    models = models.child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .items_center()
            .child(
                primary("voice-install", install_label)
                    .disabled(busy)
                    .opacity(if busy { 0.45 } else { 1.0 })
                    .on_press(|s: &mut App, _tx: &mut Tx| s.start_voice_model_install()),
            )
            .child(
                button("voice-test", "测试麦克风识别（本地）")
                    .disabled(!can_test)
                    .opacity(if can_test { 1.0 } else { 0.45 })
                    .on_press(|s: &mut App, _tx: &mut Tx| s.start_voice_microphone_test()),
            ),
    );
    let voice = &s.settings.voice;
    let mut parameters = col()
        .w_full()
        .gap(12.0)
        .child(section("识别与录音参数"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .child(
                    text("语言提示（仅 SenseVoice）")
                        .font(label_style(13.0, 550.0))
                        .color(ink()),
                )
                .child({
                    let mut langs = row().gap(6.0).flex_wrap();
                    for (id, label) in [
                        ("auto", "自动检测"),
                        ("zh", "中文（普通话）"),
                        ("en", "英语"),
                        ("ja", "日语"),
                        ("ko", "韩语"),
                        ("yue", "粤语"),
                    ] {
                        langs = langs.child(
                            choice(format!("voice-lang-{id}"), label, voice.language == id)
                                .on_press(move |s: &mut App, _tx: &mut Tx| {
                                    if s.settings.voice.language != id {
                                        s.settings.voice.language = id.to_string();
                                        s.save_and_broadcast();
                                    }
                                }),
                        );
                    }
                    langs
                }),
        )
        .child(
            check(
                "voice-itn",
                "SenseVoice 标点与数字规整（ITN）",
                voice.use_itn,
            )
            .on_press(|s: &mut App, _tx: &mut Tx| {
                s.settings.voice.use_itn = !s.settings.voice.use_itn;
                s.save_and_broadcast();
            }),
        )
        .child(slider_control(
            "voice-threads-slider",
            "CPU 推理线程数",
            voice.num_threads as f32,
            1.0,
            16.0,
            1.0,
            false,
            format!("{} 线程", voice.num_threads),
            set_voice_threads,
        ))
        .child(slider_control(
            "voice-max-seconds-slider",
            "等待开口时间上限（无人声则结束）",
            voice.max_seconds,
            4.0,
            60.0,
            1.0,
            false,
            format!("{:.0} 秒", voice.max_seconds),
            set_voice_max_seconds,
        ))
        .child(slider_control(
            "voice-soft-endpoint-slider",
            "软停顿：进入“即将提交”，继续说话可接着输入",
            voice.soft_endpoint_ms as f32,
            200.0,
            3000.0,
            50.0,
            false,
            format!("{:.0} ms", voice.soft_endpoint_ms),
            set_voice_soft_endpoint,
        ))
        .child(slider_control(
            "voice-hard-endpoint-slider",
            "硬停顿：持续静音多久才自动提交",
            voice.endpoint_silence_ms as f32,
            500.0,
            5000.0,
            50.0,
            false,
            format!("{:.0} ms", voice.endpoint_silence_ms),
            set_voice_endpoint,
        ))
        .child(slider_control(
            "voice-max-utterance-slider",
            "单段最长时长安全上限（建议保持 ≥120 秒）",
            voice.max_utterance_seconds,
            20.0,
            300.0,
            5.0,
            false,
            format!("{:.0} 秒", voice.max_utterance_seconds),
            set_voice_max_utterance,
        ))
        .child(slider_control(
            "voice-speech-rms-slider",
            "人声检测能量阈值（越小越灵敏）",
            voice.speech_rms,
            0.002,
            0.08,
            0.001,
            true,
            format!("{:.3}", voice.speech_rms),
            set_voice_speech_rms,
        ))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text("麦克风设备名")
                        .font(label_style(12.5, 500.0))
                        .color(ink()),
                )
                .child(
                    text_input(&s.voice_input_device_edit, label_style(13.0, 400.0))
                        .key("voice-input-device")
                        .label("麦克风设备名")
                        .w_full()
                        .h(38.0)
                        .single_line()
                        .padding(10.0)
                        .radius(8.0)
                        .fill(c("#fbf8f3"))
                        .color(ink())
                        .placeholder(
                            "留空 = Windows 默认输入设备；也可填系统声音设置中的设备名称",
                            muted(),
                        )
                        .on_edit(|s: &mut App| &mut s.voice_input_device_edit)
                        .on_input_change(voice_input_device_changed),
                ),
        );
    let mut model_info = col()
        .w_full()
        .gap(7.0)
        .child(section("模型状态与链路"))
        .child(banner(&status.message, status.ready, true));
    if status.ready {
        if let (Some(model), Some(tokens)) = (&status.model, &status.tokens) {
            model_info = model_info.child(hint(format!(
                "模型：{}（{:.1} MiB）  ·  词表：{}",
                model.display(),
                std::fs::metadata(model)
                    .map(|m| m.len() as f64 / 1048576.0)
                    .unwrap_or_default(),
                tokens.display()
            )));
        }
    }
    if status.engine == "streaming" {
        model_info = model_info
            .child(hint("推荐流式引擎：Wanxiang／X-ASR 480 ms streaming Zipformer transducer（zh-en-punct INT8，2026-06-05）。官方归档 133,895,136 字节，固定 SHA-256；解包约 169 MiB。上游 X-ASR 采用 Apache-2.0，归档 README 将文件归属于 Gilgamesh-J/X-ASR；模型不随 Imee 安装包分发，仅在用户点击后从万象官方 CNB Release 下载。"))
            .child(hint("流式推理在常驻 Rust imee-voice-worker.exe 的 CPU 线程增量解码：cpal→WASAPI 采集、单声道重采样到 16 kHz，边说边更新悬浮窗草稿。软停顿只提示即将提交，继续说话不会断开；硬停顿或再次按热键才最终提交一次。音频不上传云端。"));
    } else {
        model_info = model_info
            .child(hint("兼容引擎：官方 SenseVoice Small INT8（tar.bz2 155.5 MiB，固定 SHA-256；解包 model.int8.onnx 约 228 MiB）。权重许可见官方包内 LICENSE／FunASR 链接；Imee 不内置权重。已有 SenseVoice 模型会继续可用，也可切换到推荐流式引擎下载新模型。"))
            .child(hint("离线整段推理：录音时累计重识别作为草稿，最终再解码完整缓冲。默认的软／硬两级停顿与继续说话保护同样适用于此引擎；音频不上传云端。"));
    }
    if busy {
        model_info = model_info.child(
            text(format!("◌ {}", s.task_label))
                .font(label_style(12.5, 550.0))
                .color(accent()),
        );
    }
    if let Some((message, ok)) = &s.voice_test_result {
        model_info = model_info.child(banner(message, *ok, false));
    }
    col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "本地离线语音输入",
            "常驻 Rust worker · X-ASR 流式 Zipformer（推荐）与 SenseVoice 双引擎 · 本地离线识别。",
            s.ping.is_some(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(10.0)
                .child(section("语音听写"))
                .child(
                    check(
                        "voice-enabled",
                        "启用 Imee 候选菜单中的本地离线语音输入",
                        s.settings.voice.enabled,
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.settings.voice.enabled = !s.settings.voice.enabled;
                        s.save_and_broadcast();
                    }),
                )
                .child(hotkey_row)
                .child(hint(format!("当前实际引擎：{actual}。常驻服务拥有全局热键和底部悬浮麦克风窗：按快捷键开始，直接说话即可流式显示草稿。默认采用软／硬两级停顿：短暂换气只显示“即将提交”，继续说话会接着识别；持续静音达到硬阈值才最终提交。再按一次热键可立即提交，Esc 或悬浮窗 × 取消。语音完全本地离线，不调用云端或 Ollama。")))
                .child(el().h(2.0))
                .child(models),
        ))
        .child(panel(parameters))
        .child(panel(model_info))
}

fn ai_fields_changed(s: &mut App, _tx: &mut Tx) {
    s.sync_backing_from_edits();
    s.save_and_broadcast();
}

fn ai_page(s: &App) -> El {
    let ai = &s.settings.ai;
    let local = ai.provider == "lmstudio";
    const RECORDING_PROMPT: &str = "请按 Ctrl / Alt / Shift + 键…（Esc 放弃）";
    let provider = row()
        .w_full()
        .gap(7.0)
        .flex_wrap()
        .items_center()
        .child(
            text("当前供应商")
                .font(label_style(13.0, 500.0))
                .color(ink()),
        )
        .child(
            choice(
                "ai-provider-local",
                "LM Studio 本地（OpenAI 兼容 API）",
                local,
            )
            .on_press(|s: &mut App, _tx: &mut Tx| {
                if s.settings.ai.provider != "lmstudio" {
                    s.settings.ai.provider = "lmstudio".into();
                    s.save_and_broadcast();
                }
            }),
        )
        .child(
            choice(
                "ai-provider-remote",
                "OpenAI 兼容远程官方 API（如 DeepSeek）",
                !local,
            )
            .on_press(|s: &mut App, _tx: &mut Tx| {
                if s.settings.ai.provider != "openai" {
                    s.settings.ai.provider = "openai".into();
                    s.save_and_broadcast();
                }
            }),
        );
    let mut server = col().w_full().gap(7.0);
    if local {
        server = server
            .child(
                text("LM Studio API 地址")
                    .font(label_style(12.5, 500.0))
                    .color(ink()),
            )
            .child(
                text_input(&s.ai_local_url_edit, label_style(13.5, 400.0))
                    .key("ai-local-url")
                    .label("LM Studio API 地址")
                    .w(390.0)
                    .max_w_full()
                    .h(38.0)
                    .single_line()
                    .padding(10.0)
                    .radius(8.0)
                    .fill(c("#fbf8f3"))
                    .color(ink())
                    .placeholder("http://127.0.0.1:11434/v1", muted())
                    .on_edit(|s: &mut App| &mut s.ai_local_url_edit)
                    .on_input_change(ai_fields_changed),
            )
            .child(
                text("本地模型 ID")
                    .font(label_style(12.5, 500.0))
                    .color(ink()),
            )
            .child(
                text_input(&s.ai_local_model_edit, label_style(13.5, 400.0))
                    .key("ai-local-model")
                    .label("本地模型 ID")
                    .w(390.0)
                    .max_w_full()
                    .h(38.0)
                    .single_line()
                    .padding(10.0)
                    .radius(8.0)
                    .fill(c("#fbf8f3"))
                    .color(ink())
                    .placeholder(
                        "例如 google/gemma-4-e4b；填写 LM Studio 已加载/可用的模型 ID",
                        muted(),
                    )
                    .on_edit(|s: &mut App| &mut s.ai_local_model_edit)
                    .on_input_change(ai_fields_changed),
            )
            .child(hint("默认 http://127.0.0.1:11434/v1（本机已确认可用的 LM Studio OpenAI 兼容服务），模型 ID 可在 LM Studio 的 Developer / Local Server 页面查看。Imee 只通过本机 HTTP 发送本次明确请求；LM Studio 不参与语音识别。"));
    } else {
        let key_placeholder = if s.ai_api_key_saved {
            "已通过 Windows DPAPI 加密保存；留空保持不变"
        } else {
            "粘贴官方 API Key；不会写入 settings.json"
        };
        server = server
            .child(
                text("API Base URL")
                    .font(label_style(12.5, 500.0))
                    .color(ink()),
            )
            .child(
                text_input(&s.ai_remote_url_edit, label_style(13.5, 400.0))
                    .key("ai-remote-url")
                    .label("API Base URL")
                    .w(390.0)
                    .max_w_full()
                    .h(38.0)
                    .single_line()
                    .padding(10.0)
                    .radius(8.0)
                    .fill(c("#fbf8f3"))
                    .color(ink())
                    .placeholder("https://api.deepseek.com", muted())
                    .on_edit(|s: &mut App| &mut s.ai_remote_url_edit)
                    .on_input_change(ai_fields_changed),
            )
            .child(hint("DeepSeek 官方默认 https://api.deepseek.com（OpenAI 兼容 /chat/completions）。也可填写其他兼容官方服务地址。"))
            .child(
                text("远程模型 ID")
                    .font(label_style(12.5, 500.0))
                    .color(ink()),
            )
            .child(
                text_input(&s.ai_remote_model_edit, label_style(13.5, 400.0))
                    .key("ai-remote-model")
                    .label("远程模型 ID")
                    .w(390.0)
                    .max_w_full()
                    .h(38.0)
                    .single_line()
                    .padding(10.0)
                    .radius(8.0)
                    .fill(c("#fbf8f3"))
                    .color(ink())
                    .placeholder("例如 deepseek-chat", muted())
                    .on_edit(|s: &mut App| &mut s.ai_remote_model_edit)
                    .on_input_change(ai_fields_changed),
            )
            .child(
                text("API Key")
                    .font(label_style(12.5, 500.0))
                    .color(ink()),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .flex_wrap()
                    .items_center()
                    .child(
                        text_input(&s.ai_api_key_edit, label_style(13.5, 400.0))
                            .key("ai-api-key")
                            .label("API Key（隐藏显示）")
                            .w(300.0)
                            .h(38.0)
                            .single_line()
                            .secure()
                            .padding(10.0)
                            .radius(8.0)
                            .fill(c("#fbf8f3"))
                            .color(ink())
                            .placeholder(key_placeholder, muted())
                            .on_edit(|s: &mut App| &mut s.ai_api_key_edit)
                            .on_input_change(sync_input),
                    )
                    .child(
                        primary("ai-save-key", "加密保存 Key").on_press(
                            |s: &mut App, _tx: &mut Tx| {
                                s.sync_backing_from_edits();
                                let key = s.ai_api_key_input.trim().to_string();
                                if key.is_empty() {
                                    s.ai_status = Some((
                                        "请输入 API Key；如需保留现有凭据请留空。".into(),
                                        false,
                                    ));
                                } else {
                                    match imee_core::ai::save_ai_api_key(&s.paths, &key) {
                                        Ok(()) => {
                                            s.ai_api_key_input.clear();
                                            s.ai_api_key_edit.replace_text(String::new());
                                            s.ai_api_key_saved = true;
                                            s.ai_status = Some((
                                                "API Key 已通过 Windows DPAPI 加密保存。".into(),
                                                true,
                                            ));
                                        }
                                        Err(e) => {
                                            s.ai_status = Some((format!("保存凭据失败：{e}"), false));
                                        }
                                    }
                                }
                            },
                        ),
                    )
                    .child(if s.ai_api_key_saved {
                        danger("ai-delete-key", "删除已保存 Key").on_press(
                            |s: &mut App, _tx: &mut Tx| {
                                match imee_core::ai::save_ai_api_key(&s.paths, "") {
                                    Ok(()) => {
                                        s.ai_api_key_input.clear();
                                        s.ai_api_key_edit.replace_text(String::new());
                                        s.ai_api_key_saved = false;
                                        s.ai_status =
                                            Some(("已删除保存的 API Key。".into(), true));
                                    }
                                    Err(e) => {
                                        s.ai_status =
                                            Some((format!("删除凭据失败：{e}"), false));
                                    }
                                }
                            },
                        )
                    } else {
                        el().h(0.0)
                    }),
            )
            .child(
                text(if s.ai_api_key_saved {
                    "凭据状态：已加密保存（仅当前 Windows 用户可解密，不写日志、不显示明文）。"
                } else {
                    "凭据状态：未保存。远程请求会在 AI 面板显示认证错误，不会自动改用其他供应商。"
                })
                .key("ai-credential-status")
                .font(label_style(11.5, 500.0))
                .color(if s.ai_api_key_saved { green() } else { amber() })
                .w_full()
                .wrap(),
            );
    }
    let main_hotkey_label = if s.recording_ai_hotkey == 1 {
        RECORDING_PROMPT
    } else {
        ai.hotkey.as_str()
    };
    let translate_hotkey_label = if s.recording_ai_hotkey == 2 {
        RECORDING_PROMPT
    } else {
        ai.translate_hotkey.as_str()
    };
    let hotkeys = col()
        .w_full()
        .gap(7.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    text("AI 主快捷键（打开统一面板）")
                        .font(label_style(13.5, 650.0))
                        .color(ink()),
                )
                .child(
                    button("ai-hotkey-record", main_hotkey_label)
                        .fill(accent_soft())
                        .on_press(|s: &mut App, _tx: &mut Tx| {
                            s.recording_ai_hotkey = 1;
                            s.recording_hotkey = false;
                            s.hotkey_capture_down = false;
                        }),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    text("明确翻译快捷键（中英互译）")
                        .font(label_style(13.5, 650.0))
                        .color(ink()),
                )
                .child(
                    button("ai-translate-hotkey-record", translate_hotkey_label)
                        .fill(accent_soft())
                        .on_press(|s: &mut App, _tx: &mut Tx| {
                            s.recording_ai_hotkey = 2;
                            s.recording_hotkey = false;
                            s.hotkey_capture_down = false;
                        }),
                ),
        );
    let mut body = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "AI 写作助手",
            "统一 AI 面板 · 供应商中立 · 默认本地 LM Studio，也可明确配置 DeepSeek 等官方 API。AI 与本地语音识别彼此独立。",
            s.ping.is_some(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(8.0)
                .child(section("写作助手"))
                .child(
                    check(
                        "ai-enabled",
                        "启用 AI 写作助手（独立于语音输入）",
                        ai.enabled,
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.settings.ai.enabled = !s.settings.ai.enabled;
                        s.save_and_broadcast();
                    }),
                )
                .child(hint("按 AI 主快捷键打开一个可聚焦的文字面板：可以直接打字、粘贴原文或让语音填入指令；也可以点明确动作。结果先流式预览，确认后才走稳定提交协议。没有配置或关闭 AI 不影响 Rime 正常打字和本地听写。"))
                .child(
                    check(
                        "ai-capture-fallback",
                        "兼容捕获：只读 UI Automation 读不到选区时，允许临时模拟 Ctrl+C 并恢复纯文本剪贴板",
                        ai.capture_clipboard_fallback,
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.settings.ai.capture_clipboard_fallback =
                            !s.settings.ai.capture_clipboard_fallback;
                        s.save_and_broadcast();
                    }),
                )
                .child(hint("默认关闭。启用后仅对非受保护的普通选区生效；若原剪贴板含图片、文件或富文本格式则拒绝覆盖，遇到密码/受保护控件始终不读取。捕获的过程与结果会写入 ai-host 诊断状态，不记录正文。"))
                .child(hotkeys)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .child(
                            primary("ai-show", "启动/显示 AI 面板")
                                .on_press(|s: &mut App, _tx: &mut Tx| s.launch_ai_panel()),
                        )
                        .child(
                            button("ai-wake", "唤醒后台语音服务")
                                .on_press(|s: &mut App, _tx: &mut Tx| s.start_voice_resident_service()),
                        ),
                ),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(9.0)
                .child(section("模型供应商与路由"))
                .child(hint("默认本地 LM Studio（OpenAI 兼容本机接口）；只有你在这里选择远程官方 API 并配置凭据后，AI 结果请求才会发送到该远程地址。远程失败不会偷偷回退到另一个厂商。"))
                .child(provider)
                .child(server)
                .child(slider_control(
                    "ai-temperature-slider",
                    "生成温度（越低越稳定）",
                    ai.temperature,
                    0.0,
                    1.2,
                    0.01,
                    false,
                    format!("{:.2}", ai.temperature),
                    set_ai_temperature,
                ))
                .child(slider_control(
                    "ai-max-tokens-slider",
                    "最大输出 Token",
                    ai.max_tokens as f32,
                    256.0,
                    8192.0,
                    256.0,
                    false,
                    format!("{} Token", ai.max_tokens),
                    set_ai_max_tokens,
                )),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(7.0)
                .child(section("统一入口与明确动作"))
                .child(
                    text(format!(
                        "一个 AI 主入口 + 可选明确动作键：\n• {} 打开统一面板，可直接打字、粘贴、语音或选择动作。\n• {} 明确进入中英翻译：选中中文默认译为英文，选中英文默认译为中文；未选中时在面板输入原文。\n• 润色、精简、更正式、生成回复、解释／问答、整理结构、续写均在面板内一键选择，无需写提示词。\n• 改写类动作预览后替换原文；生成回复只插入草稿、绝不自动发送；解释默认作为信息卡复制，不改原文。",
                        ai.hotkey, ai.translate_hotkey
                    ))
                    .font(label_style(12.0, 400.0))
                    .color(ink())
                    .w_full()
                    .wrap(),
                )
                .child(hint("AI 与语音输出统一经目标寻址的稳定提交协议：原生 TSF 文档或 Imee 应用内输入框确认写入后才报告成功；没有原生接收器的目标只尝试明确标注的兼容键入，不声称已确认写入。模型适配器不能直接操作 TSF、窗口或剪贴板提交。")),
        ));
    if let Some((message, ok)) = &s.ai_status {
        body = body.child(banner(message, *ok, false));
    }
    body
}

fn diagnostics_page(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let mut body = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "运行诊断",
            "检查词库来源、运行时、工作区、引擎和 TSF 注册。所有信息都来自真实文件与进程。",
            s.ping.is_some(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(9.0)
                .child(section("引擎服务"))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .child(
                            primary("diag-start", "启动引擎")
                                .on_press(|s: &mut App, _tx: &mut Tx| s.start_engine()),
                        )
                        .child(
                            button("diag-stop", "停止引擎")
                                .on_press(|s: &mut App, _tx: &mut Tx| s.stop_engine()),
                        )
                        .child(button("diag-refresh", "刷新状态").on_press(
                            |s: &mut App, _tx: &mut Tx| {
                                s.refresh();
                                s.toast = Some(("状态已刷新。".into(), true));
                            },
                        )),
                )
                .child(match &s.ping {
                    Some((pid, ready, _)) => banner(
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
                    None => banner(
                        "引擎服务未运行。部署成功后会自动启动，也可以点击「启动引擎」。",
                        false,
                        true,
                    ),
                }),
        ));
    if busy {
        body = body.child(banner(&format!("{} 正在处理…", s.task_label), true, true));
    }
    if let Some((message, ok)) = &s.toast {
        body = body.child(banner(message, *ok, false));
    }
    let mut info = col().w_full().gap(6.0).child(section("配置与运行时"));
    for (name, value) in [
        ("配置目录", s.paths.home.display().to_string()),
        ("设置文件", s.paths.settings.display().to_string()),
        ("只读镜像 / 工作区", s.paths.workspace.display().to_string()),
        ("日志目录", s.paths.logs.display().to_string()),
        ("万象来源", s.path_text.clone()),
    ] {
        info = info.child(
            text(format!("{name}：{value}"))
                .font(label_style(12.0, 400.0).mono())
                .color(ink())
                .w_full()
                .wrap()
                .selectable(true),
        );
    }
    info = match &s.runtime {
        Ok(rt) => info
            .child(
                text(format!("rime.dll 正常 · {}", rt.dll.display()))
                    .font(label_style(12.0, 500.0))
                    .color(green())
                    .wrap(),
            )
            .child(
                text(format!("共享数据 · {}", rt.shared_data_dir.display()))
                    .font(label_style(12.0, 500.0))
                    .color(green())
                    .wrap(),
            ),
        Err(error) => info.child(banner(&format!("Rime 运行库不可用：{error}"), false, true)),
    };
    body = body.child(panel(info));
    let mut report = col().w_full().gap(8.0).child(section("最近一次部署"));
    report = match &s.report {
        Some(r) => report
            .child(banner(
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
                false,
            ))
            .child(hint(format!(
                "运行库：{} · 日志 {} 个 · 警告 {} 条 · 错误 {} 条",
                r.runtime,
                r.log_files.len(),
                r.warnings.len(),
                r.errors.len()
            ))),
        None => report.child(banner(
            "尚无部署记录。请先在「万象词库」部署。",
            false,
            true,
        )),
    };
    report = report
        .child(hint(format!("TSF 组件：{}", if s.tsf_registered { "已注册到当前用户" } else { "尚未注册" })))
        .child(row().gap(8.0).flex_wrap().child(button("diag-register", "注册 TSF 组件").on_press(|s: &mut App, _tx: &mut Tx| s.register_tsf())).child(button("diag-copy", "复制诊断摘要").on_press(|s: &mut App, tx: &mut Tx| {
            let summary = format!(
                "Imee v{} · {}\nhome={}\nwanxiang={}\nruntime={}\nengine={}\ntsf_registered={}\nreport={}",
                imee_core::VERSION,
                std::env::consts::OS,
                s.paths.home.display(),
                s.path_text,
                if s.runtime.is_ok() { "ready" } else { "unavailable" },
                if s.ping.is_some() { "online" } else { "stopped" },
                s.tsf_registered,
                s.report.as_ref().map(|r| format!("{} ms, success={}", r.duration_ms, r.success)).unwrap_or_else(|| "none".into()),
            );
            tx.copy(summary);
            s.toast = Some(("诊断摘要已复制到剪贴板。".into(), true));
        })));
    body.child(panel(report))
}

fn view(s: &App, _cx: &mut Cx<App>) -> El {
    let content = match s.page {
        Page::General => general_page(s),
        Page::Library => library_page(s),
        Page::Menus => menus_page(s),
        Page::Appearance => appearance_page(s),
        Page::Voice => voice_page(s),
        Page::Ai => ai_page(s),
        Page::Diagnostics => diagnostics_page(s),
    };
    let mut main_col = col()
        .key("settings-main")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .padding(28.0)
        .gap(10.0)
        .fill(bg());
    if let Some((message, ok)) = &s.toast {
        if s.page != Page::Diagnostics {
            main_col = main_col.child(banner(message, *ok, false));
        }
    }
    main_col = main_col.child(
        col()
            .key("settings-page-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(content)
            .child(el().h(22.0)),
    );
    row()
        .key("settings-root")
        .w_full()
        .h_full()
        .fill(bg())
        .child(sidebar(s))
        .child(main_col)
}

pub(super) fn run() {
    let mut spec = AppSpec::<App>::new(
        "Imee · 万象输入法",
        (1100.0, 720.0),
        || unreachable!(),
        view,
    );
    spec.min_size = Some((920.0, 620.0));
    spec.poll = Some(rune_poll);
    rune::App::new(spec)
        .init(App::new)
        .on_key_capture(on_key_capture)
        .on_key_up_capture(on_key_up_capture)
        .run();
}

#[cfg(test)]
mod rune_headless_tests {
    //! Agent-friendly UI regressions. These are ordinary `cargo test` tests:
    //! no desktop window, foreground focus, OS screenshot, or real user home.
    //! Rune lays out the production view, synthesizes pointer/keyboard input,
    //! runs the production poll hook, and exposes observable state + disk.

    use super::*;

    const WIDTH: f32 = 1100.0;
    // Deliberately taller than any page so a test can synthesize clicks on
    // every control without coupling the test to scroll animation timing.
    // The production window (1100x720) scrolls normally.
    const HEIGHT: f32 = 2600.0;

    fn isolated_app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().expect("temp home");
        let paths = AppPaths::new(dir.path().join("imee-home"));
        let settings = Settings {
            // Never inspect or touch the machine's real Wanxiang checkout.
            wanxiang_path: Some(dir.path().join("no-wanxiang-here")),
            candidate_font: None,
            candidate_font_path: None,
            ..Settings::default()
        };
        paths
            .save_settings(&settings)
            .expect("seed isolated settings");
        let mut app = App::new_for(paths);
        app.path_edit = TextEdit::new(app.path_text.clone());
        (dir, app)
    }

    fn spec() -> AppSpec<App> {
        let mut spec = AppSpec::<App>::new(
            "Imee settings test",
            (WIDTH, HEIGHT),
            || unreachable!(),
            view,
        );
        spec.poll = Some(rune_poll);
        spec
    }

    fn runtime(app: App) -> rune::Runtime<App> {
        let mut rt = rune::App::new(spec())
            .init(move || app)
            .on_key_capture(on_key_capture)
            .on_key_up_capture(on_key_up_capture)
            .headless_runtime((WIDTH, HEIGHT), rune::Env::new(false, 1.0));
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        rt
    }

    fn persisted(rt: &rune::Runtime<App>) -> Settings {
        serde_json::from_str(&std::fs::read_to_string(&rt.state.paths.settings).unwrap()).unwrap()
    }

    #[test]
    fn all_pages_and_sidebar_navigation_render_without_a_desktop_window() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Library;
        let mut rt = runtime(app);
        assert!(rt.find("settings-sidebar").is_some());
        assert!(rt.find("settings-main").is_some());
        for (key, page, marker) in [
            ("nav-01", Page::General, "general-capslock"),
            ("nav-02", Page::Library, "library-path"),
            ("nav-03", Page::Menus, "menus-usage"),
            ("nav-04", Page::Appearance, "candidate-preview"),
            ("nav-05", Page::Voice, "voice-enabled"),
            ("nav-06", Page::Ai, "ai-provider-local"),
            ("nav-07", Page::Diagnostics, "diag-refresh"),
        ] {
            rt.click(key);
            assert_eq!(rt.state.page, page, "{key} must select {page:?}");
            assert!(
                rt.find(marker).is_some(),
                "{marker} must render on {page:?}"
            );
        }
    }

    #[test]
    fn appearance_font_preview_loads_a_real_system_font_and_filters_picker() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        // The first poll resolved Microsoft YaHei UI from the real system files.
        assert!(rt.state.preview_font_ok, "{}", rt.state.preview_font_info);
        assert!(
            rt.state
                .preview_font_info
                .starts_with("预览字体：Microsoft YaHei UI · ")
        );
        assert!(rt.state.preview_font_family.is_some());
        rt.click("font-picker-toggle");
        assert!(rt.state.font_picker_open);
        rt.click("font-filter");
        rt.paste("Consolas");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.font_filter, "Consolas");
        assert_eq!(rt.state.font_filter_edit.text, "Consolas");
        assert!(rt.find("font-choice-0").is_some(), "Consolas choice");
        rt.click("font-choice-0");
        assert_eq!(
            rt.state.settings.candidate_font.as_deref(),
            Some("Consolas")
        );
        assert!(rt.state.settings.candidate_font_path.is_none());
        assert!(!rt.state.font_picker_open);
        rt.frame(1.0 / 60.0);
        let saved = persisted(&rt);
        assert_eq!(saved.candidate_font.as_deref(), Some("Consolas"));
        assert!(
            rt.state.preview_font_info.contains("Consolas"),
            "{}",
            rt.state.preview_font_info
        );
        assert!(rt.state.preview_font_ok);
    }

    #[test]
    fn private_font_file_is_registered_for_preview_and_missing_file_falls_back() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let system_font = imee_fonts::resolve_system_font_file("Consolas")
            .expect("Windows test host has Consolas");
        let copy = app.paths.home.join("imported-consolas.ttf");
        std::fs::create_dir_all(&app.paths.home).unwrap();
        std::fs::copy(&system_font, &copy).unwrap();
        app.settings.candidate_font = Some("Consolas".into());
        app.settings.candidate_font_path = Some(copy.display().to_string());
        let mut rt = runtime(app);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.preview_font_ok, "{}", rt.state.preview_font_info);
        assert!(rt.state.preview_font_info.contains("imported-consolas.ttf"));
        // A subsequently selected missing private face must not keep showing
        // the previous successful face.
        rt.state.settings.candidate_font_path = Some(
            rt.state
                .paths
                .home
                .join("not-there.ttf")
                .display()
                .to_string(),
        );
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.preview_font_ok);
        assert!(rt.state.preview_font_family.is_none());
        assert!(rt.state.preview_font_info.contains("暂不可用"));
        assert!(
            rt.state
                .preview_font_info
                .contains("候选文字已回退到界面字体")
        );
    }

    #[test]
    fn appearance_controls_persist_scale_and_comments_and_preview_honours_them() {
        const DT: f64 = 1.0 / 60.0;
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        assert_eq!(rt.state.settings.candidate_scale, 1.0);
        let (rect, _) = rt.presented("scale-slider").expect("scale slider laid out");
        let x25 = rect[0] + rect[2] * 0.25;
        let x75 = rect[0] + rect[2] * 0.75;
        let y = rect[1] + rect[3] * 0.5;
        // Pressing the track jumps to that position (the egui Slider behavior).
        rt.pointer_move(x25, y);
        rt.pointer_down(x25, y);
        rt.frame(DT);
        let pressed = rt.state.settings.candidate_scale;
        assert!(
            (pressed - 0.95).abs() < 0.04,
            "track pressed at 25%: {pressed}"
        );
        rt.pointer_move(x75, y);
        rt.frame(DT);
        let dragged = rt.state.settings.candidate_scale;
        assert!(
            dragged > pressed + 0.15,
            "dragging must change the real setting: {pressed} -> {dragged}"
        );
        // Escape cancels the gesture and restores its starting value.
        rt.key(rune::KeyEvent::from(rune::Key::Escape));
        rt.frame(DT);
        rt.pointer_up(x75, y);
        rt.frame(DT);
        assert!((rt.state.settings.candidate_scale - 1.0).abs() < 0.001);
        // Click centers the slider; Right is handled by on_step (5% increment).
        rt.click("scale-slider");
        let clicked = rt.state.settings.candidate_scale;
        assert!((0.8..=1.4).contains(&clicked));
        rt.key(rune::KeyEvent::from(rune::Key::Right));
        rt.frame(DT);
        let stepped = rt.state.settings.candidate_scale;
        assert!((stepped - clicked - 0.05).abs() < 0.001 || ((stepped - 1.4).abs() < 0.001));
        rt.click("show-comments");
        assert!(!rt.state.settings.show_comments);
        rt.frame(DT);
        let saved = persisted(&rt);
        assert!((saved.candidate_scale - stepped).abs() < 0.001);
        assert!(!saved.show_comments);
        assert!(rt.find("candidate-preview").is_some());
    }

    #[test]
    fn ai_provider_temperature_and_remote_fields_update_through_rune_editors() {
        const DT: f64 = 1.0 / 60.0;
        let (_dir, mut app) = isolated_app();
        app.page = Page::Ai;
        let mut rt = runtime(app);
        // Real draggable temperature slider, then keyboard step (0.01).
        rt.click("ai-temperature-slider");
        let centered = rt.state.settings.ai.temperature;
        assert!(
            (centered - 0.6).abs() < 0.03,
            "temperature center {centered}"
        );
        rt.key(rune::KeyEvent::from(rune::Key::Right));
        rt.frame(DT);
        let stepped = rt.state.settings.ai.temperature;
        assert!(
            (stepped - centered - 0.01).abs() < 0.001,
            "{centered} -> {stepped}"
        );
        // Drag beyond the right edge: clamp to egui's 1.2 maximum, not 2.0.
        let (rect, _) = rt.presented("ai-temperature-slider").unwrap();
        let y = rect[1] + rect[3] * 0.5;
        rt.pointer_move(rect[0] + rect[2] * 0.5, y);
        rt.pointer_down(rect[0] + rect[2] * 0.5, y);
        rt.frame(DT);
        rt.pointer_move(rect[0] + rect[2] + 200.0, y);
        rt.frame(DT);
        rt.pointer_up(rect[0] + rect[2] + 200.0, y);
        rt.frame(DT);
        assert_eq!(rt.state.settings.ai.temperature, 1.2);
        // Token slider has 256..8192 in steps of 256 (previously the buttons
        // allowed an incompatible 65536 ceiling).
        rt.click("ai-max-tokens-slider");
        let tokens = rt.state.settings.ai.max_tokens;
        assert!((256..=8192).contains(&tokens) && (tokens - 256) % 256 == 0);
        rt.click("ai-provider-remote");
        assert_eq!(rt.state.settings.ai.provider, "openai");
        // Text editing goes through Rune's real TextEdit and syncs to settings.
        rt.click("ai-remote-model");
        rt.key(rune::KeyEvent {
            key: rune::Key::End,
            mods: rune::Mods::NONE,
        });
        rt.frame(1.0 / 60.0);
        rt.paste("-v2");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.ai_remote_model_edit.text, "deepseek-chat-v2");
        assert_eq!(rt.state.settings.ai.remote_model, "deepseek-chat-v2");
        rt.click("ai-remote-url");
        rt.key(rune::KeyEvent {
            key: rune::Key::End,
            mods: rune::Mods::NONE,
        });
        rt.frame(DT);
        rt.paste("/v9");
        rt.frame(DT);
        assert_eq!(
            rt.state.settings.ai.remote_url,
            "https://api.deepseek.com/v9"
        );
        let saved = persisted(&rt);
        assert_eq!(saved.ai.provider, "openai");
        assert_eq!(saved.ai.temperature, 1.2);
        assert_eq!(saved.ai.max_tokens, tokens);
        assert_eq!(saved.ai.remote_model, "deepseek-chat-v2");
        assert_eq!(saved.ai.remote_url, "https://api.deepseek.com/v9");
    }

    #[test]
    fn ai_api_key_is_masked_saved_and_only_offers_delete_when_credential_exists() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Ai;
        let mut rt = runtime(app);
        rt.click("ai-provider-remote");
        assert!(rt.find("ai-delete-key").is_none());
        rt.click("ai-api-key");
        rt.paste("sk-rune-headless-test");
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.ai_api_key_edit.text, "sk-rune-headless-test");
        assert!(rt.state.ai_api_key_edit.is_secure());
        let tree = rt.accessibility_json().to_string();
        assert!(
            !tree.contains("sk-rune-headless-test"),
            "secure field must not expose plaintext to accessibility"
        );
        rt.click("ai-save-key");
        assert!(rt.state.ai_api_key_saved);
        assert!(rt.state.ai_api_key_edit.text.is_empty());
        assert!(
            rt.state.ai_api_key_edit.is_secure(),
            "clearing must retain secure mode"
        );
        assert_eq!(
            rt.state.ai_status.as_ref().unwrap().0,
            "API Key 已通过 Windows DPAPI 加密保存。"
        );
        assert_eq!(
            imee_core::ai::load_ai_api_key(&rt.state.paths).as_deref(),
            Some("sk-rune-headless-test")
        );
        assert!(
            !std::fs::read_to_string(&rt.state.paths.settings)
                .unwrap()
                .contains("sk-rune-headless-test")
        );
        assert!(
            rt.find("ai-delete-key").is_some(),
            "delete only exists after save"
        );
        rt.click("ai-delete-key");
        assert!(!rt.state.ai_api_key_saved);
        assert_eq!(
            rt.state.ai_status.as_ref().unwrap().0,
            "已删除保存的 API Key。"
        );
        assert!(imee_core::ai::load_ai_api_key(&rt.state.paths).is_none());
        assert!(rt.find("ai-delete-key").is_none());
    }

    #[test]
    fn voice_settings_expose_every_slider_and_persist_edits_like_egui() {
        const DT: f64 = 1.0 / 60.0;
        let (_dir, mut app) = isolated_app();
        app.page = Page::Voice;
        let mut rt = runtime(app);
        for key in [
            "voice-threads-slider",
            "voice-max-seconds-slider",
            "voice-soft-endpoint-slider",
            "voice-hard-endpoint-slider",
            "voice-max-utterance-slider",
            "voice-speech-rms-slider",
        ] {
            assert!(rt.find(key).is_some(), "{key} must be rendered");
        }
        // Thread count: 1..=16, integer.
        let (rect, _) = rt.presented("voice-threads-slider").unwrap();
        let y = rect[1] + rect[3] * 0.5;
        rt.pointer_move(rect[0] + rect[2] * 0.5, y);
        rt.pointer_down(rect[0] + rect[2] * 0.5, y);
        rt.frame(DT);
        rt.pointer_move(rect[0] + rect[2] + 200.0, y);
        rt.frame(DT);
        rt.pointer_up(rect[0] + rect[2] + 200.0, y);
        rt.frame(DT);
        assert_eq!(rt.state.settings.voice.num_threads, 16);
        // RMS uses a logarithmic scale: a quarter of the track is near 0.005,
        // while the default linear midpoint would be ~0.041.
        let (rect, _) = rt.presented("voice-speech-rms-slider").unwrap();
        let y = rect[1] + rect[3] * 0.5;
        rt.pointer_move(rect[0] + rect[2] * 0.25, y);
        rt.pointer_down(rect[0] + rect[2] * 0.25, y);
        rt.frame(DT);
        rt.pointer_up(rect[0] + rect[2] * 0.25, y);
        rt.frame(DT);
        let rms = rt.state.settings.voice.speech_rms;
        assert!(
            (0.004..=0.008).contains(&rms),
            "logarithmic quarter point: {rms}"
        );
        assert!((0.002..=0.08).contains(&rms));
        // Soft pause >= 2000ms pushes hard pause to at least soft + 250ms.
        let (rect, _) = rt.presented("voice-soft-endpoint-slider").unwrap();
        let y = rect[1] + rect[3] * 0.5;
        rt.pointer_move(rect[0] + rect[2] * 0.65, y);
        rt.pointer_down(rect[0] + rect[2] * 0.65, y);
        rt.frame(DT);
        rt.pointer_up(rect[0] + rect[2] * 0.65, y);
        rt.frame(DT);
        let voice = rt.state.settings.voice.clone();
        assert!(voice.soft_endpoint_ms > 1600);
        assert!(voice.endpoint_silence_ms >= voice.soft_endpoint_ms + 250);
        // Model directory edits now persist to the effective engine's field.
        rt.click("voice-engine-sensevoice");
        assert_eq!(rt.state.settings.voice.engine, "sensevoice");
        rt.click("voice-model-dir");
        rt.key(rune::KeyEvent {
            key: rune::Key::End,
            mods: rune::Mods::NONE,
        });
        rt.frame(DT);
        rt.paste("-custom");
        rt.frame(DT);
        let expected_dir = rt
            .state
            .settings
            .voice
            .model_dir
            .clone()
            .expect("model dir persisted");
        assert!(expected_dir.to_string_lossy().ends_with("-custom"));
        rt.click("voice-default-model-dir");
        assert!(rt.state.settings.voice.model_dir.is_none());
        assert!(rt.state.settings.voice.streaming_model_dir.is_none());
        // Microphone device trims whitespace and blank maps to None.
        rt.click("voice-input-device");
        rt.paste("  阵列麦克风  ");
        rt.frame(DT);
        assert_eq!(
            rt.state.settings.voice.input_device.as_deref(),
            Some("阵列麦克风")
        );
        rt.frame(DT);
        let saved = persisted(&rt);
        assert_eq!(saved.voice.num_threads, 16);
        assert_eq!(saved.voice.speech_rms, rms);
        assert_eq!(saved.voice.soft_endpoint_ms, voice.soft_endpoint_ms);
        assert_eq!(saved.voice.endpoint_silence_ms, voice.endpoint_silence_ms);
        assert_eq!(saved.voice.engine, "sensevoice");
        assert!(saved.voice.model_dir.is_none());
        assert_eq!(saved.voice.input_device.as_deref(), Some("阵列麦克风"));
    }

    #[test]
    fn hotkey_recorders_normalize_persist_cancel_and_consume_auto_repeat() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Voice;
        let mut rt = runtime(app);
        rt.click("voice-hotkey-record");
        assert!(rt.state.recording_hotkey);
        // Invalid bare letter is consumed but does not bind or leak to widgets.
        rt.key(rune::KeyEvent::from(rune::Key::Text("g".into())));
        rt.frame(1.0 / 60.0);
        assert!(rt.state.recording_hotkey);
        assert_eq!(rt.state.settings.voice.hotkey, "Ctrl+Alt+V");
        rt.key_up(rune::KeyEvent::from(rune::Key::Text("g".into())));
        rt.frame(1.0 / 60.0);
        let chord = rune::KeyEvent {
            key: rune::Key::Command('g'),
            mods: rune::Mods {
                ctrl: true,
                alt: true,
                ..rune::Mods::NONE
            },
        };
        rt.key(chord.clone());
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.recording_hotkey);
        let bound = rt.state.settings.voice.hotkey.clone();
        assert_eq!(bound, "Ctrl+Alt+G");
        // The held key repeats while captured: no state leaks into page logic.
        rt.key(chord.clone());
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings.voice.hotkey, bound);
        rt.key_up(chord);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.hotkey_capture_down);
        // Esc cancels a pending recording without changing the setting.
        rt.click("voice-hotkey-record");
        rt.key(rune::KeyEvent::from(rune::Key::Escape));
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.recording_hotkey);
        assert_eq!(rt.state.settings.voice.hotkey, bound);
        assert_eq!(persisted(&rt).voice.hotkey, bound);
        // AI has two independent recorders; F9 requires no modifier.
        rt.click("nav-06");
        assert_eq!(rt.state.page, Page::Ai);
        rt.click("ai-hotkey-record");
        assert_eq!(rt.state.recording_ai_hotkey, 1);
        let f9 = rune::KeyEvent::from(rune::Key::Function(9));
        rt.key(f9.clone());
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings.ai.hotkey, "F9");
        rt.key_up(f9);
        rt.frame(1.0 / 60.0);
        rt.click("ai-translate-hotkey-record");
        assert_eq!(rt.state.recording_ai_hotkey, 2);
        let translate = rune::KeyEvent {
            key: rune::Key::Command('h'),
            mods: rune::Mods {
                ctrl: true,
                shift: true,
                ..rune::Mods::NONE
            },
        };
        rt.key(translate.clone());
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings.ai.translate_hotkey, "Ctrl+Shift+H");
        rt.key_up(translate);
        rt.frame(1.0 / 60.0);
        let saved = persisted(&rt);
        assert_eq!(saved.ai.hotkey, "F9");
        assert_eq!(saved.ai.translate_hotkey, "Ctrl+Shift+H");
        // Rune-only Ctrl+1..7 navigation was removed for egui parity.
        rt.key(rune::KeyEvent {
            key: rune::Key::Command('1'),
            mods: rune::Mods {
                ctrl: true,
                ..rune::Mods::NONE
            },
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.page, Page::Ai);
    }
}
