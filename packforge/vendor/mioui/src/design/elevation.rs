//! Surface hierarchy in logical points. No window, device, or application state.
use super::{mix, surface_shade, theme, Pal};
use crate::{pos2, vec2, Color32, Frame, Rect, Shadow, Stroke, Vec2};

/// The host chooses a density. Reserve a detached footer gap ONCE on the
/// common parent of all columns, before computing scrolling and hit targets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceSpacing {
    pub edge: f32,
    pub gap: f32,
    pub footer: f32,
    pub padding: Vec2,
}
impl SurfaceSpacing {
    pub const DESKTOP: Self = Self {
        edge: 10.,
        gap: 8.,
        footer: 10.,
        padding: vec2(22., 20.),
    };
    pub const COMPACT: Self = Self {
        edge: 10.,
        gap: 8.,
        footer: 8.,
        padding: vec2(18., 16.),
    };
    /// Title/toolbar owns its own padding. Keep room for the top rim and
    /// reserve the bottom gutter even when a second action bar is present.
    pub fn below_header(self, bounds: Rect) -> Rect {
        let y = (bounds.bottom() - self.footer).max(bounds.top());
        Rect::from_min_max(
            pos2(bounds.left(), (bounds.top() + 2.).min(y)),
            pos2(bounds.right(), y),
        )
    }
    pub fn sheet(self, bounds: Rect) -> Rect {
        self.below_header(bounds)
            .shrink2(vec2(self.edge.min(bounds.width().max(0.) * 0.5), 0.))
    }
}

/// Visual depth only. Input, layer ordering, and accessibility are independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    Base,
    Panel,
    Card,
    Floating,
    Overlay,
}

impl Elevation {
    pub fn frame(self, p: &Pal, face: Color32, scale: f32) -> Frame {
        self.interactive(p, face, scale, 0., 0.)
    }

    /// Resolve lighting from the actual face, including inverted sidebars and
    /// intermediate themes. Press retracts the light and shadow in place.
    pub fn interactive(self, p: &Pal, face: Color32, scale: f32, hover: f32, press: f32) -> Frame {
        let (radius, offset, blur, day, night, rim, edge) = match self {
            Self::Base => return Frame::NONE.fill(face),
            Self::Panel => (12, 2, 8, 13., 76., 17., 0.061),
            Self::Card => (8, 1, 4, 16., 69., 23., 0.070),
            Self::Floating => (9, 3, 12, 26., 108., 24., 0.105),
            Self::Overlay => (12, 6, 18, 32., 132., 26., 0.118),
        };
        let shade = surface_shade(face);
        let lift = (1. + hover.clamp(0., 1.) * 0.18) * (1. - press.clamp(0., 1.));
        let hair = 1. / scale.max(1.);
        let depth = (day + (night - day) * shade) * lift;
        let shadow = Shadow {
            offset: [0, offset],
            blur,
            spread: 0,
            color: theme::alpha(p.shadow, depth.round() as u8),
        };
        let edge_ink = mix(Color32::BLACK, Color32::WHITE, shade);
        let border = mix(face, edge_ink, edge * (0.85 + 0.15 * lift));
        let light = theme::alpha(Color32::WHITE, (rim * shade * lift).round() as u8);
        Frame::NONE
            .fill(face)
            .corner_radius(radius)
            .shadow(shadow)
            .stroke(Stroke::new(hair, border))
            .top_light(Stroke::new(hair, light))
    }
}

/// Raised fill for persistent choices. The field/selection ink still belongs
/// to the widget so focus and multi-selection outlines remain unambiguous.
pub fn selected_face(p: &Pal, base: Color32) -> Color32 {
    let dark = surface_shade(base);
    let high = mix(base, Color32::WHITE, 0.116);
    let face = mix(mix(base, p.card, 0.94), high, dark);
    mix(face, p.accent, 0.055 * super::accent_strength(p.mark))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pos2, Shape};
    #[test]
    fn gutters_do_not_depend_on_column_count_or_zoom() {
        for density in [SurfaceSpacing::COMPACT, SurfaceSpacing::DESKTOP] {
            for size in [vec2(520., 260.), vec2(760., 380.), vec2(1480., 940.)] {
                let available = Rect::from_min_size(Pos2::ZERO, size);
                let sheet = density.sheet(available);
                assert_eq!(available.bottom() - sheet.bottom(), density.footer);
                assert_eq!(sheet.bottom(), density.below_header(available).bottom());
                assert_eq!(sheet.left(), density.edge);
                assert!(sheet.shrink2(density.padding).is_positive());
                for dpi in [1., 1.25, 1.5, 1.75, 2.] {
                    let f = Elevation::Panel.frame(
                        &super::super::pal(true),
                        Color32::from_gray(34),
                        dpi,
                    );
                    assert_eq!(f.stroke.width * dpi, 1.);
                    let extent = f.paint(sheet).visual_bounding_rect();
                    assert!(extent.bottom() < available.bottom());
                }
            }
        }
    }
    #[test]
    fn light_tracks_the_surface_not_the_os_switch() {
        let p = super::super::pal(false);
        let face = super::super::pal(true).card;
        let rest = Elevation::Card.frame(&p, face, 1.5);
        let down = Elevation::Card.interactive(&p, face, 1.5, 1., 1.);
        assert!(rest.top_light.color.a() > 0);
        assert!(rest.shadow.color.a() > Elevation::Card.frame(&p, p.card, 1.5).shadow.color.a());
        assert_eq!(down.top_light.color.a(), 0);
        assert_eq!(down.shadow.color.a(), 0);
        assert_eq!(down.total_margin(), rest.total_margin());
        assert!(matches!(
            down.paint(Rect::from_min_size(Pos2::ZERO, vec2(80., 30.))),
            Shape::Rect(_)
        ));
        for dark in [false, true] {
            let p = super::super::pal(dark);
            let mut opacity = 0;
            for layer in [
                Elevation::Base,
                Elevation::Panel,
                Elevation::Floating,
                Elevation::Overlay,
            ] {
                let next = layer.frame(&p, p.bg, 1.).shadow.color.a();
                assert!(next >= opacity);
                opacity = next;
            }
            assert!(super::super::lum(selected_face(&p, p.sidebar)) > super::super::lum(p.sidebar));
        }
    }
}
