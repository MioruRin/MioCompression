//! Design system: colour palette, fonts, style injection.
//!
//! Shared corner radius in logical points for standard and custom widgets.

/// 唯一圆角：按钮、输入框、下拉、菜单项、标签、卡片、弹窗、开关全部共用。
/// 取 0 即统一直角（与方形滑块、定位线、点阵拖放区的硬朗风格一致）。
pub use crate::widgets::controls::RADIUS;
// Shared logical points. See docs/DESIGN.md.
pub const CONTROL_H: f32 = 32.;
pub const FIELD_GAP: egui::Vec2 = egui::vec2(12., 10.);
pub const FIELD_PAD: egui::Margin = egui::Margin::symmetric(10, 7);
/// 4 点间距阶梯：控件内 4、同组 8、组内段 12、组间 16、大段 24。
pub const GAP_1: f32 = 4.;
pub const GAP_2: f32 = 8.;
pub const GAP_3: f32 = 12.;
pub const GAP_4: f32 = 16.;
pub const GAP_6: f32 = 24.;
pub const GROUP_GAP: f32 = GAP_4;
/// 主窗口与归档管理的统一左右内边距。
pub const PAGE_INSET: f32 = 18.;

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

// ───────── colour palette ─────────

#[derive(Clone, Copy, PartialEq)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub primary: Color32,
    pub primary_ink: Color32,
    pub field: Color32,
    pub mark: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_dim: Color32,
    /// 选中底：比 accent_dim 更中性，用于分段/网格的选中格
    pub sel: Color32,
    pub on_accent: Color32,
    pub hover: Color32,
    pub hover_strong: Color32,
    pub shadow: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
}

pub fn alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
}

pub fn blend(a: &Pal, b: &Pal, t: f32) -> Pal {
    let m = |x, y| mix(x, y, t);
    Pal {
        dark: if t < 0.5 { a.dark } else { b.dark },
        bg: m(a.bg, b.bg),
        sidebar: m(a.sidebar, b.sidebar),
        surface: m(a.surface, b.surface),
        card: m(a.card, b.card),
        card_alt: m(a.card_alt, b.card_alt),
        border: m(a.border, b.border),
        divider: m(a.divider, b.divider),
        text: m(a.text, b.text),
        text2: m(a.text2, b.text2),
        text3: m(a.text3, b.text3),
        primary: m(a.primary, b.primary),
        primary_ink: m(a.primary_ink, b.primary_ink),
        field: m(a.field, b.field),
        mark: m(a.mark, b.mark),
        accent: m(a.accent, b.accent),
        accent_hover: m(a.accent_hover, b.accent_hover),
        accent_dim: m(a.accent_dim, b.accent_dim),
        sel: m(a.sel, b.sel),
        on_accent: m(a.on_accent, b.on_accent),
        hover: m(a.hover, b.hover),
        hover_strong: m(a.hover_strong, b.hover_strong),
        shadow: m(a.shadow, b.shadow),
        ok: m(a.ok, b.ok),
        warn: m(a.warn, b.warn),
        err: m(a.err, b.err),
    }
}

pub fn pal(dark: bool) -> Pal {
    if dark {
        Pal {
            dark,
            bg: Color32::from_rgb(0x1A, 0x1B, 0x19),
            sidebar: Color32::from_rgb(0x23, 0x24, 0x22),
            surface: Color32::from_rgb(0x23, 0x24, 0x22),
            card: Color32::from_rgb(0x2A, 0x2B, 0x28),
            card_alt: Color32::from_rgb(0x32, 0x33, 0x2E),
            field: Color32::from_rgb(0x50, 0x51, 0x49),
            border: Color32::from_rgb(0x50, 0x51, 0x49),
            divider: Color32::from_rgb(0x36, 0x37, 0x33),
            text: Color32::from_rgb(0xF1, 0xF0, 0xE9),
            text2: Color32::from_rgb(0xD0, 0xD0, 0xC7),
            text3: Color32::from_rgb(0xA6, 0xA8, 0x9E),
            primary: Color32::from_rgb(0xE4, 0xB9, 0x93),
            mark: Color32::from_rgb(0xE4, 0xB9, 0x93),
            accent: Color32::from_rgb(0xE4, 0xB9, 0x93),
            accent_hover: Color32::from_rgb(0xF0, 0xD1, 0xAF),
            accent_dim: Color32::from_rgb(0x45, 0x3A, 0x30),
            sel: Color32::from_rgb(0x3D, 0x35, 0x2D),
            primary_ink: Color32::from_rgb(0x19, 0x1A, 0x18),
            on_accent: Color32::from_rgb(0x19, 0x1A, 0x18),
            hover: Color32::from_white_alpha(10),
            hover_strong: Color32::from_rgb(0x3B, 0x3C, 0x36),
            shadow: Color32::from_black_alpha(100),
            ok: Color32::from_rgb(0xB7, 0xC8, 0x95),
            warn: Color32::from_rgb(0xFF, 0xC1, 0x56),
            err: Color32::from_rgb(0xF1, 0x77, 0x80),
        }
    } else {
        Pal {
            dark,
            bg: Color32::from_rgb(0xF9, 0xF8, 0xF5),
            sidebar: Color32::from_rgb(0xEC, 0xEA, 0xE4),
            surface: Color32::from_rgb(0xEC, 0xEA, 0xE4),
            card: Color32::from_rgb(0xFF, 0xFE, 0xFA),
            card_alt: Color32::from_rgb(0xE5, 0xE5, 0xDD),
            field: Color32::from_rgb(0xC9, 0xCB, 0xC1),
            border: Color32::from_rgb(0xC9, 0xCB, 0xC1),
            divider: Color32::from_rgb(0xDE, 0xDE, 0xD5),
            text: Color32::from_rgb(0x26, 0x28, 0x22),
            text2: Color32::from_rgb(0x51, 0x54, 0x4B),
            text3: Color32::from_rgb(0x68, 0x6C, 0x62),
            primary: Color32::from_rgb(0x28, 0x2B, 0x22),
            mark: Color32::from_rgb(0x28, 0x2B, 0x22),
            accent: Color32::from_rgb(0x28, 0x2B, 0x22),
            accent_hover: Color32::from_rgb(0x68, 0x52, 0x3B),
            accent_dim: Color32::from_rgb(0xE0, 0xE3, 0xD7),
            sel: Color32::from_rgb(0xE5, 0xE7, 0xDC),
            primary_ink: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            hover: Color32::from_black_alpha(7),
            hover_strong: Color32::from_rgb(0xDF, 0xDF, 0xD6),
            shadow: Color32::from_black_alpha(30),
            ok: Color32::from_rgb(0x53, 0x68, 0x3E),
            warn: Color32::from_rgb(0x92, 0x5C, 0x00),
            err: Color32::from_rgb(0xCA, 0x39, 0x45),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Preset {
    #[default]
    Warm,
    Pink,
    Mint,
}
impl Preset {
    pub fn parse(s: &str) -> Self {
        match s {
            "pink" => Self::Pink,
            "mint" => Self::Mint,
            _ => Self::Warm,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Warm => "warm",
            Self::Pink => "pink",
            Self::Mint => "mint",
        }
    }
}

pub const SCOPES: [(&str, &str); 8] = [
    ("global", "全局默认"),
    ("compress", "压缩"),
    ("extract", "解压"),
    ("archive", "归档管理"),
    ("tasks", "任务中心"),
    ("quick", "快捷模式"),
    ("vault", "密码库"),
    ("settings", "设置"),
];

#[derive(Clone, PartialEq, Default)]
pub struct Colors {
    pub preset: Preset,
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
        let mut p = palette(dark, self.preset);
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
            mix(self.card, Color32::WHITE, 0.72)
        }
    }
    /// Keep form fields visible against a group of settings without adding borders.
    pub fn section_controls(&self) -> Self {
        let mut local = *self;
        local.card = mix(
            self.section(),
            self.text,
            if lum(self.card) < 0.18 { 0.075 } else { 0.045 },
        );
        local
    }
    pub fn panel(&self) -> Color32 {
        self.surface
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
        self.accent_dim = mix(self.bg, self.accent, 0.16);
        self.field = mix(self.card, readable(self.mark, self.card, 3.), 0.63);
    }
}
pub fn palette(dark: bool, preset: Preset) -> Pal {
    let mut p = pal(dark);
    if preset == Preset::Warm {
        p.field = mix(p.border, p.accent, 0.22);
        return p;
    }
    let color = |day, night| rgb(if dark { night } else { day });
    let pink = preset == Preset::Pink;
    let tint = |rose, mint, night| color(if pink { rose } else { mint }, night);
    p.bg = tint(0xFFF8FA, 0xF5FCF9, 0x1B1C1D);
    p.surface = tint(0xF8EDF1, 0xE8F5EF, 0x222425);
    p.sidebar = p.surface;
    p.card = tint(0xFFFCFD, 0xFBFFFD, 0x2B2D2E);
    p.card_alt = tint(0xEADBE1, 0xD7E8E1, 0x373A3B);
    p.border = tint(0xB09FA7, 0x95ADA4, 0x656A69);
    p.sel = tint(0xF8E2EB, 0xD7EFE6, 0x2B2E2F);
    p.hover_strong = tint(0xDECED6, 0xC9DBD4, 0x383B3B);
    p.text = tint(0x31282D, 0x272C2A, 0xEDEFEA);
    p.mark = if pink {
        color(0xA75772, 0xEFA9C0)
    } else {
        color(0x398C79, 0x89D8C2)
    };
    p.primary = if pink {
        color(0xF5C6D6, 0xE8ABBF)
    } else {
        color(0xB3E7D9, 0x95D5C3)
    };
    p.accents();
    p.primary_ink = if pink { rgb(0x51293B) } else { rgb(0x173F36) };
    p.field = if pink {
        color(0xC29AA9, 0x996F7F)
    } else {
        color(0x87B5A9, 0x59877D)
    };
    p
}

#[test]
fn pink_light_controls_stand_out_on_settings_panel() {
    let p = palette(false, Preset::Pink);
    let panel = mix(p.bg, p.surface, 0.58);
    let brightness = |c: Color32| {
        0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b())
    };
    // 以灰度差约束层次，避免仅靠粉色饱和度区分交互状态。
    assert!(brightness(panel) - brightness(p.card_alt) >= 16.);
    assert!(brightness(p.card_alt) - brightness(p.hover_strong) >= 10.);
    assert!(brightness(p.card) - brightness(p.sel) >= 16.);
    assert!(brightness(p.sel) - brightness(p.hover_strong) >= 6.);
    assert!(brightness(p.card) - brightness(p.border) >= 80.);
}

/// 空态拖放区的虚线：从「边框灰」往主题色偏一点，跟着主题走。
pub fn dash(p: &Pal) -> Color32 {
    mix(p.border, p.accent, 0.12)
}

impl Pal {
    pub fn close_hover(&self) -> Color32 {
        Color32::from_rgb(0xE8, 0x3B, 0x2A)
    }
    pub fn on_status(&self) -> Color32 {
        Color32::WHITE
    }
    pub fn toast_icon(&self, err: bool) -> Color32 {
        alpha(self.on_status(), if err { 40 } else { 34 })
    }
    pub fn modal_scrim(&self) -> Color32 {
        Color32::from_black_alpha(if self.dark { 140 } else { 92 })
    }
    pub fn drop_scrim(&self, t: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(15, 17, 23, (176.0 * t) as u8)
    }
    pub fn progress_highlight(&self) -> Color32 {
        Color32::from_white_alpha(34)
    }
    pub fn accent_pressed(&self) -> Color32 {
        mix(self.primary, self.primary_ink, 0.1)
    }
    pub fn danger_fill(&self, press: bool, hover: f32) -> Color32 {
        if press {
            mix(self.err, Color32::BLACK, 0.14)
        } else {
            mix(self.err, Color32::WHITE, hover * 0.14)
        }
    }
}

#[test]
fn status_colors_ignore_palette_choice() {
    for dark in [false, true] {
        let a = palette(dark, Preset::Warm);
        for preset in [Preset::Mint, Preset::Pink] {
            let b = palette(dark, preset);
            assert_eq!(
                (a.ok, a.warn, a.err, a.close_hover(), a.on_status()),
                (b.ok, b.warn, b.err, b.close_hover(), b.on_status())
            );
        }
    }
}

// ───────── fonts ─────────

const MISANS: &[u8] = include_bytes!("../res/MiSans-Medium.ttf");
const MISANS_SB: &[u8] = include_bytes!("../res/MiSans-Demibold.ttf");
/// Lucide 子集：只保留界面实际用到的 39 个字形（13.8 KB）。
/// 图标不再是「一笔一笔画出来的几何」，而是字体字形——同一 weight 下外接盒、
/// 笔画密度、光学尺寸都是设计师统一调过的，不会再出现一个实心一个细线。
const ICONS: &[u8] = include_bytes!("../res/icons.ttf");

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
    FontId::new(size, font_bold())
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

    // 图标字体：Lucide 的 ascent 1000 / descent 0，字形正好压在基线上，
    // 按 ascent/descent 居中后本来就落在文字的视觉中线上（和 Remix 时代下移 0.06em 的结果一致），
    // 所以这里不再额外偏移，换 Remix 那种有 descent 的字体才需要正的 y_offset_factor。
    fonts.font_data.insert(
        "icons".to_string(),
        std::sync::Arc::new(FontData::from_static(ICONS).tweak(egui::FontTweak {
            scale: 1.0,
            y_offset_factor: 0.0,
            y_offset: 0.0,
            baseline_offset_factor: 0.0,
        })),
    );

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
        FontFamily::Name("ui-semibold".into()),
        vec!["misans-sb".to_string(), "misans".to_string()],
    );

    // 图标族独立注册：不参与 Proportional 回退，避免普通文字误命中图标码位
    fonts
        .families
        .insert(FontFamily::Name("ic".into()), vec!["icons".to_string()]);

    ctx.set_fonts(fonts);
}

/// 图标字号：字形是正方形占满 em，所以 size 就是图标的视觉边长。
pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ic".into()))
}

// ───────── style ─────────

pub fn apply_style(ctx: &Context, p: &Pal) {
    let mut style = (*ctx.style()).clone();
    style.animation_time = if crate::widgets::noanim() { 0.0 } else { 0.16 };

    style.text_styles = [
        (TextStyle::Heading, semibold(21.0)),
        (TextStyle::Body, ui(14.0)),
        (TextStyle::Button, ui(14.0)),
        (TextStyle::Small, ui(12.0)),
        (TextStyle::Monospace, mono(12.5)),
    ]
    .into();

    style.spacing.item_spacing = FIELD_GAP;
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = CONTROL_H;
    style.spacing.slider_width = 160.0;
    style.spacing.menu_margin = egui::Margin::same(4);
    style.spacing.indent = 16.0;
    // Animate the thumb inside a reserved gutter, keeping content width stable.
    let scroll = &mut style.spacing.scroll;
    scroll.floating = true;
    scroll.bar_width = 6.0;
    scroll.floating_width = 3.0;
    scroll.bar_outer_margin = 2.0;
    scroll.floating_allocated_width = scroll.bar_width + scroll.bar_outer_margin + 6.0;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.08;
    scroll.foreground_color = true;
    scroll.dormant_handle_opacity = 0.26;
    scroll.active_handle_opacity = 0.42;
    scroll.interact_handle_opacity = 0.70;

    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.window_corner_radius = egui::CornerRadius::same(RADIUS);
    v.menu_corner_radius = egui::CornerRadius::same(RADIUS);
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
            preset: Preset::Mint,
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
        for preset in [Preset::Warm, Preset::Pink, Preset::Mint] {
            let p = palette(dark, preset);
            let local = p.section_controls();
            assert_ne!(p.section(), p.bg);
            assert_ne!(p.section(), p.panel());
            assert_ne!(local.card, p.section());
            assert_eq!(local.warn, p.warn);
            assert_eq!(local.primary, p.primary);
        }
    }
}
