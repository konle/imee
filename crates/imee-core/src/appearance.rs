//! Appearance contract shared by the settings GUI and disposable renderers.
//!
//! The TSF shim deliberately does not decide how a palette or font is painted.
//! Renderers own that interpretation and read this global, persisted snapshot.
//! Themes are declarative tokens (colour, typography, shape, layout policy)
//! shared by the Rune preview and the native GDI candidate host so a theme
//! cannot silently look different in the two places.

use crate::config::{AppPaths, Settings};
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The renderer understands a host-owned appearance snapshot. Older shims do
/// not send this field; new renderers still load the snapshot directly from
/// disk, so this marker is informational and additive.
pub const APPEARANCE_OWNER_RENDERER: u32 = 2;

/// Canonical name of the per-user settings-change broadcast. Windows resolves
/// this exact string to the same registered message number in every process.
pub const SETTINGS_CHANGED_MESSAGE: &str = "Imee.SettingsChanged.v1";

/// Saturated RGB colour in the serialized appearance contract. JSON uses a
/// compact `[r,g,b]` array; the advanced editor uses `#rrggbb` text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let raw = text.trim().trim_start_matches('#');
        if raw.len() != 6 || !raw.is_ascii() {
            return None;
        }
        let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
        let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
        let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// WCAG relative luminance (sRGB, 0..=1).
    pub fn luminance(self) -> f32 {
        fn linear(v: u8) -> f32 {
            let c = v as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG contrast ratio, 1.0..=21.0. Used by theme tests and the editor's
    /// readability warnings; colour alone never carries the selected state.
    pub fn contrast(self, other: Self) -> f32 {
        let a = self.luminance();
        let b = other.luminance();
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    pub fn mix(self, other: Self, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Self::new(f(self.r, other.r), f(self.g, other.g), f(self.b, other.b))
    }
}

/// Readable foreground for an arbitrary accent (for example Windows' current
/// system accent). Chooses whichever of near-white/near-black has more contrast.
pub fn contrast_ink(background: Rgb) -> Rgb {
    let light = Rgb::new(255, 252, 246);
    let dark = Rgb::new(24, 22, 20);
    if background.contrast(light) >= background.contrast(dark) {
        light
    } else {
        dark
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeStyle {
    #[default]
    Classic,
    Pixel,
    Glass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CandidateLayoutMode {
    #[default]
    Horizontal,
    TwoRow,
    Vertical,
}

impl CandidateLayoutMode {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "two_row" | "tworow" | "grid" => Self::TwoRow,
            "vertical" | "list" => Self::Vertical,
            _ => Self::Horizontal,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::TwoRow => "two_row",
            Self::Vertical => "vertical",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CandidateDensity {
    #[default]
    Comfortable,
    Compact,
}

impl CandidateDensity {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "compact" | "tight" => Self::Compact,
            _ => Self::Comfortable,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SelectionStyle {
    #[default]
    Fill,
    Outline,
    LeftBar,
    Underline,
    Minimal,
}

impl SelectionStyle {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "outline" => Self::Outline,
            "left_bar" | "bar" => Self::LeftBar,
            "underline" => Self::Underline,
            "minimal" => Self::Minimal,
            _ => Self::Fill,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Outline => "outline",
            Self::LeftBar => "left_bar",
            Self::Underline => "underline",
            Self::Minimal => "minimal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrandMode {
    #[default]
    Always,
    FirstPage,
    Hidden,
}

impl BrandMode {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "first_page" | "first" => Self::FirstPage,
            "hidden" | "never" => Self::Hidden,
            _ => Self::Always,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::FirstPage => "first_page",
            Self::Hidden => "hidden",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CommentLayout {
    #[default]
    Below,
    Inline,
}

impl CommentLayout {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "inline" | "right" => Self::Inline,
            _ => Self::Below,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Inline => "inline",
        }
    }
}

/// Background material for a candidate theme. Images are local managed
/// assets; no network URLs or scripts are accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundKind {
    #[default]
    Solid,
    Image,
    Wallpaper,
    /// Optional system-backed frosted material. The host attempts native
    /// acrylic/glass and always falls back safely (opaque theme colour when
    /// transparency is unavailable).
    Acrylic,
}

impl BackgroundKind {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "image" | "picture" => Self::Image,
            "wallpaper" | "desktop" => Self::Wallpaper,
            "acrylic" | "glass" | "frosted" => Self::Acrylic,
            _ => Self::Solid,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Image => "image",
            Self::Wallpaper => "wallpaper",
            Self::Acrylic => "acrylic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundFit {
    #[default]
    Cover,
    Contain,
    Tile,
}

impl BackgroundFit {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "contain" | "fit" => Self::Contain,
            "tile" | "repeat" => Self::Tile,
            _ => Self::Cover,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Tile => "tile",
        }
    }
}

/// Background-and-texture tokens attached to a theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeBackground {
    pub kind: BackgroundKind,
    /// Safe managed file name under `<home>/themes/backgrounds/`, never an
    /// absolute path, URL or traversal string.
    pub image: Option<String>,
    pub fit: BackgroundFit,
    /// Image contribution over the theme base colour (0 = hidden, 1 = full).
    pub opacity: f32,
    /// Pre-render blur strength in logical pixels (0–24). Blur is computed
    /// into the cached backdrop, never during per-key painting.
    pub blur: f32,
    /// Theme-colour scrim opacity over the image (0–0.95).
    pub tint: f32,
    pub tint_color: Option<Rgb>,
    /// Raise the scrim automatically when the image's mean luminance would
    /// otherwise threaten text contrast. High contrast always disables images.
    pub auto_readability: bool,
}

impl Default for ThemeBackground {
    fn default() -> Self {
        Self {
            kind: BackgroundKind::Solid,
            image: None,
            fit: BackgroundFit::Cover,
            opacity: 0.82,
            blur: 0.0,
            tint: 0.58,
            tint_color: None,
            auto_readability: true,
        }
    }
}

impl ThemeBackground {
    pub fn acrylic() -> Self {
        Self {
            kind: BackgroundKind::Acrylic,
            blur: 18.0,
            tint: 0.30,
            opacity: 1.0,
            ..Self::default()
        }
    }

    pub fn normalized(mut self) -> Self {
        self.image = self.image.and_then(|name| clean_asset_name(&name));
        if self.kind == BackgroundKind::Image && self.image.is_none() {
            self.kind = BackgroundKind::Solid;
        }
        self.fit = BackgroundFit::parse(self.fit.as_str());
        self.opacity = clamp_finite(self.opacity, 0.0, 1.0, 0.82);
        self.blur = clamp_finite(self.blur, 0.0, 24.0, 0.0);
        self.tint = clamp_finite(self.tint, 0.0, 0.95, 0.58);
        if self.auto_readability
            && matches!(self.kind, BackgroundKind::Image | BackgroundKind::Wallpaper)
        {
            self.tint = self.tint.max(0.25);
        }
        self
    }
}

/// Only a single portable filename is ever accepted from theme files.
pub fn clean_asset_name(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 96
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".bmp")
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Layer 1: colours. All fields are opaque sRGB; the separate shape opacity is
/// applied to the whole candidate window, never only to text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePalette {
    pub bg: Rgb,
    pub surface: Rgb,
    pub highlight: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub text: Rgb,
    pub secondary: Rgb,
    pub muted: Rgb,
    pub border: Rgb,
    pub shadow: Rgb,
}

/// Optional per-role overrides for themes that want finer control than the ten
/// semantic base tokens. Every field is absent by default, so older exported
/// themes and all curated built-ins keep their existing appearance and dynamic
/// fallbacks (selection style, Windows accent, high contrast).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ThemeRoleColors {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preedit_text: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preedit_highlight_text: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preedit_highlight_background: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_text: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_candidate_text: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_label: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_comment: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_border: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_mark: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_page: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_page: Option<Rgb>,
}

impl ThemeRoleColors {
    /// Whether no role is overridden and the whole layer can be omitted from
    /// exported theme JSON.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Resolve optional overrides against the effective base palette. `None`
    /// means "follow the semantic token", never "transparent" or "draw black".
    pub fn resolve(&self, p: &ThemePalette, selection: SelectionStyle) -> ResolvedRoleColors {
        let selected_candidate_text = match selection {
            SelectionStyle::Outline | SelectionStyle::Minimal => p.accent,
            SelectionStyle::Fill | SelectionStyle::LeftBar | SelectionStyle::Underline => p.text,
        };
        ResolvedRoleColors {
            preedit_text: self.preedit_text.unwrap_or(p.text),
            preedit_highlight_text: self.preedit_highlight_text.unwrap_or(p.on_accent),
            preedit_highlight_background: self.preedit_highlight_background.unwrap_or(p.accent),
            candidate_text: self.candidate_text.unwrap_or(p.text),
            label: self.label.unwrap_or(p.secondary),
            comment: self.comment.unwrap_or(p.secondary),
            selected_candidate_text: self
                .selected_candidate_text
                .unwrap_or(selected_candidate_text),
            selected_label: self.selected_label.unwrap_or(p.accent),
            selected_comment: self.selected_comment.unwrap_or(p.accent),
            selection_border: self.selection_border.unwrap_or(p.accent),
            selection_mark: self.selection_mark.unwrap_or(p.accent),
            previous_page: self.previous_page.unwrap_or(p.accent),
            next_page: self.next_page.unwrap_or(p.accent),
        }
    }
}

/// Paint-ready role colours after applying optional overrides and fallbacks.
/// Shared by the native GDI host and the Rune preview so both stay identical.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedRoleColors {
    pub preedit_text: Rgb,
    pub preedit_highlight_text: Rgb,
    pub preedit_highlight_background: Rgb,
    pub candidate_text: Rgb,
    pub label: Rgb,
    pub comment: Rgb,
    pub selected_candidate_text: Rgb,
    pub selected_label: Rgb,
    pub selected_comment: Rgb,
    pub selection_border: Rgb,
    pub selection_mark: Rgb,
    pub previous_page: Rgb,
    pub next_page: Rgb,
}

/// Layer 3: shape and material. Pixel themes set radii/border to hard values;
/// glass themes use backdrop opacity, which the host disables on RDP or when
/// the user asks for reduced transparency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeShape {
    pub radius: f32,
    pub cell_radius: f32,
    pub border_width: f32,
    pub shadow_strength: f32,
    pub backdrop_opacity: f32,
    pub divider: bool,
}

/// Layer 2: typography tokens, in logical pixels before the global scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeTypography {
    pub preedit_size: f32,
    pub candidate_size: f32,
    pub comment_size: f32,
    pub badge_size: f32,
    pub label_size: f32,
    pub candidate_weight: u16,
    pub preedit_weight: u16,
    pub comment_weight: u16,
}

/// One complete, portable theme. It intentionally contains only declarative
/// tokens: no files, scripts or CSS. Layout/density/selected-style choices live
/// in [`ThemeSettings`] and are shared across themes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeSpec {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    pub pair: String,
    pub dark: bool,
    pub style: ThemeStyle,
    pub palette: ThemePalette,
    /// Fine-grained optional role colours. Missing/empty = semantic defaults.
    #[serde(default, skip_serializing_if = "ThemeRoleColors::is_empty")]
    pub roles: ThemeRoleColors,
    pub shape: ThemeShape,
    pub typography: ThemeTypography,
    /// Optional background material; absent in older exported themes = solid.
    #[serde(default)]
    pub background: ThemeBackground,
}

impl ThemeSpec {
    /// Effective role colours for the selected highlight style.
    pub fn role_colors(&self, selection: SelectionStyle) -> ResolvedRoleColors {
        self.roles.resolve(&self.palette, selection)
    }

    /// Clamp every numeric token to a renderable range. Invalid imported files
    /// fail on enum/JSON structure; out-of-range numbers degrade predictably
    /// instead of making the candidate window invisible.
    pub fn normalized(&self) -> Self {
        let mut out = self.clone();
        out.schema_version = 1;
        out.id = clean_id(&out.id);
        out.name = clean_text(&out.name, "未命名主题", 40);
        out.description = clean_text(&out.description, "", 160);
        out.pair = clean_id(&out.pair);
        out.shape.radius = clamp_finite(out.shape.radius, 0.0, 24.0, 10.0);
        out.shape.cell_radius = clamp_finite(out.shape.cell_radius, 0.0, 20.0, 10.0);
        out.shape.border_width = clamp_finite(out.shape.border_width, 0.0, 4.0, 1.0);
        out.shape.shadow_strength = clamp_finite(out.shape.shadow_strength, 0.0, 1.0, 0.5);
        out.shape.backdrop_opacity = clamp_finite(out.shape.backdrop_opacity, 0.65, 1.0, 1.0);
        out.typography.preedit_size = clamp_finite(out.typography.preedit_size, 12.0, 28.0, 16.0);
        out.typography.candidate_size =
            clamp_finite(out.typography.candidate_size, 16.0, 34.0, 22.0);
        out.typography.comment_size = clamp_finite(out.typography.comment_size, 9.0, 20.0, 12.5);
        out.typography.badge_size = clamp_finite(out.typography.badge_size, 9.0, 18.0, 11.5);
        out.typography.label_size = clamp_finite(out.typography.label_size, 9.0, 20.0, 12.0);
        out.typography.candidate_weight = out.typography.candidate_weight.clamp(300, 800);
        out.typography.preedit_weight = out.typography.preedit_weight.clamp(300, 800);
        out.typography.comment_weight = out.typography.comment_weight.clamp(300, 700);
        out.background = out.background.normalized();
        out
    }

    /// Non-fatal readability checks shown by the advanced editor. The selected
    /// style also changes weight/border, so `highlight` contrast is advisory.
    pub fn contrast_warnings(&self) -> Vec<String> {
        let p = &self.palette;
        let mut warnings = Vec::new();
        let main = p.text.contrast(p.bg);
        if main < 4.5 {
            warnings.push(format!("正文与背景对比度 {:.1}:1，低于 4.5:1", main));
        }
        let secondary = p.secondary.contrast(p.bg);
        if secondary < 3.0 {
            warnings.push(format!("次要文字与背景对比度 {:.1}:1，低于 3:1", secondary));
        }
        if p.accent.contrast(p.bg) < 2.5 && p.accent.contrast(p.highlight) < 2.5 {
            warnings.push("强调色在背景/选中底上都偏淡".into());
        }
        warnings.extend(self.role_contrast_warnings());
        warnings
    }

    /// Only explicit role overrides are warned about: built-in themes and old
    /// custom themes inherit already-validated base tokens and stay quiet.
    fn role_contrast_warnings(&self) -> Vec<String> {
        let p = &self.palette;
        let r = &self.roles;
        let mut warnings = Vec::new();
        if let Some(color) = r.preedit_text {
            let ratio = color.contrast(p.bg);
            if ratio < 3.0 {
                warnings.push(format!("预编辑文字与背景对比度 {ratio:.1}:1，低于 3:1"));
            }
        }
        if r.preedit_highlight_text.is_some() || r.preedit_highlight_background.is_some() {
            let fg = r.preedit_highlight_text.unwrap_or(p.on_accent);
            let bg = r.preedit_highlight_background.unwrap_or(p.accent);
            let ratio = fg.contrast(bg);
            if ratio < 4.5 {
                warnings.push(format!(
                    "预编辑高亮文字与高亮底对比度 {ratio:.1}:1，低于 4.5:1"
                ));
            }
        }
        if let Some(color) = r.candidate_text {
            let ratio = color.contrast(p.bg);
            if ratio < 4.5 {
                warnings.push(format!("候选正文与背景对比度 {ratio:.1}:1，低于 4.5:1"));
            }
        }
        if let Some(color) = r.label {
            let ratio = color.contrast(p.bg);
            if ratio < 3.0 {
                warnings.push(format!("未选中序号与背景对比度 {ratio:.1}:1，低于 3:1"));
            }
        }
        if let Some(color) = r.comment {
            let ratio = color.contrast(p.bg);
            if ratio < 3.0 {
                warnings.push(format!("未选中注释与背景对比度 {ratio:.1}:1，低于 3:1"));
            }
        }
        if let Some(color) = r.selected_candidate_text {
            let ratio = color.contrast(p.highlight).max(color.contrast(p.bg));
            if ratio < 3.0 {
                warnings.push("选中候选文字在选中底/背景上对比度均偏淡".into());
            }
        }
        for (label, color) in [
            ("选中序号", r.selected_label),
            ("选中注释", r.selected_comment),
            ("选中边框", r.selection_border),
            ("选中标记", r.selection_mark),
        ] {
            if let Some(color) = color {
                if color.contrast(p.highlight).max(color.contrast(p.bg)) < 2.5 {
                    warnings.push(format!("{label}在选中底/背景上均偏淡"));
                }
            }
        }
        for (label, color) in [("上一页箭头", r.previous_page), ("下一页箭头", r.next_page)]
        {
            if let Some(color) = color {
                if color.contrast(p.bg) < 2.5 {
                    warnings.push(format!("{label}与背景对比度偏低"));
                }
            }
        }
        warnings
    }

    pub fn validate_import(&self) -> std::result::Result<Self, String> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("主题必须包含非空的 id 与 name".into());
        }
        if self.schema_version != 1 {
            return Err(format!(
                "不支持的主题格式版本 {}；当前只接受 schema_version=1",
                self.schema_version
            ));
        }
        if self.palette.bg == self.palette.text {
            return Err("背景色与正文色完全相同，主题不可读".into());
        }
        if self.background.kind == BackgroundKind::Image
            && self
                .background
                .image
                .as_deref()
                .and_then(clean_asset_name)
                .is_none()
        {
            return Err("主题背景为图片，但缺少合法的受管背景资源文件名".into());
        }
        Ok(self.normalized())
    }
}

fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn clean_text(value: &str, fallback: &str, max: usize) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        fallback.into()
    } else {
        trimmed.chars().take(max).collect()
    }
}

fn clean_id(value: &str) -> String {
    let cleaned: String = value
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "ink".into()
    } else {
        cleaned
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSettings {
    /// Built-in or custom theme id. `auto_scheme` chooses its light/dark pair
    /// member according to Windows; high contrast and system accent can then
    /// override the palette without destroying the user's chosen theme.
    pub id: String,
    pub auto_scheme: bool,
    pub follow_accent: bool,
    pub force_high_contrast: bool,
    pub density: String,
    pub layout: String,
    pub selection: String,
    pub show_labels: bool,
    pub brand: String,
    pub show_hints: bool,
    pub show_pagination: bool,
    pub comment_layout: String,
    pub custom_themes: Vec<ThemeSpec>,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            id: "ink".into(),
            auto_scheme: true,
            follow_accent: false,
            force_high_contrast: false,
            density: "comfortable".into(),
            layout: "horizontal".into(),
            selection: "fill".into(),
            show_labels: true,
            brand: "always".into(),
            show_hints: false,
            show_pagination: true,
            comment_layout: "below".into(),
            custom_themes: Vec::new(),
        }
    }
}

impl ThemeSettings {
    /// Existing 0.14.x settings only stored a palette name. Preserve it on
    /// upgrade without forcing auto dark mode onto users who deliberately
    /// chose a specific palette.
    pub fn from_legacy_palette(palette: &str) -> Self {
        let mut out = Self::default();
        out.auto_scheme = false;
        out.id = match palette.trim().to_ascii_lowercase().as_str() {
            "midnight" => "midnight",
            "jade" => "jade",
            _ => "ink",
        }
        .into();
        out
    }

    pub fn normalized(mut self) -> Self {
        self.id = clean_id(&self.id);
        self.density = CandidateDensity::parse(&self.density).as_str().into();
        self.layout = CandidateLayoutMode::parse(&self.layout).as_str().into();
        self.selection = SelectionStyle::parse(&self.selection).as_str().into();
        self.brand = BrandMode::parse(&self.brand).as_str().into();
        self.comment_layout = CommentLayout::parse(&self.comment_layout).as_str().into();
        self.custom_themes = self
            .custom_themes
            .iter()
            .filter(|theme| !theme.id.trim().is_empty())
            .map(|theme| theme.normalized())
            .take(64)
            .collect();
        if !self.id.starts_with("custom-") && !builtin_themes().iter().any(|t| t.id == self.id) {
            self.id = "ink".into();
        }
        if self.id.starts_with("custom-") && !self.custom_themes.iter().any(|t| t.id == self.id) {
            self.id = "ink".into();
        }
        self
    }
}

/// Read-only system inputs used by pure theme resolution tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SystemAppearance {
    pub dark: bool,
    pub accent: Option<Rgb>,
    pub high_contrast: bool,
    pub reduce_transparency: bool,
}

/// Final paint-ready theme consumed by the GDI host and mirrored by Rune.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTheme {
    pub spec: ThemeSpec,
    pub selected_id: String,
    pub dark: bool,
    pub auto_scheme: bool,
    pub system_accent: bool,
    pub high_contrast: bool,
    pub transparency_allowed: bool,
    pub layout: CandidateLayoutMode,
    pub density: CandidateDensity,
    pub selection: SelectionStyle,
    pub show_labels: bool,
    pub brand: BrandMode,
    pub show_hints: bool,
    pub show_pagination: bool,
    pub comment_layout: CommentLayout,
}

impl ResolvedTheme {
    pub fn glass_active(&self) -> bool {
        self.spec.style == ThemeStyle::Glass && self.transparency_allowed
    }

    /// Final role colours consumed by every paint surface.
    pub fn role_colors(&self) -> ResolvedRoleColors {
        self.spec.role_colors(self.selection)
    }
}

/// Effective background after system policy and asset availability checks.
#[derive(Clone, Debug, PartialEq)]
pub enum BackdropSource {
    Solid,
    Image(PathBuf),
    Wallpaper(PathBuf),
    Acrylic,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedBackdrop {
    pub source: BackdropSource,
    pub fit: BackgroundFit,
    pub opacity: f32,
    pub blur: f32,
    pub tint: f32,
    pub tint_color: Rgb,
    pub auto_readability: bool,
    pub fallback_reason: Option<String>,
}

impl ResolvedBackdrop {
    pub fn is_solid(&self) -> bool {
        matches!(self.source, BackdropSource::Solid)
    }
    pub fn is_acrylic(&self) -> bool {
        matches!(self.source, BackdropSource::Acrylic)
    }
    pub fn is_image_based(&self) -> bool {
        matches!(
            self.source,
            BackdropSource::Image(_) | BackdropSource::Wallpaper(_)
        )
    }
}

/// Resolve per-theme background material without touching pixels. Handles
/// missing files, high contrast and reduced-transparency policy; pixel
/// composition lives in [`crate::background`].
pub fn resolve_backdrop(theme: &ResolvedTheme, paths: &AppPaths) -> ResolvedBackdrop {
    let p = &theme.spec.palette;
    let mut bg = theme.spec.background.clone().normalized();
    let mut fallback_reason = None;
    let mut source = BackdropSource::Solid;
    if theme.high_contrast {
        fallback_reason = Some("高对比模式已停用背景图片与透明材质".into());
    } else {
        match bg.kind {
            BackgroundKind::Solid => {}
            BackgroundKind::Acrylic => {
                if theme.transparency_allowed {
                    source = BackdropSource::Acrylic;
                } else {
                    fallback_reason = Some("当前远程桌面/减透明环境已降级为实色".into());
                }
            }
            BackgroundKind::Image => {
                let path = bg
                    .image
                    .as_ref()
                    .map(|name| paths.home.join("themes").join("backgrounds").join(name));
                if let Some(path) = path.filter(|path| path.is_file()) {
                    source = BackdropSource::Image(path);
                } else {
                    fallback_reason = Some("背景图片资源不存在，已回退到主题底色".into());
                }
            }
            BackgroundKind::Wallpaper => {
                if let Some(path) = crate::background::current_wallpaper_path() {
                    source = BackdropSource::Wallpaper(path);
                } else {
                    fallback_reason = Some("未找到当前桌面壁纸，已回退到主题底色".into());
                }
            }
        }
    }
    let reduced = !theme.transparency_allowed;
    ResolvedBackdrop {
        source,
        fit: bg.fit,
        opacity: bg.opacity,
        blur: if reduced { 0.0 } else { bg.blur },
        tint: bg.tint,
        tint_color: bg.tint_color.unwrap_or(p.bg),
        auto_readability: bg.auto_readability,
        fallback_reason,
    }
}

/// Compact literal helper used only by the curated built-in table below.
fn theme(
    id: &str,
    pair: &str,
    name: &str,
    description: &str,
    dark: bool,
    style: ThemeStyle,
    bg: (u8, u8, u8),
    surface: (u8, u8, u8),
    highlight: (u8, u8, u8),
    accent: (u8, u8, u8),
    on_accent: (u8, u8, u8),
    text: (u8, u8, u8),
    secondary: (u8, u8, u8),
    muted: (u8, u8, u8),
    border: (u8, u8, u8),
    shadow: (u8, u8, u8),
) -> ThemeSpec {
    let rgb = |(r, g, b): (u8, u8, u8)| Rgb::new(r, g, b);
    let pixel = style == ThemeStyle::Pixel;
    let glass = style == ThemeStyle::Glass;
    ThemeSpec {
        schema_version: 1,
        id: id.into(),
        name: name.into(),
        description: description.into(),
        pair: pair.into(),
        dark,
        style,
        palette: ThemePalette {
            bg: rgb(bg),
            surface: rgb(surface),
            highlight: rgb(highlight),
            accent: rgb(accent),
            on_accent: rgb(on_accent),
            text: rgb(text),
            secondary: rgb(secondary),
            muted: rgb(muted),
            border: rgb(border),
            shadow: rgb(shadow),
        },
        roles: ThemeRoleColors::default(),
        shape: ThemeShape {
            radius: if pixel {
                0.0
            } else if glass {
                14.0
            } else {
                11.0
            },
            cell_radius: if pixel {
                0.0
            } else if glass {
                10.0
            } else {
                10.0
            },
            border_width: if pixel { 2.0 } else { 1.0 },
            shadow_strength: if pixel {
                0.0
            } else if glass {
                0.5
            } else {
                0.65
            },
            backdrop_opacity: if glass { 0.86 } else { 1.0 },
            divider: true,
        },
        typography: ThemeTypography {
            preedit_size: 16.0,
            candidate_size: 22.0,
            comment_size: 12.5,
            badge_size: 11.5,
            label_size: 12.0,
            candidate_weight: if pixel { 700 } else { 600 },
            preedit_weight: 600,
            comment_weight: 400,
        },
        background: if glass {
            ThemeBackground::acrylic()
        } else {
            ThemeBackground::default()
        },
    }
}

/// 15 carefully paired light/dark/styled themes. Each pair is tuned separately
/// instead of mechanically inverting the light palette.
pub fn builtin_themes() -> Vec<ThemeSpec> {
    use ThemeStyle::{Classic, Glass, Pixel};
    vec![
        theme(
            "ink",
            "paper",
            "宣纸 · Ink",
            "暖白纸感，朱砂强调",
            false,
            Classic,
            (250, 247, 241),
            (239, 232, 221),
            (235, 225, 210),
            (165, 82, 45),
            (255, 252, 245),
            (45, 38, 33),
            (121, 108, 97),
            (154, 143, 133),
            (222, 211, 196),
            (76, 57, 41),
        ),
        theme(
            "midnight",
            "paper",
            "午夜 · Midnight",
            "深灰蓝底，琥珀高亮",
            true,
            Classic,
            (24, 27, 35),
            (37, 43, 56),
            (46, 54, 72),
            (242, 181, 92),
            (28, 26, 22),
            (245, 242, 233),
            (170, 180, 195),
            (116, 127, 146),
            (54, 62, 78),
            (0, 0, 0),
        ),
        theme(
            "jade",
            "jade",
            "青瓷 · Jade",
            "浅青底色，松石绿强调",
            false,
            Classic,
            (243, 249, 246),
            (225, 239, 232),
            (212, 235, 223),
            (24, 128, 99),
            (250, 255, 252),
            (24, 50, 43),
            (84, 117, 106),
            (128, 154, 144),
            (201, 222, 213),
            (32, 71, 59),
        ),
        theme(
            "pine",
            "jade",
            "松烟 · Pine",
            "墨绿黑底，浅金强调",
            true,
            Classic,
            (17, 29, 25),
            (28, 46, 40),
            (37, 62, 52),
            (224, 189, 120),
            (34, 25, 10),
            (237, 244, 238),
            (170, 193, 183),
            (123, 149, 137),
            (43, 70, 59),
            (0, 0, 0),
        ),
        theme(
            "mist",
            "mist",
            "晨雾 · Mist",
            "冷灰蓝底，靛青强调",
            false,
            Classic,
            (242, 245, 248),
            (227, 234, 241),
            (213, 226, 239),
            (54, 91, 134),
            (255, 255, 255),
            (30, 43, 56),
            (76, 100, 122),
            (116, 135, 154),
            (203, 216, 228),
            (28, 43, 60),
        ),
        theme(
            "night_blue",
            "mist",
            "夜航 · Night Blue",
            "深海蓝底，冰青强调",
            true,
            Classic,
            (15, 24, 38),
            (26, 42, 64),
            (35, 61, 92),
            (102, 199, 232),
            (7, 26, 36),
            (238, 245, 251),
            (167, 186, 203),
            (114, 137, 157),
            (42, 64, 89),
            (0, 0, 0),
        ),
        theme(
            "begonia",
            "blush",
            "海棠 · Begonia",
            "奶油白底，豆沙珊瑚强调",
            false,
            Classic,
            (255, 245, 242),
            (251, 229, 223),
            (247, 215, 207),
            (166, 62, 77),
            (255, 250, 247),
            (59, 37, 39),
            (130, 87, 93),
            (161, 123, 128),
            (236, 209, 202),
            (74, 34, 40),
        ),
        theme(
            "amber_night",
            "blush",
            "暖夜 · Amber Night",
            "深棕黑底，奶油琥珀强调",
            true,
            Classic,
            (33, 26, 22),
            (51, 40, 32),
            (71, 55, 42),
            (240, 173, 99),
            (42, 24, 8),
            (247, 239, 229),
            (203, 184, 165),
            (155, 135, 117),
            (73, 58, 46),
            (0, 0, 0),
        ),
        theme(
            "porcelain",
            "porcelain",
            "白瓷 · Porcelain",
            "近白极简，冷灰细边",
            false,
            Classic,
            (255, 255, 255),
            (242, 243, 245),
            (231, 235, 239),
            (47, 74, 99),
            (255, 255, 255),
            (27, 35, 43),
            (88, 101, 113),
            (131, 144, 156),
            (215, 221, 227),
            (38, 53, 68),
        ),
        theme(
            "obsidian",
            "porcelain",
            "墨玉 · Obsidian",
            "近黑玉石，印章红强调",
            true,
            Classic,
            (16, 17, 20),
            (28, 29, 33),
            (43, 36, 39),
            (233, 109, 90),
            (26, 14, 12),
            (242, 239, 233),
            (185, 178, 170),
            (132, 126, 119),
            (58, 52, 49),
            (0, 0, 0),
        ),
        theme(
            "daylight_hc",
            "contrast",
            "高对比 · Daylight",
            "纯白底黑字，粗边与亮黄选中",
            false,
            Classic,
            (255, 255, 255),
            (240, 240, 240),
            (255, 225, 0),
            (0, 0, 0),
            (255, 255, 255),
            (0, 0, 0),
            (0, 0, 0),
            (32, 32, 32),
            (0, 0, 0),
            (0, 0, 0),
        ),
        theme(
            "pixel",
            "pixel",
            "像素 · Pixel",
            "直角硬边、方块序号与复古配色",
            false,
            Pixel,
            (255, 253, 232),
            (244, 237, 200),
            (255, 226, 122),
            (184, 58, 30),
            (255, 253, 232),
            (33, 28, 20),
            (90, 81, 66),
            (119, 108, 88),
            (41, 35, 27),
            (33, 28, 20),
        ),
        theme(
            "pixel_night",
            "pixel",
            "像素夜 · Pixel Night",
            "暗紫底、亮黄像素高亮",
            true,
            Pixel,
            (23, 21, 31),
            (39, 35, 56),
            (67, 58, 98),
            (255, 204, 77),
            (26, 20, 37),
            (245, 237, 218),
            (197, 185, 220),
            (142, 131, 168),
            (91, 77, 130),
            (0, 0, 0),
        ),
        theme(
            "frosted",
            "frosted",
            "柔光玻璃 · Frosted",
            "雾白半透光感，清透淡蓝",
            false,
            Glass,
            (238, 243, 248),
            (255, 255, 255),
            (217, 232, 245),
            (46, 107, 158),
            (255, 255, 255),
            (23, 42, 59),
            (79, 104, 126),
            (120, 144, 165),
            (211, 225, 237),
            (33, 56, 80),
        ),
        theme(
            "frosted_night",
            "frosted",
            "夜雾玻璃 · Night Glass",
            "深蓝透光，冰青细边",
            true,
            Glass,
            (22, 29, 41),
            (38, 51, 71),
            (48, 72, 99),
            (143, 211, 255),
            (12, 28, 41),
            (242, 247, 252),
            (179, 199, 217),
            (126, 153, 174),
            (54, 80, 107),
            (0, 0, 0),
        ),
    ]
}

pub fn find_theme<'a>(themes: &'a [ThemeSpec], id: &str) -> Option<&'a ThemeSpec> {
    themes.iter().find(|theme| theme.id == id)
}

/// Resolve settings + system state into the final paint tokens. Pure so both
/// host and headless tests get identical results regardless of the desktop.
pub fn resolve_theme(settings: &ThemeSettings, system: SystemAppearance) -> ResolvedTheme {
    let settings = settings.clone().normalized();
    let builtins = builtin_themes();
    let all = || builtins.iter().chain(settings.custom_themes.iter());
    let selected = find_theme(&builtins, &settings.id)
        .or_else(|| find_theme(&settings.custom_themes, &settings.id))
        .unwrap_or(&builtins[0]);
    let mut spec = selected.clone();
    let mut used_auto = false;
    if settings.auto_scheme {
        used_auto = true;
        if let Some(paired) =
            all().find(|theme| theme.pair == selected.pair && theme.dark == system.dark)
        {
            spec = paired.clone();
        }
    }
    if settings.force_high_contrast || system.high_contrast {
        if let Some(hc) = builtins.iter().find(|t| t.id == "daylight_hc") {
            spec = hc.clone();
        }
    } else if settings.follow_accent {
        if let Some(accent) = system.accent {
            spec.palette.accent = accent;
            spec.palette.on_accent = contrast_ink(accent);
        }
    }
    let high_contrast = settings.force_high_contrast || system.high_contrast;
    let transparency_allowed = !system.reduce_transparency && !high_contrast;
    if !transparency_allowed && spec.style == ThemeStyle::Glass {
        // Fallback stays visually glassy via soft surfaces, but is fully
        // opaque so RDP/remote desktops and reduced-transparency users never
        // get washed-out or unreadable candidate text.
        spec.shape.backdrop_opacity = 1.0;
    }
    ResolvedTheme {
        selected_id: spec.id.clone(),
        dark: spec.dark,
        auto_scheme: used_auto,
        system_accent: settings.follow_accent
            && !(settings.force_high_contrast || system.high_contrast),
        high_contrast,
        transparency_allowed,
        layout: CandidateLayoutMode::parse(&settings.layout),
        density: CandidateDensity::parse(&settings.density),
        selection: SelectionStyle::parse(&settings.selection),
        show_labels: settings.show_labels,
        brand: BrandMode::parse(&settings.brand),
        show_hints: settings.show_hints,
        show_pagination: settings.show_pagination,
        comment_layout: CommentLayout::parse(&settings.comment_layout),
        spec,
    }
}

/// Snapshot handed to the renderer process. Typed fields remain as rolling
/// compatibility fallbacks for older shims; `theme` is the full shared layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuntimeAppearance {
    pub palette: String,
    pub candidate_scale: f32,
    pub show_comments: bool,
    pub candidate_font: Option<String>,
    pub candidate_font_path: Option<String>,
    pub theme: ThemeSettings,
}

impl Default for RuntimeAppearance {
    fn default() -> Self {
        let mut theme = ThemeSettings::default();
        theme.auto_scheme = false;
        Self {
            palette: "ink".into(),
            candidate_scale: 1.0,
            show_comments: true,
            candidate_font: None,
            candidate_font_path: None,
            theme,
        }
    }
}

impl RuntimeAppearance {
    pub fn from_settings(settings: &Settings) -> Self {
        let theme = settings.effective_theme_settings();
        Self {
            palette: theme.id.clone(),
            candidate_scale: settings.candidate_scale,
            show_comments: settings.show_comments,
            candidate_font: settings.candidate_font.clone(),
            candidate_font_path: settings.candidate_font_path.clone(),
            theme,
        }
        .normalized()
    }

    pub fn normalized(mut self) -> Self {
        self.palette = clean_id(&self.palette);
        self.candidate_scale = if self.candidate_scale.is_finite() {
            self.candidate_scale.clamp(0.8, 1.6)
        } else {
            1.0
        };
        self.candidate_font = clean_optional(self.candidate_font);
        self.candidate_font_path = clean_optional(self.candidate_font_path);
        self.theme = self.theme.normalized();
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
fn reg_dword(subkey: &str, name: &str) -> Option<u32> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let subkey: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut value = 0u32;
    let mut bytes = 4u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            windows::core::PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut bytes),
        )
    };
    (status == ERROR_SUCCESS && bytes == 4).then_some(value)
}

/// Read Windows' current light/dark preference, system accent (sampled by
/// Windows from the user's wallpaper/theme) and high-contrast/remote state.
pub fn detect_system_appearance() -> SystemAppearance {
    let mut system = SystemAppearance::default();
    #[cfg(windows)]
    {
        system.dark = reg_dword(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        )
        .map(|v| v == 0)
        .unwrap_or(false);
        system.accent = reg_dword(
            r"Software\Microsoft\Windows\CurrentVersion\DWM",
            "AccentColor",
        )
        .map(|v| {
            Rgb::new(
                (v & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
                ((v >> 16) & 0xff) as u8,
            )
        });
        let flags = reg_dword(r"Control Panel\Accessibility\HighContrast", "Flags")
            .and_then(|raw| raw.to_string().parse::<u32>().ok())
            .unwrap_or(0);
        system.high_contrast = (flags & 1) != 0;
        let remote = std::env::var("SESSIONNAME")
            .map(|v| v.to_ascii_lowercase().starts_with("rdp-"))
            .unwrap_or(false);
        let forced_reduce = std::env::var("IMEE_REDUCE_EFFECTS")
            .map(|v| !v.is_empty() && v != "0")
            .unwrap_or(false);
        system.reduce_transparency = remote || forced_reduce || system.high_contrast;
    }
    #[cfg(target_os = "macos")]
    {
        system.dark = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|out| {
                out.status.success()
                    && String::from_utf8_lossy(&out.stdout)
                        .trim()
                        .eq_ignore_ascii_case("Dark")
            })
            .unwrap_or(false);
        let forced_reduce = std::env::var("IMEE_REDUCE_EFFECTS")
            .map(|v| !v.is_empty() && v != "0")
            .unwrap_or(false);
        system.reduce_transparency = forced_reduce || system.high_contrast;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        system.reduce_transparency = true;
    }
    system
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

    fn test_system(dark: bool) -> SystemAppearance {
        SystemAppearance {
            dark,
            accent: Some(Rgb::new(0, 120, 215)),
            high_contrast: false,
            reduce_transparency: false,
        }
    }

    #[test]
    fn runtime_appearance_normalizes_and_ignores_unrelated_settings() {
        let mut settings = Settings::default();
        settings.candidate_scale = 9.0;
        settings.show_comments = false;
        settings.candidate_font = Some("  KaiTi  ".into());
        settings.candidate_font_path = Some("   ".into());
        let mut theme = ThemeSettings::default();
        theme.auto_scheme = false;
        theme.id = "midnight".into();
        settings.theme = Some(theme);
        settings.palette = "midnight".into();
        let a = RuntimeAppearance::from_settings(&settings);
        assert_eq!(a.palette, "midnight");
        assert_eq!(a.candidate_scale, 1.6);
        assert!(!a.show_comments);
        assert_eq!(a.candidate_font.as_deref(), Some("KaiTi"));
        assert_eq!(a.candidate_font_path, None);
        assert_eq!(a.theme.id, "midnight");
        settings.candidate_scale = f32::NAN;
        let b = RuntimeAppearance::from_settings(&settings);
        assert_eq!(b.candidate_scale, 1.0);
    }

    #[test]
    fn legacy_palette_migrates_without_forced_auto_scheme() {
        let mut settings = Settings::default();
        settings.theme = None;
        settings.palette = "jade".into();
        let effective = settings.effective_theme_settings();
        assert_eq!(effective.id, "jade");
        assert!(!effective.auto_scheme);
    }

    #[test]
    fn renderer_snapshot_is_loaded_from_disk_independently_of_tsf_state() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path());
        assert_eq!(load_render_appearance(&paths).unwrap(), None);
        let mut settings = Settings::default();
        settings.candidate_scale = 1.25;
        settings.candidate_font = Some("霞鹜文楷等宽".into());
        settings.candidate_font_path = Some("D:/Imee/fonts/my-font.ttf".into());
        paths.save_settings(&settings).unwrap();
        let loaded = load_render_appearance(&paths).unwrap().unwrap();
        assert_eq!(loaded, RuntimeAppearance::from_settings(&settings));
    }

    #[test]
    fn builtin_library_is_curated_unique_and_meets_readability_floor() {
        let themes = builtin_themes();
        assert!(themes.len() >= 15);
        let mut ids = std::collections::BTreeSet::new();
        for theme in &themes {
            assert!(
                ids.insert(theme.id.clone()),
                "duplicate theme id {}",
                theme.id
            );
            assert_eq!(theme, &theme.normalized());
            let p = &theme.palette;
            let floor = if theme.id == "daylight_hc" { 7.0 } else { 4.5 };
            assert!(
                p.text.contrast(p.bg) >= floor,
                "{} main contrast {:.2}",
                theme.id,
                p.text.contrast(p.bg)
            );
            assert!(
                p.secondary.contrast(p.bg) >= 3.0,
                "{} secondary contrast {:.2}",
                theme.id,
                p.secondary.contrast(p.bg)
            );
            assert!(
                p.on_accent.contrast(p.accent) >= 4.5,
                "{} accent label contrast {:.2}",
                theme.id,
                p.on_accent.contrast(p.accent)
            );
        }
        assert!(themes.iter().any(|t| t.style == ThemeStyle::Pixel));
        assert!(themes.iter().any(|t| t.style == ThemeStyle::Glass));
        assert!(themes.iter().filter(|t| t.dark).count() >= 6);
        assert!(themes.iter().filter(|t| !t.dark).count() >= 6);
    }

    #[test]
    fn auto_scheme_selects_tuned_pair_and_high_contrast_overrides() {
        let mut theme = ThemeSettings::default();
        theme.id = "jade".into();
        theme.auto_scheme = true;
        let light = resolve_theme(&theme, test_system(false));
        let dark = resolve_theme(&theme, test_system(true));
        assert_eq!(light.selected_id, "jade");
        assert_eq!(dark.selected_id, "pine");
        assert!(!light.dark && dark.dark);

        let hc = resolve_theme(
            &theme,
            SystemAppearance {
                dark: true,
                accent: None,
                high_contrast: true,
                reduce_transparency: true,
            },
        );
        assert_eq!(hc.selected_id, "daylight_hc");
        assert!(hc.high_contrast);
        assert!(!hc.glass_active());
    }

    #[test]
    fn system_accent_overrides_only_accent_with_contrasting_ink() {
        let mut theme = ThemeSettings::default();
        theme.id = "porcelain".into();
        theme.auto_scheme = false;
        theme.follow_accent = true;
        let resolved = resolve_theme(&theme, test_system(false));
        assert!(resolved.system_accent);
        assert_eq!(resolved.spec.palette.accent, Rgb::new(0, 120, 215));
        assert_eq!(
            resolved.spec.palette.on_accent,
            contrast_ink(Rgb::new(0, 120, 215))
        );
        // Arbitrary Windows accent colours can sit in the middle of the
        // luminance range; contrast_ink picks the better of near-white/near-black.
        assert!(
            resolved
                .spec
                .palette
                .on_accent
                .contrast(resolved.spec.palette.accent)
                >= 3.0
        );
    }

    #[test]
    fn glass_degrades_to_opaque_on_remote_or_reduced_transparency() {
        let mut theme = ThemeSettings::default();
        theme.id = "frosted".into();
        theme.auto_scheme = false;
        let normal = resolve_theme(&theme, test_system(false));
        assert!(normal.glass_active());
        assert!(normal.spec.shape.backdrop_opacity < 1.0);
        let mut reduced = test_system(false);
        reduced.reduce_transparency = true;
        let fallback = resolve_theme(&theme, reduced);
        assert!(!fallback.glass_active());
        assert_eq!(fallback.spec.shape.backdrop_opacity, 1.0);
    }

    #[test]
    fn imported_theme_is_validated_and_normalized() {
        let mut candidate = builtin_themes()
            .into_iter()
            .find(|t| t.id == "mist")
            .unwrap();
        candidate.id = "custom-mist-2".into();
        candidate.shape.radius = 999.0;
        candidate.typography.candidate_size = f32::NAN;
        let checked = candidate.validate_import().unwrap();
        assert_eq!(checked.shape.radius, 24.0);
        assert_eq!(checked.typography.candidate_size, 22.0);
        let mut bad = candidate.clone();
        bad.schema_version = 99;
        assert!(bad.validate_import().is_err());
        let mut unreadable = candidate.clone();
        unreadable.palette.text = unreadable.palette.bg;
        assert!(unreadable.validate_import().is_err());
    }

    #[test]
    fn role_colors_fall_back_to_semantic_tokens_per_selection_style() {
        let spec = builtin_themes()
            .into_iter()
            .find(|t| t.id == "ink")
            .unwrap();
        let p = &spec.palette;
        assert!(spec.roles.is_empty());
        let fill = spec.role_colors(SelectionStyle::Fill);
        assert_eq!(fill.preedit_text, p.text);
        assert_eq!(fill.preedit_highlight_text, p.on_accent);
        assert_eq!(fill.preedit_highlight_background, p.accent);
        assert_eq!(fill.candidate_text, p.text);
        assert_eq!(fill.label, p.secondary);
        assert_eq!(fill.comment, p.secondary);
        assert_eq!(fill.selected_candidate_text, p.text);
        assert_eq!(fill.selected_label, p.accent);
        assert_eq!(fill.selected_comment, p.accent);
        assert_eq!(fill.selection_border, p.accent);
        assert_eq!(fill.selection_mark, p.accent);
        assert_eq!(fill.previous_page, p.accent);
        assert_eq!(fill.next_page, p.accent);
        assert_eq!(
            spec.role_colors(SelectionStyle::Outline)
                .selected_candidate_text,
            p.accent
        );
        assert_eq!(
            spec.role_colors(SelectionStyle::Minimal)
                .selected_candidate_text,
            p.accent
        );
        assert_eq!(
            spec.role_colors(SelectionStyle::LeftBar)
                .selected_candidate_text,
            p.text
        );

        let overridden = spec.roles.resolve(p, SelectionStyle::Fill);
        let mut roles = spec.roles.clone();
        roles.selected_candidate_text = Some(Rgb::new(1, 2, 3));
        let outline = roles.resolve(p, SelectionStyle::Outline);
        assert_eq!(outline.selected_candidate_text, Rgb::new(1, 2, 3));
        assert_eq!(outline.selected_label, overridden.selected_label);
        assert_eq!(outline.candidate_text, p.text);
        assert_eq!(
            spec.role_colors(SelectionStyle::Outline)
                .selected_candidate_text,
            p.accent
        );
    }

    #[test]
    fn role_overrides_round_trip_and_legacy_theme_json_stays_compatible() {
        let mut custom = builtin_themes()
            .into_iter()
            .find(|t| t.id == "porcelain")
            .unwrap();
        custom.id = "custom-porcelain-7".into();
        let plain = serde_json::to_string(&custom).unwrap();
        assert!(!plain.contains("\"roles\""));

        custom.roles.label = Some(Rgb::new(10, 20, 30));
        custom.roles.previous_page = Some(Rgb::new(11, 21, 31));
        let encoded = serde_json::to_string(&custom).unwrap();
        assert!(encoded.contains("\"roles\""));
        assert!(encoded.contains("\"label\""));
        assert!(encoded.contains("\"previous_page\""));
        assert!(!encoded.contains("\"comment\""));
        let decoded: ThemeSpec = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, custom);
        assert_eq!(decoded.roles.label, Some(Rgb::new(10, 20, 30)));

        // Old exports had no `roles` member at all and must remain importable.
        let mut legacy = serde_json::to_value(&custom).unwrap();
        legacy.as_object_mut().unwrap().remove("roles");
        let old: ThemeSpec = serde_json::from_value(legacy).unwrap();
        assert!(old.roles.is_empty());
        assert!(old.validate_import().is_ok());
    }

    #[test]
    fn explicit_role_overrides_get_readability_warnings() {
        let mut custom = builtin_themes()
            .into_iter()
            .find(|t| t.id == "midnight")
            .unwrap();
        custom.id = "custom-midnight-1".into();
        assert!(custom.contrast_warnings().is_empty());
        custom.roles.comment = Some(custom.palette.bg);
        custom.roles.preedit_highlight_text = Some(custom.palette.bg);
        custom.roles.preedit_highlight_background = Some(custom.palette.bg);
        custom.roles.selected_comment = Some(custom.palette.bg);
        let warnings = custom.contrast_warnings();
        assert!(warnings.iter().any(|w| w.contains("未选中注释")));
        assert!(warnings.iter().any(|w| w.contains("预编辑高亮文字")));
        assert!(warnings.iter().any(|w| w.contains("选中注释")));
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
