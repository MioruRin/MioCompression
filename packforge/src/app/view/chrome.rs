//! 窗口骨架的自绘件：标题栏、标签导航、「更多」菜单、底部状态行

use super::*;

pub(super) fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("title")
        .show_separator_line(false)
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.surface))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let drag = ui.interact(bar, egui::Id::new("titlebar"), Sense::click_and_drag());
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
            }

            paint_logo(
                ui.painter(),
                &app.sys.logo,
                Rect::from_center_size(bar.left_center() + egui::vec2(24., 0.), Vec2::splat(24.)),
            );
            ui.painter().text(
                bar.left_center() + egui::vec2(44., 0.),
                Align2::LEFT_CENTER,
                concat!("MioCompression   /   ", env!("CARGO_PKG_VERSION")),
                theme::ui(12.),
                p.text2,
            );
            let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            let mut x = bar.right();
            for (id, ic, close) in [
                ("close", Ic::Close, true),
                (
                    "max",
                    if maxed { Ic::WinRestore } else { Ic::WinMax },
                    false,
                ),
                ("min", Ic::WinMin, false),
            ] {
                x -= 46.0;
                let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(46.0, TITLE_H));
                if window_button(ui, p, r, ic, close, id) {
                    match id {
                        "close" => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        "max" => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)),
                        _ => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    }
                }
            }
        });
}
