//! Rune-side theme center: shared-token live preview, gallery, behavior
//! controls, custom editor and portable theme import/export.

use super::*;
use imee_core::appearance::{
    BrandMode, CandidateDensity, CandidateLayoutMode, CommentLayout, ResolvedTheme, Rgb,
    SelectionStyle, ThemePalette, ThemeSettings, ThemeSpec, ThemeStyle, builtin_themes,
    detect_system_appearance, resolve_theme,
};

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
    s.theme_editor_hex = (0..10)
        .map(|i| TextEdit::new(palette_color(&spec.palette, i).hex()))
        .collect();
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

fn commit_editor(s: &mut App, colors: bool) {
    let mut theme = state(s);
    if !theme.id.starts_with("custom-") {
        s.theme_editor_notice = Some(("当前不是自定义主题，请先创建或导入。".into(), false));
        return;
    }
    let Some(idx) = theme.custom_themes.iter().position(|t| t.id == theme.id) else {
        return;
    };
    let mut spec = theme.custom_themes[idx].clone();
    spec.name = s.theme_editor_name.text.trim().chars().take(40).collect();
    if spec.name.is_empty() {
        spec.name = "我的主题".into();
    }
    spec.description = s.theme_editor_desc.text.trim().chars().take(160).collect();
    let mut invalid = Vec::new();
    if colors {
        if s.theme_editor_hex.len() < 10 {
            return;
        }
        for i in 0..10 {
            match Rgb::from_hex(&s.theme_editor_hex[i].text) {
                Some(rgb) => set_palette_color(&mut spec.palette, i, rgb),
                None => invalid.push(COLOR_LABELS[i].split(' ').next().unwrap_or("颜色")),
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
        return;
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
        .and_then(|text| {
            serde_json::from_str::<ThemeSpec>(&text).map_err(|e| format!("JSON 无效：{e}"))
        })
        .and_then(|spec| spec.validate_import());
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
    match serde_json::to_string_pretty(&resolved.spec)
        .map_err(|e| e.to_string())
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
                    text("1. 万象")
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

pub(super) fn preview(s: &App, res: &ResolvedTheme) -> El {
    let p = &res.spec.palette;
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
        ("万象", "wan xiang"),
        ("万象更新", "更新"),
        ("输入法", "ru fu fa"),
        ("词库", "ci ku"),
    ];
    let mut items: Vec<El> = Vec::new();
    for (index, (word, comment)) in words.iter().enumerate() {
        let selected = index == 0;
        let minimal_selected = selected && res.selection == SelectionStyle::Minimal;
        let text_color = if minimal_selected {
            rgb_color(p.accent)
        } else {
            rgb_color(p.text)
        };
        let label_color = if selected {
            rgb_color(p.accent)
        } else {
            rgb_color(p.secondary)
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
                    .color(if selected {
                        rgb_color(p.accent)
                    } else {
                        rgb_color(p.secondary)
                    }),
            );
        }
        let mut body = col().gap(1.0).child(line);
        if res.comment_layout == CommentLayout::Below && s.settings.show_comments {
            body = body.child(
                text(*comment)
                    .font(style_fn(ty.comment_size * scale, ty.comment_weight as f32))
                    .color(if selected {
                        rgb_color(p.accent)
                    } else {
                        rgb_color(p.secondary)
                    }),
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
                    cell = cell.fill(card()).border(1.5, rgb_color(p.accent));
                }
                SelectionStyle::LeftBar => {
                    cell = cell
                        .fill(rgb_color(p.highlight))
                        .border(2.0, rgb_color(p.accent));
                }
                SelectionStyle::Underline => {
                    body = body.child(el().h(2.0).w(56.0).fill(rgb_color(p.accent)));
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
        .border(shape.border_width.max(0.0), rgb_color(p.border));
    let mut header = row().w_full().justify_between().items_center().child(
        text("wan xiang")
            .key("preview-composition")
            .font(style_fn(ty.preedit_size * scale, ty.preedit_weight as f32))
            .color(rgb_color(p.text)),
    );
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
                    text("万象拼音PRO · 中文")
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
                            .color(rgb_color(p.accent)),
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
                            .w(390.0)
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
                                    el().size(17.0, 17.0)
                                        .radius(4.0)
                                        .fill(rgb_color(swatch_rgb))
                                        .border(1.0, line()),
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
