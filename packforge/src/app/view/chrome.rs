//! 主窗口标题栏。

use super::*;

pub(super) fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("title")
        .show_separator_line(false)
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            ui.painter().hline(
                bar.x_range(),
                bar.bottom() - 0.5,
                Stroke::new(1., p.divider),
            );
            if super::super::window_controls(ui, p, bar) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            paint_logo(
                ui.painter(),
                &app.sys.logo,
                Rect::from_center_size(bar.left_center() + egui::vec2(24., 0.), Vec2::splat(24.)),
            );
            ui.painter().text(
                bar.left_center() + egui::vec2(44., 0.),
                Align2::LEFT_CENTER,
                "MioCompression",
                theme::semibold(13.),
                p.text,
            );
        });
}
