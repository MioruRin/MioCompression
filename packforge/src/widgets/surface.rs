//! Common shell geometry. The footer and both panes resolve from the same rect.
use super::*;
use mioui::vec2;
pub const SHEET_RADIUS: u8 = 12;
pub const EDGE: f32 = controls::SurfaceSpacing::DESKTOP.edge;
pub const BAR: f32 = 68.;
pub const RAIL_ROW: f32 = 40.;
pub fn top_inset(height: f32) -> f32 {
    if height < 600. {
        16.
    } else {
        22.
    }
}
pub fn rail_margin(height: f32) -> mioui::Margin {
    let top = top_inset(height - EDGE - 2.) + 1. + (theme::CONTROL_H - RAIL_ROW) * 0.5;
    let bottom = EDGE + 1. + (BAR - RAIL_ROW) * 0.5;
    mioui::Margin {
        left: 10,
        right: 10,
        top: top as i8,
        bottom: bottom as i8,
    }
}

pub const HEADER: f32 = 48.;

pub fn inspector_header(body_height: f32) -> f32 {
    if body_height < 490. {
        40.
    } else {
        HEADER
    }
}

pub fn inspector_gap(viewport_height: f32, quick: bool) -> f32 {
    if quick {
        9.
    } else if viewport_height < 620. {
        7.
    } else if viewport_height < 680. {
        9.
    } else if viewport_height < 760. {
        controls::FORM_GAP
    } else {
        13.
    }
}

pub fn inset(width: f32) -> f32 {
    if width < 750. {
        18.
    } else if width < 1020. {
        22.
    } else {
        28.
    }
}
pub fn rule(ui: &Ui, p: &Pal, left: f32, right: f32, y: f32) {
    ui.painter().hline(
        left..=right,
        y,
        Stroke::new(controls::hairline_width(ui), p.divider),
    );
}
fn decoration(id: &str, p: &Pal, r: Rect) -> Id {
    Id::new((
        id,
        p,
        [r.left(), r.top(), r.right(), r.bottom()].map(f32::to_bits),
    ))
}
pub fn paint_sheet(ui: &Ui, p: &Pal, rect: Rect) {
    ui.painter()
        .cached_drawing(decoration("sheet", p, rect), |paint| {
            let frame = controls::Elevation::Panel
                .frame(p, p.bg, ui.ctx().pixels_per_point())
                .corner_radius(SHEET_RADIUS);
            paint.add(frame.paint(rect));
        });
}
pub fn sheet(ctx: &Context, p: &Pal, outer: Color32, render: impl FnOnce(&mut Ui)) {
    mioui::CentralPanel::default()
        .frame(mioui::Frame::NONE.fill(outer))
        .show(ctx, |ui| {
            let bounds = ui.available_rect_before_wrap();
            let rect = Rect::from_min_max(bounds.min, bounds.max - vec2(EDGE, EDGE));
            paint_sheet(ui, p, rect);
            let mut page = pane(ui, "workspace", rect.shrink(1.));
            work_area(ctx, page.max_rect());
            render(&mut page);
        });
}
#[derive(Clone, Copy)]
pub struct DeskLayout {
    pub files: Rect,
    pub settings: Rect,
    pub status: Rect,
    pub start: Rect,
    pub body: Rect,
    pub divider: f32,
}
impl DeskLayout {
    pub fn new(bounds: Rect, rail: f32) -> Self {
        let pad = inset(bounds.width());
        let bottom = bounds.bottom() - BAR;
        let body = bounds.with_max_y(bottom);
        let divider = bounds.right() - rail + EDGE + 1.;
        let dx = if bounds.width() < 780. { 16. } else { 24. };
        let top = top_inset(bounds.height());
        let files = Rect::from_min_max(
            bounds.min + vec2(pad, top),
            mioui::pos2(divider - pad, bottom - 18.),
        );
        let settings = Rect::from_min_max(
            mioui::pos2(divider + dx, files.top()),
            mioui::pos2(
                bounds.right() - dx,
                bottom
                    - if body.height() < 490. {
                        controls::SurfaceSpacing::COMPACT.footer
                    } else {
                        14.
                    },
            ),
        );
        let target_w = settings.width().clamp(204., 344.);
        let start = Rect::from_center_size(
            mioui::pos2(settings.right() - target_w * 0.5, bottom + BAR * 0.5),
            vec2(target_w, theme::ACTION_H),
        );
        let status = start
            .with_min_x(files.left())
            .with_max_x(start.left() - pad);
        Self {
            files,
            settings,
            status,
            start,
            body,
            divider,
        }
    }
    pub fn paint(self, ui: &Ui, p: &Pal) {
        let key = decoration("workspace", p, self.body).with(self.divider.to_bits());
        ui.painter().cached_drawing(key, |paint| {
            let footer = Rect::from_min_size(self.body.left_bottom(), vec2(self.body.width(), BAR));
            paint.rect_filled(
                footer,
                CornerRadius {
                    sw: SHEET_RADIUS,
                    se: SHEET_RADIUS,
                    ..CornerRadius::ZERO
                },
                theme::mix(p.bg, p.surface, 0.52),
            );
            let right = self.body.with_min_x(self.divider);
            let radius = CornerRadius {
                ne: SHEET_RADIUS,
                ..CornerRadius::ZERO
            };
            paint.rect_filled(right, radius, p.panel());
            paint.vline(
                self.divider,
                self.body.y_range(),
                Stroke::new(
                    controls::hairline_width(ui),
                    theme::mix(p.panel(), p.divider, 0.72),
                ),
            );
            rule(
                ui,
                p,
                self.body.left(),
                self.body.right(),
                self.body.bottom(),
            );
        });
    }
}
#[test]
fn panes_keep_one_header_and_footer_grid() {
    for (w, h, rail) in [(682., 524., 326.), (974., 742., 384.), (1580., 980., 580.)] {
        let desk = DeskLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(w, h)), rail);
        assert_eq!(desk.files.top(), desk.settings.top());
        assert_eq!(desk.status.center().y, desk.start.center().y);
        assert!(desk.settings.width() >= 275. && desk.files.width() > 310.);
        assert!(desk.status.right() < desk.start.left());
        assert!(desk.start.right() == desk.settings.right());
    }
}

#[test]
fn navigation_tracks_workspace_centers() {
    for h in [532., 600., 690., 840.] {
        let rail = rail_margin(h);
        let bounds = Rect::from_min_max(mioui::pos2(165., 1.), mioui::pos2(1169., h - 1. - EDGE));
        let desk = DeskLayout::new(bounds, 380.);
        assert_eq!(
            rail.topf() + RAIL_ROW * 0.5,
            desk.files.top() + theme::CONTROL_H * 0.5
        );
        assert_eq!(h - rail.bottomf() - RAIL_ROW * 0.5, desk.start.center().y);
    }
}

/// Fade the edge that has more content, leaving pointer and scrollbar bounds alone.
pub fn scroll_edges(ui: &Ui, r: Rect, color: Color32, offset: f32, total: f32) {
    for (top, remaining) in [(true, offset), (false, total - offset - r.height())] {
        let depth = remaining.clamp(0., 14.);
        if depth < 1. {
            continue;
        }
        let y = if top { r.top() } else { r.bottom() };
        let end = y + if top { depth } else { -depth };
        let mut mesh = mioui::Mesh::default();
        for (v, c) in [(y, color), (end, Color32::TRANSPARENT)] {
            for x in [r.left(), r.right()] {
                mesh.colored_vertex(mioui::pos2(x, v), c);
            }
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(2, 1, 3);
        ui.painter().add(mioui::Shape::mesh(mesh));
    }
}
