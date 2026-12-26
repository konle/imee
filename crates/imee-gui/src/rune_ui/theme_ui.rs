//! Rune-side theme center: shared-token live preview, gallery, behavior
//! controls, custom editor and portable theme import/export.

use super::*;
use imee_core::appearance::{
    BackgroundFit, BackgroundKind, BrandMode, CandidateDensity, CandidateLayoutMode, CommentLayout,
    ResolvedRoleColors, ResolvedTheme, Rgb, SelectionStyle, ThemeBackground, ThemePalette,
    ThemeRoleColors, ThemeSettings, ThemeSpec, ThemeStyle, builtin_themes,
    detect_system_appearance, resolve_backdrop, resolve_theme,
};
use imee_core::background::{
    current_wallpaper_path, export_theme_package, import_background, import_theme_package,
    render_backdrop, render_preview_acrylic,
};
use std::sync::Arc;

const COLOR_LABELS: [&str; 10] = [
    "背景 bg",
    "表面 surface",
    "选中底 highlight",
    "强调 accent",
    "强调上文字 on_accent",
    "正文 text",
    "次要 secondary",
    "弱化 muted",
    "边框 border",
    "阴影 shadow",
];

/// Optional fine-grained roles shown after the ten base palette tokens, in
/// the same order as [`ThemeRoleColors`] and [`ResolvedRoleColors`].
const ROLE_LABELS: [&str; 13] = [
    "预编辑正文",
    "预编辑高亮文字",
    "预编辑高亮底",
    "候选正文",
    "未选中序号",
    "未选中注释",
    "选中候选文字",
    "选中序号",
    "选中注释",
    "选中边框",
    "选中标记",
    "上一页箭头",
    "下一页箭头",
];

fn role_color(roles: &ResolvedRoleColors, index: usize) -> Rgb {
    match index {
        0 => roles.preedit_text,
        1 => roles.preedit_highlight_text,
        2 => roles.preedit_highlight_background,
        3 => roles.candidate_text,
        4 => roles.label,
        5 => roles.comment,
        6 => roles.selected_candidate_text,
        7 => roles.selected_label,
        8 => roles.selected_comment,
        9 => roles.selection_border,
        10 => roles.selection_mark,
        11 => roles.previous_page,
        _ => roles.next_page,
    }
}

fn role_override(roles: &ThemeRoleColors, index: usize) -> Option<Rgb> {
    match index {
        0 => roles.preedit_text,
        1 => roles.preedit_highlight_text,
        2 => roles.preedit_highlight_background,
        3 => roles.candidate_text,
        4 => roles.label,
        5 => roles.comment,
        6 => roles.selected_candidate_text,
        7 => roles.selected_label,
        8 => roles.selected_comment,
        9 => roles.selection_border,
        10 => roles.selection_mark,
        11 => roles.previous_page,
        _ => roles.next_page,
    }
}

fn set_role_override(roles: &mut ThemeRoleColors, index: usize, value: Option<Rgb>) {
    match index {
        0 => roles.preedit_text = value,
        1 => roles.preedit_highlight_text = value,
        2 => roles.preedit_highlight_background = value,
        3 => roles.candidate_text = value,
        4 => roles.label = value,
        5 => roles.comment = value,
        6 => roles.selected_candidate_text = value,
        7 => roles.selected_label = value,
        8 => roles.selected_comment = value,
        9 => roles.selection_border = value,
        10 => roles.selection_mark = value,
        11 => roles.previous_page = value,
        _ => roles.next_page = value,
    }
}

pub(super) fn state(s: &App) -> ThemeSettings {
    s.settings.effective_theme_settings().normalized()
}

pub(super) fn resolved(s: &App) -> ResolvedTheme {
    resolve_theme(&state(s), detect_system_appearance())
}

fn palette_color(p: &ThemePalette, index: usize) -> Rgb {
    match index {
        0 => p.bg,
        1 => p.surface,
        2 => p.highlight,
        3 => p.accent,
        4 => p.on_accent,
        5 => p.text,
        6 => p.secondary,
        7 => p.muted,
        8 => p.border,
        _ => p.shadow,
    }
}

fn set_palette_color(p: &mut ThemePalette, index: usize, value: Rgb) {
    match index {
        0 => p.bg = value,
        1 => p.surface = value,
        2 => p.highlight = value,
        3 => p.accent = value,
        4 => p.on_accent = value,
        5 => p.text = value,
        6 => p.secondary = value,
        7 => p.muted = value,
        8 => p.border = value,
        _ => p.shadow = value,
    }
}

pub(super) fn rgb_color(rgb: Rgb) -> Color {
    rune::hex(&rgb.hex()).unwrap_or(c("#000000"))
}

fn mutate(s: &mut App, f: impl FnOnce(&mut ThemeSettings)) {
    let mut theme = state(s);
    f(&mut theme);
    theme = theme.normalized();
    s.settings.palette = theme.id.clone();
    s.settings.theme = Some(theme);
    s.save_and_broadcast();
}

fn sync_editor(s: &mut App, spec: &ThemeSpec) {
    s.theme_editor_name = TextEdit::new(spec.name.clone());
    s.theme_editor_desc = TextEdit::new(spec.description.clone());
    let mut fields: Vec<TextEdit> = (0..COLOR_LABELS.len())
        .map(|i| TextEdit::new(palette_color(&spec.palette, i).hex()))
        .collect();
    fields.extend((0..ROLE_LABELS.len()).map(|i| {
        TextEdit::new(
            role_override(&spec.roles, i)
                .map(Rgb::hex)
                .unwrap_or_default(),
        )
    }));
    s.theme_editor_hex = fields;
}

/// Restore the advanced editor when the app reopens on a persisted custom
/// theme, so fields are populated before the first frame is rendered.
pub(crate) fn initialize(app: &mut App) {
    let theme = state(app);
    if theme.id.starts_with("custom-") {
        if let Some(spec) = theme.custom_themes.iter().find(|t| t.id == theme.id) {
            sync_editor(app, spec);
            app.theme_editor_open = true;
        }
    }
}

fn create_custom(s: &mut App) {
    let theme = state(s);
    if theme.id.starts_with("custom-") {
        if let Some(spec) = theme.custom_themes.iter().find(|t| t.id == theme.id) {
            sync_editor(s, spec);
        }
        s.theme_editor_open = true;
        return;
    }
    let mut spec = resolved(s).spec;
    let mut n = 1;
    loop {
        let candidate = format!("custom-{}-{n}", spec.pair);
        if !theme.custom_themes.iter().any(|t| t.id == candidate)
            && !builtin_themes().iter().any(|t| t.id == candidate)
        {
            spec.id = candidate;
            break;
        }
        n += 1;
    }
    spec.name = format!(
        "{} · 自定义",
        spec.name.chars().take(26).collect::<String>()
    );
    spec.description = "基于当前主题创建，可在高级编辑器中实时调整并导出。".into();
    sync_editor(s, &spec);
    let id = spec.id.clone();
    mutate(s, move |t| {
        t.custom_themes.push(spec);
        t.id = id;
        t.auto_scheme = false;
        t.follow_accent = false;
    });
    s.theme_editor_open = true;
    s.theme_editor_notice = Some((
        "已创建自定义主题；修改会立即保存并重绘真实候选窗。".into(),
        true,
    ));
}

fn commit_editor(s: &mut App, colors: bool) -> bool {
    let mut theme = state(s);
    if !theme.id.starts_with("custom-") {
        s.theme_editor_notice = Some(("当前不是自定义主题，请先创建或导入。".into(), false));
        return false;
    }
    let Some(idx) = theme.custom_themes.iter().position(|t| t.id == theme.id) else {
        return false;
    };
    let mut spec = theme.custom_themes[idx].clone();
    spec.name = s.theme_editor_name.text.trim().chars().take(40).collect();
    if spec.name.is_empty() {
        spec.name = "我的主题".into();
    }
    spec.description = s.theme_editor_desc.text.trim().chars().take(160).collect();
    let mut invalid = Vec::new();
    if colors {
        if s.theme_editor_hex.len() < COLOR_LABELS.len() + ROLE_LABELS.len() {
            return false;
        }
        for i in 0..COLOR_LABELS.len() {
            match Rgb::from_hex(&s.theme_editor_hex[i].text) {
                Some(rgb) => set_palette_color(&mut spec.palette, i, rgb),
                None => invalid.push(COLOR_LABELS[i].split(' ').next().unwrap_or("颜色")),
            }
        }
        for i in 0..ROLE_LABELS.len() {
            let raw = s.theme_editor_hex[COLOR_LABELS.len() + i].text.trim();
            if raw.is_empty() {
                // Empty means inherit the semantic fallback, not black.
                set_role_override(&mut spec.roles, i, None);
            } else {
                match Rgb::from_hex(raw) {
                    Some(rgb) => set_role_override(&mut spec.roles, i, Some(rgb)),
                    None => invalid.push(ROLE_LABELS[i]),
                }
            }
        }
    }
    if !invalid.is_empty() {
        s.theme_editor_notice = Some((
            format!(
                "这些颜色不是 #rrggbb 格式，保留修改前的值：{}",
                invalid.join("、")
            ),
            false,
        ));
        return false;
    }
    let warnings = spec.contrast_warnings();
    spec = spec.normalized();
    theme.custom_themes[idx] = spec;
    s.settings.palette = theme.id.clone();
    s.settings.theme = Some(theme);
    s.save_and_broadcast();
    s.theme_editor_notice = if warnings.is_empty() {
        Some(("已保存并广播；对比度检查通过。".into(), true))
    } else {
        Some((
            format!("已保存并广播，但请注意可读性：{}", warnings.join("；")),
            false,
        ))
    };
    true
}

fn name_changed(s: &mut App, _tx: &mut Tx) {
    commit_editor(s, false);
}

fn color_changed(s: &mut App, _tx: &mut Tx) {
    commit_editor(s, true);
}

fn import(s: &mut App) {
    let Some(path) = rfd::FileDialog::new()
        .set_title("导入 Imee 主题 JSON")
        .add_filter("Imee Theme JSON", &["json"])
        .pick_file()
    else {
        return;
    };
    let parsed = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取失败：{e}"))
        .and_then(|text| import_theme_package(&text, &s.paths));
    match parsed {
        Ok(mut spec) => {
            let theme = state(s);
            let base = spec.id.trim_start_matches("custom-").to_string();
            let mut n = 1;
            let mut id = format!("custom-{base}");
            while theme.custom_themes.iter().any(|t| t.id == id)
                || builtin_themes().iter().any(|t| t.id == id)
            {
                n += 1;
                id = format!("custom-{base}-{n}");
            }
            spec.id = id.clone();
            sync_editor(s, &spec);
            let name = spec.name.clone();
            mutate(s, move |t| {
                t.custom_themes.push(spec);
                t.id = id.clone();
                t.auto_scheme = false;
                t.follow_accent = false;
            });
            s.theme_editor_open = true;
            s.theme_editor_notice = Some((
                format!("已导入「{name}」并应用；可在高级编辑器中继续调整。"),
                true,
            ));
        }
        Err(error) => s.theme_editor_notice = Some((format!("导入主题失败：{error}"), false)),
    }
}

fn export(s: &mut App) {
    let resolved = resolved(s);
    let suggested = format!("imee-{}.imeetheme.json", resolved.spec.id);
    let Some(path) = rfd::FileDialog::new()
        .set_title("导出当前主题")
        .add_filter("Imee Theme JSON", &["json"])
        .set_file_name(&suggested)
        .save_file()
    else {
        return;
    };
    match export_theme_package(&resolved.spec, &s.paths)
        .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()))
    {
        Ok(()) => s.theme_editor_notice = Some((format!("已导出主题到 {}", path.display()), true)),
        Err(error) => s.theme_editor_notice = Some((format!("导出失败：{error}"), false)),
    }
}

fn delete_custom(s: &mut App) {
    let theme = state(s);
    let current = theme.id.clone();
    if !current.starts_with("custom-") {
        return;
    }
    let dark = theme
        .custom_themes
        .iter()
        .find(|t| t.id == current)
        .map(|t| t.dark)
        .unwrap_or(false);
    mutate(s, |t| {
        t.custom_themes.retain(|x| x.id != current);
        t.id = if dark { "midnight" } else { "ink" }.into();
        t.auto_scheme = false;
    });
    s.theme_editor_open = false;
    s.theme_editor_notice = Some(("已移除自定义主题，并切换到内置主题。".into(), true));
}

fn theme_card(theme: &ThemeSpec, selected: bool, resolved_accent: Rgb) -> El {
    let p = &theme.palette;
    let swatch = |rgb: Rgb, w: f32| {
        el().w(w)
            .h(18.0)
            .radius(if theme.style == ThemeStyle::Pixel {
                0.0
            } else {
                5.0
            })
            .fill(rgb_color(rgb))
            .border(1.0, rgb_color(p.border))
    };
    // Paint the sample word on the theme's own background. Putting a dark
    // theme's near-white text directly on the light settings card made it
    // appear empty; a mini candidate pill proves the actual text contrast.
    let samples = row()
        .gap(4.0)
        .items_center()
        .child(swatch(p.bg, 26.0))
        .child(swatch(p.surface, 20.0))
        .child(swatch(p.highlight, 20.0))
        .child(swatch(p.accent, 20.0))
        .child(
            row()
                .px(6.0)
                .py(3.0)
                .radius(if theme.style == ThemeStyle::Pixel {
                    0.0
                } else {
                    4.0
                })
                .fill(rgb_color(p.bg))
                .border(1.0, rgb_color(p.border))
                .child(
                    text("1. 你好")
                        .font(label_style(12.0, 600.0))
                        .color(rgb_color(p.text)),
                ),
        );
    let mut tag = if theme.dark { "深色" } else { "浅色" }.to_string();
    match theme.style {
        ThemeStyle::Classic => {}
        ThemeStyle::Pixel => tag.push_str(" · 像素"),
        ThemeStyle::Glass => tag.push_str(" · 玻璃"),
    }
    if selected {
        tag.push_str(" · ● 使用中");
    }
    col()
        .key(format!("theme-card-{}", theme.id))
        .role("button")
        .label(format!("{}（{tag}）", theme.name))
        .focusable(true)
        .press_on_return()
        .grow(1.0)
        .gap(6.0)
        .padding(11.0)
        .radius(10.0)
        .fill(if selected { c("#fffaf2") } else { card() })
        .border(
            if selected { 2.0 } else { 1.0 },
            if selected {
                rgb_color(resolved_accent)
            } else {
                line()
            },
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(samples),
        )
        .child(
            text(theme.name.clone())
                .font(label_style(13.0, 650.0))
                .color(ink()),
        )
        .child(
            text(theme.description.clone())
                .font(label_style(11.0, 400.0))
                .color(muted())
                .wrap(),
        )
        .child(text(tag).font(label_style(10.5, 400.0)).color(muted()))
}

pub(super) fn gallery(s: &App, settings: &ThemeSettings, res: &ResolvedTheme) -> El {
    let mut out = col().w_full().gap(9.0);
    let active = res.selected_id.clone();
    for chunk in builtin_themes().chunks(3) {
        let mut row_el = row().w_full().gap(9.0).items_start();
        for theme in chunk {
            let id = theme.id.clone();
            let card = theme_card(theme, id == active, res.spec.palette.accent).on_press(
                move |s: &mut App, _tx: &mut Tx| {
                    let id = id.clone();
                    mutate(s, move |t| {
                        t.id = id;
                        t.auto_scheme = false;
                    });
                    s.theme_editor_open = false;
                    s.theme_editor_notice = None;
                },
            );
            row_el = row_el.child(card);
        }
        out = out.child(row_el);
    }
    if !settings.custom_themes.is_empty() {
        out = out.child(section("我的主题 · Custom"));
        for chunk in settings.custom_themes.chunks(3) {
            let mut row_el = row().w_full().gap(9.0).items_start();
            for theme in chunk {
                let id = theme.id.clone();
                let spec = theme.clone();
                let card = theme_card(theme, id == active, res.spec.palette.accent).on_press(
                    move |s: &mut App, _tx: &mut Tx| {
                        let id = id.clone();
                        sync_editor(s, &spec);
                        mutate(s, move |t| {
                            t.id = id;
                            t.auto_scheme = false;
                        });
                        s.theme_editor_open = true;
                        s.theme_editor_notice = None;
                    },
                );
                row_el = row_el.child(card);
            }
            out = out.child(row_el);
        }
    }
    out
}

pub(super) fn controls(s: &App, settings: &ThemeSettings, res: &ResolvedTheme) -> El {
    let auto = settings.auto_scheme;
    let accent = settings.follow_accent;
    let hc = settings.force_high_contrast;
    col()
        .w_full()
        .gap(9.0)
        .child(section("颜色、深浅与无障碍"))
        .child(
            check(
                "theme-follow-system",
                "跟随 Windows 浅色/深色，自动使用当前主题的配对主题（如 青瓷 ↔ 松烟、晨雾 ↔ 夜航）",
                auto,
            )
            .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.auto_scheme = !t.auto_scheme)),
        )
        .child(
            check(
                "theme-follow-accent",
                "使用 Windows 当前系统强调色（主题的强调色与强调文字随之调整；高对比时以可读性优先）",
                accent,
            )
            .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.follow_accent = !t.follow_accent)),
        )
        .child(
            check(
                "theme-force-high-contrast",
                "始终使用高对比主题（禁用半透明与装饰阴影）",
                hc,
            )
            .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.force_high_contrast = !t.force_high_contrast)),
        )
        .child(hint(format!(
            "当前解析：{}（{}）；{}；{}",
            res.spec.name,
            if res.dark { "深色" } else { "浅色" },
            if res.system_accent {
                "已采用 Windows 强调色"
            } else {
                "使用主题强调色"
            },
            if res.glass_active() {
                "玻璃半透明生效"
            } else if res.spec.style == ThemeStyle::Glass {
                "玻璃已降级为不透明"
            } else {
                "实色不透明"
            }
        )))
        .child(section("布局与密度"))
        .child(
            row()
                .w_full()
                .gap(7.0)
                .flex_wrap()
                .items_center()
                .child(
                    button("theme-layout-horizontal", "横向单行 / 自动换行")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.layout = "horizontal".into())),
                )
                .child(
                    button("theme-layout-two_row", "横向双行")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.layout = "two_row".into())),
                )
                .child(
                    button("theme-layout-vertical", "竖排列表")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.layout = "vertical".into())),
                )
                .child(
                    button("theme-density-comfortable", "舒适")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.density = "comfortable".into())),
                )
                .child(
                    button("theme-density-compact", "紧凑")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.density = "compact".into())),
                ),
        )
        .child(
            text(format!(
                "当前布局：{} · {}；{}",
                res.layout.as_str(),
                res.density.as_str(),
                if res.layout == CandidateLayoutMode::Vertical {
                    "适合长注释与代码场景"
                } else {
                    "适合日常输入"
                }
            ))
            .font(label_style(11.5, 450.0))
            .color(muted()),
        )
        .child(section("选中态风格（不只靠颜色表达）"))
        .child(
            row()
                .w_full()
                .gap(7.0)
                .flex_wrap()
                .child(
                    button("theme-selection-fill", "柔和填充")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.selection = "fill".into())),
                )
                .child(
                    button("theme-selection-outline", "填充细框")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.selection = "outline".into())),
                )
                .child(
                    button("theme-selection-left_bar", "左侧色条")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.selection = "left_bar".into())),
                )
                .child(
                    button("theme-selection-underline", "下划线")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.selection = "underline".into())),
                )
                .child(
                    button("theme-selection-minimal", "极简无底")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.selection = "minimal".into())),
                ),
        )
        .child(section("候选细节"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    check("theme-show-labels", "显示序号", res.show_labels)
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.show_labels = !t.show_labels)),
                )
                .child(
                    check("theme-show-hints", "底部操作提示", res.show_hints)
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.show_hints = !t.show_hints)),
                )
                .child(
                    check("theme-show-pagination", "分页页码与翻页提示", res.show_pagination)
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.show_pagination = !t.show_pagination)),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(7.0)
                .flex_wrap()
                .items_center()
                .child(
                    text("品牌胶囊：")
                        .font(label_style(12.0, 550.0))
                        .color(muted()),
                )
                .child(
                    button("theme-brand-always", "总是")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.brand = "always".into())),
                )
                .child(
                    button("theme-brand-first_page", "仅首页")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.brand = "first_page".into())),
                )
                .child(
                    button("theme-brand-hidden", "隐藏")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.brand = "hidden".into())),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(7.0)
                .flex_wrap()
                .items_center()
                .child(
                    text("注释排版：")
                        .font(label_style(12.0, 550.0))
                        .color(muted()),
                )
                .child(
                    button("theme-comment-below", "词下小字")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.comment_layout = "below".into())),
                )
                .child(
                    button("theme-comment-inline", "词后同行")
                        .on_press(|s: &mut App, _tx: &mut Tx| mutate(s, |t| t.comment_layout = "inline".into())),
                ),
        )
}

/// Re-render the background preview only when its composited token key changes.
/// Decoding/blur runs in the poll hook, never while walking the element tree.
pub(super) fn sync_preview_backdrop(s: &mut App) -> bool {
    let res = resolved(s);
    let backdrop = resolve_backdrop(&res, &s.paths);
    let key = format!(
        "{:?}|{:?}|{:.3}|{:.2}|{:.3}|{}|{}|{}|{}|{}|{}|{}",
        backdrop.source,
        backdrop.fit,
        backdrop.opacity,
        backdrop.blur,
        backdrop.tint,
        backdrop.tint_color.hex(),
        backdrop.auto_readability,
        res.spec.id,
        res.spec.palette.bg.hex(),
        res.spec.palette.text.hex(),
        res.layout.as_str(),
        backdrop.fallback_reason.clone().unwrap_or_default()
    );
    if key == s.preview_backdrop_key {
        return false;
    }
    s.preview_backdrop_key = key;
    s.preview_backdrop_pixels = None;
    s.preview_backdrop_note = backdrop.fallback_reason.clone();
    let target_w = 720u32;
    // Match the content-like aspect so Rune's intrinsic image sizing does not
    // make the preview card much taller than its text. Tall layouts expand the
    // card to their content and SurfaceFit::Fill covers that space.
    let target_h = match res.layout {
        CandidateLayoutMode::TwoRow => 160u32,
        CandidateLayoutMode::Vertical => 190u32,
        CandidateLayoutMode::Horizontal => 112u32,
    };
    if backdrop.is_image_based() {
        match render_backdrop(&backdrop, &res.spec, target_w, target_h, 1.0) {
            Ok(rendered) => {
                let cache = rune::ImageCache::new(Arc::new(|| {}) as rune::Waker);
                let img = cache.rgba(rendered.width, rendered.height, rendered.rgba);
                s.preview_backdrop_pixels = Some(img.pixels().clone());
                s.preview_backdrop_note = Some(format!(
                    "背景预览已合成：{}，自动蒙层 {:.0}%{})",
                    match backdrop.source {
                        imee_core::appearance::BackdropSource::Image(_) => "自定义图片",
                        imee_core::appearance::BackdropSource::Wallpaper(_) => "当前桌面壁纸",
                        _ => "背景",
                    },
                    rendered.effective_tint * 100.0,
                    if backdrop.auto_readability {
                        "（自动可读性保护）"
                    } else {
                        ""
                    }
                ));
            }
            Err(error) => {
                s.preview_backdrop_note =
                    Some(format!("背景渲染失败，预览已回退到主题底色：{error}"));
            }
        }
    } else if backdrop.is_acrylic() {
        match render_preview_acrylic(&backdrop, &res.spec, target_w, target_h, 1.0) {
            Ok(rendered) => {
                let cache = rune::ImageCache::new(Arc::new(|| {}) as rune::Waker);
                let img = cache.rgba(rendered.width, rendered.height, rendered.rgba);
                s.preview_backdrop_pixels = Some(img.pixels().clone());
                s.preview_backdrop_note = Some(
                    "毛玻璃预览以当前桌面壁纸虚化示意；真实候选窗由 Windows 合成效果绘制，不支持时安全降级。"
                        .into(),
                );
            }
            Err(note) => s.preview_backdrop_note = Some(note),
        }
    }
    true
}

fn clone_for_background(s: &mut App) -> bool {
    if state(s).id.starts_with("custom-") {
        return false;
    }
    create_custom(s);
    // Background edits should not force the large advanced editor open.
    s.theme_editor_open = false;
    s.theme_editor_notice = None;
    true
}

fn update_custom_background(s: &mut App, f: impl FnOnce(&mut ThemeBackground)) {
    clone_for_background(s);
    let id = state(s).id;
    mutate(s, move |t| {
        if let Some(spec) = t.custom_themes.iter_mut().find(|x| x.id == id) {
            f(&mut spec.background);
            spec.background = spec.background.clone().normalized();
        }
    });
}

fn choose_background_image(s: &mut App) {
    let Some(path) = rfd::FileDialog::new()
        .set_title("选择候选窗背景图片（PNG / JPG / BMP）")
        .add_filter("背景图片", &["png", "jpg", "jpeg", "bmp"])
        .pick_file()
    else {
        return;
    };
    match import_background(&path, &s.paths) {
        Ok(info) => {
            let initial = !matches!(
                resolved(s).spec.background.kind,
                BackgroundKind::Image | BackgroundKind::Wallpaper
            );
            update_custom_background(s, |background| {
                if initial {
                    *background = ThemeBackground {
                        kind: BackgroundKind::Image,
                        image: None,
                        ..ThemeBackground::default()
                    };
                }
                background.kind = BackgroundKind::Image;
                background.image = Some(info.file_name.clone());
            });
            s.theme_editor_notice = Some((
                format!(
                    "已导入背景图 {}×{}（规范化 PNG {} KB，托管复制到 Imee 主题目录）；自动蒙层保护已开启。",
                    info.width,
                    info.height,
                    (info.bytes / 1024).max(1)
                ),
                true,
            ));
        }
        Err(error) => {
            s.theme_editor_notice = Some((format!("导入背景图片失败：{error}"), false));
        }
    }
}

fn backdrop_set_kind(s: &mut App, kind: BackgroundKind) {
    let current = resolved(s).spec.background.clone().normalized();
    let custom = state(s).id.starts_with("custom-");
    match kind {
        BackgroundKind::Image => {
            choose_background_image(s);
            return;
        }
        BackgroundKind::Wallpaper => {
            if current_wallpaper_path().is_none() {
                s.theme_editor_notice = Some((
                    "未找到当前 Windows 桌面壁纸文件（纯色桌面或壁纸路径不可用）".into(),
                    false,
                ));
                return;
            }
            if custom && current.kind == BackgroundKind::Wallpaper {
                return;
            }
            update_custom_background(s, |background| {
                let keep = matches!(
                    background.kind,
                    BackgroundKind::Image | BackgroundKind::Wallpaper
                );
                background.kind = BackgroundKind::Wallpaper;
                if !keep {
                    background.fit = BackgroundFit::Cover;
                    background.opacity = 0.78;
                    background.blur = 0.0;
                    background.tint = 0.62;
                    background.auto_readability = true;
                }
            });
            s.theme_editor_notice = Some((
                "已跟随当前 Windows 桌面壁纸；背景仅在 Imee 候选窗内部裁切显示，不读取或修改你的原始图片。"
                    .into(),
                true,
            ));
        }
        BackgroundKind::Acrylic => {
            if !custom && current.kind == BackgroundKind::Acrylic {
                return;
            }
            if custom && current.kind == BackgroundKind::Acrylic {
                return;
            }
            update_custom_background(s, |background| {
                *background = ThemeBackground::acrylic();
            });
            s.theme_editor_notice = Some((
                "已切换为系统毛玻璃材质；在 Windows 支持时显示柔光透明，高对比/RDP/减透明环境自动回退实色。"
                    .into(),
                true,
            ));
        }
        BackgroundKind::Solid => {
            if current.kind == BackgroundKind::Solid && !custom {
                return;
            }
            if current.kind == BackgroundKind::Solid && custom {
                return;
            }
            update_custom_background(s, |background| {
                background.kind = BackgroundKind::Solid;
                background.image = None;
            });
            s.theme_editor_notice = Some(("已恢复主题纯色背景。".into(), true));
        }
    }
}

fn remove_background_image(s: &mut App) {
    if !state(s).id.starts_with("custom-") {
        return;
    }
    update_custom_background(s, |background| {
        background.kind = BackgroundKind::Solid;
        background.image = None;
    });
    s.theme_editor_notice = Some((
        "已移除该主题的自定义背景图并恢复纯色；源图片未被修改。".into(),
        true,
    ));
}

fn backdrop_set_fit(s: &mut App, fit: BackgroundFit) {
    update_custom_background(s, move |background| {
        background.fit = fit;
    });
    s.theme_editor_notice = Some((format!("背景适配已切换为 {}", fit.as_str()), true));
}

fn set_backdrop_opacity(s: &mut App, v: f32) {
    update_custom_background(s, move |background| background.opacity = v);
}
fn set_backdrop_blur(s: &mut App, v: f32) {
    update_custom_background(s, move |background| background.blur = v);
}
fn set_backdrop_tint(s: &mut App, v: f32) {
    update_custom_background(s, move |background| background.tint = v);
}
fn set_backdrop_auto_toggle(s: &mut App) {
    let current = resolved(s).spec.background.auto_readability;
    update_custom_background(s, move |background| {
        background.auto_readability = !current;
    });
}

/// "背景与质感" panel: local image/wallpaper/acrylic choice, fit, blur, scrim
/// and readability protection. Editing a built-in theme clones it into a
/// custom theme so the built-in catalogue stays curated and reproducible.
pub(super) fn backdrop_panel(s: &App) -> El {
    let res = resolved(s);
    let backdrop = resolve_backdrop(&res, &s.paths);
    let bg = res.spec.background.clone().normalized();
    let kind = bg.kind;
    let is_custom = state(s).id.starts_with("custom-");
    let source_label = match &backdrop.source {
        imee_core::appearance::BackdropSource::Solid => "主题纯色".to_string(),
        imee_core::appearance::BackdropSource::Image(path) => format!(
            "自定义图片 · {}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("背景图")
        ),
        imee_core::appearance::BackdropSource::Wallpaper(_) => "当前 Windows 桌面壁纸".to_string(),
        imee_core::appearance::BackdropSource::Acrylic => "系统毛玻璃".to_string(),
    };
    let kind_button = |key: &'static str, label: &'static str, target: BackgroundKind| {
        let btn = if kind == target {
            primary(key, label)
        } else {
            button(key, label)
        };
        btn.on_press(move |s: &mut App, _tx: &mut Tx| backdrop_set_kind(s, target))
    };
    let mut out = col()
        .w_full()
        .gap(9.0)
        .child(section("背景与质感"))
        .child(hint("每套主题可独立设置背景。图片只接受本地 PNG/JPG/BMP，校验后规范化复制到 Imee 托管目录；高对比模式自动禁用背景图与透明，RDP/减透明环境关闭毛玻璃和模糊。"))
        .child(
            row()
                .w_full()
                .gap(7.0)
                .flex_wrap()
                .items_center()
                .child(kind_button("backdrop-kind-solid", "主题纯色", BackgroundKind::Solid))
                .child(kind_button("backdrop-kind-image", "本地图片…", BackgroundKind::Image))
                .child(kind_button(
                    "backdrop-kind-wallpaper",
                    "跟随桌面壁纸",
                    BackgroundKind::Wallpaper,
                ))
                .child(kind_button("backdrop-kind-acrylic", "系统毛玻璃", BackgroundKind::Acrylic))
                .child(if kind == BackgroundKind::Image && is_custom {
                    button("backdrop-remove-image", "移除图片").on_press(|s: &mut App, _tx: &mut Tx| remove_background_image(s))
                } else {
                    el().h(0.0)
                })
                .child(button("backdrop-import-image", "选择本地图片…").on_press(|s: &mut App, _tx: &mut Tx| choose_background_image(s))),
        )
        .child(
            text(format!(
                "当前材质：{}；{}",
                source_label,
                if backdrop.is_acrylic() {
                    "由 Windows 合成透明，预览仅供参考".to_string()
                } else if backdrop.is_image_based() {
                    format!(
                        "适配 {} · 图片贡献 {:.0}%{} · 模糊 {:.0}px · 主题蒙层 {:.0}%{}",
                        bg.fit.as_str(),
                        bg.opacity * 100.0,
                        if bg.auto_readability { "（自动可读性）" } else { "" },
                        bg.blur,
                        bg.tint * 100.0,
                        if bg.auto_readability { " + 自动提升" } else { "" }
                    )
                } else {
                    "纯色".to_string()
                }
            ))
            .font(label_style(11.5, 500.0))
            .color(muted()),
        );
    if let Some(reason) = &backdrop.fallback_reason {
        out = out.child(
            text(format!("⚠ {reason}"))
                .key("backdrop-fallback")
                .font(label_style(11.5, 550.0))
                .color(amber())
                .wrap(),
        );
    }
    if let Some((notice, ok)) = &s.theme_editor_notice {
        out = out.child(
            text(notice.clone())
                .key("backdrop-notice")
                .font(label_style(11.5, 500.0))
                .color(if *ok { green() } else { amber() })
                .wrap(),
        );
    }
    if backdrop.is_image_based() && is_custom {
        let fit_btn = |key: &'static str, label: &'static str, target: BackgroundFit| {
            let btn = if bg.fit == target {
                primary(key, label)
            } else {
                button(key, label)
            };
            btn.on_press(move |s: &mut App, _tx: &mut Tx| backdrop_set_fit(s, target))
        };
        out = out
            .child(
                row()
                    .w_full()
                    .gap(7.0)
                    .flex_wrap()
                    .items_center()
                    .child(text("图片适配：").font(label_style(12.0, 550.0)).color(muted()))
                    .child(fit_btn("backdrop-fit-cover", "填充裁切 Cover", BackgroundFit::Cover))
                    .child(fit_btn("backdrop-fit-contain", "完整显示 Contain", BackgroundFit::Contain))
                    .child(fit_btn("backdrop-fit-tile", "平铺 Tile", BackgroundFit::Tile)),
            )
            .child(slider_control(
                "backdrop-opacity",
                "图片贡献 · 0–100%（越低越接近主题底色）",
                bg.opacity,
                0.0,
                1.0,
                0.05,
                false,
                format!("{:.0}%", bg.opacity * 100.0),
                set_backdrop_opacity,
            ))
            .child(slider_control(
                "backdrop-blur",
                "背景模糊 · 0–24px（渲染前预模糊并缓存）",
                bg.blur,
                0.0,
                24.0,
                1.0,
                false,
                format!("{:.0}px", bg.blur),
                set_backdrop_blur,
            ))
            .child(slider_control(
                "backdrop-tint",
                "主题蒙层 · 0–95%（在图片上叠加主题底色以保护文字）",
                bg.tint,
                0.0,
                0.95,
                0.05,
                false,
                format!("{:.0}%", bg.tint * 100.0),
                set_backdrop_tint,
            ))
            .child(
                check(
                    "backdrop-auto-readability",
                    "自动可读性保护：按图片均值亮度自动提高主题蒙层，确保正文对比度目标（4.5:1，高对比 7:1）",
                    bg.auto_readability,
                )
                .on_press(|s: &mut App, _tx: &mut Tx| set_backdrop_auto_toggle(s)),
            );
    }
    if kind == BackgroundKind::Acrylic {
        out = out.child(hint("系统毛玻璃会尝试 Windows 合成透明/模糊；无法支持的环境保持清晰实色。可在自定义主题的高级编辑器中调整玻璃不透明度。"));
    }
    if !is_custom && kind != BackgroundKind::Solid {
        out = out.child(hint("内置主题经过调校；直接修改背景会自动创建一个可编辑的自定义主题副本，不改变内置主题本身。"));
    }
    out
}

pub(super) fn preview(s: &App, res: &ResolvedTheme) -> El {
    let p = &res.spec.palette;
    let roles = res.role_colors();
    let shape = &res.spec.shape;
    let ty = &res.spec.typography;
    let scale = s.settings.candidate_scale.clamp(0.8, 1.4);
    let preview_family = s
        .preview_font_family
        .as_deref()
        .and_then(Family::try_intern)
        .unwrap_or(Family::Sans);
    let style_fn =
        move |size: f32, weight: f32| TextStyle::new(size, weight).family(preview_family);
    let compact = res.density == CandidateDensity::Compact;
    let pad = (if compact { 11.0 } else { 16.0 } * scale).round();
    let gap_px = (if compact { 2.0 } else { 4.0 } * scale).round();
    let cell_px = (if compact { 7.0 } else { 10.0 } * scale).round();
    let cell_py = (if compact { 3.0 } else { 5.0 } * scale).round();
    let words = [
        ("你好", "ni hao"),
        ("你好吗", "ma"),
        ("输入法", "ru fu fa"),
        ("词库", "ci ku"),
    ];
    let mut items: Vec<El> = Vec::new();
    for (index, (word, comment)) in words.iter().enumerate() {
        let selected = index == 0;
        let text_color = if selected {
            rgb_color(roles.selected_candidate_text)
        } else {
            rgb_color(roles.candidate_text)
        };
        let label_color = if selected {
            rgb_color(roles.selected_label)
        } else {
            rgb_color(roles.label)
        };
        let comment_color = if selected {
            rgb_color(roles.selected_comment)
        } else {
            rgb_color(roles.comment)
        };
        let mut line = row().gap(4.0).items_center();
        if res.show_labels {
            line = line.child(
                text(format!("{}.", index + 1))
                    .font(style_fn(ty.label_size * scale, 700.0))
                    .color(label_color),
            );
        }
        line = line.child(
            text(*word)
                .font(style_fn(
                    ty.candidate_size * scale,
                    ty.candidate_weight as f32,
                ))
                .color(text_color),
        );
        if res.comment_layout == CommentLayout::Inline && s.settings.show_comments {
            line = line.child(
                text(*comment)
                    .font(style_fn(ty.comment_size * scale, ty.comment_weight as f32))
                    .color(comment_color),
            );
        }
        let mut body = col().gap(1.0).child(line);
        if res.comment_layout == CommentLayout::Below && s.settings.show_comments {
            body = body.child(
                text(*comment)
                    .font(style_fn(ty.comment_size * scale, ty.comment_weight as f32))
                    .color(comment_color),
            );
        }
        let mut cell = col()
            .key(format!("preview-candidate-{index}"))
            .gap(2.0)
            .px(cell_px)
            .py(cell_py)
            .radius(shape.cell_radius.max(0.0));
        if selected {
            match res.selection {
                SelectionStyle::Fill => {
                    cell = cell.fill(rgb_color(p.highlight));
                }
                SelectionStyle::Outline => {
                    cell = cell
                        .fill(card())
                        .border(1.5, rgb_color(roles.selection_border));
                }
                SelectionStyle::LeftBar => {
                    cell = cell
                        .fill(rgb_color(p.highlight))
                        .border(2.0, rgb_color(roles.selection_mark));
                }
                SelectionStyle::Underline => {
                    body = body.child(el().h(2.0).w(56.0).fill(rgb_color(roles.selection_mark)));
                }
                SelectionStyle::Minimal => {}
            }
        }
        cell = cell.child(body);
        items.push(cell);
    }
    let gap = gap_px;
    let body = match res.layout {
        CandidateLayoutMode::Vertical => {
            let mut c = col().w_full().gap(gap);
            for item in items {
                c = c.child(item);
            }
            c
        }
        CandidateLayoutMode::TwoRow => {
            let mut c = col().w_full().gap(gap);
            let n = items.len();
            let mut iter = items.into_iter();
            for _ in 0..2 {
                let mut r = row().w_full().gap(gap).items_center();
                for _ in 0..n.div_ceil(2) {
                    if let Some(item) = iter.next() {
                        r = r.child(item);
                    }
                }
                c = c.child(r);
            }
            c
        }
        _ => {
            let mut r = row().w_full().gap(gap).flex_wrap().items_center();
            for item in items {
                r = r.child(item);
            }
            r
        }
    };
    let mut out = col()
        .key("candidate-preview")
        .w_full()
        .gap(if compact { 4.0 } else { 7.0 })
        .px(pad)
        .py((if compact { 8.0 } else { 12.0 } * scale).round())
        .radius(shape.radius.clamp(0.0, 16.0))
        .fill(rgb_color(p.bg))
        .border(shape.border_width.max(0.0), rgb_color(p.border))
        .clip_rounded(shape.radius.clamp(0.0, 16.0));
    if let Some(pixels) = &s.preview_backdrop_pixels {
        out = out.pixels_fit(pixels, rune::SurfaceFit::Fill);
    }
    let preedit_style = style_fn(ty.preedit_size * scale, ty.preedit_weight as f32);
    let highlight_style = style_fn(ty.preedit_size * scale, ty.preedit_weight as f32);
    let composition = row()
        .key("preview-composition")
        .w_fit()
        .gap(1.0)
        .items_center()
        .child(
            text("ni ")
                .font(preedit_style)
                .color(rgb_color(roles.preedit_text)),
        )
        .child(
            row()
                .px(4.0)
                .py(1.0)
                .radius(if res.spec.style == ThemeStyle::Pixel {
                    0.0
                } else {
                    shape.cell_radius.clamp(0.0, 8.0)
                })
                .fill(rgb_color(roles.preedit_highlight_background))
                .child(
                    text("hao")
                        .font(highlight_style)
                        .color(rgb_color(roles.preedit_highlight_text)),
                ),
        );
    let mut header = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(composition);
    if res.brand != BrandMode::Hidden {
        header = header.child(
            row()
                .w_fit()
                .px(8.0)
                .py(3.0)
                .radius(if res.spec.style == ThemeStyle::Pixel {
                    0.0
                } else {
                    4.0
                })
                .fill(rgb_color(p.surface))
                .child(
                    text("Imee 输入法 · 中文")
                        .font(style_fn(ty.badge_size * scale, 650.0))
                        .color(rgb_color(p.accent)),
                ),
        );
    }
    out = out.child(header);
    if shape.divider {
        out = out.child(el().w_full().h(1.0).fill(rgb_color(p.border)));
    }
    out = out.child(body);
    if res.show_hints || res.show_pagination {
        // Shared footer contract with the GDI host: pagination is always
        // anchored left and hints always right. A flexible spacer keeps hints
        // right when pagination is off; pagination alone must stay left.
        let mut footer = row().w_full().items_center();
        if res.show_pagination {
            footer = footer.child(
                row()
                    .key("preview-pagination")
                    .w_fit()
                    .gap(6.0)
                    .items_center()
                    .child(
                        text("‹")
                            .font(style_fn(ty.label_size * scale, 700.0))
                            .color(rgb_color(p.muted)),
                    )
                    .child(
                        text("第 1 页")
                            .font(style_fn((ty.comment_size - 0.5).max(9.5) * scale, 550.0))
                            .color(rgb_color(p.secondary)),
                    )
                    .child(
                        text("›")
                            .font(style_fn(ty.label_size * scale, 700.0))
                            .color(rgb_color(roles.next_page)),
                    ),
            );
        }
        if res.show_hints {
            footer = footer.child(el().grow(1.0)).child(
                text("↑↓ 选择 · 空格上屏 · Esc 取消")
                    .key("preview-hints")
                    .font(style_fn((ty.comment_size - 1.0).max(9.0) * scale, 500.0))
                    .color(rgb_color(p.muted)),
            );
        }
        out = out.child(footer);
    }
    out
}

/// Runtime appearance for the native preview. A picker draft replaces exactly
/// one resolved token in a cloned settings value; committed settings, disk and
/// real IME sessions are untouched until the user presses 确定.
pub(super) fn preview_appearance(s: &App) -> imee_core::appearance::RuntimeAppearance {
    let mut settings = s.settings.clone();
    if let Some(picker) = &s.theme_picker {
        let mut theme = settings.effective_theme_settings().normalized();
        if theme.id.starts_with("custom-")
            && let Some(spec) = theme.custom_themes.iter_mut().find(|t| t.id == theme.id)
        {
            if picker.field < COLOR_LABELS.len() {
                set_palette_color(&mut spec.palette, picker.field, picker.color);
            } else if picker.field < COLOR_LABELS.len() + ROLE_LABELS.len() {
                set_role_override(
                    &mut spec.roles,
                    picker.field - COLOR_LABELS.len(),
                    Some(picker.color),
                );
            }
            settings.theme = Some(theme);
        }
    }
    imee_core::appearance::RuntimeAppearance::from_settings(&settings)
}

pub(super) fn sync_native_preview(s: &mut App) -> bool {
    if cfg!(test) {
        return false;
    }
    let appearance = preview_appearance(s);
    let snapshot = crate::theme_preview::sample_snapshot();
    let active = s.page == Page::Appearance;
    s.theme_preview
        .sync(active, &s.paths, &appearance, &snapshot)
}

fn rgb_to_hsv(rgb: Rgb) -> (f32, f32, f32) {
    let r = rgb.r as f32 / 255.0;
    let g = rgb.g as f32 / 255.0;
    let b = rgb.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let mut hue = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    if hue < 0.0 {
        hue += 360.0;
    }
    let saturation = if max <= f32::EPSILON { 0.0 } else { delta / max };
    (hue, saturation.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> Rgb {
    let hue = hue.rem_euclid(360.0);
    let saturation = saturation.clamp(0.0, 1.0);
    let value = value.clamp(0.0, 1.0);
    let chroma = value * saturation;
    let sector = hue / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector.floor() as i32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = value - chroma;
    let byte = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb::new(byte(r), byte(g), byte(b))
}

fn picker_color_name(field: usize) -> &'static str {
    if field < COLOR_LABELS.len() {
        COLOR_LABELS[field]
    } else {
        ROLE_LABELS[field - COLOR_LABELS.len()]
    }
}

fn open_picker(s: &mut App, field: usize) {
    if field >= COLOR_LABELS.len() + ROLE_LABELS.len()
        || s.theme_editor_hex.len() < COLOR_LABELS.len() + ROLE_LABELS.len()
    {
        return;
    }
    let effective = resolved(s);
    let raw = &s.theme_editor_hex[field].text;
    let color = Rgb::from_hex(raw).unwrap_or_else(|| {
        if field < COLOR_LABELS.len() {
            palette_color(&effective.spec.palette, field)
        } else {
            role_color(&effective.role_colors(), field - COLOR_LABELS.len())
        }
    });
    let (hue, saturation, value) = rgb_to_hsv(color);
    s.theme_picker = Some(ThemeColorPicker {
        field,
        color,
        hue,
        saturation,
        value,
    });
}

fn cancel_picker(s: &mut App) {
    s.theme_picker = None;
}

fn confirm_picker(s: &mut App) {
    let Some(picker) = s.theme_picker.clone() else {
        return;
    };
    let Some(field) = s.theme_editor_hex.get_mut(picker.field) else {
        s.theme_picker = None;
        return;
    };
    let previous = field.text.clone();
    field.text = picker.color.hex();
    if commit_editor(s, true) {
        s.theme_picker = None;
    } else {
        // A different invalid manual field can reject the whole transaction.
        // Restore this field so the picker dialog still represents the truth.
        s.theme_editor_hex[picker.field].text = previous;
    }
}

fn inherit_picker_role(s: &mut App) {
    let Some(picker) = s.theme_picker.clone() else {
        return;
    };
    if picker.field < COLOR_LABELS.len() {
        return;
    }
    let Some(field) = s.theme_editor_hex.get_mut(picker.field) else {
        s.theme_picker = None;
        return;
    };
    let previous = field.text.clone();
    field.text.clear();
    if commit_editor(s, true) {
        s.theme_picker = None;
    } else {
        s.theme_editor_hex[picker.field].text = previous;
    }
}

#[derive(Clone, Copy)]
enum PickerChannel {
    Hue,
    Saturation,
    Brightness,
}

fn picker_track(
    key: &'static str,
    stops: Vec<(f32, Color)>,
    ratio: f32,
    channel: PickerChannel,
) -> El {
    const WIDTH: f32 = 280.0;
    let thumb = (ratio.clamp(0.0, 1.0) * (WIDTH - 14.0)).clamp(0.0, WIDTH - 14.0);
    row()
        .key(key)
        .w(WIDTH)
        .h(22.0)
        .radius(11.0)
        .linear_gradient(std::f32::consts::FRAC_PI_2, stops)
        .border(1.0, line())
        .on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| {
            let ratio = if drag.w > 0.0 {
                (drag.x / drag.w).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if let Some(picker) = s.theme_picker.as_mut() {
                match channel {
                    PickerChannel::Hue => picker.hue = ratio * 359.999,
                    PickerChannel::Saturation => picker.saturation = ratio,
                    PickerChannel::Brightness => picker.value = ratio,
                }
                picker.color = hsv_to_rgb(picker.hue, picker.saturation, picker.value);
            }
            tx.instant();
        })
        .child(
            el().absolute(thumb, 4.0)
                .size(14.0, 14.0)
                .radius(7.0)
                .fill(c("#fffdf9"))
                .border(2.0, c("#2a2521")),
        )
}

/// Floating HSV palette for one base or optional role token. It is drawn above
/// the scrollable editor without dimming the native preview on the right.
pub(super) fn color_picker_overlay(s: &App) -> Option<El> {
    let picker = s.theme_picker.as_ref()?;
    let theme = state(s);
    if !theme.id.starts_with("custom-") || !s.theme_editor_open {
        return None;
    }
    let field = picker.field;
    let name = picker_color_name(field);
    let optional = field >= COLOR_LABELS.len();
    let inherited = optional && s.theme_editor_hex.get(field).is_some_and(|e| e.text.trim().is_empty());
    let original = s
        .theme_editor_hex
        .get(field)
        .and_then(|e| Rgb::from_hex(&e.text))
        .unwrap_or(picker.color);
    let rgb = picker.color;
    let hue_stops = [0.0, 60.0, 120.0, 180.0, 240.0, 300.0, 360.0]
        .into_iter()
        .map(|h| (h / 360.0, rgb_color(hsv_to_rgb(h, 1.0, 1.0))))
        .collect();
    let sat_stops = vec![
        (0.0, rgb_color(hsv_to_rgb(picker.hue, 0.0, picker.value))),
        (1.0, rgb_color(hsv_to_rgb(picker.hue, 1.0, picker.value))),
    ];
    let val_stops = vec![
        (0.0, rgb_color(hsv_to_rgb(picker.hue, picker.saturation, 0.0))),
        (1.0, rgb_color(hsv_to_rgb(picker.hue, picker.saturation, 1.0))),
    ];
    let mut actions = row().w_full().gap(8.0).items_center();
    if optional {
        actions = actions.child(
            button("theme-picker-inherit", "恢复继承")
                .on_press(|s: &mut App, tx: &mut Tx| {
                    inherit_picker_role(s);
                    tx.instant();
                }),
        );
    }
    actions = actions
        .child(
            primary("theme-picker-confirm", "确定")
                .on_press(|s: &mut App, tx: &mut Tx| {
                    confirm_picker(s);
                    tx.instant();
                }),
        )
        .child(
            button("theme-picker-cancel", "取消")
                .on_press(|s: &mut App, tx: &mut Tx| {
                    cancel_picker(s);
                    tx.instant();
                }),
        );
    Some(
        col()
            .key("theme-color-picker")
            .absolute(272.0, 96.0)
            .w(350.0)
            .padding(16.0)
            .gap(9.0)
            .radius(14.0)
            .fill(card())
            .border(2.0, accent())
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(
                        text(format!("调色盘 · {name}"))
                            .font(label_style(15.0, 650.0))
                            .color(ink()),
                    )
                    .child(
                        el().grow(1.0).h(1.0),
                    )
                    .child(
                        text(format!("#{:02x}{:02x}{:02x}", rgb.r, rgb.g, rgb.b))
                            .font(label_style(12.0, 550.0).mono())
                            .color(muted()),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(
                        row().gap(6.0).items_center()
                            .child(el().size(30.0, 30.0).radius(7.0).fill(rgb_color(original)).border(1.0, line()))
                            .child(text(if inherited { "继承值" } else { "当前值" }).font(label_style(11.5, 500.0)).color(muted())),
                    )
                    .child(text("→").font(label_style(15.0, 500.0)).color(muted()))
                    .child(
                        row().gap(6.0).items_center()
                            .child(el().size(30.0, 30.0).radius(7.0).fill(rgb_color(rgb)).border(1.0, ink()))
                            .child(text("草稿 · 尚未保存").font(label_style(11.5, 600.0)).color(ink())),
                    ),
            )
            .child(
                row().w_full().gap(10.0).items_center()
                    .child(text("色相").font(label_style(11.5, 500.0)).color(muted()).w(32.0))
                    .child(picker_track("theme-picker-hue", hue_stops, picker.hue / 360.0, PickerChannel::Hue)),
            )
            .child(
                row().w_full().gap(10.0).items_center()
                    .child(text("饱和").font(label_style(11.5, 500.0)).color(muted()).w(32.0))
                    .child(picker_track("theme-picker-saturation", sat_stops, picker.saturation, PickerChannel::Saturation)),
            )
            .child(
                row().w_full().gap(10.0).items_center()
                    .child(text("明度").font(label_style(11.5, 500.0)).color(muted()).w(32.0))
                    .child(picker_track("theme-picker-brightness", val_stops, picker.value, PickerChannel::Brightness)),
            )
            .child(hint("拖动滑条只更新右侧真实草稿预览；按「确定」才把最终 #rrggbb 写入代码区并保存广播，按「取消」或 Esc 丢弃草稿。"))
            .child(actions),
    )
}

/// Fixed right-hand stage for the production settings window. The actual
/// pixels above the placeholder are painted by the native ui-host child.
pub(super) fn native_preview_rail(s: &App) -> El {
    use crate::theme_preview::{
        PREVIEW_DOCK_HEIGHT, PREVIEW_DOCK_WIDTH, PREVIEW_RAIL_WIDTH, ThemePreviewState,
    };
    let (tone, status) = match s.theme_preview.state {
        ThemePreviewState::Idle => (muted(), "原生预览尚未启动".to_string()),
        ThemePreviewState::Running => (green(), s.theme_preview.message.clone()),
        ThemePreviewState::Unavailable => (red(), s.theme_preview.message.clone()),
    };
    col()
        .key("theme-preview-rail")
        .w(PREVIEW_RAIL_WIDTH)
        .h_full()
        .padding(16.0)
        .gap(8.0)
        .fill(bg())
        .border(1.0, line())
        .child(
            row()
                .w_full()
                .h(22.0)
                .gap(7.0)
                .items_center()
                .child(el().size(8.0, 8.0).radius(4.0).fill(tone))
                .child(
                    text("原生候选窗 · 实时预览")
                        .font(label_style(14.0, 650.0))
                        .color(ink()),
                ),
        )
        .child(
            col()
                .key("theme-native-preview-stage")
                .w(PREVIEW_DOCK_WIDTH)
                .h(PREVIEW_DOCK_HEIGHT)
                .center()
                .radius(12.0)
                .fill(c("#efe8de"))
                .border(1.0, line())
                .child(
                    text(if s.theme_preview.state == ThemePreviewState::Running {
                        "真实候选窗由 imee-ui-host.exe 覆盖在此区域"
                    } else {
                        "真实候选窗将停靠在这里"
                    })
                    .font(label_style(11.0, 450.0))
                    .color(muted()),
                ),
        )
        .child(
            text(status)
                .key("theme-native-preview-status")
                .font(label_style(11.5, 550.0))
                .color(tone)
                .w_full()
                .wrap(),
        )
        .child(hint("不是截图，也不是 Rune 重画：由与正常输入同一个 imee-ui-host.exe 绘制。"))
        .child(hint("位置固定在右侧停靠区；切换页面、设置最小化或失去前台时自动隐藏。"))
        .child(hint("调色盘拖动只改变此处的草稿。确定后写入字段、主题文件并广播；取消或恢复继承不写盘。"))
}

pub(super) fn editor_panel(s: &App) -> El {
    let theme = state(s);
    let res = resolved(s);
    let is_custom = theme.id.starts_with("custom-");
    let mut out = col()
        .w_full()
        .gap(10.0)
        .child(section("高级主题编辑器 · 自定义与主题包"))
        .child(hint("从当前效果复制出可编辑主题，实时调整颜色、名称、字体尺寸与形状；所有修改按版本化 Token 校验并立即广播给独立候选宿主。可导出 .imeetheme.json 分享或导入。"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    primary(
                        "theme-copy-edit",
                        if is_custom {
                            "编辑当前自定义主题"
                        } else {
                            "基于当前效果创建自定义主题"
                        },
                    )
                    .on_press(|s: &mut App, _tx: &mut Tx| create_custom(s)),
                )
                .child(
                    button("theme-import", "导入主题包…").on_press(|s: &mut App, _tx: &mut Tx| import(s)),
                )
                .child(
                    button("theme-export", "导出当前主题…").on_press(|s: &mut App, _tx: &mut Tx| export(s)),
                )
                .child(if is_custom {
                    button("theme-delete-custom", "移除当前自定义")
                        .on_press(|s: &mut App, _tx: &mut Tx| delete_custom(s))
                } else {
                    el().h(0.0)
                })
                .child(button("theme-reset-defaults", "恢复默认外观").on_press(|s: &mut App, _tx: &mut Tx| {
                    s.settings.palette = "ink".into();
                    s.settings.theme = Some(ThemeSettings::default());
                    s.theme_editor_open = false;
                    s.theme_editor_notice = None;
                    s.save_and_broadcast();
                })),
        );
    if let Some((notice, ok)) = &s.theme_editor_notice {
        out = out.child(
            text(notice.clone())
                .key("theme-editor-notice")
                .font(label_style(11.5, 500.0))
                .color(if *ok { green() } else { amber() })
                .wrap(),
        );
    }
    if is_custom && s.theme_editor_open {
        let mut editor = col()
            .key("theme-editor")
            .w_full()
            .gap(8.0)
            .padding(12.0)
            .radius(9.0)
            .fill(c("#fbf6ee"))
            .border(1.0, line())
            .child(section("主题名称与说明"))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .flex_wrap()
                    .child(
                        text_input(&s.theme_editor_name, label_style(13.0, 500.0))
                            .key("theme-editor-name")
                            .label("主题名称")
                            .w(220.0)
                            .h(36.0)
                            .single_line()
                            .padding(8.0)
                            .radius(7.0)
                            .fill(card())
                            .color(ink())
                            .placeholder("主题名称", muted())
                            .on_edit(|s: &mut App| &mut s.theme_editor_name)
                            .on_input_change(name_changed),
                    )
                    .child(
                        text_input(&s.theme_editor_desc, label_style(13.0, 500.0))
                            .key("theme-editor-desc")
                            .label("主题说明")
                            .w(330.0)
                            .h(36.0)
                            .single_line()
                            .padding(8.0)
                            .radius(7.0)
                            .fill(card())
                            .color(ink())
                            .placeholder("简短描述", muted())
                            .on_edit(|s: &mut App| &mut s.theme_editor_desc)
                            .on_input_change(name_changed),
                    ),
            )
            .child(section("配色 Token · #rrggbb"));
        for row_chunk in (0..10).collect::<Vec<_>>().chunks(2) {
            let mut row_el = row().w_full().gap(10.0).flex_wrap().items_end();
            for &i in row_chunk {
                let label = COLOR_LABELS[i];
                let swatch_rgb = Rgb::from_hex(&s.theme_editor_hex[i].text)
                    .unwrap_or_else(|| palette_color(&res.spec.palette, i));
                row_el = row_el.child(
                    col()
                        .gap(3.0)
                        .child(
                            row()
                                .w_fit()
                                .gap(5.0)
                                .items_center()
                                .child(
                                    el().key(format!("theme-color-swatch-{i}"))
                                        .role("button")
                                        .label(format!("{label} · 点击打开调色盘"))
                                        .focusable(true)
                                        .press_on_return()
                                        .size(22.0, 22.0)
                                        .radius(5.0)
                                        .fill(rgb_color(swatch_rgb))
                                        .border(1.0, ink())
                                        .hover(accent())
                                        .on_press(move |s: &mut App, tx: &mut Tx| {
                                            open_picker(s, i);
                                            tx.instant();
                                        }),
                                )
                                .child(text(label).font(label_style(11.0, 550.0)).color(muted())),
                        )
                        .child(
                            text_input(&s.theme_editor_hex[i], label_style(12.5, 500.0).mono())
                                .key(format!("theme-color-{i}"))
                                .label(label)
                                .w(155.0)
                                .h(32.0)
                                .single_line()
                                .padding(7.0)
                                .radius(7.0)
                                .fill(card())
                                .color(ink())
                                .placeholder("#rrggbb", muted())
                                .on_edit(move |s: &mut App| &mut s.theme_editor_hex[i])
                                .on_input_change(color_changed),
                        ),
                );
            }
            editor = editor.child(row_el);
        }
        let effective_roles = res.role_colors();
        editor = editor
            .child(section("高级角色颜色（可选覆盖）"))
        .child(hint("按绘制位置细分选中态、预编辑、序号、注释、边框、标记与翻页箭头。点击色块用调色盘选色，确定后填入 #rrggbb；留空保持继承，未覆盖的角色会继续跟随选中态风格、系统强调色和高对比策略。"));
        for row_chunk in (0..ROLE_LABELS.len()).collect::<Vec<_>>().chunks(2) {
            let mut row_el = row().w_full().gap(10.0).flex_wrap().items_end();
            for &i in row_chunk {
                let label = ROLE_LABELS[i];
                let field_index = COLOR_LABELS.len() + i;
                let inherited = role_color(&effective_roles, i);
                let raw = &s.theme_editor_hex[field_index].text;
                let swatch_rgb = if raw.trim().is_empty() {
                    inherited
                } else {
                    Rgb::from_hex(raw).unwrap_or(inherited)
                };
                let placeholder = format!("继承 {}", inherited.hex());
                row_el = row_el.child(
                    col()
                        .gap(3.0)
                        .child(
                            row()
                                .w_fit()
                                .gap(5.0)
                                .items_center()
                                .child(
                                    el().key(format!("theme-role-swatch-{i}"))
                                        .role("button")
                                        .label(format!("{label} · 点击打开调色盘"))
                                        .focusable(true)
                                        .press_on_return()
                                        .size(22.0, 22.0)
                                        .radius(5.0)
                                        .fill(rgb_color(swatch_rgb))
                                        .border(1.0, ink())
                                        .hover(accent())
                                        .on_press(move |s: &mut App, tx: &mut Tx| {
                                            open_picker(s, COLOR_LABELS.len() + i);
                                            tx.instant();
                                        }),
                                )
                                .child(text(label).font(label_style(11.0, 550.0)).color(muted())),
                        )
                        .child(
                            text_input(
                                &s.theme_editor_hex[field_index],
                                label_style(12.5, 500.0).mono(),
                            )
                            .key(format!("theme-role-{i}"))
                            .label(label)
                            .w(155.0)
                            .h(32.0)
                            .single_line()
                            .padding(7.0)
                            .radius(7.0)
                            .fill(card())
                            .color(ink())
                            .placeholder(&placeholder, muted())
                            .on_edit(move |s: &mut App| &mut s.theme_editor_hex[field_index])
                            .on_input_change(color_changed),
                        ),
                );
            }
            editor = editor.child(row_el);
        }
        let shape = &res.spec.shape;
        let typography = &res.spec.typography;
        editor = editor
            .child(section("形状与字体 Token（随主题保存）"))
            .child(
                text(format!(
                    "当前：圆角 {:.0}px · 单元格 {:.0}px · 边框 {:.1}px · 玻璃透明度 {:.0}% · 阴影 {:.0}% · 候选 {:.1}px / 注释 {:.1}px",
                    shape.radius,
                    shape.cell_radius,
                    shape.border_width,
                    shape.backdrop_opacity * 100.0,
                    shape.shadow_strength * 100.0,
                    typography.candidate_size,
                    typography.comment_size
                ))
                .font(label_style(11.5, 450.0))
                .color(muted()),
            )
            .child(slider_control(
                "theme-radius",
                "面板圆角 · 0–24px",
                shape.radius,
                0.0,
                24.0,
                1.0,
                false,
                format!("{:.0}px", shape.radius),
                set_theme_radius,
            ))
            .child(slider_control(
                "theme-border",
                "边框宽度 · 0–4px",
                shape.border_width,
                0.0,
                4.0,
                0.5,
                false,
                format!("{:.1}px", shape.border_width),
                set_theme_border,
            ))
            .child(slider_control(
                "theme-opacity",
                "玻璃不透明度 · 65–100%（环境不支持时自动实色）",
                shape.backdrop_opacity,
                0.65,
                1.0,
                0.01,
                false,
                format!("{:.0}%", shape.backdrop_opacity * 100.0),
                set_theme_opacity,
            ))
            .child(slider_control(
                "theme-candidate-size",
                "候选字号 · 16–34px",
                typography.candidate_size,
                16.0,
                34.0,
                0.5,
                false,
                format!("{:.1}px", typography.candidate_size),
                set_theme_candidate_size,
            ))
            .child(slider_control(
                "theme-preedit-size",
                "拼音字号 · 12–28px",
                typography.preedit_size,
                12.0,
                28.0,
                0.5,
                false,
                format!("{:.1}px", typography.preedit_size),
                set_theme_preedit_size,
            ))
            .child(slider_control(
                "theme-comment-size",
                "注释字号 · 9–20px",
                typography.comment_size,
                9.0,
                20.0,
                0.5,
                false,
                format!("{:.1}px", typography.comment_size),
                set_theme_comment_size,
            ));
        out = out.child(editor);
    }
    out
}

fn custom_shape(
    s: &mut App,
    change: impl Fn(&mut imee_core::appearance::ThemeShape) + Copy + 'static,
) {
    let id = state(s).id;
    mutate(s, move |t| {
        if let Some(spec) = t.custom_themes.iter_mut().find(|x| x.id == id) {
            change(&mut spec.shape);
        }
    });
}

fn set_theme_radius(s: &mut App, v: f32) {
    custom_shape(s, move |shape| shape.radius = v);
}
fn set_theme_border(s: &mut App, v: f32) {
    custom_shape(s, move |shape| shape.border_width = v);
}
fn set_theme_opacity(s: &mut App, v: f32) {
    custom_shape(s, move |shape| shape.backdrop_opacity = v);
}

fn set_theme_candidate_size(s: &mut App, v: f32) {
    custom_type(s, move |ty| ty.candidate_size = v);
}
fn set_theme_preedit_size(s: &mut App, v: f32) {
    custom_type(s, move |ty| ty.preedit_size = v);
}
fn set_theme_comment_size(s: &mut App, v: f32) {
    custom_type(s, move |ty| ty.comment_size = v);
}

fn custom_type(
    s: &mut App,
    change: impl Fn(&mut imee_core::appearance::ThemeTypography) + Copy + 'static,
) {
    let id = state(s).id;
    mutate(s, move |t| {
        if let Some(spec) = t.custom_themes.iter_mut().find(|x| x.id == id) {
            change(&mut spec.typography);
        }
    });
}

#[cfg(test)]
mod picker_color_tests {
    use super::*;

    #[test]
    fn hsv_roundtrip_preserves_srgb_tokens_used_by_the_editor() {
        for color in [
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(241, 236, 228),
            Rgb::new(164, 82, 45),
            Rgb::new(18, 52, 86),
            Rgb::new(5, 128, 250),
        ] {
            let (h, s, v) = rgb_to_hsv(color);
            assert_eq!(hsv_to_rgb(h, s, v), color);
        }
        // Hue is canonical even when saturation is zero; dragging brightness
        // back up from accent-black must produce an opaque neutral, not NaN.
        assert_eq!(rgb_to_hsv(Rgb::new(0, 0, 0)), (0.0, 0.0, 0.0));
        assert_eq!(hsv_to_rgb(-30.0, 1.0, 1.0), Rgb::new(255, 0, 128));
        assert_eq!(hsv_to_rgb(360.0, 1.0, 1.0), Rgb::new(255, 0, 0));
        assert_eq!(hsv_to_rgb(720.0, 0.0, 1.0), Rgb::new(255, 255, 255));
    }
}
