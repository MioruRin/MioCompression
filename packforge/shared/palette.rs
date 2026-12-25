//! 主程序与独立自解压程序的基础色板。
use eframe::egui::Color32;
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
        bg: tone(0xffffff, 0x1d1e21),
        sidebar: tone(0xf1f2f4, 0x16171a),
        surface: tone(0xf7f8fa, 0x232428),
        card: tone(0xffffff, 0x292a2e),
        card_alt: tone(0xf2f3f5, 0x2e3035),
        field: tone(0xd7d9df, 0x45474e),
        border: tone(0xe0e2e6, 0x3c3e43),
        divider: tone(0xe7e9ed, 0x343539),
        text: tone(0x1c1e24, 0xeeeff2),
        text2: tone(0x474a51, 0xced0d5),
        text3: tone(0x636975, 0xabadb7),
        primary: tone(0x222328, 0xf1f2f4),
        primary_ink: tone(0xffffff, 0x1d1e21),
        mark: tone(0x28282b, 0xe5e5ea),
        accent: tone(0x222225, 0xefeff1),
        accent_hover: tone(0x050505, 0xffffff),
        accent_dim: tone(0xeceef1, 0x37393e),
        sel: tone(0xeff1f4, 0x34363c),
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
