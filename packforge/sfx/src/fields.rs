//! 独立解压器的字段绑定。框线、布局、菜单键盘操作和配色来自 shared。
use crate::{
    controls::{self, Pal, RADIUS},
    Choice,
};
use eframe::egui::{self, Align2, FontId, Sense, Stroke, StrokeKind, Ui, Vec2};

pub fn conflict(ui: &mut Ui, p: &Pal, mode: &mut Option<Choice>) {
    const ROWS: [(Option<Choice>, &str); 4] = [
        (None, "询问我"),
        (Some(Choice::Skip), "跳过已有文件"),
        (Some(Choice::Both), "保留两份"),
        (Some(Choice::Overwrite), "覆盖已有文件"),
    ];
    let id = ui.make_persistent_id("conflict").with("popup");
    let selected = ROWS.iter().position(|row| row.0 == *mode).unwrap_or(0);
    let (cursor, accept) = controls::menu_keyboard(ui, id, selected, ROWS.len());
    controls::Dropdown {
        id,
        width: ui.available_width(),
        height: controls::MENU_ROW * ROWS.len() as f32,
        title: ROWS[selected].1,
        search: false,
    }
    .show(
        ui,
        p,
        |ui, r| {
            ui.painter().text(
                r.left_center() + egui::vec2(controls::TEXT_INSET, 0.),
                Align2::LEFT_CENTER,
                ROWS[selected].1,
                FontId::proportional(13.),
                p.text,
            );
        },
        |ui| {
            for (i, (choice, label)) in ROWS.into_iter().enumerate() {
                let (row, hit) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), controls::MENU_ROW),
                    Sense::click(),
                );
                let hot = controls::motion::state(
                    ui.ctx(),
                    hit.id,
                    hit.hovered() || hit.has_focus(),
                    controls::motion::Motion::Hover,
                );
                controls::menu_background(
                    ui,
                    p,
                    row.shrink2(egui::vec2(0., 1.)),
                    i == selected,
                    hot,
                    controls::motion::state(
                        ui.ctx(),
                        hit.id.with("press"),
                        hit.is_pointer_button_down_on(),
                        controls::motion::Motion::Press,
                    ),
                );
                if cursor == Some(i) {
                    ui.painter().rect_stroke(
                        row.shrink(1.),
                        RADIUS,
                        Stroke::new(1_f32, p.accent),
                        StrokeKind::Inside,
                    );
                }
                ui.painter().text(
                    row.left_center() + Vec2::new(controls::TEXT_INSET, 0.),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(13.),
                    p.text,
                );
                if hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                    || accept && cursor == Some(i)
                {
                    *mode = choice;
                    ui.memory_mut(|m| m.close_popup());
                }
            }
        },
    );
}
