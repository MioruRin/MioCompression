//! Geometry in device-independent points. Screen y increases downwards.
use std::ops::*;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos2 {
    pub x: f32,
    pub y: f32,
}
pub const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}
pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}
impl Pos2 {
    pub const ZERO: Self = pos2(0., 0.);
    pub const fn new(x: f32, y: f32) -> Self {
        pos2(x, y)
    }
    pub fn to_vec2(self) -> Vec2 {
        vec2(self.x, self.y)
    }
    pub fn distance(self, b: Self) -> f32 {
        (self - b).length()
    }
}
impl Vec2 {
    pub const ZERO: Self = vec2(0., 0.);
    pub const fn new(x: f32, y: f32) -> Self {
        vec2(x, y)
    }
    pub const fn splat(a: f32) -> Self {
        vec2(a, a)
    }
    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn normalized(self) -> Self {
        self / self.length().max(f32::EPSILON)
    }
    pub fn to_pos2(self) -> Pos2 {
        pos2(self.x, self.y)
    }
}
macro_rules! pair {
    ($t:ident,$ctor:ident) => {
        impl From<[f32; 2]> for $t {
            fn from(v: [f32; 2]) -> Self {
                $ctor(v[0], v[1])
            }
        }
        impl Add<Vec2> for $t {
            type Output = Self;
            fn add(self, v: Vec2) -> Self {
                $ctor(self.x + v.x, self.y + v.y)
            }
        }
        impl Sub<Vec2> for $t {
            type Output = Self;
            fn sub(self, v: Vec2) -> Self {
                $ctor(self.x - v.x, self.y - v.y)
            }
        }
        impl AddAssign<Vec2> for $t {
            fn add_assign(&mut self, v: Vec2) {
                *self = *self + v
            }
        }
        impl SubAssign<Vec2> for $t {
            fn sub_assign(&mut self, v: Vec2) {
                *self = *self - v
            }
        }
        impl Mul<f32> for $t {
            type Output = Self;
            fn mul(self, s: f32) -> Self {
                $ctor(self.x * s, self.y * s)
            }
        }
        impl Div<f32> for $t {
            type Output = Self;
            fn div(self, s: f32) -> Self {
                $ctor(self.x / s, self.y / s)
            }
        }
        impl $t {
            pub fn round(self) -> Self {
                $ctor(self.x.round(), self.y.round())
            }
            pub fn min(self, b: Self) -> Self {
                $ctor(self.x.min(b.x), self.y.min(b.y))
            }
            pub fn max(self, b: Self) -> Self {
                $ctor(self.x.max(b.x), self.y.max(b.y))
            }
        }
    };
}
pair!(Pos2, pos2);
pair!(Vec2, vec2);
impl Sub<Pos2> for Pos2 {
    type Output = Vec2;
    fn sub(self, b: Pos2) -> Vec2 {
        vec2(self.x - b.x, self.y - b.y)
    }
}
impl Neg for Vec2 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.
    }
}
impl Mul<Vec2> for f32 {
    type Output = Vec2;
    fn mul(self, v: Vec2) -> Vec2 {
        v * self
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}
impl Default for Rect {
    fn default() -> Self {
        Self::NOTHING
    }
}
impl Rect {
    pub const NOTHING: Self = Self {
        min: pos2(f32::INFINITY, f32::INFINITY),
        max: pos2(f32::NEG_INFINITY, f32::NEG_INFINITY),
    };
    pub const fn from_min_max(min: Pos2, max: Pos2) -> Self {
        Self { min, max }
    }
    pub fn from_min_size(min: Pos2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }
    pub fn from_center_size(c: Pos2, s: Vec2) -> Self {
        Self {
            min: c - s * 0.5,
            max: c + s * 0.5,
        }
    }
    pub fn size(self) -> Vec2 {
        self.max - self.min
    }
    pub fn width(self) -> f32 {
        self.max.x - self.min.x
    }
    pub fn height(self) -> f32 {
        self.max.y - self.min.y
    }
    pub fn left(self) -> f32 {
        self.min.x
    }
    pub fn right(self) -> f32 {
        self.max.x
    }
    pub fn top(self) -> f32 {
        self.min.y
    }
    pub fn bottom(self) -> f32 {
        self.max.y
    }
    pub fn x_range(self) -> RangeInclusive<f32> {
        self.min.x..=self.max.x
    }
    pub fn y_range(self) -> RangeInclusive<f32> {
        self.min.y..=self.max.y
    }
    pub fn center(self) -> Pos2 {
        self.min + self.size() * 0.5
    }
    pub fn left_top(self) -> Pos2 {
        self.min
    }
    pub fn right_bottom(self) -> Pos2 {
        self.max
    }
    pub fn right_top(self) -> Pos2 {
        pos2(self.right(), self.top())
    }
    pub fn left_bottom(self) -> Pos2 {
        pos2(self.left(), self.bottom())
    }
    pub fn center_bottom(self) -> Pos2 {
        pos2(self.center().x, self.bottom())
    }
    pub fn center_top(self) -> Pos2 {
        pos2(self.center().x, self.top())
    }
    pub fn left_center(self) -> Pos2 {
        pos2(self.left(), self.center().y)
    }
    pub fn right_center(self) -> Pos2 {
        pos2(self.right(), self.center().y)
    }
    pub fn contains(self, p: Pos2) -> bool {
        self.x_range().contains(&p.x) && self.y_range().contains(&p.y)
    }
    pub fn is_positive(self) -> bool {
        self.width() > 0. && self.height() > 0.
    }
    pub fn translate(self, v: Vec2) -> Self {
        Self::from_min_max(self.min + v, self.max + v)
    }
    pub fn expand(self, f: f32) -> Self {
        self.expand2(Vec2::splat(f))
    }
    pub fn expand2(self, v: Vec2) -> Self {
        Self::from_min_max(self.min - v, self.max + v)
    }
    pub fn shrink(self, f: f32) -> Self {
        self.expand(-f)
    }
    pub fn shrink2(self, v: Vec2) -> Self {
        self.expand2(-v)
    }
    pub fn intersect(self, b: Self) -> Self {
        Self::from_min_max(self.min.max(b.min), self.max.min(b.max))
    }
    pub fn intersects(self, b: Self) -> bool {
        self.intersect(b).is_positive()
    }
    pub fn union(self, b: Self) -> Self {
        Self::from_min_max(self.min.min(b.min), self.max.max(b.max))
    }
    pub fn clamp(self, p: Pos2) -> Pos2 {
        p.max(self.min).min(self.max)
    }
    pub fn lerp_inside(self, p: Vec2) -> Pos2 {
        self.min + vec2(p.x * self.width(), p.y * self.height())
    }
    pub fn with_min_x(mut self, x: f32) -> Self {
        self.min.x = x;
        self
    }
    pub fn with_min_y(mut self, y: f32) -> Self {
        self.min.y = y;
        self
    }
    pub fn with_max_x(mut self, x: f32) -> Self {
        self.max.x = x;
        self
    }
    pub fn with_max_y(mut self, y: f32) -> Self {
        self.max.y = y;
        self
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Min,
    Center,
    Max,
}
impl Align {
    pub fn factor(self) -> f32 {
        match self {
            Self::Min => 0.,
            Self::Center => 0.5,
            Self::Max => 1.,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Align2(pub Align, pub Align);
impl Align2 {
    pub const CENTER_CENTER: Self = Self(Align::Center, Align::Center);
    pub const LEFT_CENTER: Self = Self(Align::Min, Align::Center);
    pub const RIGHT_CENTER: Self = Self(Align::Max, Align::Center);
    pub const LEFT_TOP: Self = Self(Align::Min, Align::Min);
    pub fn anchor_size(self, p: Pos2, s: Vec2) -> Rect {
        Rect::from_min_size(p - vec2(self.0.factor() * s.x, self.1.factor() * s.y), s)
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Margin {
    pub top: i8,
    pub bottom: i8,
    pub left: i8,
    pub right: i8,
}
impl Margin {
    pub const fn same(a: i8) -> Self {
        Self::symmetric(a, a)
    }
    pub const fn symmetric(x: i8, y: i8) -> Self {
        Self {
            left: x,
            right: x,
            top: y,
            bottom: y,
        }
    }
    pub fn left_top(self) -> Vec2 {
        vec2(self.left as _, self.top as _)
    }
    pub fn right_bottom(self) -> Vec2 {
        vec2(self.right as _, self.bottom as _)
    }
    pub fn sum(self) -> Vec2 {
        self.left_top() + self.right_bottom()
    }
}
impl From<i8> for Margin {
    fn from(i: i8) -> Self {
        Self::same(i)
    }
}
impl Sub<Margin> for Rect {
    type Output = Rect;
    fn sub(self, m: Margin) -> Rect {
        Rect::from_min_max(self.min + m.left_top(), self.max - m.right_bottom())
    }
}
impl Add<Margin> for Rect {
    type Output = Rect;
    fn add(self, m: Margin) -> Rect {
        Rect::from_min_max(self.min - m.left_top(), self.max + m.right_bottom())
    }
}
pub fn lerp(range: RangeInclusive<f32>, t: f32) -> f32 {
    range.start() + (range.end() - range.start()) * t
}
pub fn remap_clamp(x: f32, range: RangeInclusive<f32>, target: RangeInclusive<f32>) -> f32 {
    let diff = range.end() - range.start();
    lerp(
        target,
        if diff.abs() < f32::EPSILON {
            0.
        } else {
            ((x - range.start()) / diff).clamp(0., 1.)
        },
    )
}
pub mod math {
    use super::*;
    #[derive(Clone, Copy)]
    pub struct Rot2(f32, f32);
    impl Rot2 {
        pub fn from_angle(a: f32) -> Self {
            Self(a.cos(), a.sin())
        }
    }
    impl Mul<Vec2> for Rot2 {
        type Output = Vec2;
        fn mul(self, v: Vec2) -> Vec2 {
            vec2(self.0 * v.x - self.1 * v.y, self.1 * v.x + self.0 * v.y)
        }
    }
    pub trait GuiRounding {
        fn round_to_pixels(self, dpi: f32) -> Self;
    }
    impl GuiRounding for f32 {
        fn round_to_pixels(self, dpi: f32) -> Self {
            (self * dpi).round() / dpi
        }
    }
    impl GuiRounding for Rect {
        fn round_to_pixels(self, dpi: f32) -> Self {
            Self::from_min_max(
                (self.min * dpi).round() / dpi,
                (self.max * dpi).round() / dpi,
            )
        }
    }
    pub trait Numeric: Copy + PartialOrd + std::fmt::Display {
        fn to_f64(self) -> f64;
        fn from_f64(n: f64) -> Self;
    }
    macro_rules! num {($($n:ty),*)=>{$(impl Numeric for $n{fn to_f64(self)->f64{self as f64}fn from_f64(n:f64)->Self{n as Self}})*}}
    num!(usize, u8, u16, u32, u64, i8, i16, i32, i64, f32, f64);
}

impl Rect {
    pub fn contains_rect(self, r: Self) -> bool {
        self.contains(r.min) && self.contains(r.max)
    }
}
impl Vec2 {
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
}

impl Margin {
    pub fn leftf(self) -> f32 {
        self.left as f32
    }
    pub fn topf(self) -> f32 {
        self.top as f32
    }
    pub fn bottomf(self) -> f32 {
        self.bottom as f32
    }
}
