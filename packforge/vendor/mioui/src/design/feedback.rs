//! Shared surface states. Each item fades at its own bounds. Only navigation moves a marker.
use super::{
    buttons::{action_motion, fade, press_motion},
    motion::{state, Motion},
    theme, Elevation, Pal,
};
use crate::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceRole {
    /// Always visible, with space for a preview or swatch.
    Preview,
    /// A row or tile with a transparent resting surface.
    Item,
    /// A non-selectable action or settings row.
    Action,
    /// A tab attached to its content.
    Tab,
    /// A mode toggle in a toolbar.
    Mode,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Feedback {
    pub hover: f32,
    pub selection: f32,
    pub press: f32,
    pub focused: bool,
}
impl Feedback {
    pub fn for_response(hit: &Response, selected: bool) -> Self {
        let hover = action_motion(hit);
        let mut state = Self::at(&hit.ctx, hit.id, hover, selected);
        state.press = press_motion(hit);
        state.focused = hit.has_focus() && hit.enabled();
        state
    }
    pub fn for_region(ctx: &Context, id: Id, hover: bool, selected: bool) -> Self {
        Self::at(
            ctx,
            id,
            state(ctx, id.with("hover"), hover, Motion::Hover),
            selected,
        )
    }
    fn at(ctx: &Context, id: Id, hover: f32, selected: bool) -> Self {
        let selection = state(ctx, id.with("selected"), selected, Motion::Menu);
        Self {
            hover,
            selection,
            ..Default::default()
        }
    }
    pub fn paint(self, paint: &Painter, p: &Pal, r: Rect, role: SurfaceRole) {
        if !r.is_positive() {
            return;
        }
        let h = self.hover;
        let t = self.selection;
        match role {
            SurfaceRole::Preview | SurfaceRole::Item => {
                let preview = role == SurfaceRole::Preview;
                let radius = if preview {
                    theme::PANEL_RADIUS
                } else {
                    theme::RADIUS
                };
                let shade = super::surface_shade(p.panel());
                let tone = theme::mix(p.panel(), p.text, 0.028 * h + (0.016 + 0.05 * shade) * t);
                if !preview {
                    hover_surface(paint, p, r, h * (1. - t));
                }
                if preview || t > 0. {
                    let frame = Elevation::Card
                        .interactive(p, tone, paint.pixels_per_point(), h, self.press)
                        .corner_radius(radius);
                    let mut brush = paint.clone();
                    if !preview {
                        brush.opacity *= t;
                    }
                    brush.add(frame.paint(r));
                }
                if t > 0. {
                    paint.rect_stroke(
                        r,
                        radius,
                        Stroke::new(1.4, fade(p.mark, t * 0.84)),
                        StrokeKind::Inside,
                    );
                }
            }
            SurfaceRole::Action => hover_surface(paint, p, r, h),
            SurfaceRole::Tab => {
                let fill = theme::mix(p.sidebar, p.text, h * 0.045);
                paint.rect_filled(r, 8, fill);
                if t > 0. {
                    let mut brush = paint.clone();
                    brush.opacity *= t;
                    brush.add(
                        Elevation::Card
                            .interactive(p, p.bg, paint.pixels_per_point(), h, self.press)
                            .paint(r),
                    );
                }
            }
            SurfaceRole::Mode => {
                hover_surface(paint, p, r, h * (1. - t));
                if t > 0. {
                    let mut brush = paint.clone();
                    brush.opacity *= t;
                    brush.add(
                        Elevation::Card
                            .interactive(
                                p,
                                super::selected_face(p, p.sidebar),
                                paint.pixels_per_point(),
                                h,
                                self.press,
                            )
                            .corner_radius(theme::RADIUS)
                            .paint(r),
                    );
                }
            }
        }
        if self.focused {
            focus(paint, p, r)
        }
    }
}
pub fn hover_surface(paint: &Painter, p: &Pal, r: Rect, phase: f32) {
    if phase > 0.001 {
        paint.rect_filled(r, theme::RADIUS, fade(p.hover, phase));
    }
}
pub fn focus(paint: &Painter, p: &Pal, r: Rect) {
    paint.rect_stroke(
        r,
        theme::RADIUS,
        Stroke::new(1.5, p.accent),
        StrokeKind::Inside,
    );
}
pub fn menu_item(ui: &Ui, p: &Pal, r: Rect, selected: bool, hover: f32, press: f32) {
    hover_surface(ui.painter(), p, r, hover * (0.82 + 0.18 * press));
    if selected {
        super::icons::icon(
            ui.painter(),
            r.right_center() - vec2(17., 0.),
            15.,
            super::icons::Ic::Check,
            p.accent,
            1.55,
            p.card,
        )
    }
}

pub fn selection(p: &Pal, tile: Rect, t: f32) -> Shape {
    selection_at_scale(p, tile, t, 1.)
}
pub fn selection_at_scale(p: &Pal, tile: Rect, t: f32, scale: f32) -> Shape {
    let face = super::selected_face(p, p.sidebar);
    let mut frame = Elevation::Card.frame(p, face, scale);
    frame.fill = fade(frame.fill, t);
    frame.shadow.color = fade(frame.shadow.color, t);
    frame.top_light.color = fade(frame.top_light.color, t);
    frame.stroke.color = fade(frame.stroke.color, t);
    frame.paint(tile)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes_stay_in_place_even_when_distant_items_swap() {
        let c = Context::default();
        let a = Rect::from_min_size(pos2(10., 10.), vec2(120., 36.));
        let b = a.translate(vec2(240., 600.));
        let frame = |now: f64, left: bool, right: bool| {
            let mut phases = [0.; 2];
            let output = c.run(
                RawInput {
                    time: Some(now),
                    ..Default::default()
                },
                |ctx| {
                    let painter = ctx.layer_painter(LayerId::default());
                    for (i, (r, selected)) in [(a, left), (b, right)].into_iter().enumerate() {
                        let f = Feedback::for_region(ctx, Id::new(i), false, selected);
                        phases[i] = f.selection;
                        f.paint(&painter, &super::super::pal(false), r, SurfaceRole::Item);
                    }
                },
            );
            for shape in output.shapes {
                // Shadows may extend beyond their tile, but each face and
                // selection outline must stay on one of the two items.
                if let Shape::Vec(parts) = &shape.shape {
                    assert!(parts
                        .iter()
                        .any(|v| matches!(v,Shape::Rect(s) if s.rect==a||s.rect==b)));
                } else {
                    let r = shape.shape.visual_bounding_rect();
                    assert!(r == a || r == b);
                }
            }
            phases
        };
        assert_eq!(frame(0., true, false), [1., 0.]);
        let mid = frame(5., false, true);
        if !crate::motion::noanim() {
            assert!(mid[0] > 0. && mid[0] < 1. && mid[1] > 0. && mid[1] < 1.);
        }
        assert_eq!(frame(5.4, false, true), [0., 1.]);
        frame(5.45, true, true);
        assert_eq!(frame(6., true, true), [1., 1.]);
    }
    #[test]
    fn preview_and_file_use_the_same_selection_outline() {
        for dark in [false, true] {
            let p = super::super::pal(dark);
            let outline = |role| {
                let o = Context::default().run(RawInput::default(), |ctx| {
                    Feedback {
                        selection: 1.,
                        hover: 0.5,
                        ..Default::default()
                    }
                    .paint(
                        &ctx.layer_painter(LayerId::default()),
                        &p,
                        Rect::from_min_size(Pos2::ZERO, vec2(120., 42.)),
                        role,
                    )
                });
                o.shapes
                    .into_iter()
                    .find_map(|s| match s.shape {
                        Shape::Rect(r) if r.stroke.width > 0. => Some(r.stroke),
                        _ => None,
                    })
                    .unwrap()
            };
            assert_eq!(outline(SurfaceRole::Preview), outline(SurfaceRole::Item));
        }
    }
}
