//! 支持键盘、拖动和双击复位的数值滑块。
use super::*;
use egui::vec2;
pub const RAIL_VALUE_WIDTH: f32 = 32.;
pub fn numeric_slider<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
) -> Rect {
    let track_width = ui.available_width() - RAIL_VALUE_WIDTH - ui.spacing().item_spacing.x;
    let (r, hit) = ui.allocate_exact_size(
        vec2(track_width.max(22.), theme::CONTROL_H),
        Sense::click_and_drag(),
    );
    let a = r.left() + 7.;
    let b = r.right() - 7.;
    let y = r.center().y;
    let lo = range.start().to_f64();
    let span = range.end().to_f64() - lo;
    if hit.clicked() || hit.drag_started() {
        hit.request_focus();
    }
    if hit.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                hit.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let step = ui.input(|i| {
            i.num_presses(egui::Key::ArrowRight) as f64 - i.num_presses(egui::Key::ArrowLeft) as f64
        });
        *value = N::from_f64((value.to_f64() + step).clamp(lo, lo + span));
    }
    if hit.double_clicked() {
        *value = N::from_f64(recommended.to_f64().clamp(lo, lo + span));
    } else if let Some(pos) = hit.interact_pointer_pos() {
        *value =
            N::from_f64((lo + span * egui::remap_clamp(pos.x, a..=b, 0.0..=1.0) as f64).round());
    }
    let t = ((value.to_f64() - lo) / span.max(1.)).clamp(0., 1.) as f32;
    let c = Pos2::new(a + t * (b - a), y);
    let painter = ui.painter();
    painter.line_segment(
        [Pos2::new(a, y), Pos2::new(b, y)],
        Stroke::new(2., p.border),
    );
    painter.line_segment([Pos2::new(a, y), c], Stroke::new(2., p.accent));
    let size = if hit.hovered() || hit.dragged() {
        12.
    } else {
        10.
    };
    painter.rect_filled(
        Rect::from_center_size(c, Vec2::splat(size)),
        theme::RADIUS,
        p.accent,
    );
    if hit.has_focus() {
        painter.rect_stroke(
            r,
            theme::RADIUS as f32,
            Stroke::new(1., p.accent),
            egui::StrokeKind::Inside,
        );
    }
    hit.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!(
            "左右方向键微调，双击恢复推荐值 {}",
            recommended.to_f64()
        ));
    let (readout, _) =
        ui.allocate_exact_size(vec2(RAIL_VALUE_WIDTH, theme::CONTROL_H), Sense::hover());
    ui.painter().text(
        readout.right_center(),
        Align2::RIGHT_CENTER,
        format!("{:.0}", value.to_f64()),
        theme::semibold(13.),
        p.text,
    );
    r
}
