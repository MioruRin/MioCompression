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
    Color32::from_rgba_unmultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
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
            bg: Color32::from_rgb(0xFA, 0xFA, 0xF8),
            sidebar: Color32::from_rgb(0xEF, 0xEE, 0xEA),
            surface: Color32::from_rgb(0xEF, 0xEE, 0xEA),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFD),
            card_alt: Color32::from_rgb(0xE5, 0xE5, 0xDD),
            field: Color32::from_rgb(0xC9, 0xCB, 0xC1),
            border: Color32::from_rgb(0xC9, 0xCB, 0xC1),
            divider: Color32::from_rgb(0xDE, 0xDE, 0xD5),
            text: Color32::from_rgb(0x26, 0x28, 0x22),
            text2: Color32::from_rgb(0x51, 0x54, 0x4B),
            text3: Color32::from_rgb(0x68, 0x6C, 0x62),
            primary: Color32::from_rgb(0x28, 0x2C, 0x29),
            mark: Color32::from_rgb(0x94, 0x50, 0x28),
            accent: Color32::from_rgb(0x94, 0x50, 0x28),
            accent_hover: Color32::from_rgb(0x68, 0x52, 0x3B),
            accent_dim: Color32::from_rgb(0xF4, 0xE7, 0xDD),
            sel: Color32::from_rgb(0xF3, 0xE7, 0xDA),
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
