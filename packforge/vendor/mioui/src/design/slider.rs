//! 支持键盘、拖动和双击复位的数值滑块。
use crate::design::{
    self as controls,
    motion::{state as motion, Motion},
    theme, Pal,
};
use crate::*;

pub fn numeric_slider<N: crate::math::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    title: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
    help: &str,
) -> Rect {
    labeled(
        ui,
        p,
        value,
        range,
        recommended,
        SliderLabel {
            title,
            help,
            unit: "",
            touch: false,
        },
    )
}
pub(super) struct SliderLabel<'a> {
    pub title: &'a str,
    pub help: &'a str,
    pub unit: &'a str,
    pub touch: bool,
}
pub(super) fn labeled<N: crate::math::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
    label: SliderLabel<'_>,
) -> Rect {
    let SliderLabel {
        title,
        help,
        unit,
        touch,
    } = label;
    let inset = if touch { 10. } else { 6. };
    let caption = controls::field_title(ui, p, title, theme::ui(if touch { 15. } else { 13. }));
    let header = caption.rect;
    let height = ui.ctx().touch_target().max(24.);
    let (r, hit) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    caption.on_hover_text(help);
    let a = r.left() + inset;
    let b = r.right() - inset;
    let lo = range.start().to_f64();
    let span = range.end().to_f64() - lo;
    if (!touch && (hit.clicked() || hit.drag_started()))
        || (touch && hit.clicked() && hit.interact_pointer_pos().is_none())
    {
        hit.request_focus();
    }
    if hit.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                hit.id,
                crate::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let step = ui.input(|i| {
            i.num_presses(crate::Key::ArrowRight) as f64
                - i.num_presses(crate::Key::ArrowLeft) as f64
        });
        *value = N::from_f64((value.to_f64() + step).clamp(lo, lo + span));
    }
    if hit.double_clicked() {
        *value = N::from_f64(recommended.to_f64().clamp(lo, lo + span));
    } else if let Some(pos) = hit.interact_pointer_pos() {
        *value =
            N::from_f64((lo + span * crate::remap_clamp(pos.x, a..=b, 0.0..=1.0) as f64).round());
    }
    hit.widget_info(|| crate::WidgetInfo::slider(ui.is_enabled(), value.to_f64(), title));
    let t = ((value.to_f64() - lo) / span.max(1.)).clamp(0., 1.) as f32;
    paint_track(ui, p, r, &hit, t, inset);
    hit.on_hover_cursor(crate::CursorIcon::PointingHand)
        .on_hover_text(format!(
            "左右方向键微调，双击恢复推荐值 {}",
            recommended.to_f64()
        ));
    ui.painter().text(
        header.right_center(),
        Align2::RIGHT_CENTER,
        format!("{:.0}{unit}", value.to_f64()),
        theme::semibold(if touch { 14. } else { 13. }),
        p.text,
    );
    r
}

pub(super) fn paint_track(ui: &Ui, p: &Pal, r: Rect, hit: &Response, t: f32, inset: f32) {
    let a = r.left() + inset;
    let b = r.right() - inset;
    let y = r.center().y;
    let c = Pos2::new(a + t * (b - a), y);
    let painter = ui.painter();
    painter.line_segment(
        [Pos2::new(r.left() + 1., y), Pos2::new(r.right() - 1., y)],
        Stroke::new(2., p.border),
    );
    painter.line_segment([Pos2::new(r.left() + 1., y), c], Stroke::new(2., p.accent));
    let hover = motion(
        ui.ctx(),
        hit.id.with("thumb-hover"),
        hit.hovered() || hit.dragged(),
        Motion::Hover,
    );
    let press = motion(
        ui.ctx(),
        hit.id.with("thumb-press"),
        hit.is_pointer_button_down_on(),
        Motion::Press,
    );
    let radius = (if inset > 6. { 9. } else { 6.5 }) + hover - press;
    painter.circle_filled(c + vec2(0., 1.), radius + 0.5, p.shadow);
    painter.circle_filled(c, radius, p.card);
    painter.circle_stroke(
        c,
        radius,
        Stroke::new(controls::hairline_width(ui), p.border),
    );
    painter.circle_filled(
        c,
        (if inset > 6. { 5.5 } else { 3.75 }) + hover - press,
        p.accent,
    );
    if hit.has_focus() {
        painter.rect_stroke(
            r,
            theme::RADIUS as f32,
            Stroke::new(1., p.accent),
            crate::StrokeKind::Inside,
        );
    }
}
