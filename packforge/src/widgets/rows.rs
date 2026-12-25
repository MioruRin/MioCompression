use super::*;

/// The interaction owns the full cell. Insets are in logical points, independent
/// of pane scale, hover progress and the width of the trailing control.
#[derive(Clone, Copy)]
pub(crate) struct Row {
    pub hit: Rect,
    pub face: Rect,
    pub content: Rect,
}
/// Inline form rows are flush with the other fields. Reserve space for hover,
/// keyboard focus and pointer taps in the pane padding, never across a scroll edge.
pub const FORM_BLEED: f32 = 8.;
pub fn form_gutters(ui: &mut Ui) {
    let bounds = ui.max_rect().expand2(egui::vec2(FORM_BLEED, 0.));
    let clip = ui.clip_rect();
    let visible = clip
        .with_min_x(clip.left().min(bounds.left()))
        .with_max_x(clip.right().max(bounds.right()));
    ui.set_clip_rect(visible.intersect(ui.ctx().screen_rect()));
}
impl Row {
    pub(crate) fn field_hit(ui: &Ui, id: Id, r: Rect) -> Response {
        let target = r.expand2(egui::vec2(FORM_BLEED, 0.));
        let mut response = ui.interact(target, id, Sense::click());
        response.rect = r;
        response
    }

    pub fn new(hit: Rect, grouped: bool) -> Self {
        let pad = if grouped {
            egui::vec2(6., 4.)
        } else {
            egui::vec2(0., 1.)
        };
        let face = hit.shrink2(pad);
        let content = face.shrink2(egui::vec2(12., 0.));
        Self { hit, face, content }
    }
    /// Keep labels on the field edge. Only the hover surface extends into the gutter.
    pub fn field(ui: &Ui, content: Rect) -> Self {
        let outer = content
            .expand2(egui::vec2(FORM_BLEED, 0.))
            .intersect(ui.clip_rect());
        let face = outer.shrink2(egui::vec2(0., 1.));
        Self {
            hit: outer,
            face,
            content,
        }
    }
    pub fn switch(self) -> Pos2 {
        self.content.right_center() - egui::vec2(16., 0.)
    }
    pub fn feedback(self, ui: &Ui, p: &Pal, response: &Response) -> f32 {
        let h = action_motion(response);
        let strength = if p.dark { 15. } else { 10. };
        let paint = ui
            .painter()
            .with_clip_rect(self.hit.intersect(ui.clip_rect()));
        paint.rect_filled(
            self.face,
            theme::RADIUS,
            theme::alpha(p.text, (h * strength) as u8),
        );
        if response.has_focus() && response.enabled() {
            paint.rect_stroke(
                self.face.shrink(0.75),
                theme::RADIUS,
                Stroke::new(1.5, p.accent),
                StrokeKind::Inside,
            );
        }
        h
    }
}

pub struct Preference<'a> {
    pub icon: Ic,
    pub label: &'a str,
    pub note: Option<(&'a str, Color32)>,
    pub swatch: Option<Color32>,
    pub on: bool,
}

pub fn preference(ui: &Ui, p: &Pal, bounds: Rect, item: Preference<'_>) -> bool {
    let Preference {
        icon: ic,
        label,
        note,
        swatch,
        on,
    } = item;
    let row = Row::field(ui, bounds.shrink2(egui::vec2(0., 3.)));
    let res = ui
        .interact(row.hit, ui.id().with(("setting", label)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    res.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, label)
    });
    let h = row.feedback(ui, p, &res);
    let t = motion(ui.ctx(), res.id.with("state"), on, Motion::Control);
    let at = row.content.left_center();
    animated_icon(
        ui.painter(),
        at + egui::vec2(10., 0.),
        18.,
        ic,
        theme::mix(p.text2, p.text, h),
        1.45,
        icon_intent(&res),
    );
    let x = at.x + 34.;
    let last = row.switch().x - if swatch.is_some() { 64. } else { 30. };
    let text = |dy, value: &str, font: FontId, color| {
        let line = ellipsize(ui, value, &font, (last - x).max(1.));
        ui.painter().text(
            Pos2::new(x, at.y + dy),
            Align2::LEFT_CENTER,
            &line,
            font,
            color,
        );
        line != value
    };
    let mut clipped = text(
        if note.is_some() { -10. } else { 0. },
        label,
        theme::semibold(13.),
        p.text,
    );
    if let Some((hint, color)) = note {
        clipped |= text(10., hint, theme::ui(12.), color);
    }
    if let Some(color) = swatch {
        let center = row.switch() - egui::vec2(40., 0.);
        ui.painter().circle_filled(center, 7., color);
        ui.painter()
            .circle_stroke(center, 7., Stroke::new(1., theme::alpha(p.text, 30)));
    }
    paint_switch(ui.painter(), row.switch(), p, t);
    if clipped {
        res.clone()
            .on_hover_text(note.map_or_else(|| label.to_owned(), |(n, _)| format!("{label}\n{n}")));
    }
    res.clicked()
}

/// 分隔线只占一个物理像素，避免分数缩放时半像素占位挤进相邻两行。
pub fn row_divider(ui: &mut Ui, p: &Pal) {
    let px = controls::hairline_width(ui);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), px), Sense::hover());
    let y = (r.top() / px).round() * px;
    ui.painter()
        .rect_filled(r.with_min_y(y).with_max_y(y + px), 0, p.divider);
}
pub fn preference_divider(ui: &Ui, p: &Pal, row: Rect) {
    let inner = row;
    rule(ui, p, inner.left() + 34., inner.right(), row.top());
}

#[test]
fn row_insets_survive_scaling_and_panel_resizes() {
    for scale in [1_f32, 1.25, 1.5, 1.75, 2.] {
        for width in [224., 276., 332., 602., 816.] {
            for grouped in [false, true] {
                let r = Row::new(
                    Rect::from_min_size(
                        egui::pos2(9.5, 8.5),
                        egui::vec2(width, if grouped { 64. } else { 36. }),
                    ),
                    grouped,
                );
                let px = |x: f32| (x * scale).round();
                assert_eq!(px(r.content.left()) - px(r.face.left()), px(12.));
                assert_eq!(px(r.face.right()) - px(r.switch().x + 16.), px(12.));
                assert!(r.hit.contains_rect(r.face));
                assert!(r
                    .face
                    .contains_rect(Rect::from_center_size(r.switch(), egui::vec2(32., 18.))));
            }
        }
    }
}

#[test]
fn form_text_and_switches_follow_field_edges_at_every_width() {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for width in [220., 292., 362., 544.] {
                let r = Rect::from_min_size(egui::pos2(28., 33.), egui::vec2(width, 32.));
                let mut pane = super::pane(ui, "field-test", r);
                form_gutters(&mut pane);
                let field = Row::field(&pane, r);
                assert_eq!(pane.clip_rect().y_range(), r.y_range());
                let hit = Row::field_hit(&pane, pane.id().with("test-hit"), r);
                assert_eq!(hit.interact_rect, field.hit);
                assert_eq!(field.content.left(), r.left());
                assert_eq!(field.switch().x + 16., r.right());
                assert!(field.face.left() < r.left());
                assert!(field.face.right() > r.right());
            }
        });
    });
}
