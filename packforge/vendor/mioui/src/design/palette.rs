//! 主程序与独立自解压程序的基础色板。
use crate::Color32;
#[derive(Clone, Copy, PartialEq, Hash)]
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

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    // Color32 stores premultiplied channels. Re-applying alpha here would
    // brighten translucent strokes during the theme transition.
    Color32::from_rgba_premultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
}

/// 中性明暗色板。只有状态色携带固定的语义，强调色可独立替换。
pub fn pal(dark: bool) -> Pal {
    let tone = |day: u32, night: u32| {
        let [_, r, g, b] = (if dark { night } else { day }).to_be_bytes();
        Color32::from_rgb(r, g, b)
    };
    Pal {
        dark,
        bg: tone(0xffffff, 0x1f2024),
        sidebar: tone(0xf1f2f4, 0x141518),
        surface: tone(0xf7f8fa, 0x26272c),
        card: tone(0xffffff, 0x2e3036),
        card_alt: tone(0xf2f3f5, 0x33353c),
        field: tone(0xd7d9df, 0x45474e),
        border: tone(0xe0e2e6, 0x404249),
        divider: tone(0xe7e9ed, 0x37393f),
        text: tone(0x1c1e24, 0xeeeff2),
        text2: tone(0x474a51, 0xced0d5),
        text3: tone(0x636975, 0xabadb7),
        primary: tone(0x222328, 0xf1f2f4),
        primary_ink: tone(0xffffff, 0x1d1e21),
        mark: tone(0x28282b, 0xe5e5ea),
        accent: tone(0x222225, 0xefeff1),
        accent_hover: tone(0x050505, 0xffffff),
        accent_dim: tone(0xeceef1, 0x37393e),
        sel: tone(0xeff1f4, 0x3a3c44),
        on_accent: tone(0xffffff, 0x171719),
        hover: if dark {
            Color32::WHITE.gamma_multiply(13. / 255.)
        } else {
            Color32::from_black_alpha(10)
        },
        hover_strong: tone(0xe7e9ed, 0x414349),
        shadow: Color32::from_black_alpha(if dark { 85 } else { 19 }),
        ok: tone(0x287251, 0x88cdb0),
        warn: tone(0x87550c, 0xf1bb74),
        err: tone(0xbd3340, 0xff8a90),
    }
}

#[test]
fn hover_stays_subtle_during_theme_changes() {
    for i in 0..=20 {
        let layer = mix(pal(false).hover, pal(true).hover, i as f32 / 20.);
        for c in [layer.r(), layer.g(), layer.b()] {
            assert!(c <= layer.a() && c <= 13);
        }
    }
}
fn rgb(v: u32) -> Color32 {
    let [_, r, g, b] = v.to_be_bytes();
    Color32::from_rgb(r, g, b)
}
pub fn lum(c: Color32) -> f32 {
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
    1. - crate::remap_clamp(lum(color).sqrt(), 0.14..=0.88, 0.0..=1.0)
}

pub fn accent_strength(c: Color32) -> f32 {
    let spread = c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b());
    crate::remap_clamp(spread as f32, 8.0..=48.0, 0.0..=1.0)
}

pub fn contrast_ink(c: Color32) -> Color32 {
    if lum(c) > 0.179 {
        rgb(0x101212)
    } else {
        rgb(0xFAFAF9)
    }
}
pub fn readable(mut c: Color32, bg: Color32, target: f32) -> Color32 {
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
    pub fn accents(&mut self) {
        self.accent = readable(self.mark, self.bg, 4.5);
        self.accent_hover = mix(self.accent, self.text, 0.2);
        self.on_accent = contrast_ink(self.accent);
        self.accent_dim = mix(self.bg, self.accent, 0.09);
        self.field = mix(self.card, readable(self.mark, self.card, 3.), 0.63);
    }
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
