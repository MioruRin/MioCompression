//! 主窗口标题栏。

use super::*;

pub(super) fn titlebar(app: &mut Screen, ctx: &mioui::Context, p: &Pal) {
    mioui::TopBottomPanel::top("title")
        .show_separator_line(false)
        .exact_height(TITLE_H)
        .frame(mioui::Frame::new().fill(app.shell_fill(p)))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let p = &p.sidebar_palette();
            let slot = Rect::from_center_size(
                bar.left_center() + mioui::vec2(theme::NAV_WIDTH + 17., 0.),
                Vec2::splat(theme::CONTROL_H),
            );
            let open = widgets::archive_action_bounds(bar, super::super::WINDOW_BUTTONS);
            let targets = [slot, open];
            let active = if bar.width() >= theme::WIDE_WINDOW {
                &targets[..]
            } else {
                &targets[1..]
            };
            if super::super::window_controls(ui, p, bar, active) {
                ui.ctx().send_viewport_cmd(mioui::ViewportCommand::Close);
            }
            let end = bar.right() - super::super::WINDOW_BUTTONS - 9.;
            ui.painter().vline(
                end,
                bar.center().y - 8. ..=bar.center().y + 8.,
                Stroke::new(1., theme::mix(p.sidebar, p.text, 0.12)),
            );
            if widgets::archive_action(ui, p, open) {
                app.dispatch(ctx, crate::app::Command::OpenArchive);
            }
            paint_logo(
                ui.painter(),
                app.logo(),
                Rect::from_center_size(bar.left_center() + mioui::vec2(24., 0.), Vec2::splat(22.)),
            );
            ui.painter().text(
                bar.left_center() + mioui::vec2(43., 0.),
                Align2::LEFT_CENTER,
                "MioCompression",
                theme::semibold(14.),
                p.text,
            );
            if bar.width() >= theme::WIDE_WINDOW {
                let label = if app.ui().nav_collapsed {
                    "展开侧栏"
                } else {
                    "收起侧栏"
                };
                let mut tools = ui.new_child(mioui::UiBuilder::new().max_rect(slot));
                if widgets::toolbar_action(&mut tools, p, Ic::PanelLeft, label, true).clicked() {
                    app.ui_mut().nav_collapsed = !app.ui().nav_collapsed;
                    ctx.request_repaint();
                }
            }
        });
}
