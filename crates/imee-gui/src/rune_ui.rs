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

pub(crate) mod theme_ui;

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

    pub(super) fn launch_ai_panel(&mut self) {
        // The resident Rune host must activate itself. Showing its HWND from
        // this process with Win32 ShowWindow bypasses Rune's internal window
        // state: the panel appears but its text fields/title bar stay inert.
        // Send a private wake to the host's hotkey-window message pump so it
        // performs handle.show()/focus() on its UI thread, exactly like the
        // working global-hotkey path. This is deliberately not a hotkey-open
        // event: it must not capture the settings window or clear a draft.
        #[cfg(windows)]
        {
            const MSG_SHOW_FROM_SETTINGS: u32 = 0x8000 + 0x41; // WM_APP + 0x41
            unsafe {
                if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
                    windows::core::w!("ImeeAiHotkeys.v1"),
                    windows::core::w!("Imee AI hotkeys"),
                ) {
                    if !hwnd.0.is_null() {
                        if windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            hwnd,
                            MSG_SHOW_FROM_SETTINGS,
                            windows::Win32::Foundation::WPARAM(0),
                            windows::Win32::Foundation::LPARAM(0),
                        )
                        .is_ok()
                        {
                            self.ai_status = Some(("已激活常驻 AI 面板。".into(), true));
                            return;
                        }
                    }
                }
            }
        }
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(platform_exe("imee-ai-host"))));
        let Some(exe) = exe.filter(|p| p.is_file()) else {
            self.ai_status = Some((
                format!(
                    "找不到 {}；请使用完整安装包。",
                    platform_exe("imee-ai-host")
                ),
                false,
            ));
            return;
        };
        let mut command = std::process::Command::new(&exe);
        command
            .arg("--show")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        background_command(&mut command);
        match command.spawn() {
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
    dirty |= theme_ui::sync_preview_backdrop(s);
    dirty |= theme_ui::sync_native_preview(s);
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
    if !cfg!(test) && s.page == Page::Appearance {
        // Reconcile native preview visibility with foreground/minimise state
        // even when no pointer event is arriving.
        tx.wake_after(Duration::from_millis(160));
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
    if s.recording_hotkey || s.recording_ai_hotkey != 0 || s.recording_menu_hotkey {
        if ev.key == rune::Key::Escape {
            s.recording_hotkey = false;
            s.recording_ai_hotkey = 0;
            s.recording_menu_hotkey = false;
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
            } else if s.recording_ai_hotkey == 2 {
                s.settings.ai.translate_hotkey = label;
            } else {
                s.settings.menu_hotkey = label;
            }
            s.recording_hotkey = false;
            s.recording_ai_hotkey = 0;
            s.recording_menu_hotkey = false;
            s.save_and_broadcast();
            tx.request_poll();
        }
        return true;
    }
    if s.theme_picker.is_some() && ev.key == rune::Key::Escape {
        s.theme_picker = None;
        tx.instant();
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

/// A checkbox that only occupies its own tick (no full-width label row), so
/// it can share a horizontal line with a schema name and its action buttons.
fn compact_check(key: impl Into<String>, label: impl Into<String>, checked: bool) -> El {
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
        .label(label)
        .checked(checked)
        .focusable(true)
        .w_fit()
        .items_center()
        .px(2.0)
        .py(2.0)
        .child(tick)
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

fn page_header(
    title: &'static str,
    subtitle: &'static str,
    ping: Option<&(u32, bool, String)>,
) -> El {
    let (status, bgc, fg) = match ping {
        Some((_, true, _)) => ("● 引擎在线", green_soft(), green()),
        Some((_, false, _)) => ("● 引擎未就绪", amber_soft(), amber()),
        None => ("○ 引擎未启动", secondary_bg(), muted()),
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
                text("基于 librime 的个人自用输入法")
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
            s.ping.as_ref(),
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
                .child(hint("开启（推荐）：每次按 CapsLock 在中文和英文直输间切换，对应 Rime 的 good_old_caps_lock: false。关闭：CapsLock 只控制大写，Shift 负责中英文切换。修改后由 Imee 自己生成托管补丁并重新部署，已打开的应用由引擎热加载，无需重装或重开应用。"))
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
            text(format!("◌ {}", s.task_label))
                .font(label_style(12.5, 500.0))
                .color(accent()),
        );
    }
    body
}

fn library_path_changed(s: &mut App, _tx: &mut Tx) {
    s.path_text = s.path_edit.text.clone();
    s.toast = None;
    if !s.path_text.is_empty() {
        s.need_inspect = false;
        s.inspection =
            inspect_source(&PathBuf::from(s.path_text.trim())).map_err(|error| error.to_string());
        s.refresh_schema_dictionaries();
    } else {
        s.need_inspect = true;
    }
}

fn library_path_submitted(s: &mut App, _tx: &mut Tx) {
    s.path_text = s.path_edit.text.clone();
    s.need_inspect = false;
    s.inspection =
        inspect_source(&PathBuf::from(s.path_text.trim())).map_err(|error| error.to_string());
    s.refresh_schema_dictionaries();
}

fn library_default_hint() -> String {
    std::env::var("APPDATA")
        .map(|path| PathBuf::from(path).join("Rime").display().to_string())
        .unwrap_or_default()
}

fn upstream_option(key: String, title: String, subtitle: String, selected: bool) -> El {
    let base = col()
        .key(key)
        .role("button")
        .label(format!("{title} — {subtitle}"))
        .focusable(true)
        .press_on_return()
        .w_full()
        .gap(2.0)
        .padding(9.0)
        .radius(7.0)
        .fill(if selected {
            accent_soft()
        } else {
            c("#fbf8f3")
        })
        .border(1.0, if selected { accent() } else { line() });
    base.child(
        text(title)
            .font(label_style(12.5, if selected { 650.0 } else { 500.0 }))
            .color(if selected { accent() } else { ink() }),
    )
    .child(
        text(subtitle)
            .font(label_style(11.0, 400.0))
            .color(muted())
            .w_full()
            .wrap(),
    )
}

fn stat_tile(title: &'static str, value: String, subtitle: String, accent_color: Color) -> El {
    col()
        .grow(1.0)
        .min_w(150.0)
        .gap(3.0)
        .padding(12.0)
        .radius(8.0)
        .fill(bg())
        .border(1.0, line())
        .child(text(title).font(label_style(11.5, 500.0)).color(muted()))
        .child(
            text(value)
                .font(label_style(23.0, 700.0))
                .color(accent_color),
        )
        .child(
            text(subtitle)
                .font(label_style(11.0, 400.0))
                .color(muted())
                .wrap(),
        )
}

fn inspection_panel(info: &SourceInspection) -> El {
    let counts = &info.counts;
    let mut card_el = col()
        .key("library-inspection-card")
        .w_full()
        .gap(11.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .flex_wrap()
                .child(
                    row()
                        .w_fit()
                        .px(9.0)
                        .py(4.0)
                        .radius(5.0)
                        .fill(green_soft())
                        .child(text("已识别").font(label_style(12.0, 650.0)).color(green())),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        info.kind,
                        if info.edition.is_empty() {
                            "通用 Rime"
                        } else {
                            &info.edition
                        }
                    ))
                    .font(label_style(13.5, 600.0))
                    .color(ink()),
                )
                .child(
                    text(format!("{} 个 Rime 方案", counts.schema_files))
                        .font(label_style(12.0, 500.0))
                        .color(muted())
                        .grow(1.0),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(9.0)
                .flex_wrap()
                .child(stat_tile(
                    "方案文件",
                    counts.schema_files.to_string(),
                    "*.schema.yaml".into(),
                    navy(),
                ))
                .child(stat_tile(
                    "词典文件",
                    counts.dict_files.to_string(),
                    format!("{:.1} MiB · dicts/", counts.dict_bytes as f64 / 1048576.0),
                    accent(),
                ))
                .child(stat_tile(
                    "Lua 扩展",
                    counts.lua_files.to_string(),
                    if counts.has_lua_dir {
                        "lua/ 已就绪".into()
                    } else {
                        "未发现 lua/".into()
                    },
                    if counts.has_lua_dir { green() } else { amber() },
                ))
                .child(stat_tile(
                    "语法模型",
                    counts.grammar_files.to_string(),
                    if counts.grammar_files == 0 {
                        "未发现 .gram".into()
                    } else {
                        format!(
                            "{:.1} MiB · {}",
                            counts.grammar_bytes as f64 / 1048576.0,
                            counts
                                .grammar_names
                                .first()
                                .cloned()
                                .unwrap_or_else(|| ".gram".into())
                        )
                    },
                    if counts.grammar_files > 0 {
                        green()
                    } else {
                        amber()
                    },
                )),
        )
        .child(
            text("已发现方案")
                .font(label_style(13.0, 650.0))
                .color(ink()),
        );
    if info.schemas.is_empty() {
        card_el = card_el.child(hint("未发现可列出的方案。"));
    } else {
        let mut chips = row().w_full().gap(7.0).flex_wrap();
        for schema in &info.schemas {
            let label = if schema.switches > 0 {
                format!("{} · {} 组开关", schema.name, schema.switches)
            } else {
                schema.name.clone()
            };
            chips = chips.child(
                row()
                    .w_fit()
                    .px(9.0)
                    .py(5.0)
                    .radius(6.0)
                    .fill(if schema.role == "primary" {
                        accent_soft()
                    } else {
                        bg()
                    })
                    .border(1.0, line())
                    .child(
                        text(label)
                            .font(label_style(
                                11.5,
                                if schema.role == "primary" {
                                    600.0
                                } else {
                                    450.0
                                },
                            ))
                            .color(if schema.role == "primary" {
                                accent()
                            } else {
                                muted()
                            }),
                    ),
            );
        }
        card_el = card_el.child(chips);
    }
    if info.is_wanxiang {
        let tags = [
            ("原生 Rime 语法", true),
            ("递归 __include / __patch", true),
            ("Lua 扩展", counts.has_lua_dir),
            ("语法模型", counts.grammar_files > 0),
        ];
        let mut compatibility = row().w_full().gap(7.0).flex_wrap();
        for (label, ok) in tags {
            compatibility = compatibility.child(
                row()
                    .w_fit()
                    .px(8.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(if ok { green_soft() } else { amber_soft() })
                    .child(
                        text(format!("{} {label}", if ok { "●" } else { "○" }))
                            .font(label_style(11.0, 550.0))
                            .color(if ok { green() } else { amber() }),
                    ),
            );
        }
        card_el = card_el.child(compatibility);
    }
    for warning in &info.warnings {
        card_el = card_el.child(banner(warning, false, true));
    }
    card_el.child(hint("词库保护：万象源目录只读；Imee 在独立数据目录生成工作副本、写入方案菜单补丁并编译。大型词典、OpenCC 与语法模型在同盘时优先硬链接，不复制也不改动源文件。可选附加词库（如物种、诗词）请在「方案与菜单」中按方案启用；部署时会下载到 Imee 缓存并转换，不修改源目录。"))
}

fn library_success_card(report: &DeployReport, live_menu: Option<&MenuModel>) -> El {
    let mut card_el = col().key("library-success-card").w_full().gap(9.0).child(
        row()
            .w_full()
            .gap(10.0)
            .items_center()
            .flex_wrap()
            .child(
                row()
                    .w_fit()
                    .px(9.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(green_soft())
                    .child(
                        text("部署成功")
                            .font(label_style(12.0, 650.0))
                            .color(green()),
                    ),
            )
            .child(
                text(format!(
                    "耗时 {:.1} 秒  ·  librime {}",
                    report.duration_ms as f64 / 1000.0,
                    report
                        .probe
                        .as_ref()
                        .map(|probe| probe.version.as_str())
                        .unwrap_or("-")
                ))
                .font(label_style(12.0, 450.0))
                .color(muted()),
            ),
    );
    if let Some(probe) = &report.probe {
        let mut sample = row().w_full().gap(8.0).items_center().flex_wrap().child(
            text(format!("实时试打  {}", probe.sample_input))
                .font(label_style(12.0, 450.0))
                .color(muted()),
        );
        for (index, candidate) in probe.candidates.iter().enumerate() {
            let first = index == 0;
            sample = sample.child(
                row()
                    .w_fit()
                    .px(10.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(if first { accent() } else { bg() })
                    .child(
                        text(format!("{}. {}", index + 1, candidate))
                            .font(label_style(
                                if first { 16.0 } else { 13.5 },
                                if first { 700.0 } else { 450.0 },
                            ))
                            .color(if first { white() } else { ink() }),
                    ),
            );
        }
        sample = sample.child(
            row()
                .w_fit()
                .px(9.0)
                .py(5.0)
                .radius(5.0)
                .fill(if probe.lua_loaded {
                    green_soft()
                } else {
                    amber_soft()
                })
                .child(
                    text(if probe.lua_loaded {
                        "Lua 正常 · /wx 有响应"
                    } else {
                        "Lua 未确认"
                    })
                    .font(label_style(11.5, 650.0))
                    .color(if probe.lua_loaded { green() } else { amber() }),
                ),
        );
        card_el = card_el.child(sample);
    }
    card_el = card_el.child(el().w_full().h(1.0).fill(line())).child(
        text(format!(
            "已启用：{}  ·  镜像 {} 个文件（复用 {}，硬链接 {}，复制 {}）",
            report.enabled_schemas.join("、"),
            report.mirror.total_files,
            report.mirror.reused_files,
            report.mirror.linked_files,
            report.mirror.copied_files
        ))
        .font(label_style(12.0, 450.0))
        .color(muted())
        .w_full()
        .wrap(),
    );
    if let Some(menu) = live_menu {
        card_el = card_el.child(
            text(format!(
                "实时菜单：{} 个方案入口 · {} 组方案开关由 YAML 生成  ·  按 Ctrl+` 或右键候选窗呼出",
                menu.schemas.len(),
                menu.switches.len()
            ))
            .font(label_style(12.0, 500.0))
            .color(green())
            .w_full()
            .wrap(),
        );
    }
    card_el
}

fn library_upstream_card(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let source_dir = PathBuf::from(s.path_text.trim().trim_matches('"'));
    let managed = load_managed(&source_dir).ok().flatten();
    let installed_scheme = managed.as_ref().and_then(|install| install.scheme.clone());
    let scheme_mismatch = managed
        .as_ref()
        .is_some_and(|_| installed_scheme.as_deref() != Some(s.scheme.as_str()));
    let edition_label = imee_core::upstream::edition(&s.edition)
        .map(|edition| edition.label)
        .unwrap_or("选择官方发行版本");
    let edition_detail = imee_core::upstream::edition(&s.edition)
        .map(|edition| edition.detail)
        .unwrap_or("请选择一个官方版本以查看说明。");
    let mut card_el = col()
        .key("upstream-card")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(9.0)
                .items_center()
                .flex_wrap()
                .child(section("官方万象词库 · 下载与更新"))
                .child(if managed.is_some() {
                    row()
                        .w_fit()
                        .px(9.0)
                        .py(4.0)
                        .radius(5.0)
                        .fill(green_soft())
                        .child(text("Imee 托管").font(label_style(11.5, 650.0)).color(green()))
                } else {
                    el().h(0.0)
                }),
        )
        .child(hint("唯一上游：github.com/amzxyz/rime-wanxiang 的 GitHub Releases。方案包与必装 LTS 语法模型都会校验固定大小与 SHA-256；下载的发行包不执行任何脚本。"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .flex_wrap()
                .child(text("官方发行版本").font(label_style(12.5, 500.0)).color(ink()))
                .child(
                    button(
                        "upstream-edition-toggle",
                        format!("{edition_label}  {}", if s.edition_picker_open { "▴" } else { "▾" }),
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.edition_picker_open = !s.edition_picker_open;
                        s.scheme_picker_open = false;
                    }),
                )
                .child(text("基础双拼方案").font(label_style(12.5, 500.0)).color(ink()))
                .child(
                    button(
                        "upstream-scheme-toggle",
                        format!(
                            "{}  {}",
                            if s.scheme == "小鹤双拼" { "小鹤双拼（flypy）" } else { s.scheme.as_str() },
                            if s.scheme_picker_open { "▴" } else { "▾" }
                        ),
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.scheme_picker_open = !s.scheme_picker_open;
                        s.edition_picker_open = false;
                    }),
                ),
        );
    if s.edition_picker_open {
        let mut list = col()
            .key("upstream-edition-list")
            .w_full()
            .max_h(250.0)
            .gap(4.0)
            .padding(7.0)
            .radius(8.0)
            .fill(c("#fbf6ee"))
            .border(1.0, line())
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for (index, edition) in EDITIONS.iter().enumerate() {
            let id = edition.id;
            let suggested = suggested_scheme(id).to_string();
            list = list.child(
                upstream_option(
                    format!("upstream-edition-choice-{index}"),
                    edition.label.to_string(),
                    edition.detail.to_string(),
                    s.edition == id,
                )
                .on_press(move |s: &mut App, _tx: &mut Tx| {
                    s.edition = id.to_string();
                    // A manually chosen base scheme survives edition changes.
                    if !s.scheme_touched {
                        s.scheme = suggested.clone();
                    }
                    s.edition_picker_open = false;
                }),
            );
        }
        card_el = card_el.child(list);
    }
    if s.scheme_picker_open {
        let mut list = col()
            .key("upstream-scheme-list")
            .w_full()
            .max_h(230.0)
            .gap(4.0)
            .padding(7.0)
            .radius(8.0)
            .fill(c("#fbf6ee"))
            .border(1.0, line())
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for (index, scheme) in INPUT_SCHEMES.iter().enumerate() {
            let chosen = *scheme;
            let display = if chosen == "小鹤双拼" {
                "小鹤双拼（flypy）"
            } else {
                chosen
            };
            list = list.child(
                upstream_option(
                    format!("upstream-scheme-choice-{index}"),
                    display.to_string(),
                    if chosen == "小鹤双拼" {
                        "双拼基础方案（flypy）".into()
                    } else {
                        "双拼基础方案".into()
                    },
                    s.scheme == chosen,
                )
                .on_press(move |s: &mut App, _tx: &mut Tx| {
                    s.scheme = chosen.to_string();
                    s.scheme_touched = true;
                    s.scheme_picker_open = false;
                }),
            );
        }
        card_el = card_el.child(list);
    }
    let mut actions = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .items_center()
        .child(
            button("upstream-use-default", "使用默认托管目录")
                .disabled(busy)
                .opacity(if busy { 0.45 } else { 1.0 })
                .on_press(|s: &mut App, _tx: &mut Tx| {
                    let directory = default_managed_dir(&s.paths.home);
                    let text = directory.display().to_string();
                    s.path_text = text.clone();
                    s.path_edit.replace_text(text);
                    s.need_inspect = false;
                    s.inspection = inspect_source(&directory).map_err(|error| error.to_string());
                    s.toast = Some((
                        format!(
                            "已选择默认托管目录 {}。可检查官方版本或直接下载安装。",
                            directory.display()
                        ),
                        true,
                    ));
                }),
        )
        .child(
            button("upstream-check", "检查官方最新版本")
                .disabled(busy)
                .opacity(if busy { 0.45 } else { 1.0 })
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_upstream_check()),
        )
        .child(
            primary(
                "upstream-install",
                if managed.is_some() {
                    "从官方下载更新"
                } else {
                    "从官方下载并安装"
                },
            )
            .disabled(busy)
            .opacity(if busy { 0.45 } else { 1.0 })
            .on_press(|s: &mut App, _tx: &mut Tx| s.start_upstream_install()),
        );
    if managed.is_some() {
        actions = actions.child(
            button(
                "upstream-apply-scheme",
                if installed_scheme.as_deref() == Some(s.scheme.as_str()) {
                    "重新应用基础方案"
                } else {
                    "仅应用基础方案到本地"
                },
            )
            .disabled(busy)
            .opacity(if busy { 0.45 } else { 1.0 })
            .on_press(|s: &mut App, _tx: &mut Tx| s.start_apply_scheme()),
        );
    }
    card_el = card_el.child(actions);
    card_el = card_el.child(
        text(format!("{edition_label}：{edition_detail}"))
            .font(label_style(12.0, 500.0))
            .color(ink())
            .wrap(),
    );
    card_el = card_el.child(hint("建议选择默认托管目录或一个全新的目标目录。已有个人配置（例如 AppData\\Roaming\\Rime）不会被覆盖或改写；升级时保留你修改过的官方文件，其余文件按官方版本更新。"));
    if let Some(install) = &managed {
        card_el = card_el.child(
            text(format!(
                "已安装：{} · {} · 基础方案：{} · 发布于 {} · 语法模型 {}（{:.1} MiB）",
                imee_core::upstream::edition(&install.edition)
                    .map(|edition| edition.label)
                    .unwrap_or(&install.edition),
                install.release_tag,
                install
                    .scheme
                    .as_deref()
                    .unwrap_or("尚未初始化（0.1.9 旧配置）"),
                install
                    .published_at
                    .get(..10)
                    .unwrap_or(&install.published_at),
                install.grammar_tag,
                install.grammar_size as f64 / 1048576.0
            ))
            .font(label_style(12.0, 500.0))
            .color(green())
            .w_full()
            .wrap(),
        );
    }
    if scheme_mismatch {
        card_el = card_el.child(
            text(format!("基础方案「{}」尚未写入当前托管安装。点击「仅应用基础方案到本地」只会把基础映射写入自定义配置并重新部署，不会联网或重新下载；也可以直接下载官方更新。", s.scheme))
                .font(label_style(12.0, 550.0))
                .color(amber())
                .w_full()
                .wrap(),
        );
    }
    card_el = card_el.child(hint("提示：官方 Pro 包名里的“自然码辅助码／小鹤辅助码”指辅助码词典；官方完整包默认基础映射为自然码。若你用的小鹤双拼，请在基础方案选择并应用小鹤：例如「给/gei = gw」「挂/gua = gx」；自然码下则为「给 = gz」「挂 = gw」。"));
    if let Some(release) = &s.upstream_release {
        card_el = card_el.child(
            text(format!(
                "官方最新稳定版：{} · 发布于 {} · 必装 LTS 语法模型 {:.1} MiB（已校验 SHA-256）",
                release.tag,
                release
                    .published_at
                    .get(..10)
                    .unwrap_or(&release.published_at),
                release.grammar.size as f64 / 1048576.0
            ))
            .font(label_style(12.0, 550.0))
            .color(navy())
            .w_full()
            .wrap(),
        );
        if managed.is_some() {
            match imee_core::upstream::update_status(&source_dir, release) {
                Ok(Some(status)) if status.update_available => {
                    card_el = card_el.child(
                        text(format!("发现更新：{}", status.reasons.join("；")))
                            .font(label_style(12.0, 600.0))
                            .color(accent())
                            .w_full()
                            .wrap(),
                    );
                }
                Ok(Some(_)) => {
                    card_el = card_el.child(
                        text("已安装版本与官方最新版及语法模型摘要一致，无需更新。")
                            .font(label_style(12.0, 550.0))
                            .color(green())
                            .w_full()
                            .wrap(),
                    );
                }
                _ => {}
            }
        }
    }
    if let Some(error) = &s.upstream_error {
        card_el = card_el.child(
            text(format!("官方源：{error}"))
                .key("upstream-error")
                .font(label_style(12.0, 500.0))
                .color(red())
                .w_full()
                .wrap(),
        );
    }
    let upstream_activity = busy
        && (s.task_label.contains("官方")
            || s.task_label.contains("基础方案")
            || s.task_label.contains("托管目录"));
    if upstream_activity {
        card_el = card_el.child(
            text(format!("◌ {}", s.task_label))
                .font(label_style(12.0, 550.0))
                .color(accent()),
        );
    }
    panel(card_el)
}

fn github_token_panel(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let saved = s.github_token_saved;
    let verifying = busy && s.task_label.contains("GitHub PAT");
    let verify_failed = matches!(&s.github_token_status, Some((_, false)));
    let (state_text, state_color) = if saved && verifying {
        ("● 令牌已保存 · 正在向 GitHub 验证…", accent())
    } else if saved && verify_failed {
        ("● 令牌已保存 · 上次在线验证未通过", amber())
    } else if saved {
        ("● 已启用 PAT 鉴权 · 加密已保存", green())
    } else {
        ("● 当前匿名访问 · 60 次/小时/IP，共享出口容易限流", amber())
    };
    let can_save = !busy && !s.github_token_input.trim().is_empty();
    let mut panel_el = col()
        .key("github-token-panel")
        .w_full()
        .gap(8.0)
        .child(
            text(state_text)
                .key("github-token-state")
                .font(label_style(12.0, 600.0))
                .color(state_color),
        )
        .child(hint("GitHub PAT 完全可选：匿名访问官方 Releases 为 60 次/小时/IP；保存细粒度或经典令牌后提升到 5,000 次/小时并可下载 Release 资产。令牌用 Windows DPAPI 按当前用户加密，不写入 settings.json、日志、命令行或安装包。"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    text_input(&s.github_token_edit, label_style(12.5, 400.0).mono())
                        .key("github-token-input")
                        .label("GitHub 个人访问令牌（隐藏显示）")
                        .w(330.0)
                        .h(36.0)
                        .single_line()
                        .secure()
                        .disabled(busy)
                        .padding(9.0)
                        .radius(8.0)
                        .fill(c("#fbf8f3"))
                        .color(ink())
                        .placeholder(
                            if saved {
                                "已保存令牌；输入新 PAT 可替换（隐藏显示）"
                            } else {
                                "粘贴 ghp_… 或 github_pat_…（隐藏显示）"
                            },
                            muted(),
                        )
                        .on_edit(|s: &mut App| &mut s.github_token_edit)
                        .on_input_change(sync_input)
                        .on_submit(move |s: &mut App, _tx: &mut Tx| {
                            if !s.task_rx.is_some() && !s.github_token_input.trim().is_empty() {
                                s.save_github_token();
                            }
                        }),
                )
                .child(
                    primary(
                        "github-token-save",
                        if saved { "保存新令牌并验证" } else { "加密保存并验证" },
                    )
                    .disabled(!can_save)
                    .opacity(if can_save { 1.0 } else { 0.45 })
                    .on_press(|s: &mut App, _tx: &mut Tx| s.save_github_token()),
                )
                .child(if saved {
                    button("github-token-verify", "重新验证")
                        .disabled(busy)
                        .opacity(if busy { 0.45 } else { 1.0 })
                        .on_press(|s: &mut App, _tx: &mut Tx| s.start_github_token_verify())
                } else {
                    el().h(0.0)
                })
                .child(if saved {
                    danger("github-token-delete", "删除令牌")
                        .disabled(busy)
                        .opacity(if busy { 0.45 } else { 1.0 })
                        .on_press(|s: &mut App, _tx: &mut Tx| s.delete_github_token())
                } else {
                    el().h(0.0)
                }),
        );
    if verifying {
        panel_el = panel_el.child(
            text("◌ 正在向 GitHub 验证令牌并读取认证配额（只读检查）…")
                .font(label_style(12.0, 550.0))
                .color(accent()),
        );
    }
    if let Some((message, ok)) = &s.github_token_status {
        panel_el = panel_el.child(
            text(message.clone())
                .key("github-token-status")
                .font(label_style(12.0, if *ok { 500.0 } else { 550.0 }))
                .color(if *ok { green() } else { red() })
                .w_full()
                .wrap(),
        );
    }
    panel_el = panel_el.child(hint("细粒度令牌只需要对官方仓库的公共只读访问（Public repositories: Read-only；或仅选该仓库的 Contents: Read-only）；经典 PAT 无需勾选任何 scope。仅用于读取版本信息、配额和下载 Release，不会写入你的 GitHub 账户。")).child(
        row().w_fit().on_press(|_s: &mut App, tx: &mut Tx| {
            let _ = tx.open_url("https://github.com/settings/personal-access-tokens");
        }).child(
            text("打开 GitHub 令牌管理 ↗")
                .key("github-token-open")
                .font(label_style(12.0, 600.0))
                .color(accent()),
        ),
    );
    panel(panel_el)
}

fn library_page(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let mut body = col()
        .key("library-page")
        .w_full()
        .gap(14.0)
        .child(page_header(
            "连接你的万象词库",
            "使用本机已有方案（只读），或从万象官方仓库下载到指定目录并在这里检查更新。Imee 不会改动已有个人词库，也不会干扰官方小狼毫。",
            s.ping.as_ref(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(7.0)
                .child(section("万象词库路径"))
                .child(hint("指向直接包含 wanxiang_pro.schema.yaml、default.yaml、dicts/ 与 lua/ 的目录。"))
                .child(
                    row()
                        .w_full()
                        .gap(9.0)
                        .items_center()
                        .flex_wrap()
                        .child(
                            text_input(&s.path_edit, label_style(13.5, 400.0).mono())
                                .key("library-path")
                                .label("万象词库路径")
                                .grow(1.0)
                                .min_w(300.0)
                                .h(38.0)
                                .single_line()
                                .padding(10.0)
                                .radius(8.0)
                                .fill(c("#fbf8f3"))
                                .color(ink())
                                .placeholder("例如 C:\\Users\\你的名字\\AppData\\Roaming\\Rime", muted())
                                .on_edit(|s: &mut App| &mut s.path_edit)
                                .on_input_change(library_path_changed)
                                .on_submit(library_path_submitted),
                        )
                        .child(
                            primary("library-browse", "浏览文件夹…").on_press(
                                |s: &mut App, _tx: &mut Tx| {
                                    let mut dialog =
                                        rfd::FileDialog::new().set_title("选择万象词库根目录");
                                    if let Some(parent) =
                                        PathBuf::from(s.path_text.trim()).parent()
                                    {
                                        if parent.is_dir() {
                                            dialog = dialog.set_directory(parent);
                                        }
                                    }
                                    if let Some(folder) = dialog.pick_folder() {
                                        s.path_text = folder.display().to_string();
                                        s.path_edit.replace_text(s.path_text.clone());
                                        s.need_inspect = false;
                                        s.inspection = inspect_source(&folder)
                                            .map_err(|error| error.to_string());
                                        s.toast = None;
                                    }
                                },
                            ),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .flex_wrap()
                        .items_center()
                        .child(
                            button("library-reinspect", "重新检测").on_press(
                                |s: &mut App, _tx: &mut Tx| {
                                    s.path_text = s.path_edit.text.clone();
                                    s.inspection = inspect_source(&PathBuf::from(
                                        s.path_text.trim(),
                                    ))
                                    .map_err(|error| error.to_string());
                                    s.need_inspect = false;
                                },
                            ),
                        )
                        .child(if !s.path_text.is_empty()
                            && s.path_text != library_default_hint()
                        {
                            text("● 手动指定")
                                .font(label_style(11.5, 500.0))
                                .color(accent())
                        } else if !s.path_text.is_empty() {
                            text("● 自动检测到本机万象配置")
                                .font(label_style(11.5, 450.0))
                                .color(muted())
                        } else {
                            el().h(0.0)
                        }),
                ),
        ))
        .child(library_upstream_card(s))
        .child(github_token_panel(s));
    let target_path = PathBuf::from(s.path_text.trim().trim_matches('"'));
    let empty_target = target_path.is_dir()
        && std::fs::read_dir(&target_path)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
    match &s.inspection {
        Ok(info) if info.valid => {
            body = body.child(panel(inspection_panel(info)));
        }
        Ok(info) if empty_target => {
            body = body.child(
                col()
                    .key("library-empty-dir")
                    .w_full()
                    .gap(6.0)
                    .padding(18.0)
                    .radius(10.0)
                    .fill(amber_soft())
                    .border(1.0, c("#efd5a1"))
                    .child(
                        text("○ 空目录，等待安装万象词库")
                            .font(label_style(15.0, 700.0))
                            .color(amber()),
                    )
                    .child(hint(format!(
                        "{} 目前是空目录。点击上方「从官方下载并安装」后，Imee 会先下载并校验官方方案包及语法模型，全部通过后才写入这里并自动部署。",
                        target_path.display()
                    )))
                    .child(hint("空目录是首次安装的正常状态，不是配置错误。若下载失败，这里会保持为空，不会留下半成品；修复网络后直接重试即可，无需更换目录。")),
            );
        }
        Ok(info) => {
            let mut problem = col()
                .key("library-problem")
                .w_full()
                .gap(5.0)
                .padding(18.0)
                .radius(10.0)
                .fill(red_soft())
                .border(1.0, c("#e8b8b0"))
                .child(
                    text("× 无法使用这个目录")
                        .font(label_style(15.0, 700.0))
                        .color(red()),
                );
            for error in &info.errors {
                problem = problem.child(
                    text(format!("• {error}"))
                        .font(label_style(12.5, 500.0))
                        .color(red())
                        .wrap(),
                );
            }
            problem = problem.child(hint("请确认目录中直接解压了 amzxyz/rime-wanxiang 的 schemas、dicts/、lua/、opencc/ 与 .gram 等文件；不要只复制单个 YAML 或把多层压缩包留在目录里。"));
            body = body.child(problem);
        }
        Err(error) => {
            let problem = col()
                .key("library-problem")
                .w_full()
                .gap(5.0)
                .padding(18.0)
                .radius(10.0)
                .fill(red_soft())
                .border(1.0, c("#e8b8b0"))
                .child(text("× 尚未找到万象词库").font(label_style(15.0, 700.0)).color(red()))
                .child(text(error.clone()).font(label_style(12.5, 500.0)).color(red()).wrap())
                .child(hint("请确认目录中直接解压了 amzxyz/rime-wanxiang 的 schemas、dicts/、lua/、opencc/ 与 .gram 等文件；不要只复制单个 YAML 或把多层压缩包留在目录里。"));
            body = body.child(problem);
        }
    }
    let can_deploy = !busy && matches!(&s.inspection, Ok(info) if info.valid);
    let deploying = busy && s.task_label.contains("部署");
    body = body.child(
        row()
            .w_full()
            .gap(10.0)
            .flex_wrap()
            .items_center()
            .child(
                primary(
                    "library-deploy",
                    if deploying {
                        "正在部署并验证…"
                    } else {
                        "部署并启用输入  →"
                    },
                )
                .disabled(!can_deploy)
                .opacity(if can_deploy { 1.0 } else { 0.45 })
                .on_press(|s: &mut App, _tx: &mut Tx| s.start_deploy()),
            )
            .child(if busy {
                text(format!("◌ {}", s.task_label))
                    .font(label_style(12.5, 500.0))
                    .color(muted())
            } else if matches!(&s.inspection, Ok(info) if info.valid) {
                text("部署 = 生成工作副本 → 写入方案菜单补丁 → librime 编译 → 真实试打")
                    .font(label_style(12.0, 450.0))
                    .color(muted())
            } else {
                el().h(0.0)
            }),
    );
    if let Some((message, ok)) = &s.toast {
        body = body.child(banner(message, *ok, false));
    }
    if let Some(report) = &s.report {
        if report.success {
            body = body.child(panel(library_success_card(report, s.live_menu.as_ref())));
        }
    }
    body
}

/// Build the same style preview egui shows before a live engine is connected.
fn preview_menu(s: &App, catalog: &Catalog) -> MenuModel {
    let active = s
        .enabled
        .first()
        .and_then(|id| catalog.find(id))
        .or_else(|| catalog.schemas.first());
    let (schema_id, schema_name) = active
        .map(|schema| (schema.id.clone(), schema.name.clone()))
        .unwrap_or_default();
    let switches = active
        .map(|schema| schema.switches.as_slice())
        .unwrap_or(&[])
        .iter()
        .map(|switch| {
            let labels = switch.labels();
            let selected = switch
                .reset
                .unwrap_or(0)
                .min(labels.len().saturating_sub(1));
            imee_core::protocol::OptionState {
                name: switch.name.clone(),
                options: if switch.options.is_empty() {
                    vec![switch.name.clone().unwrap_or_default()]
                } else {
                    switch.options.clone()
                },
                active_label: labels.get(selected).cloned().unwrap_or_default(),
                values: (0..labels.len()).map(|i| i == selected).collect(),
                shortcut: active
                    .and_then(|schema| schema.shortcuts.get(&switch.id()))
                    .cloned(),
                labels,
                active: selected,
            }
        })
        .collect();
    MenuModel {
        title: "「Imee 状态面板」".into(),
        caption: "「Imee 状态面板」".into(),
        engine_ready: true,
        schema_id,
        schema_name,
        schemas: s
            .enabled
            .iter()
            .filter_map(|id| catalog.find(id))
            .map(|schema| imee_core::protocol::SchemaMenuEntry {
                id: schema.id.clone(),
                name: schema.name.clone(),
                description: schema.summary(),
                role: schema.role.clone(),
                active: schema.id == s.enabled.first().cloned().unwrap_or_default(),
            })
            .collect(),
        switches,
        hotkey: s.settings.menu_hotkey.clone(),
        notice: String::new(),
    }
}

fn menu_preview(model: &MenuModel, live: bool) -> El {
    let paper = c("#faf7f1");
    let border = c("#ded3c4");
    let mut panel_el = col()
        .key("menu-preview")
        .w_full()
        .gap(9.0)
        .padding(18.0)
        .radius(8.0)
        .fill(paper)
        .border(1.0, border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(
                    text(model.title.clone())
                        .font(label_style(21.0, 700.0))
                        .color(ink())
                        .grow(1.0),
                )
                .child(
                    text(format!(
                        "{} 个方案 · {} 组开关",
                        model.schemas.len(),
                        model.switches.len()
                    ))
                    .font(label_style(12.0, 500.0))
                    .color(muted()),
                ),
        )
        .child(
            text(format!(
                "Imee · 由 Rime YAML 实时生成 · 状态自动保存 · {}",
                imee_core::menu_hotkey::friendly_menu_hotkey(&model.hotkey)
            ))
            .font(label_style(11.5, 400.0))
            .color(muted()),
        );
    if !model.caption.is_empty() && model.caption != model.title {
        panel_el = panel_el.child(
            text(model.caption.clone())
                .font(label_style(13.0, 550.0))
                .color(accent()),
        );
    }
    if !model.notice.is_empty() {
        panel_el = panel_el.child(
            text(model.notice.clone())
                .font(label_style(12.0, 450.0))
                .color(amber()),
        );
    }
    panel_el = panel_el.child(
        text("输入方案 · 点击切换要配置的方案")
            .font(label_style(13.5, 650.0))
            .color(ink()),
    );
    for (index, schema) in model.schemas.iter().enumerate() {
        let mut schema_row = row()
            .key(format!("menu-schema-{index}"))
            .w_full()
            .gap(8.0)
            .items_center()
            .px(8.0)
            .py(5.0)
            .radius(7.0)
            .fill(if schema.active { accent_soft() } else { paper })
            .child(
                text(if schema.active { "◉" } else { "○" })
                    .font(label_style(15.0, 600.0))
                    .color(if schema.active { accent() } else { muted() }),
            )
            .child(
                text(schema.name.clone())
                    .font(label_style(13.5, if schema.active { 650.0 } else { 450.0 }))
                    .color(if schema.active { accent() } else { ink() }),
            )
            .child(
                text(schema.id.clone())
                    .font(label_style(11.5, 400.0).mono())
                    .color(muted()),
            );
        if live && !schema.active {
            let id = schema.id.clone();
            let label = format!("切换到 {} 的配置", schema.name);
            schema_row = schema_row
                .role("button")
                .label(label)
                .focusable(true)
                .press_on_return()
                .hover(c("#f1e7da"))
                .press(accent_soft())
                .on_press(move |s: &mut App, _tx: &mut Tx| {
                    s.apply_menu_action(MenuAction::SelectSchema { id: id.clone() });
                });
        }
        panel_el = panel_el.child(schema_row);
    }
    panel_el = panel_el.child(
        text(format!(
            "方案开关 · {} 组，来自 schema.yaml 的 switches",
            model.switches.len()
        ))
        .font(label_style(13.5, 650.0))
        .color(ink()),
    );
    for (index, switch) in model.switches.iter().enumerate() {
        let mut buttons = row().w_full().gap(6.0).flex_wrap();
        for (state, label) in switch.labels.iter().enumerate() {
            let active = switch.active == state;
            let mut control = choice(
                format!("menu-switch-{index}-{state}"),
                if label.is_empty() {
                    format!("选项 {}", state + 1)
                } else {
                    label.clone()
                },
                active,
            );
            if active || !live {
                control = control
                    .disabled(true)
                    .opacity(if active { 1.0 } else { 0.55 });
            }
            if live && !active {
                control = control.on_press(move |s: &mut App, _tx: &mut Tx| {
                    s.apply_menu_action(MenuAction::SetSwitch { index, state });
                });
            }
            buttons = buttons.child(control);
        }
        let key_id = switch
            .name
            .clone()
            .unwrap_or_else(|| switch.options.join("|"));
        let mut line = row()
            .key(format!("menu-switch-row-{index}"))
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .items_center()
            .child(buttons)
            .child(
                text(key_id)
                    .font(label_style(11.0, 400.0).mono())
                    .color(muted())
                    .grow(1.0),
            );
        if let Some(shortcut) = &switch.shortcut {
            line = line.child(
                text(shortcut.clone())
                    .font(label_style(11.0, 600.0).mono())
                    .color(accent()),
            );
        }
        panel_el = panel_el.child(line);
    }
    panel_el = panel_el.child(
        text("↑↓ 选择    Enter 切换    Esc 关闭")
            .font(label_style(11.5, 500.0).mono())
            .color(muted()),
    );
    if !live {
        panel_el = panel_el.child(
            text("这是未连接引擎时的样式示意；启动引擎后此处变为可点击的实时状态。")
                .font(label_style(12.0, 500.0))
                .color(amber())
                .wrap(),
        );
    }
    panel_el
}

fn menus_page(s: &App) -> El {
    let mut body = col().w_full().gap(14.0).key("menus-page").child(page_header(
        "方案与菜单，由 YAML 驱动",
        "点击预览中的方案即可切换要配置的开关；各方案的状态独立保存，离线时仅显示样式预览。",
        s.ping.as_ref(),
    ));
    let Some(catalog) = &s.catalog else {
        return body.child(panel(
            col()
                .w_full()
                .gap(8.0)
                .child(section("方案目录"))
                .child(banner(
                    "还没有菜单目录。请先在「万象词库」中完成一次部署。",
                    false,
                    false,
                )),
        ));
    };
    let live = s.live_menu.is_some();
    let model = s
        .live_menu
        .clone()
        .unwrap_or_else(|| preview_menu(s, catalog));
    body = body.child(panel(menu_preview(&model, live)));
    if let Some((message, ok)) = &s.toast {
        body = body.child(banner(message, *ok, true).key("menus-toast"));
    }
    let busy = s.task_rx.is_some();
    let mut list = col()
        .w_full()
        .gap(8.0)
        .child(section("启用的输入方案"))
        .child(hint("勾选要在 Imee 菜单中出现的方案，组件方案也可以独立启用；用 ↑ 调整顺序。修改只在点击底部按钮部署后生效。"));
    for schema in &catalog.schemas {
        let id = schema.id.clone();
        let enabled = s.enabled.contains(&schema.id);
        let enabled_position = s.enabled.iter().position(|known| known == &schema.id);
        let toggle_id = id.clone();
        let mut schema_row = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .flex_wrap()
            .child(
                compact_check(
                    format!("schema-toggle-{}", schema.id),
                    format!("启用 {}", schema.name),
                    enabled,
                )
                .disabled(busy)
                .opacity(if busy { 0.5 } else { 1.0 })
                .on_press(move |s: &mut App, _tx: &mut Tx| {
                    if s.enabled.contains(&toggle_id) {
                        s.enabled.retain(|item| item != &toggle_id);
                    } else {
                        s.enabled.push(toggle_id.clone());
                    }
                    // egui keeps edits pending until the apply/restart button.
                    s.menu_dirty = true;
                }),
            )
            .child(
                col()
                    .key(format!("schema-name-{}", schema.id))
                    .gap(2.0)
                    .child(
                        text(schema.name.clone())
                            .font(label_style(13.5, 650.0))
                            .color(ink()),
                    )
                    .child(
                        text(schema.id.clone())
                            .font(label_style(11.0, 400.0).mono())
                            .color(muted()),
                    ),
            )
            .child(
                text(if schema.role == "primary" {
                    "主方案"
                } else {
                    "组件方案 · 可独立启用"
                })
                .font(label_style(11.0, 500.0))
                .color(muted()),
            );
        if !schema.switches.is_empty() {
            schema_row = schema_row.child(
                text(format!(
                    "{} 组开关 · {}",
                    schema.switches.len(),
                    if schema.source == "compiled" {
                        "Rime 已编译"
                    } else {
                        "源 YAML"
                    }
                ))
                .font(label_style(11.5, 500.0))
                .color(if enabled { accent() } else { muted() }),
            );
        }
        if let Some(position) = enabled_position {
            schema_row = schema_row.child(
                button(format!("schema-up-{id}"), "↑")
                    .disabled(position == 0 || busy)
                    .opacity(if position == 0 || busy { 0.4 } else { 1.0 })
                    .on_press(move |s: &mut App, _tx: &mut Tx| {
                        if position > 0 && position < s.enabled.len() {
                            s.enabled.swap(position - 1, position);
                            s.menu_dirty = true;
                        }
                    }),
            );
            let remove_id = id.clone();
            schema_row = schema_row.child(button(format!("schema-remove-{id}"), "移除").on_press(
                move |s: &mut App, _tx: &mut Tx| {
                    s.enabled.retain(|item| item != &remove_id);
                    s.menu_dirty = true;
                },
            ));
        }
        list = list.child(schema_row);
    }
    if let Some(scan) = s.schema_dictionaries.get(&model.schema_id)
        && !scan.optional.is_empty()
    {
        let selected_ids = imee_core::dictionaries::selected_dictionary_ids(scan, &s.settings);
        let mut dictionaries = col()
            .key("schema-dictionaries")
            .w_full()
            .gap(7.0)
            .padding(12.0)
            .radius(8.0)
            .fill(bg())
            .border(1.0, line())
            .child(section("方案词库"))
            .child(hint(format!(
                "由「{}」的词典 import_tables 与官方附加词库目录扫描生成；核心词库保持启用。修改与方案启用一样，点击下方「应用方案并重启引擎」部署后生效。选择保存在 Imee 自己的 settings.json，万象词库更新不会覆盖。",
                model.schema_name
            )));
        if !scan.core.is_empty() {
            dictionaries = dictionaries.child(
                text(format!(
                    "核心词库：{}",
                    scan.core
                        .iter()
                        .map(|entry| entry.label.clone())
                        .collect::<Vec<_>>()
                        .join(" · ")
                ))
                .font(label_style(11.5, 450.0))
                .color(muted())
                .w_full()
                .wrap(),
            );
        }
        for entry in &scan.optional {
            let selected = selected_ids.contains(&entry.id);
            let can_toggle = !busy && (entry.available || entry.downloadable);
            let schema_id = scan.schema_id.clone();
            let dictionary_id = entry.id.clone();
            let status = if selected {
                if entry.available {
                    "已启用"
                } else {
                    "已启用 · 部署时自动下载并转换"
                }
            } else if entry.available {
                "可用"
            } else if entry.downloadable {
                "未下载 · 启用后自动下载"
            } else {
                "缺少词库文件"
            };
            let status_color = if selected {
                accent()
            } else if entry.available || entry.downloadable {
                muted()
            } else {
                red()
            };
            let toggle_label = format!(
                "{} {}",
                if selected { "停用" } else { "启用" },
                entry.label
            );
            dictionaries = dictionaries.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .flex_wrap()
                    .child(
                        compact_check(
                            format!("dict-toggle-{}-{}", scan.schema_id, entry.id),
                            toggle_label,
                            selected,
                        )
                        .disabled(!can_toggle)
                        .opacity(if can_toggle { 1.0 } else { 0.45 })
                        .on_press(move |s: &mut App, _tx: &mut Tx| {
                            s.toggle_dictionary(&schema_id, &dictionary_id);
                        }),
                    )
                    .child(
                        col()
                            .gap(1.0)
                            .child(
                                text(entry.label.clone())
                                    .font(label_style(12.5, 600.0))
                                    .color(ink()),
                            )
                            .child(
                                text(entry.table.clone())
                                    .font(label_style(10.5, 400.0).mono())
                                    .color(muted()),
                            ),
                    )
                    .child(
                        text(status)
                            .font(label_style(11.0, 550.0))
                            .color(status_color)
                            .grow(1.0)
                            .wrap(),
                    ),
            );
        }
        dictionaries = dictionaries.child(hint("Pro 方案的附加词库首次启用时，会从官方 rime-wanxiang-data 下载到 Imee 缓存并刷新辅助码；不会写入或修改万象源目录。"));
        list = list.child(dictionaries);
    }
    if s.menu_dirty {
        list = list.child(
            text("有尚未应用的更改")
                .key("menus-pending-changes")
                .font(label_style(12.0, 600.0))
                .color(amber()),
        );
    }
    let can_apply = !busy && !s.enabled.is_empty();
    list = list.child(
        row()
            .w_full()
            .gap(10.0)
            .flex_wrap()
            .items_center()
            .child(
                primary("menus-save-deploy", "应用方案并重启引擎")
                    .disabled(!can_apply)
                    .opacity(if can_apply { 1.0 } else { 0.45 })
                    .on_press(|s: &mut App, _tx: &mut Tx| {
                        s.settings.enabled_schemas = Some(s.enabled.clone());
                        s.menu_dirty = false;
                        s.start_deploy();
                    }),
            )
            .child(if busy {
                text(format!("◌ {}", s.task_label))
                    .font(label_style(12.0, 550.0))
                    .color(accent())
            } else {
                el().h(0.0)
            }),
    );
    body = body.child(panel(list));
    let menu_hotkey_display =
        imee_core::menu_hotkey::friendly_menu_hotkey(&s.settings.menu_hotkey);
    let recording_label = if s.recording_menu_hotkey {
        "请按下新的组合键…（Esc 取消）".to_string()
    } else {
        menu_hotkey_display.clone()
    };
    let mut usage = col()
        .key("menus-usage")
        .w_full()
        .gap(8.0)
        .child(section("在 Imee 输入法里使用菜单"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    text("状态面板呼出快捷键")
                        .font(label_style(13.5, 650.0))
                        .color(ink()),
                )
                .child(
                    button("menu-hotkey-record", recording_label)
                        .fill(accent_soft())
                        .child(
                            el().key("menu-hotkey-capture-state")
                                .size(0.0, 0.0)
                                .a11y_value(if s.recording_menu_hotkey {
                                    "recording"
                                } else {
                                    "idle"
                                }),
                        )
                        .on_press(|s: &mut App, _tx: &mut Tx| {
                            s.recording_menu_hotkey = true;
                            s.recording_hotkey = false;
                            s.recording_ai_hotkey = 0;
                            s.hotkey_capture_down = false;
                        }),
                )
                .child(
                    button("menu-hotkey-reset", "恢复默认 Ctrl + `").on_press(
                        |s: &mut App, _tx: &mut Tx| {
                            s.settings.menu_hotkey = "Control+grave".into();
                            s.recording_menu_hotkey = false;
                            s.recording_hotkey = false;
                            s.recording_ai_hotkey = 0;
                            s.save_and_broadcast();
                        },
                    ),
                ),
        )
        .child(hint("点击按钮后按下新的组合键（Ctrl / Alt / Shift + 字母、数字、空格或 F1–F12），保存后下一次按键立即生效。"));
    for (keys, explanation) in [
        (
            menu_hotkey_display.as_str(),
            "呼出 / 收起 Imee 状态面板（可在上方修改，立即生效）",
        ),
        ("右键候选窗", "在任意应用里打开同一份动态菜单"),
        (
            "Ctrl+T 等",
            "菜单右侧标出的快捷键来自当前方案的 YAML（如提示、辅助、简繁），输入出现候选时由真实 Rime 切换并自动记住",
        ),
        ("↑ ↓  /  Enter", "选择方案或循环切换开关；左右键切换选项组"),
        ("鼠标点击", "直接点选开关的具体状态，候选文字支持点击上屏"),
        (
            "自动固化",
            "所选状态存入 state\\options.json；切换其他输入法或重启后自动恢复，即使方案为开关声明了 reset",
        ),
        ("Esc", "关闭菜单，回到输入状态"),
    ] {
        usage = usage.child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .flex_wrap()
                .child(
                    row().w_fit().px(8.0).py(3.0).radius(4.0).fill(bg()).child(
                        text(keys)
                            .font(label_style(11.5, 650.0).mono())
                            .color(accent()),
                    ),
                )
                .child(
                    text(explanation)
                        .font(label_style(12.0, 400.0))
                        .color(muted())
                        .grow(1.0)
                        .wrap(),
                ),
        );
    }
    body.child(panel(usage))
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
            text("1. 你好")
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
    let theme_settings = theme_ui::state(s);
    let theme_resolved = theme_ui::resolved(s);
    let palettes = theme_ui::gallery(s, &theme_settings, &theme_resolved);
    let scale = s.settings.candidate_scale;
    let scale_row = slider_control(
        "scale-slider",
        "拖动或使用方向键调整 · 80%–140%，步进 5%",
        scale,
        0.8,
        1.4,
        0.05,
        false,
        format!("{:.0}%", scale * 100.0),
        set_candidate_scale,
    );
    let preview = theme_ui::preview(s, &theme_resolved);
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
                    text(imee_core::menu_hotkey::friendly_menu_hotkey(
                        &s.settings.menu_hotkey,
                    ))
                    .font(label_style(12.0, 650.0).mono())
                    .color(accent()),
                ),
            )
            .child(
                text("可在「方案与菜单」中修改；也可随时右键候选窗打开菜单。")
                    .font(label_style(11.5, 400.0))
                    .color(muted()),
            ),
    );
    let content = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "外观与交互",
            "四层主题系统：配色、字体、形状与布局。所有内置与自定义主题都使用共享 Token，由 Rune 预览与独立候选宿主一致解析。",
            s.ping.as_ref(),
        ))
        .child(panel(
            col()
                .w_full()
                .gap(10.0)
                .child(section("主题画廊 · 15 套内置主题"))
                .child(hint("浅色、深色与风格主题成对调校；跟随系统时会选择同组配对主题。点击卡片立即应用并广播到可见的真实候选窗。"))
                .child(palettes),
        ))
        .child(panel(theme_ui::controls(s, &theme_settings, &theme_resolved)))
        .child(panel(theme_ui::backdrop_panel(s)))
        .child(panel(
            col()
                .w_full()
                .gap(10.0)
                .child(section("候选窗大小与注释"))
                .child(scale_row)
                .child(hint("100% 为统一物理像素基准；这里的全局缩放会叠加到主题字体 Token 上。主题、缩放、布局与注释修改保存后，独立候选宿主立即按同一份 Token 重绘。"))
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
                .child(section("实时主题预览 · 与候选宿主共用同一 Token"))
                .child(preview)
                .child(if let Some(note) = &s.preview_backdrop_note {
                    text(note.clone())
                        .key("preview-backdrop-note")
                        .font(label_style(11.5, 500.0))
                        .color(muted())
                        .w_full()
                        .wrap()
                } else {
                    el().h(0.0)
                })
                .child(
                    text(s.preview_font_info.clone())
                        .key("preview-font-info")
                        .font(label_style(11.5, 450.0))
                        .color(if s.preview_font_ok { green() } else { amber() })
                        .w_full()
                        .wrap(),
                )
                .child(hint("预览直接使用主题 Token 与真实所选字体文件绘制。布局、密度、选中态、品牌胶囊、注释排版、分页与操作提示会随选择即时变化；真实 GDI 候选窗消费同一份解析后的主题。")),
        ))
        .child(panel(theme_ui::editor_panel(s)))
        .child(panel(font_card));
    content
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
                    s.recording_menu_hotkey = false;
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
    let parameters = col()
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
            s.ping.as_ref(),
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
                            s.recording_menu_hotkey = false;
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
                            s.recording_menu_hotkey = false;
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
            s.ping.as_ref(),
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

fn open_directory_in_explorer(path: &PathBuf) {
    #[cfg(windows)]
    let mut command = {
        let mut c = std::process::Command::new("explorer.exe");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    let _ = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn diagnostics_page(s: &App) -> El {
    let busy = s.task_rx.is_some();
    let can_stop = !busy && s.ping.is_some();
    let mut body = col()
        .w_full()
        .gap(14.0)
        .child(page_header(
            "运行诊断",
            "检查词库来源、运行时、工作区、引擎和 TSF 注册。所有信息都来自真实文件与进程。",
            s.ping.as_ref(),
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
                        .items_center()
                        .child(
                            primary("diag-start", "启动引擎")
                                .disabled(busy)
                                .opacity(if busy { 0.45 } else { 1.0 })
                                .on_press(|s: &mut App, _tx: &mut Tx| s.start_engine()),
                        )
                        .child(
                            button("diag-stop", "停止引擎")
                                .disabled(!can_stop)
                                .opacity(if can_stop { 1.0 } else { 0.45 })
                                .on_press(|s: &mut App, _tx: &mut Tx| s.stop_engine()),
                        )
                        .child(
                            button("diag-refresh", "刷新状态")
                                .disabled(busy)
                                .opacity(if busy { 0.45 } else { 1.0 })
                                .on_press(|s: &mut App, _tx: &mut Tx| {
                                    s.refresh();
                                    s.toast = Some(("状态已刷新。".into(), true));
                                }),
                        )
                        .child(if busy {
                            text(format!("◌ {}", s.task_label))
                                .font(label_style(12.5, 550.0))
                                .color(accent())
                        } else {
                            el().h(0.0)
                        }),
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
                        "引擎服务未运行。部署成功后会自动启动，也可以点击「启动引擎」。首次启动需要加载词典和模型，请稍候；若一直没有就绪，请打开日志目录检查部署报告。",
                        false,
                        true,
                    ),
                }),
        ));
    if let Some((message, ok)) = &s.toast {
        body = body.child(banner(message, *ok, false));
    }
    let mut info = col().w_full().gap(7.0).child(section("配置与运行时"));
    for (name, value) in [
        ("配置目录", s.paths.home.display().to_string()),
        ("设置文件", s.paths.settings.display().to_string()),
        ("只读镜像 / 工作区", s.paths.workspace.display().to_string()),
        ("日志目录", s.paths.logs.display().to_string()),
        ("万象来源", s.path_text.clone()),
        (
            "Rime 共享数据",
            s.runtime
                .as_ref()
                .map(|runtime| runtime.shared_data_dir.display().to_string())
                .unwrap_or_else(|_| "不可用".into()),
        ),
    ] {
        info = info.child(
            row()
                .w_full()
                .gap(12.0)
                .items_start()
                .child(
                    text(name)
                        .font(label_style(12.0, 500.0))
                        .color(muted())
                        .w(122.0),
                )
                .child(
                    text(value)
                        .font(label_style(12.0, 400.0).mono())
                        .color(ink())
                        .grow(1.0)
                        .shrink()
                        .wrap(),
                ),
        );
    }
    info = match &s.runtime {
        Ok(runtime) => info
            .child(
                text(format!("rime.dll 正常 · {}", runtime.dll.display()))
                    .font(label_style(12.0, 500.0))
                    .color(green())
                    .wrap(),
            )
            .child(
                text(format!("共享数据 · {}", runtime.shared_data_dir.display()))
                    .font(label_style(12.0, 500.0))
                    .color(green())
                    .wrap(),
            ),
        Err(error) => info.child(
            text(format!("× {error}"))
                .font(label_style(12.0, 500.0))
                .color(red())
                .wrap(),
        ),
    };
    body = body.child(panel(info));
    let mut report = col()
        .key("diag-report")
        .w_full()
        .gap(8.0)
        .child(section("最近一次部署"));
    report = match &s.report {
        Some(deployment) => {
            report = report.child(banner(
                &format!(
                    "{} · {} ms · 方案 {}",
                    if deployment.success {
                        "部署成功"
                    } else {
                        "部署失败"
                    },
                    deployment.duration_ms,
                    deployment.enabled_schemas.join(", ")
                ),
                deployment.success,
                false,
            ));
            if let Some(probe) = &deployment.probe {
                report = report.child(hint(format!(
                    "试打「{}」→ {} · 选项 {} 组 · Lua {}",
                    probe.sample_input,
                    probe.candidates.join(" / "),
                    probe.option_labels.len(),
                    if probe.lua_loaded {
                        "已加载"
                    } else {
                        "未确认"
                    }
                )));
            }
            for warning in &deployment.warnings {
                report = report.child(
                    text(format!("提示：{warning}"))
                        .font(label_style(12.0, 500.0))
                        .color(amber())
                        .w_full()
                        .wrap(),
                );
            }
            for error in &deployment.errors {
                report = report.child(
                    text(error.clone())
                        .font(label_style(12.0, 500.0).mono())
                        .color(red())
                        .w_full()
                        .wrap(),
                );
            }
            if !deployment.log_files.is_empty() {
                report = report.child(hint(format!(
                    "Rime 日志：{} 个文件已保存在日志目录。",
                    deployment.log_files.len()
                )));
            }
            report
        }
        None => report.child(hint("还没有部署记录。")),
    };
    body = body.child(panel(report));
    let tsf = col()
        .key("diag-tsf")
        .w_full()
        .gap(8.0)
        .child(section("TSF 输入法组件与文件夹"))
        .child(
            text(if s.tsf_registered {
                "● HKCU COM 注册存在 · 可用"
            } else {
                "○ 尚未注册 Imee TSF 组件"
            })
            .font(label_style(12.5, 600.0))
            .color(if s.tsf_registered { green() } else { amber() }),
        )
        .child(hint("当前用户注册不写入 HKLM，不需要管理员权限；要加入系统托盘／语言栏并供其他用户使用，请使用管理员安装脚本。下方按钮只注册当前用户 COM 组件。"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    primary("diag-register", "注册当前用户 TSF 组件")
                        .disabled(busy)
                        .opacity(if busy { 0.45 } else { 1.0 })
                        .on_press(|s: &mut App, _tx: &mut Tx| s.register_tsf()),
                )
                .child(
                    button("diag-open-config", "打开配置目录")
                        .on_press(|s: &mut App, _tx: &mut Tx| open_directory_in_explorer(&s.paths.home)),
                )
                .child(
                    button("diag-open-logs", "打开日志目录")
                        .on_press(|s: &mut App, _tx: &mut Tx| open_directory_in_explorer(&s.paths.logs)),
                )
                .child(
                    button("diag-open-source", "打开万象源目录").on_press(
                        |s: &mut App, _tx: &mut Tx| {
                            let path = PathBuf::from(s.path_text.trim().trim_matches('"'));
                            open_directory_in_explorer(&path);
                        },
                    ),
                ),
        );
    body.child(panel(tsf))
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
    let mut root = row()
        .key("settings-root")
        .w_full()
        .h_full()
        .fill(bg())
        .child(sidebar(s))
        .child(main_col);
    if s.page == Page::Appearance && !cfg!(test) {
        root = root.child(theme_ui::native_preview_rail(s));
    }
    if let Some(picker) = theme_ui::color_picker_overlay(s) {
        root = root.child(picker);
    }
    root
}

pub(super) fn run() {
    #[cfg(target_os = "macos")]
    rune::prewarm_gpu();
    let mut spec = AppSpec::<App>::new(
        imee_core::IME_NAME,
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
    const HEIGHT: f32 = 3400.0;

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
            ("nav-03", Page::Menus, "menus-page"),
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

    fn test_catalog() -> Catalog {
        use imee_core::catalog::{SchemaInfo, SwitchInfo};
        let mut shortcuts = std::collections::BTreeMap::new();
        shortcuts.insert("zh".to_string(), "Ctrl+T".to_string());
        Catalog {
            schemas: vec![
                SchemaInfo {
                    id: "primary".into(),
                    name: "万象主方案".into(),
                    description: "主输入方案说明".into(),
                    role: "primary".into(),
                    source: "compiled".into(),
                    switches: vec![SwitchInfo {
                        name: Some("zh".into()),
                        options: vec![],
                        states: vec!["简体".into(), "繁体".into()],
                        reset: None,
                    }],
                    shortcuts,
                    ..Default::default()
                },
                SchemaInfo {
                    id: "comp".into(),
                    name: "万象组件方案".into(),
                    description: "组件方案说明".into(),
                    role: "component".into(),
                    source: "source".into(),
                    ..Default::default()
                },
            ],
            default_enabled: vec!["primary".into()],
            warnings: vec![],
        }
    }

    fn fake_menu(
        current: &str,
        primary_state: usize,
        component_state: usize,
    ) -> MenuModel {
        use imee_core::protocol::{OptionState, SchemaMenuEntry};
        let switch = |name: &str, labels: &[&str], active: usize| OptionState {
            name: Some(name.into()),
            options: vec![name.into()],
            labels: labels.iter().map(|label| (*label).into()).collect(),
            active,
            active_label: labels[active].into(),
            values: (0..labels.len()).map(|index| index == active).collect(),
            shortcut: None,
        };
        let switches = if current == "comp" {
            vec![switch("en_mode", &["组件关", "组件开"], component_state)]
        } else {
            vec![switch("zh_mode", &["简体", "繁体"], primary_state)]
        };
        let schema_name = if current == "comp" {
            "万象组件方案"
        } else {
            "万象主方案"
        };
        MenuModel {
            title: "「万象状态面板」".into(),
            caption: "「万象状态面板」".into(),
            engine_ready: true,
            schema_id: current.into(),
            schema_name: schema_name.into(),
            schemas: vec![
                SchemaMenuEntry {
                    id: "primary".into(),
                    name: "万象主方案".into(),
                    description: String::new(),
                    role: "primary".into(),
                    active: current == "primary",
                },
                SchemaMenuEntry {
                    id: "comp".into(),
                    name: "万象组件方案".into(),
                    description: String::new(),
                    role: "component".into(),
                    active: current == "comp",
                },
            ],
            switches,
            hotkey: "Control+grave".into(),
            notice: String::new(),
        }
    }

    fn spawn_fake_menu_engine(
        paths: AppPaths,
    ) -> (
        std::thread::JoinHandle<()>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        String,
    ) {
        let pipe = paths.pipe_name();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_thread = std::sync::Arc::clone(&stop);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let state = std::sync::Arc::new(std::sync::Mutex::new((
            "primary".to_string(),
            0usize,
            0usize,
        )));
        let handle = std::thread::spawn(move || {
            let mut listener =
                imee_core::ipc::PipeListener::bind(&paths.pipe_name()).expect("bind fake engine");
            let _ = ready_tx.send(());
            while !stop_thread.load(std::sync::atomic::Ordering::SeqCst) {
                let Ok(endpoint) = listener.accept() else {
                    return;
                };
                let state = std::sync::Arc::clone(&state);
                std::thread::spawn(move || {
                    let mut endpoint = endpoint;
                    while let Ok(request) = endpoint.recv::<Request>() {
                        let response = {
                            let mut guard = state.lock().unwrap();
                            let (current, primary_state, component_state) = &mut *guard;
                            match request {
                                Request::Ping => Response::Pong {
                                    pid: 1,
                                    version: "test".into(),
                                    engine_ready: true,
                                    notice: String::new(),
                                    home: String::new(),
                                },
                                Request::CreateSession => Response::Session { session: 1 },
                                Request::GetMenu => Response::Menu(fake_menu(
                                    current,
                                    *primary_state,
                                    *component_state,
                                )),
                                Request::SelectSchema { id } => {
                                    *current = id;
                                    Response::State(
                                        imee_core::protocol::EngineSnapshot::default(),
                                    )
                                }
                                Request::MenuAction { action } => match action {
                                    MenuAction::SelectSchema { id } => {
                                        *current = id;
                                        Response::Menu(fake_menu(
                                            current,
                                            *primary_state,
                                            *component_state,
                                        ))
                                    }
                                    MenuAction::SetSwitch { index, state } => {
                                        if index == 0 {
                                            if current == "comp" {
                                                *component_state = state;
                                            } else {
                                                *primary_state = state;
                                            }
                                        }
                                        Response::Menu(fake_menu(
                                            current,
                                            *primary_state,
                                            *component_state,
                                        ))
                                    }
                                    MenuAction::CycleSwitch { index } => {
                                        if index == 0 {
                                            if current == "comp" {
                                                *component_state = (*component_state + 1) % 2;
                                            } else {
                                                *primary_state = (*primary_state + 1) % 2;
                                            }
                                        }
                                        Response::Menu(fake_menu(
                                            current,
                                            *primary_state,
                                            *component_state,
                                        ))
                                    }
                                },
                                _ => Response::Error {
                                    message: "unexpected request".into(),
                                },
                            }
                        };
                        if endpoint.send(&response).is_err() {
                            break;
                        }
                    }
                });
            }
        });
        ready_rx.recv().expect("fake engine listener ready");
        (handle, stop, pipe)
    }

    #[test]
    fn live_menu_preview_switches_schemes_and_edits_the_selected_scheme() {
        let dir = tempfile::tempdir().expect("temp home");
        let paths = AppPaths::new(dir.path().join("imee-home"));
        let settings = Settings {
            enabled_schemas: Some(vec!["primary".into(), "comp".into()]),
            ..Settings::default()
        };
        paths.save_settings(&settings).unwrap();
        let (server, stop, pipe) = spawn_fake_menu_engine(paths.clone());
        let mut app = App::new_for(paths);
        app.page = Page::Menus;
        app.catalog = Some(test_catalog());
        app.enabled = vec!["primary".into(), "comp".into()];
        app.refresh_live_menu();
        let mut rt = runtime(app);
        assert_eq!(
            rt.state.live_menu.as_ref().map(|menu| menu.schema_id.as_str()),
            Some("primary")
        );
        // Click the component scheme row: the persistent preview session
        // switches and paints that scheme's own switch row.
        rt.click("menu-schema-1");
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.live_menu.as_ref().map(|menu| menu.schema_id.as_str()),
            Some("comp")
        );
        assert!(rt.find("menu-switch-0-1").is_some());
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("组件开"));
        // Set the component switch, then switch back to primary and make sure
        // its own state is untouched and still editable.
        rt.click("menu-switch-0-1");
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.live_menu.as_ref().unwrap().switches[0].active,
            1
        );
        rt.click("menu-schema-0");
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.live_menu.as_ref().map(|menu| menu.schema_id.as_str()),
            Some("primary")
        );
        assert_eq!(
            rt.state.live_menu.as_ref().unwrap().switches[0].active,
            0
        );
        rt.click("menu-switch-0-1");
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.live_menu.as_ref().unwrap().switches[0].active,
            1
        );
        drop(rt);
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let wake = connect_pipe(&pipe, Duration::ZERO);
        drop(wake);
        let _ = server.join();
    }

    #[test]
    fn menu_hotkey_recorder_persists_and_resets_to_default() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Menus;
        app.catalog = Some(test_catalog());
        app.enabled = vec!["primary".into()];
        let mut rt = runtime(app);
        rt.click("menu-hotkey-record");
        assert!(rt.state.recording_menu_hotkey);
        let chord = rune::KeyEvent {
            key: rune::Key::Command('m'),
            mods: rune::Mods {
                ctrl: true,
                alt: true,
                ..rune::Mods::NONE
            },
        };
        rt.key(chord.clone());
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.recording_menu_hotkey);
        assert_eq!(rt.state.settings.menu_hotkey, "Ctrl+Alt+M");
        assert_eq!(persisted(&rt).menu_hotkey, "Ctrl+Alt+M");
        rt.key_up(chord);
        rt.frame(1.0 / 60.0);
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("Ctrl + Alt + M"));
        rt.click("menu-hotkey-reset");
        assert_eq!(rt.state.settings.menu_hotkey, "Control+grave");
        assert_eq!(persisted(&rt).menu_hotkey, "Control+grave");
    }

    #[test]
    fn menus_offline_preview_includes_component_schemas_and_edits_stay_pending() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Menus;
        app.catalog = Some(test_catalog());
        app.enabled = vec!["primary".into()];
        app.settings.enabled_schemas = Some(vec!["primary".into()]);
        app.paths.save_settings(&app.settings).unwrap();
        let mut rt = runtime(app);
        assert!(rt.find("menu-preview").is_some());
        assert!(rt.find("menu-schema-0").is_some());
        assert!(rt.find("menus-pending-changes").is_none());
        for id in ["primary", "comp"] {
            let (tick, _) = rt
                .presented(&format!("schema-toggle-{id}"))
                .expect("schema checkbox is painted");
            let (name, _) = rt
                .presented(&format!("schema-name-{id}"))
                .expect("schema name is painted");
            let tick_center = tick[1] + tick[3] * 0.5;
            let name_center = name[1] + name[3] * 0.5;
            assert!(
                (tick_center - name_center).abs() < 8.0,
                "checkbox and schema {id} must be on the same line: tick={tick:?} name={name:?}"
            );
            assert!(
                tick[0] + tick[2] <= name[0],
                "checkbox must sit left of schema name"
            );
        }
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("「Imee 状态面板」"));
        assert!(
            tree.contains("万象组件方案"),
            "component schemes must be listed"
        );
        assert!(tree.contains("组件方案 · 可独立启用"));
        assert!(tree.contains("Ctrl+T"));
        // Offline switches are a style preview, not a live action.
        let _ = rt.try_click("menu-switch-0-1");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.live_menu.is_none());
        // Enable a component: local list and dirty flag change, disk does not.
        rt.click("schema-toggle-comp");
        assert_eq!(rt.state.enabled, vec!["primary", "comp"]);
        assert!(rt.state.menu_dirty);
        assert!(rt.find("menus-pending-changes").is_some());
        assert_eq!(persisted(&rt).enabled_schemas, Some(vec!["primary".into()]));
        // Move it up, then remove the primary. Only the pending list changes.
        rt.click("schema-up-comp");
        assert_eq!(rt.state.enabled, vec!["comp", "primary"]);
        rt.click("schema-remove-primary");
        assert_eq!(rt.state.enabled, vec!["comp"]);
        assert_eq!(persisted(&rt).enabled_schemas, Some(vec!["primary".into()]));
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("主方案"));
        assert!(tree.contains("组件方案 · 可独立启用"));
    }

    #[test]
    fn library_pickers_default_directory_and_saved_pat_controls_match_egui() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Library;
        app.upstream_error = Some("offline test error".into());
        app.github_token_saved = true;
        app.github_token_status = None;
        let mut rt = runtime(app);
        assert!(rt.find("upstream-card").is_some());
        assert!(rt.find("github-token-verify").is_some());
        assert!(rt.find("github-token-delete").is_some());
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("已启用 PAT 鉴权"));
        assert!(tree.contains("官方源：offline test error"));
        rt.click("upstream-edition-toggle");
        assert!(rt.state.edition_picker_open);
        rt.click("upstream-edition-choice-1");
        assert_eq!(rt.state.edition, "flypy-fuzhu");
        assert_eq!(rt.state.scheme, "小鹤双拼");
        assert_eq!(
            rt.state.upstream_error.as_deref(),
            Some("offline test error")
        );
        // Manual scheme survives later edition picks.
        rt.click("upstream-scheme-toggle");
        rt.click("upstream-scheme-choice-2");
        assert_eq!(rt.state.scheme, INPUT_SCHEMES[2]);
        assert!(rt.state.scheme_touched);
        rt.click("upstream-edition-toggle");
        rt.click("upstream-edition-choice-0");
        assert_eq!(rt.state.edition, "zrm-fuzhu");
        assert_eq!(rt.state.scheme, INPUT_SCHEMES[2]);
        rt.click("upstream-use-default");
        let expected = default_managed_dir(&rt.state.paths.home);
        assert_eq!(rt.state.path_text, expected.display().to_string());
        assert_eq!(rt.state.path_edit.text, expected.display().to_string());
        assert_eq!(
            rt.state.toast.as_ref().map(|toast| toast.0.as_str()),
            Some(
                format!(
                    "已选择默认托管目录 {}。可检查官方版本或直接下载安装。",
                    expected.display()
                )
                .as_str()
            )
        );
        // PAT uses Rune's secure model and typed secrets never enter a11y text.
        rt.click("github-token-input");
        rt.paste("ghp_rune_secret_should_not_leak");
        rt.frame(1.0 / 60.0);
        assert!(rt.state.github_token_edit.is_secure());
        assert!(
            !rt.accessibility_json()
                .to_string()
                .contains("ghp_rune_secret_should_not_leak")
        );
    }

    #[test]
    fn library_and_diagnostics_render_full_inspection_success_and_failure_details() {
        let (_dir, mut app) = isolated_app();
        let info = SourceInspection {
            path: app.paths.home.clone(),
            valid: true,
            ready: true,
            kind: "万象".into(),
            edition: "Pro 测试版".into(),
            is_wanxiang: true,
            schemas: vec![imee_core::workspace::SchemaBrief {
                id: "wanxiang".into(),
                name: "万象拼音".into(),
                switches: 3,
                role: "primary".into(),
            }],
            default_enabled: vec!["wanxiang".into()],
            warnings: vec!["示例警告：grammar 文件较旧".into()],
            errors: vec![],
            counts: imee_core::workspace::SourceCounts {
                schema_files: 12,
                dict_files: 9,
                dict_bytes: 4 * 1024 * 1024,
                lua_files: 7,
                grammar_files: 2,
                grammar_bytes: 64 * 1024 * 1024,
                grammar_names: vec!["wanxiang.gram".into()],
                has_opencc: true,
                has_lua_dir: true,
                total_source_bytes: 100 * 1024 * 1024,
            },
        };
        let report = DeployReport {
            success: true,
            runtime: "rime 1.0".into(),
            enabled_schemas: vec!["wanxiang".into()],
            mirror: imee_core::workspace::MirrorReport {
                total_files: 20,
                reused_files: 8,
                linked_files: 9,
                copied_files: 3,
                ..Default::default()
            },
            probe: Some(imee_core::deploy::ProbeResult {
                schema_id: "wanxiang".into(),
                schema_name: "万象拼音".into(),
                sample_input: "nihao".into(),
                candidates: vec!["你好".into(), "你号".into()],
                comments: vec![],
                option_labels: vec!["中英".into(), "简繁".into(), "全角".into()],
                lua_loaded: true,
                version: "1.11.4".into(),
            }),
            duration_ms: 1234,
            ..Default::default()
        };
        app.page = Page::Library;
        app.need_inspect = false;
        app.inspection = Ok(info.clone());
        app.report = Some(report.clone());
        app.toast = Some(("部署已完成".into(), true));
        let mut rt = runtime(app);
        assert!(rt.find("library-inspection-card").is_some());
        assert!(rt.find("library-success-card").is_some());
        let tree = rt.accessibility_json().to_string();
        for expected in [
            "已识别",
            "Pro 测试版",
            "词典文件",
            "Lua 扩展",
            "语法模型",
            "万象拼音 · 3 组开关",
            "原生 Rime 语法",
            "递归 __include / __patch",
            "词库保护",
            "示例警告：grammar 文件较旧",
            "部署成功",
            "耗时 1.2 秒",
            "librime 1.11.4",
            "实时试打",
            "nihao",
            "你好",
            "Lua 正常 · /wx 有响应",
            "镜像 20 个文件（复用 8，硬链接 9，复制 3）",
            "部署已完成",
        ] {
            assert!(tree.contains(expected), "library tree missing {expected}");
        }
        // Diagnostics is a separate page and renders the full failure/TSF details.
        rt.update(|state, _tx| {
            state.page = Page::Diagnostics;
            state.report = Some(DeployReport {
                success: false,
                enabled_schemas: vec!["wanxiang".into()],
                duration_ms: 456,
                warnings: vec!["诊断警告文本".into()],
                errors: vec!["诊断错误文本".into()],
                log_files: vec!["rime.INFO".into()],
                probe: Some(report.probe.clone().unwrap()),
                ..Default::default()
            });
            state.toast = Some(("状态已刷新。".into(), true));
            state.tsf_registered = true;
        });
        rt.frame(1.0 / 60.0);
        for key in [
            "diag-start",
            "diag-stop",
            "diag-refresh",
            "diag-report",
            "diag-tsf",
            "diag-register",
            "diag-open-config",
            "diag-open-logs",
            "diag-open-source",
        ] {
            assert!(rt.find(key).is_some(), "missing diagnostics control {key}");
        }
        let tree = rt.accessibility_json().to_string();
        for expected in [
            "部署失败",
            "456 ms",
            "试打「nihao」→ 你好 / 你号 · 选项 3 组 · Lua 已加载",
            "提示：诊断警告文本",
            "诊断错误文本",
            "Rime 日志：1 个文件已保存在日志目录。",
            "HKCU COM 注册存在 · 可用",
            "注册当前用户 TSF 组件",
            "打开配置目录",
            "打开日志目录",
            "打开万象源目录",
            "状态已刷新。",
        ] {
            assert!(
                tree.contains(expected),
                "diagnostics tree missing {expected}"
            );
        }
        assert!(
            rt.find("diag-copy").is_none(),
            "Rune-only copy-summary action removed"
        );
    }

    #[test]
    fn theme_gallery_behaviors_and_custom_editor_persist_through_run_ui() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        for id in [
            "ink",
            "midnight",
            "jade",
            "pine",
            "mist",
            "night_blue",
            "begonia",
            "amber_night",
            "porcelain",
            "obsidian",
            "daylight_hc",
            "pixel",
            "pixel_night",
            "frosted",
            "frosted_night",
        ] {
            assert!(
                rt.find(&format!("theme-card-{id}")).is_some(),
                "missing gallery card {id}"
            );
        }
        rt.click("theme-card-mist");
        let saved = persisted(&rt);
        let theme = saved.theme.expect("theme settings persisted");
        assert_eq!(theme.id, "mist");
        assert!(
            !theme.auto_scheme,
            "explicit gallery click must honor that exact theme"
        );
        assert_eq!(saved.palette, "mist");
        rt.click("theme-layout-vertical");
        rt.click("theme-selection-minimal");
        rt.click("theme-brand-hidden");
        rt.click("theme-show-labels");
        rt.click("theme-follow-system");
        rt.click("theme-copy-edit");
        rt.frame(1.0 / 60.0);
        assert!(
            rt.find("theme-editor").is_some(),
            "custom editor opens with fields"
        );
        let custom = rt.state.settings.theme.as_ref().unwrap();
        assert!(custom.id.starts_with("custom-"));
        assert!(!custom.auto_scheme);
        assert_eq!(custom.layout, "vertical");
        assert_eq!(custom.selection, "minimal");
        assert_eq!(custom.brand, "hidden");
        assert!(!custom.show_labels);

        rt.click("theme-color-0");
        rt.key(KeyEvent {
            key: rune::Key::Command('a'),
            mods: rune::Mods::CTRL,
        });
        rt.paste("#123456");
        rt.frame(1.0 / 60.0);
        let edited = persisted(&rt).theme.unwrap();
        let spec = edited
            .custom_themes
            .iter()
            .find(|t| t.id == edited.id)
            .expect("active custom theme stored");
        assert_eq!(spec.palette.bg.hex(), "#123456");
        assert!(rt.state.settings.theme.is_some());

        // Optional role colours are explicit overrides only: editing one must
        // not freeze the others, and clearing it must restore inheritance.
        rt.click("theme-role-6");
        rt.key(KeyEvent {
            key: rune::Key::Command('a'),
            mods: rune::Mods::CTRL,
        });
        rt.paste("#abcdef");
        rt.frame(1.0 / 60.0);
        let with_role = persisted(&rt).theme.unwrap();
        let role_spec = with_role
            .custom_themes
            .iter()
            .find(|t| t.id == with_role.id)
            .unwrap();
        assert_eq!(
            role_spec
                .roles
                .selected_candidate_text
                .map(|color| color.hex()),
            Some("#abcdef".into())
        );
        assert!(role_spec.roles.candidate_text.is_none());
        assert!(role_spec.roles.selected_label.is_none());

        // An invalid optional override is rejected without touching valid ones.
        rt.click("theme-role-7");
        rt.paste("not-a-color");
        rt.frame(1.0 / 60.0);
        let invalid_role = persisted(&rt).theme.unwrap();
        let invalid_spec = invalid_role
            .custom_themes
            .iter()
            .find(|t| t.id == invalid_role.id)
            .unwrap();
        assert!(invalid_spec.roles.selected_label.is_none());
        assert_eq!(
            invalid_spec
                .roles
                .selected_candidate_text
                .map(|color| color.hex()),
            Some("#abcdef".into())
        );
        assert!(rt.find("theme-editor-notice").is_some());

        // Clearing both optional fields restores pure inheritance (empty roles).
        for key in ["theme-role-7", "theme-role-6"] {
            rt.click(key);
            rt.key(KeyEvent {
                key: rune::Key::Command('a'),
                mods: rune::Mods::CTRL,
            });
            rt.key(KeyEvent {
                key: rune::Key::Backspace,
                mods: rune::Mods::NONE,
            });
            rt.frame(1.0 / 60.0);
        }
        let inherited = persisted(&rt).theme.unwrap();
        let inherited_spec = inherited
            .custom_themes
            .iter()
            .find(|t| t.id == inherited.id)
            .unwrap();
        assert!(inherited_spec.roles.is_empty());

        // Invalid hex must never write a broken colour into the shared theme.
        rt.click("theme-color-0");
        rt.key(KeyEvent {
            key: rune::Key::Command('a'),
            mods: rune::Mods::CTRL,
        });
        rt.paste("not-a-color");
        rt.frame(1.0 / 60.0);
        let unchanged = persisted(&rt).theme.unwrap();
        let spec2 = unchanged
            .custom_themes
            .iter()
            .find(|t| t.id == unchanged.id)
            .unwrap();
        assert_eq!(spec2.palette.bg.hex(), "#123456");
        assert!(rt.find("theme-editor-notice").is_some());
    }

    #[test]
    fn theme_preview_footer_matches_native_alignment_contract() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        let (preview, _) = rt.presented("candidate-preview").expect("preview visible");
        let center = preview[0] + preview[2] * 0.5;
        // Default: pagination on, hints off -> pagination stays at bottom-left.
        let (page, _) = rt
            .presented("preview-pagination")
            .expect("pagination preview visible");
        assert!(
            page[0] < center,
            "pagination must be left-anchored: {page:?}"
        );
        assert!(rt.find("preview-hints").is_none());

        // Both on -> pagination left, hints right, just like the GDI host.
        rt.click("theme-show-hints");
        rt.frame(1.0 / 60.0);
        let (page, _) = rt.presented("preview-pagination").unwrap();
        let (hints, _) = rt
            .presented("preview-hints")
            .expect("hints preview visible");
        assert!(page[0] < center);
        assert!(hints[0] > center, "hints must be right-anchored: {hints:?}");
        assert!(page[0] + page[2] < hints[0]);

        // Hints only -> still right-anchored; pagination must not be right.
        rt.click("theme-show-pagination");
        rt.frame(1.0 / 60.0);
        assert!(rt.find("preview-pagination").is_none());
        let (hints, _) = rt.presented("preview-hints").unwrap();
        assert!(hints[0] > center, "hints-only must remain right-anchored");
    }

    #[test]
    fn background_image_preview_and_backdrop_controls_use_managed_asset() {
        let (_dir, mut app) = isolated_app();
        let source = app.paths.home.join("fixture-bg.png");
        image::RgbaImage::from_pixel(160, 80, image::Rgba([30, 90, 170, 255]))
            .save(&source)
            .unwrap();
        let info = imee_core::background::import_background(&source, &app.paths).unwrap();
        let mut spec = imee_core::appearance::builtin_themes()
            .into_iter()
            .find(|theme| theme.id == "ink")
            .unwrap();
        spec.id = "custom-backdrop-1".into();
        spec.name = "背景测试".into();
        spec.background = imee_core::appearance::ThemeBackground {
            kind: imee_core::appearance::BackgroundKind::Image,
            image: Some(info.file_name.clone()),
            ..Default::default()
        };
        let mut ts = imee_core::appearance::ThemeSettings::default();
        ts.id = spec.id.clone();
        ts.auto_scheme = false;
        ts.custom_themes.push(spec);
        app.settings.theme = Some(ts);
        app.settings.palette = "custom-backdrop-1".into();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("preview-backdrop-note").is_some());
        assert!(rt.find("backdrop-kind-image").is_some());
        assert!(rt.find("backdrop-fit-tile").is_some());
        assert!(rt.find("backdrop-opacity").is_some());
        assert!(rt.find("backdrop-blur").is_some());
        assert!(rt.find("backdrop-tint").is_some());
        assert!(rt.find("backdrop-auto-readability").is_some());

        rt.click("backdrop-fit-tile");
        rt.click("backdrop-auto-readability");
        rt.frame(1.0 / 60.0);
        let saved = persisted(&rt).theme.unwrap();
        let custom = saved
            .custom_themes
            .iter()
            .find(|theme| theme.id == "custom-backdrop-1")
            .unwrap();
        assert_eq!(
            custom.background.fit,
            imee_core::appearance::BackgroundFit::Tile
        );
        assert!(!custom.background.auto_readability);
        assert!(rt.state.preview_backdrop_pixels.is_some());

        rt.click("backdrop-kind-solid");
        rt.frame(1.0 / 60.0);
        let saved = persisted(&rt).theme.unwrap();
        let custom = saved
            .custom_themes
            .iter()
            .find(|theme| theme.id == "custom-backdrop-1")
            .unwrap();
        assert_eq!(
            custom.background.kind,
            imee_core::appearance::BackgroundKind::Solid
        );
        assert!(custom.background.image.is_none());
        assert!(rt.state.preview_backdrop_pixels.is_none());
    }

    #[test]
    fn choosing_acrylic_from_builtin_clones_custom_theme_without_editing_catalog() {
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        rt.click("backdrop-kind-acrylic");
        rt.frame(1.0 / 60.0);
        let saved = persisted(&rt).theme.expect("theme persisted");
        assert!(saved.id.starts_with("custom-"));
        assert!(
            !rt.state.theme_editor_open,
            "background edits keep advanced editor closed"
        );
        let custom = saved
            .custom_themes
            .iter()
            .find(|theme| theme.id == saved.id)
            .unwrap();
        assert_eq!(
            custom.background.kind,
            imee_core::appearance::BackgroundKind::Acrylic
        );
        assert!(
            imee_core::appearance::builtin_themes()
                .iter()
                .find(|t| t.id == "ink")
                .unwrap()
                .background
                .kind
                == imee_core::appearance::BackgroundKind::Solid,
            "built-in catalogue must stay unchanged"
        );
    }

    #[test]
    fn native_theme_picker_previews_draft_then_commits_cancels_or_inherits() {
        const DT: f64 = 1.0 / 60.0;
        let (_dir, mut app) = isolated_app();
        app.page = Page::Appearance;
        let mut rt = runtime(app);
        rt.click("theme-copy-edit");
        rt.frame(DT);
        let committed_before = persisted(&rt).theme.expect("custom theme saved");
        let role_field = 10 + 2; // preedit_highlight_background is optional.

        rt.click("theme-role-swatch-2");
        rt.frame(DT);
        let opened = rt.state.theme_picker.as_ref().expect("palette opened");
        assert_eq!(opened.field, role_field);
        assert!(rt.find("theme-color-picker").is_some());
        let original = opened.color;
        let (track, _) = rt
            .presented("theme-picker-brightness")
            .expect("brightness track painted");
        let y = track[1] + track[3] * 0.5;
        let x = track[0] + track[2] * 0.72;
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(DT);
        rt.pointer_move(track[0] + track[2] * 0.58, y);
        rt.frame(DT);
        rt.pointer_up(track[0] + track[2] * 0.58, y);
        rt.frame(DT);
        let draft = rt.state.theme_picker.as_ref().unwrap().color;
        assert_ne!(draft, original, "dragging brightness changes the draft");

        // The native preview receives exactly one overridden resolved role.
        let preview = theme_ui::preview_appearance(&rt.state);
        let preview_spec = preview
            .theme
            .custom_themes
            .iter()
            .find(|t| t.id == preview.theme.id)
            .unwrap();
        assert_eq!(
            preview_spec.roles.preedit_highlight_background,
            Some(draft)
        );
        assert_eq!(
            rt.state.theme_editor_hex[role_field].text,
            "",
            "draft must not fill the code field before confirmation"
        );
        assert_eq!(
            persisted(&rt).theme.unwrap(),
            committed_before,
            "draft must never write the committed theme"
        );

        // Escape discards the draft and restores the committed preview.
        rt.key(KeyEvent::from(rune::Key::Escape));
        rt.frame(DT);
        assert!(rt.state.theme_picker.is_none());
        let restored = theme_ui::preview_appearance(&rt.state);
        assert!(
            restored.theme.custom_themes[0]
                .roles
                .preedit_highlight_background
                .is_none()
        );

        // Confirm writes the final hex and persists it atomically.
        rt.click("theme-role-swatch-2");
        rt.frame(DT);
        let (track, _) = rt.presented("theme-picker-brightness").unwrap();
        let x = track[0] + track[2] * 0.72;
        let y = track[1] + track[3] * 0.5;
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(DT);
        rt.pointer_up(x, y);
        rt.frame(DT);
        let chosen = rt.state.theme_picker.as_ref().unwrap().color;
        rt.click("theme-picker-confirm");
        rt.frame(DT);
        assert!(rt.state.theme_picker.is_none());
        assert_eq!(rt.state.theme_editor_hex[role_field].text, chosen.hex());
        let saved = persisted(&rt).theme.unwrap();
        let saved_spec = saved.custom_themes.iter().find(|t| t.id == saved.id).unwrap();
        assert_eq!(saved_spec.roles.preedit_highlight_background, Some(chosen));
        assert!(saved_spec.roles.preedit_text.is_none());

        // "恢复继承" clears the override instead of freezing another color.
        rt.click("theme-role-swatch-2");
        rt.frame(DT);
        rt.click("theme-picker-inherit");
        rt.frame(DT);
        assert!(rt.state.theme_picker.is_none());
        assert!(rt.state.theme_editor_hex[role_field].text.is_empty());
        let inherited = persisted(&rt).theme.unwrap();
        let inherited_spec = inherited
            .custom_themes
            .iter()
            .find(|t| t.id == inherited.id)
            .unwrap();
        assert!(inherited_spec.roles.preedit_highlight_background.is_none());

        // Cancelling a base-token palette leaves both field and disk untouched.
        let before_cancel = persisted(&rt).theme.unwrap();
        let before_hex = rt.state.theme_editor_hex[3].text.clone();
        rt.click("theme-color-swatch-3");
        rt.frame(DT);
        assert_eq!(rt.state.theme_picker.as_ref().unwrap().field, 3);
        rt.click("theme-picker-cancel");
        rt.frame(DT);
        assert!(rt.state.theme_picker.is_none());
        assert_eq!(rt.state.theme_editor_hex[3].text, before_hex);
        assert_eq!(persisted(&rt).theme.unwrap(), before_cancel);
    }
}
