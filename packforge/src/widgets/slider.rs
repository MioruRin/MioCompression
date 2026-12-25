//! 支持键盘、拖动和双击复位的数值滑块。
use super::*;
use egui::vec2;

pub fn numeric_slider<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    title: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
) -> Rect {
    let caption = field_caption(ui, p, title);
    let header = caption.rect;
    let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click_and_drag());
    hit.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), value.to_f64(), title));
    let help = if title == "压缩等级" {
        "等级越高通常压得越小，耗时和内存占用也可能增加。"
    } else {
        "提高并行度可加快处理，也会增加处理器负载和内存占用。"
    };
    caption.on_hover_text(help);
    let a = r.left() + 6.;
    let b = r.right() - 6.;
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
    let radius = 6.5 + hover - press;
    painter.circle_filled(c + vec2(0., 1.), radius + 0.5, p.shadow);
    painter.circle_filled(c, radius, p.card);
    painter.circle_stroke(
        c,
        radius,
        Stroke::new(controls::hairline_width(ui), p.border),
    );
    painter.circle_filled(c, 3.75 + hover - press, p.accent);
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
    ui.painter().text(
        header.right_center(),
        Align2::RIGHT_CENTER,
        format!("{:.0}", value.to_f64()),
        theme::semibold(13.),
        p.text,
    );
    r
}
