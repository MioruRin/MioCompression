//! Design system: colour palette, fonts, style injection.
//!
//! Direction: clean, spacious, airy. Neutral greys with a single accent
//! (electric blue) for emphasis. No pink. Generous padding, soft shadows.

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

// ───────── colour palette ─────────

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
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
        surface: m(a.surface, b.surface),
        card: m(a.card, b.card),
        card_alt: m(a.card_alt, b.card_alt),
        border: m(a.border, b.border),
        divider: m(a.divider, b.divider),
        text: m(a.text, b.text),
        text2: m(a.text2, b.text2),
        text3: m(a.text3, b.text3),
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
            bg: Color32::from_rgb(0x0F, 0x11, 0x17),
            surface: Color32::from_rgb(0x16, 0x19, 0x22),
            card: Color32::from_rgb(0x1C, 0x1F, 0x2B),
            card_alt: Color32::from_rgb(0x25, 0x28, 0x36),
            border: Color32::from_rgb(0x2E, 0x32, 0x42),
            divider: Color32::from_rgb(0x25, 0x28, 0x34),
            text: Color32::from_rgb(0xF1, 0xF4, 0xF8),
            text2: Color32::from_rgb(0xB8, 0xBC, 0xC8),
            text3: Color32::from_rgb(0x7D, 0x82, 0x96),
            accent: Color32::from_rgb(0x3B, 0x8D, 0xFF),
            accent_hover: Color32::from_rgb(0x63, 0xA9, 0xFF),
            accent_dim: Color32::from_rgb(0x1A, 0x3A, 0x6E),
            sel: Color32::from_rgb(0x2A, 0x3C, 0x5E),
            on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            hover: Color32::from_white_alpha(10),
            hover_strong: Color32::from_rgb(0x2A, 0x2D, 0x3A),
            shadow: Color32::from_black_alpha(100),
            ok: Color32::from_rgb(0x34, 0xD7, 0x7C),
            warn: Color32::from_rgb(0xFF, 0xC1, 0x56),
            err: Color32::from_rgb(0xFF, 0x5C, 0x5C),
        }
    } else {
        Pal {
            dark,
            bg: Color32::from_rgb(0xF4, 0xF6, 0xFA),
            surface: Color32::from_rgb(0xF8, 0xF9, 0xFC),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            card_alt: Color32::from_rgb(0xF0, 0xF2, 0xF7),
            border: Color32::from_rgb(0xE2, 0xE5, 0xEE),
            divider: Color32::from_rgb(0xEA, 0xEC, 0xEF),
            text: Color32::from_rgb(0x12, 0x14, 0x1E),
            text2: Color32::from_rgb(0x3D, 0x41, 0x52),
            text3: Color32::from_rgb(0x75, 0x7A, 0x8E),
            accent: Color32::from_rgb(0x15, 0x6D, 0xF5),
            accent_hover: Color32::from_rgb(0x0F, 0x5B, 0xD4),
            accent_dim: Color32::from_rgb(0xE3, 0xF0, 0xFF),
            sel: Color32::from_rgb(0xE3, 0xF0, 0xFF),
            on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            hover: Color32::from_black_alpha(7),
            hover_strong: Color32::from_rgb(0xEB, 0xED, 0xF3),
            shadow: Color32::from_black_alpha(30),
            ok: Color32::from_rgb(0x0F, 0x9F, 0x3D),
            warn: Color32::from_rgb(0x92, 0x5C, 0x00),
            err: Color32::from_rgb(0xB8, 0x1E, 0x1E),
        }
    }
}

// ───────── 主题色：一个种子派生整套蓝 ─────────

/// 主题色种子：`[r, g, b]`。深浅两套都从它派生；`None` = 内置蓝。
pub type Rgb = [u8; 3];

/// 深色主题色的目标明度（HSL 的 L）。内置蓝正好落在这两档上，
/// 所以默认值代入后与写死的那两组字面量只差几个色阶。
const L_LIGHT: f32 = 0.52;
const L_DARK: f32 = 0.62;

/// 亮底上的深色字（`on_accent` 用）。不能用 `Pal.text`：深色主题的 text 是白的。
const INK: Color32 = Color32::from_rgb(0x12, 0x14, 0x1E);

/// `#RGB` / `#RRGGBB` / `RGB` / `RRGGBB` 都收；其它一律当无效。
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let t = s.trim().trim_start_matches('#');
    if !t.is_ascii() {
        return None;
    }
    let n = |i: usize| u8::from_str_radix(&t[i..i + 1], 16).ok();
    match t.len() {
        3 => Some([n(0)? * 17, n(1)? * 17, n(2)? * 17]),
        6 => {
            let b = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
            Some([b(0)?, b(2)?, b(4)?])
        }
        _ => None,
    }
}

pub fn hex(c: Rgb) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// RGB → HSL（h 为 0..360，s/l 为 0..1）
fn rgb_to_hsl(c: Rgb) -> (f32, f32, f32) {
    let f = |v: u8| v as f32 / 255.0;
    let (r, g, b) = (f(c[0]), f(c[1]), f(c[2]));
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    ((h + 360.0) % 360.0, s.clamp(0.0, 1.0), l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Rgb {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let q = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(r), q(g), q(b)]
}

/// RGB → HSV（色盘用：h 0..360，s/v 0..1）
pub fn to_hsv(c: Rgb) -> (f32, f32, f32) {
    let f = |v: u8| v as f32 / 255.0;
    let (r, g, b) = (f(c[0]), f(c[1]), f(c[2]));
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    if d < 1e-6 {
        return (0.0, 0.0, mx);
    }
    let h = if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    ((h + 360.0) % 360.0, d / mx, mx)
}

pub fn from_hsv(h: f32, s: f32, v: f32) -> Rgb {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let q = |t: f32| ((t + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(r), q(g), q(b)]
}

/// 把种子压进当前主题的明度区间：色相、饱和度原样保留，只动亮度。
/// 浅色主题压到 0.52 以下、深色主题提到 0.62 以上——内置蓝那一对就是这么来的。
fn normalize(seed: Rgb, dark: bool) -> Rgb {
    let (h, s, l) = rgb_to_hsl(seed);
    let nl = if dark { l.max(L_DARK) } else { l.min(L_LIGHT) };
    hsl_to_rgb(h, s, nl)
}

fn lum(c: Rgb) -> f32 {
    let f = |v: u8| {
        let x = v as f32 / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// 由一个种子算出整套蓝。`base` 只用它的 `bg / card / card_alt` 当混合基准。
fn derive(seed: Rgb, dark: bool, base: &Pal) -> (Color32, Color32, Color32, Color32, Color32) {
    let a = normalize(seed, dark);
    let ac = Color32::from_rgb(a[0], a[1], a[2]);
    let hover = if dark {
        mix(ac, Color32::WHITE, 0.20)
    } else {
        mix(ac, Color32::BLACK, 0.12)
    };
    // 浅底往白卡上靠、深底往背景上靠：两种底色下的「淡蓝」不是同一个混法
    let dim = if dark {
        mix(base.bg, ac, 0.33)
    } else {
        mix(base.card, ac, 0.12)
    };
    // 选中格比淡淡的填充再中性一档，深色下才不会艳成一块色斑
    let sel = if dark { mix(base.card_alt, ac, 0.18) } else { dim };
    let on = if lum(a) > 0.5 { INK } else { Color32::WHITE };
    (ac, hover, dim, sel, on)
}

/// 当前色板：`seed` 为 `None` 时与原来那两套写死的值逐字节相同。
pub fn pal_seed(dark: bool, seed: Option<Rgb>) -> Pal {
    let mut p = pal(dark);
    if let Some(s) = seed {
        let (a, hv, dim, sel, on) = derive(s, dark, &p);
        p.accent = a;
        p.accent_hover = hv;
        p.accent_dim = dim;
        p.sel = sel;
        p.on_accent = on;
    }
    p
}

/// 空态拖放区的虚线：从「边框灰」往主题色偏一点，跟着主题走。
pub fn dash(p: &Pal) -> Color32 {
    mix(p.border, p.accent, 0.12)
}

// ───────── file-type semantic colours ─────────

pub mod kind {
    use super::Color32;
    /// 「正在解压」的进度条走这个偏红的橙色，和压缩时的强调蓝区分开
    pub const VIDEO: Color32 = Color32::from_rgb(0xE8, 0x3B, 0x2A);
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
    fonts.families.insert(
        FontFamily::Name("ic".into()),
        vec!["icons".to_string()],
    );

    ctx.set_fonts(fonts);
}

/// 图标字号：字形是正方形占满 em，所以 size 就是图标的视觉边长。
pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ic".into()))
}

// ───────── style ─────────

pub fn apply_style(ctx: &Context, p: &Pal) {
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Heading, semibold(26.0)),
        (TextStyle::Body, ui(14.0)),
        (TextStyle::Button, ui(13.0)),
        (TextStyle::Small, ui(11.5)),
        (TextStyle::Monospace, mono(12.5)),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(12.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.slider_width = 160.0;
    style.spacing.indent = 16.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;

    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = egui::Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.card_alt;
    v.faint_bg_color = p.card_alt;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent_dim;
    v.selection.stroke = egui::Stroke::new(1.0, p.accent);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: p.shadow,
    };
    v.popup_shadow = v.window_shadow;

    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = egui::CornerRadius::same(10);
    }
    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text3);

    v.widgets.inactive.weak_bg_fill = p.card_alt;
    v.widgets.inactive.bg_fill = p.card_alt;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text);

    v.widgets.hovered.weak_bg_fill = p.hover_strong;
    v.widgets.hovered.bg_fill = v.widgets.hovered.weak_bg_fill;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.text);

    v.widgets.active.weak_bg_fill = p.accent_dim;
    v.widgets.active.bg_fill = p.accent_dim;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.text);

    style.visuals = v;
    ctx.set_style(style);
}
