use crate::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Color32([u8; 4]);
impl Color32 {
    pub const TRANSPARENT: Self = Self([0; 4]);
    pub const WHITE: Self = Self::from_gray(255);
    pub const BLACK: Self = Self::from_gray(0);
    pub const BLUE: Self = Self::from_rgb(0, 0, 255);
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }
    pub const fn from_gray(v: u8) -> Self {
        Self::from_rgb(v, v, v)
    }
    pub const fn from_black_alpha(a: u8) -> Self {
        Self([0, 0, 0, a])
    }
    pub const fn from_rgba_premultiplied(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }
    pub fn from_rgba_unmultiplied(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::from_rgb(r, g, b).gamma_multiply(a as f32 / 255.)
    }
    pub const fn r(self) -> u8 {
        self.0[0]
    }
    pub const fn g(self) -> u8 {
        self.0[1]
    }
    pub const fn b(self) -> u8 {
        self.0[2]
    }
    pub const fn a(self) -> u8 {
        self.0[3]
    }
    pub fn to_array(self) -> [u8; 4] {
        self.0
    }
    pub fn to_normalized_gamma_f32(self) -> [f32; 4] {
        self.0.map(|v| v as f32 / 255.)
    }
    pub fn to_srgba_unmultiplied(self) -> [u8; 4] {
        let mut c = self.gamma_multiply(255. / self.a().max(1) as f32).0;
        c[3] = self.a();
        c
    }
    pub fn gamma_multiply(self, k: f32) -> Self {
        Self(self.0.map(|v| (v as f32 * k).round() as u8))
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsva {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: f32,
}
impl Hsva {
    pub fn new(h: f32, s: f32, v: f32, a: f32) -> Self {
        Self { h, s, v, a }
    }
    pub fn from_rgb([r, g, b]: [f32; 3]) -> Self {
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let h = if d == 0. {
            0.
        } else if r == v {
            (g - b) / d
        } else if g == v {
            2. + (b - r) / d
        } else {
            4. + (r - g) / d
        };
        Self::new(
            h.rem_euclid(6.) / 6.,
            if v > 0. { d / v } else { 0. },
            v,
            1.,
        )
    }
    pub fn to_rgb(self) -> [f32; 3] {
        [0., 4., 2.].map(|n| {
            let k = (n + self.h * 6.).rem_euclid(6.);
            self.v * (1. - self.s * (2. - (k - 3.).abs()).clamp(0., 1.))
        })
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color32,
}
impl Stroke {
    pub const NONE: Self = Self::new(0., Color32::TRANSPARENT);
    pub const fn new(width: f32, color: Color32) -> Self {
        Self { width, color }
    }
}
impl From<(f32, Color32)> for Stroke {
    fn from((w, c): (f32, Color32)) -> Self {
        Self::new(w, c)
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub enum StrokeKind {
    #[default]
    Inside,
    Middle,
    Outside,
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct CornerRadius {
    pub nw: u8,
    pub ne: u8,
    pub sw: u8,
    pub se: u8,
}
impl CornerRadius {
    pub const ZERO: Self = Self::same(0);
    pub const fn same(n: u8) -> Self {
        Self {
            nw: n,
            ne: n,
            sw: n,
            se: n,
        }
    }
}
impl From<u8> for CornerRadius {
    fn from(r: u8) -> Self {
        Self::same(r)
    }
}
impl From<f32> for CornerRadius {
    fn from(r: f32) -> Self {
        Self::same(r.round() as u8)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shadow {
    pub offset: [i8; 2],
    pub blur: u8,
    pub spread: u8,
    pub color: Color32,
}
impl Shadow {
    pub const NONE: Self = Self {
        offset: [0, 0],
        blur: 0,
        spread: 0,
        color: Color32::TRANSPARENT,
    };
}
#[derive(Clone, Copy, Default, Debug)]
pub struct WidgetStyle {
    pub expansion: f32,
    pub corner_radius: CornerRadius,
    pub bg_fill: Color32,
    pub weak_bg_fill: Color32,
    pub bg_stroke: Stroke,
    pub fg_stroke: Stroke,
}
#[derive(Clone, Default, Debug)]
pub struct Widgets {
    pub noninteractive: WidgetStyle,
    pub inactive: WidgetStyle,
    pub hovered: WidgetStyle,
    pub active: WidgetStyle,
    pub open: WidgetStyle,
}
#[derive(Clone, Default, Debug)]
pub struct Selection {
    pub bg_fill: Color32,
    pub stroke: Stroke,
}
#[derive(Clone, Default, Debug)]
pub struct Visuals {
    pub dark_mode: bool,
    pub panel_fill: Color32,
    pub window_fill: Color32,
    pub window_stroke: Stroke,
    pub window_corner_radius: CornerRadius,
    pub menu_corner_radius: CornerRadius,
    pub window_shadow: Shadow,
    pub popup_shadow: Shadow,
    pub selection: Selection,
    pub widgets: Widgets,
    pub extreme_bg_color: Color32,
    pub faint_bg_color: Color32,
    pub hyperlink_color: Color32,
    pub override_text_color: Option<Color32>,
    pub button_frame: bool,
}
impl Visuals {
    pub fn dark() -> Self {
        Self::base(true)
    }
    pub fn light() -> Self {
        Self::base(false)
    }
    fn base(dark: bool) -> Self {
        let mut v = Self {
            dark_mode: dark,
            panel_fill: Color32::from_gray(if dark { 30 } else { 245 }),
            window_fill: Color32::from_gray(if dark { 40 } else { 255 }),
            ..Self::default()
        };
        v.widgets.noninteractive.fg_stroke =
            Stroke::new(1., Color32::from_gray(if dark { 238 } else { 30 }));
        v.selection = Selection {
            bg_fill: Color32::from_rgba_unmultiplied(25, 122, 250, 90),
            stroke: Stroke::new(1., Color32::BLUE),
        };
        v
    }
    pub fn text_color(&self) -> Color32 {
        self.override_text_color
            .unwrap_or(self.widgets.noninteractive.fg_stroke.color)
    }
}
#[derive(Clone, Debug, Default)]
pub struct ScrollStyle {
    pub floating: bool,
    pub bar_width: f32,
    pub floating_width: f32,
    pub bar_outer_margin: f32,
    pub floating_allocated_width: f32,
    pub dormant_background_opacity: f32,
    pub active_background_opacity: f32,
    pub interact_background_opacity: f32,
    pub foreground_color: bool,
    pub dormant_handle_opacity: f32,
    pub active_handle_opacity: f32,
    pub interact_handle_opacity: f32,
}
#[derive(Clone, Debug)]
pub struct Spacing {
    pub item_spacing: Vec2,
    pub interact_size: Vec2,
    pub button_padding: Vec2,
    pub indent: f32,
    pub slider_width: f32,
    pub menu_margin: Margin,
    pub scroll: ScrollStyle,
}
impl Default for Spacing {
    fn default() -> Self {
        Self {
            item_spacing: vec2(8., 3.),
            interact_size: vec2(40., 18.),
            button_padding: vec2(4., 2.),
            indent: 18.,
            slider_width: 100.,
            menu_margin: Margin::same(6),
            scroll: ScrollStyle {
                bar_width: 6.,
                floating_width: 3.,
                floating_allocated_width: 10.,
                dormant_handle_opacity: 0.25,
                active_handle_opacity: 0.6,
                interact_handle_opacity: 0.8,
                ..Default::default()
            },
        }
    }
}
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextStyle {
    Heading,
    Body,
    Button,
    Small,
    Monospace,
}
#[derive(Clone, Debug)]
pub struct Style {
    pub visuals: Visuals,
    pub spacing: Spacing,
    pub animation_time: f32,
    pub text_styles: BTreeMap<TextStyle, FontId>,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            visuals: Visuals::light(),
            spacing: Spacing::default(),
            animation_time: 0.15,
            text_styles: [
                (TextStyle::Body, FontId::proportional(13.)),
                (TextStyle::Heading, FontId::proportional(20.)),
                (TextStyle::Small, FontId::proportional(11.)),
                (TextStyle::Button, FontId::proportional(13.)),
                (
                    TextStyle::Monospace,
                    FontId::new(13., FontFamily::Monospace),
                ),
            ]
            .into(),
        }
    }
}
