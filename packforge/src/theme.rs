//! Design system: colour palette, fonts, style injection.
//!
//! Shared corner radius in logical points for standard and custom widgets.

/// 控件和外层分组按各自尺寸使用不同圆角。
pub use crate::widgets::controls::RADIUS;
pub const PANEL_RADIUS: u8 = 10;
// Shared logical points. See docs/DESIGN.md.
pub use crate::widgets::controls::{CONTROL_H, TEXT_INSET};
pub const NAV_WIDTH: f32 = 162.;
pub const WIDE_WINDOW: f32 = 960.;
pub const TITLE_SIZE: f32 = 20.;
pub const BODY_SIZE: f32 = 13.;
pub const ACTION_H: f32 = 38.;
pub const FIELD_GAP: egui::Vec2 = egui::vec2(12., 10.);
pub const FIELD_PAD: egui::Margin = egui::Margin::symmetric(TEXT_INSET as i8, 4);
/// 4 点间距阶梯：控件内 4、同组 8、组内段 12、组间 16、大段 24。
pub const GAP_1: f32 = 4.;
pub const GAP_2: f32 = 8.;
pub const GAP_3: f32 = 12.;
pub const GAP_4: f32 = 16.;
/// 主窗口与归档管理的统一左右内边距。
pub const PAGE_INSET: f32 = 24.;

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

// ───────── colour palette ─────────

pub use crate::widgets::controls::{mix, pal, Pal};

/// Match the gamma-space blending of egui's overlay shapes. The caller
/// supplies the final opacity (including for an already translucent shadow).
pub fn alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgb(r, g, b).gamma_multiply(f32::from(a) / 255.)
}

pub fn blend(a: &Pal, b: &Pal, t: f32) -> Pal {
    if t <= 0. {
        return *a;
    }
    if t >= 1. {
        return *b;
    }
    let m = |x, y| mix(x, y, t);
    let bg = m(a.bg, b.bg);
    let primary = m(a.primary, b.primary);
    let accent = m(a.accent, b.accent);
    // Foreground and background swap polarity. Keep type readable through the crossing.
    let ink = |x, y, surface, minimum| {
        let c = m(x, y);
        if contrast(x, y) > 2. && contrast(c, surface) < minimum {
            readable(c, surface, minimum)
        } else {
            c
        }
    };
    Pal {
        dark: if t < 0.5 { a.dark } else { b.dark },
        bg,
        sidebar: m(a.sidebar, b.sidebar),
        surface: m(a.surface, b.surface),
        card: m(a.card, b.card),
        card_alt: m(a.card_alt, b.card_alt),
        border: m(a.border, b.border),
        divider: m(a.divider, b.divider),
        text: ink(a.text, b.text, bg, 4.5),
        text2: ink(a.text2, b.text2, bg, 4.),
        text3: ink(a.text3, b.text3, bg, 3.),
        primary,
        primary_ink: ink(a.primary_ink, b.primary_ink, primary, 4.5),
        field: m(a.field, b.field),
        mark: m(a.mark, b.mark),
        accent,
        accent_hover: m(a.accent_hover, b.accent_hover),
        accent_dim: m(a.accent_dim, b.accent_dim),
        sel: m(a.sel, b.sel),
        on_accent: ink(a.on_accent, b.on_accent, accent, 4.5),
        hover: m(a.hover, b.hover),
        hover_strong: m(a.hover_strong, b.hover_strong),
        shadow: m(a.shadow, b.shadow),
        ok: m(a.ok, b.ok),
        warn: m(a.warn, b.warn),
        err: m(a.err, b.err),
    }
}

pub const SCOPES: [(&str, &str); 8] = [
    ("global", "全局默认"),
    ("compress", "压缩"),
    ("extract", "解压"),
    ("archive", "归档管理"),
    ("tasks", "工具与队列"),
    ("quick", "快捷模式"),
    ("vault", "密码库"),
    ("settings", "设置"),
];

#[derive(Clone, PartialEq, Default)]
pub struct Colors {
    pub system_accent: bool,
    pub enabled: bool,
    pub overrides: std::collections::BTreeMap<String, [Color32; 4]>,
}
pub fn hex(c: Color32) -> String {
    format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}
pub fn parse_hex(v: &str) -> Option<Color32> {
    let v = v.trim().trim_start_matches('#');
    if v.len() != 6 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(rgb(u32::from_str_radix(v, 16).ok()?))
}
fn rgb(v: u32) -> Color32 {
    let [_, r, g, b] = v.to_be_bytes();
    Color32::from_rgb(r, g, b)
}
pub fn scope_key(dark: bool, scope: &str) -> String {
    format!("{}_{}", if dark { "dark" } else { "light" }, scope)
}
impl Colors {
    pub fn load(&mut self, key: &str, v: &str) {
        if !SCOPES
            .iter()
            .any(|(s, _)| [false, true].iter().any(|d| scope_key(*d, s) == key))
        {
            return;
        }
        if let Some(cols) = v
            .split(',')
            .map(parse_hex)
            .collect::<Option<Vec<_>>>()
            .and_then(|v| v.try_into().ok())
        {
            self.overrides.insert(key.to_owned(), cols);
        }
    }
    pub fn resolve(&self, dark: bool, scope: &str) -> Pal {
        let mut p = pal(dark);
        if !self.enabled {
            return p;
        }
        if let Some(&[bg, surface, primary, mark]) = self
            .overrides
            .get(&scope_key(dark, scope))
            .or_else(|| self.overrides.get(&scope_key(dark, "global")))
        {
            let original = p;
            p.sidebar = surface;
            if p.bg != bg || p.surface != surface {
                // Keep opposite-brightness sidebars independent of the main form.
                p.surface = if contrast_ink(bg) == contrast_ink(surface) {
                    surface
                } else {
                    mix(bg, surface, 0.08)
                };
            }
            if p.bg != bg {
                p.bg = bg;
                let ink = contrast_ink(bg);
                let base = pal(ink.r() > 128);
                p.text = ink;
                p.text2 = readable(mix(bg, ink, 0.8), bg, 4.5);
                p.text3 = readable(mix(bg, ink, 0.7), bg, 4.5);
                p.card = base.card;
                p.card_alt = mix(bg, ink, 0.13);
                p.hover_strong = mix(bg, ink, 0.19);
                p.sel = mix(bg, ink, 0.09);
                p.divider = mix(bg, ink, 0.15);
                p.border = mix(bg, ink, 0.36);
                p.hover = base.hover;
            }
            p.primary = primary;
            p.mark = mark;
            if primary != original.primary {
                p.primary_ink = readable(mix(primary, contrast_ink(primary), 0.80), primary, 4.5);
            }
            if bg != original.bg || mark != original.mark {
                p.accents();
            }
        }
        p
    }
}
fn lum(c: Color32) -> f32 {
    let linear = |x: u8| {
        let x = x as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
}
/// Continuous tone for decorative surfaces while the theme is changing.
/// Text and action foregrounds still use contrast_ink and readable.
pub fn surface_shade(color: Color32) -> f32 {
    1. - egui::remap_clamp(lum(color).sqrt(), 0.14..=0.88, 0.0..=1.0)
}

pub fn accent_strength(c: Color32) -> f32 {
    let spread = c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b());
    egui::remap_clamp(spread as f32, 8.0..=48.0, 0.0..=1.0)
}

pub fn contrast_ink(c: Color32) -> Color32 {
    if lum(c) > 0.179 {
        rgb(0x101212)
    } else {
        rgb(0xFAFAF9)
    }
}
fn readable(mut c: Color32, bg: Color32, target: f32) -> Color32 {
    let ink = contrast_ink(bg);
    for _ in 0..24 {
        let (a, b) = (lum(c), lum(bg));
        if (a.max(b) + 0.05) / (a.min(b) + 0.05) >= target {
            break;
        }
        c = mix(c, ink, 0.12);
    }
    c
}
impl Pal {
    /// The settings group sits above the canvas. Editable controls retain card.
    pub fn section(&self) -> Color32 {
        if lum(self.card) < 0.18 {
            mix(self.card, self.bg, 0.3)
        } else {
            mix(self.card, self.text, 0.024)
        }
    }
    pub fn panel(&self) -> Color32 {
        mix(self.bg, self.surface, 0.86)
    }
    /// Keep form hosts distinct from the standard input fill, including in custom palettes.
    pub fn form_surface(&self) -> Color32 {
        if lum(self.card) < 0.18 {
            mix(self.card, Color32::BLACK, 0.24)
        } else {
            mix(self.card, self.text, 0.055)
        }
    }
    pub fn sidebar_palette(mut self) -> Self {
        if contrast_ink(self.sidebar) != contrast_ink(self.bg) {
            let base = pal(contrast_ink(self.sidebar).r() > 128);
            self.card = base.card;
            self.text = base.text;
            self.text2 = mix(self.sidebar, self.text, 0.85);
            self.hover = base.hover;
            self.accent = readable(self.mark, self.card, 4.5);
        }
        self.surface = self.sidebar;
        self
    }
    fn accents(&mut self) {
        self.accent = readable(self.mark, self.bg, 4.5);
        self.accent_hover = mix(self.accent, self.text, 0.2);
        self.on_accent = contrast_ink(self.accent);
        self.accent_dim = mix(self.bg, self.accent, 0.09);
        self.field = mix(self.card, readable(self.mark, self.card, 3.), 0.63);
    }
}
impl Colors {
    /// 系统强调色临时覆盖操作色，明暗和分页面配置仍然独立保存。
    pub fn effective(&self, dark: bool, scope: &str, accent: Option<Color32>) -> Pal {
        let mut p = self.resolve(dark, scope);
        if let Some(c) = accent.filter(|_| self.system_accent) {
            p.primary = readable(c, p.panel(), 3.);
            p.primary_ink = contrast_ink(p.primary);
            if contrast(p.primary, p.primary_ink) < 4.5 {
                p.primary_ink = if lum(p.primary) > 0.179 {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                };
            }
            p.mark = readable(c, p.bg, 3.);
            p.accent = readable(c, p.bg, 4.65);
            p.accent_hover = mix(p.accent, p.text, 0.2);
            p.accent_dim = mix(p.bg, p.accent, 0.20);
            p.sel = mix(p.bg, p.accent, if dark { 0.17 } else { 0.10 });
            p.on_accent = contrast_ink(p.accent);
        }
        p
    }
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Pal {
    pub fn close_hover(&self) -> Color32 {
        Color32::from_rgb(0xE8, 0x3B, 0x2A)
    }
    pub fn on_status(&self) -> Color32 {
        Color32::WHITE
    }
    pub fn modal_scrim(&self) -> Color32 {
        Color32::from_black_alpha(if self.dark { 140 } else { 92 })
    }
    pub fn accent_pressed(&self) -> Color32 {
        mix(self.primary, self.primary_ink, 0.1)
    }
    pub fn danger_fill(&self, press: f32, hover: f32) -> Color32 {
        mix(
            self.form_surface(),
            self.err,
            0.045 + hover * 0.055 + press * 0.035,
        )
    }
}

#[test]
fn system_accent_preserves_contrast_and_semantic_colors() {
    for dark in [false, true] {
        let colors = Colors {
            system_accent: true,
            ..Default::default()
        };
        let a = pal(dark);
        assert_eq!(colors.effective(dark, "global", None).primary, a.primary);
        for rgb24 in [
            0, 0xffffff, 0xffff00, 0xb80042, 0x0078d4, 0x777777, 0x34b190, 0x337ab7,
        ] {
            let c = rgb(rgb24);
            let b = colors.effective(dark, "global", Some(c));
            assert!(contrast(b.primary, b.primary_ink) >= 4.5);
            assert!(contrast(b.primary, b.panel()) >= 3.);
            assert!(contrast(b.accent, b.bg) >= 4.5);
            assert_eq!(
                (
                    a.ok,
                    a.warn,
                    a.err,
                    a.close_hover(),
                    a.on_status(),
                    a.bg,
                    a.field
                ),
                (
                    b.ok,
                    b.warn,
                    b.err,
                    b.close_hover(),
                    b.on_status(),
                    b.bg,
                    b.field
                )
            );
            assert_eq!(
                Colors::default().effective(dark, "global", Some(c)).primary,
                a.primary
            );
        }
    }
}

const MISANS: &[u8] = include_bytes!("../res/MiSans-Medium.ttf");
const MISANS_SB: &[u8] = include_bytes!("../res/MiSans-Demibold.ttf");
pub fn font_ui() -> FontFamily {
    FontFamily::Proportional
}

pub fn font_bold() -> FontFamily {
    FontFamily::Name("ui-semibold".into())
}

pub fn ui(size: f32) -> FontId {
    FontId::new(size, font_ui())
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(
        size,
        if size >= 16. {
            FontFamily::Name("heading".into())
        } else {
            font_bold()
        },
    )
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let add = |fonts: &mut FontDefinitions, key: &str, data: &'static [u8]| {
        fonts.font_data.insert(
            key.to_string(),
            std::sync::Arc::new(FontData::from_static(data)),
        );
    };
    add(&mut fonts, "misans", MISANS);
    add(&mut fonts, "misans-sb", MISANS_SB);

    let emoji: Vec<String> = ["NotoEmoji-Regular", "emoji-icon-font"]
        .iter()
        .filter(|k| fonts.font_data.contains_key(**k))
        .map(|k| k.to_string())
        .collect();

    let mut prop = vec!["misans".to_string()];
    prop.extend(emoji.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop);

    let mut mono = Vec::new();
    if fonts.font_data.contains_key("Hack") {
        mono.push("Hack".to_string());
    }
    mono.push("misans".to_string());
    mono.extend(emoji);
    fonts.families.insert(FontFamily::Monospace, mono);

    fonts.families.insert(
        FontFamily::Name("heading".into()),
        vec!["misans-sb".into(), "misans".into()],
    );
    crate::widgets::controls::system_body(&mut fonts);
    let mut emphasis = vec!["misans".to_string(), "misans-sb".to_string()];
    if fonts.font_data.contains_key("seguisb.ttf") {
        emphasis.insert(0, "seguisb.ttf".into());
    }
    fonts.families.insert(font_bold(), emphasis);
    ctx.set_fonts(fonts);
}

// ───────── style ─────────

pub fn apply_style(ctx: &Context, p: &Pal) {
    let mut style = (*ctx.style()).clone();
    style.animation_time = if crate::widgets::noanim() {
        0.
    } else {
        crate::widgets::Motion::Control.seconds()
    };

    style.text_styles = [
        (TextStyle::Heading, semibold(TITLE_SIZE)),
        (TextStyle::Body, ui(BODY_SIZE)),
        (TextStyle::Button, ui(BODY_SIZE)),
        (TextStyle::Small, ui(12.0)),
        (TextStyle::Monospace, mono(12.5)),
    ]
    .into();

    style.spacing.item_spacing = FIELD_GAP;
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = CONTROL_H;
    style.spacing.slider_width = 160.0;
    style.spacing.menu_margin = egui::Margin::same(crate::widgets::controls::MENU_PAD);
    style.spacing.indent = 16.0;
    // Animate the thumb inside a reserved gutter, keeping content width stable.
    let scroll = &mut style.spacing.scroll;
    scroll.floating = true;
    scroll.bar_width = 5.0;
    scroll.floating_width = 2.0;
    scroll.bar_outer_margin = 2.0;
    scroll.floating_allocated_width = scroll.bar_width + scroll.bar_outer_margin + 6.0;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.08;
    scroll.foreground_color = true;
    scroll.dormant_handle_opacity = 0.16;
    scroll.active_handle_opacity = 0.42;
    scroll.interact_handle_opacity = 0.70;

    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.window_corner_radius = egui::CornerRadius::same(12);
    v.menu_corner_radius = egui::CornerRadius::same(9);
    v.button_frame = false;
    v.panel_fill = p.bg;
    v.window_fill = p.form_surface();
    v.window_stroke = egui::Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.card_alt;
    v.faint_bg_color = p.card_alt;
    v.override_text_color = None;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent_dim;
    v.selection.stroke = egui::Stroke::new(1.0, p.accent);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: p.shadow,
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 14,
        color: alpha(p.shadow, if p.dark { 82 } else { 23 }),
        ..v.window_shadow
    };

    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.expansion = 0.;
        w.corner_radius = egui::CornerRadius::same(RADIUS);
    }
    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.divider);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text);

    v.widgets.inactive.weak_bg_fill = p.card_alt;
    v.widgets.inactive.bg_fill = p.card_alt;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text);

    v.widgets.hovered.weak_bg_fill = p.hover_strong;
    v.widgets.hovered.bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, mix(p.border, p.accent, 0.4));
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.text);

    v.widgets.active.weak_bg_fill = p.accent_dim;
    v.widgets.active.bg_fill = p.accent_dim;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.text);

    style.visuals = v;
    ctx.set_style(style);
}

#[test]
fn custom_button_does_not_recolor_fields_or_status() {
    for dark in [false, true] {
        let mut colors = Colors {
            enabled: true,
            ..Default::default()
        };
        let base = colors.resolve(dark, "global");
        for primary in [Color32::BLACK, Color32::WHITE, rgb(0xCC8899)] {
            colors.overrides.insert(
                scope_key(dark, "global"),
                [base.bg, base.sidebar, primary, base.mark],
            );
            let p = colors.resolve(dark, "compress");
            assert_eq!(
                (p.field, p.mark, p.text, p.ok, p.warn, p.err),
                (base.field, base.mark, base.text, base.ok, base.warn, base.err)
            );
            let (a, b) = (lum(p.primary), lum(p.primary_ink));
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
        }
        let inverse = pal(!dark).surface;
        colors.overrides.insert(
            scope_key(dark, "global"),
            [base.bg, inverse, base.primary, base.mark],
        );
        let p = colors.resolve(dark, "compress");
        assert_eq!(p.sidebar_palette().surface, inverse);
        assert_ne!(p.sidebar_palette().text, p.text);
    }
}

#[test]
fn sections_keep_control_and_panel_roles_distinct() {
    for dark in [false, true] {
        for p in [
            pal(dark),
            Colors {
                system_accent: true,
                ..Default::default()
            }
            .effective(dark, "global", Some(rgb(0x0078d4))),
        ] {
            assert_ne!(p.section(), p.bg);
            assert_ne!(p.section(), p.panel());
            assert_ne!(p.card, p.section());
            assert_ne!(p.form_surface(), p.card);
        }
    }
}

#[test]
fn theme_flip_keeps_primary_text_legible_through_midpoint() {
    let (a, b) = (pal(false), pal(true));
    for i in 0..101 {
        let at = blend(&a, &b, i as f32 / 100.);
        assert!(contrast(at.text, at.bg) > 3.8, "body at {i}");
        assert!(contrast(at.primary, at.primary_ink) > 3.8, "button at {i}");
    }
}
