//! 独立解压器的字段绑定。框线、布局、菜单键盘操作和配色来自 shared。
use crate::{
    controls::{self, Pal, RADIUS},
    Choice,
};
use eframe::egui::{self, Align2, FontId, Sense, Stroke, StrokeKind, Ui, Vec2};

pub fn password(ui: &mut Ui, p: &Pal, text: &mut String, visible: &mut bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.), Sense::hover());
    let id = ui.id().with("password");
    let action = r.with_min_x(r.right() - 58.);
    let inner = controls::field_content(r, 10., action.left() - 6.);
    ui.painter().rect_filled(r, RADIUS, p.card);
    let focus = ui.memory(|m| m.has_focus(id));
    ui.put(
        inner,
        egui::TextEdit::singleline(text)
            .id(id)
            .frame(false)
            .margin(0.)
            .vertical_align(egui::Align::Center)
            .font(FontId::proportional(13.))
            .password(!*visible)
            .desired_width(f32::INFINITY)
            .hint_text("输入解压密码"),
    );
    let label = if *visible { "隐藏" } else { "显示" };
    let hit = ui
        .interact(action, id.with("action"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = ui
        .ctx()
        .animate_bool_with_time(hit.id, hit.hovered() || hit.has_focus(), 0.12);
    ui.painter()
        .rect_filled(action.shrink(3.), RADIUS, p.hover.gamma_multiply(hot));
    let tr = ui.painter().text(
        action.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.),
        p.accent,
    );
    controls::underline(ui.painter(), tr, p.accent, hot);
    if hit.clicked() {
        *visible = !*visible;
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(id.with("focus"), focus, 0.13);
    controls::field_outline(ui, r, t, controls::mix(p.field, p.accent, t));
}

pub fn conflict(ui: &mut Ui, p: &Pal, mode: &mut Option<Choice>) {
    const ROWS: [(Option<Choice>, &str); 4] = [
        (None, "询问我"),
        (Some(Choice::Skip), "跳过已有文件"),
        (Some(Choice::Both), "保留两份"),
        (Some(Choice::Overwrite), "覆盖已有文件"),
    ];
    let (r, response) = ui.allocate_exact_size(egui::vec2(204., 32.), Sense::click());
    let id = response.id.with("popup");
    let selected = ROWS.iter().position(|row| row.0 == *mode).unwrap_or(0);
    let (cursor, accept) = controls::menu_keyboard(ui, id, selected, ROWS.len());
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    let phase = ui
        .ctx()
        .animate_bool_with_time(id.with("arrow"), open, 0.14);
    let header = |ui: &Ui| {
        ui.painter().text(
            r.left_center() + egui::vec2(12., 0.),
            Align2::LEFT_CENTER,
            ROWS[selected].1,
            FontId::proportional(13.),
            p.text,
        );
        controls::chevron(
            ui,
            r.right_center() - Vec2::new(17., 0.5),
            p.text2,
            1. + 2. * phase,
        );
    };
    ui.painter().rect_filled(r, RADIUS, p.card);
    controls::field_outline(
        ui,
        r,
        phase,
        if response.has_focus() {
            p.accent
        } else {
            p.field
        },
    );
    header(ui);
    controls::Popup {
        phase,
        id,
        height: controls::MENU_ROW * ROWS.len() as f32,
        search: false,
        card: p.card,
        border: p.border,
    }
    .show(ui, &response, header, |ui| {
        for (i, (choice, label)) in ROWS.into_iter().enumerate() {
            let (row, hit) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), controls::MENU_ROW),
                Sense::click(),
            );
            let hot =
                ui.ctx()
                    .animate_bool_with_time(hit.id, hit.hovered() || hit.has_focus(), 0.12);
            controls::menu_background(
                ui,
                p,
                row.shrink2(egui::vec2(0., 1.)),
                i == selected,
                hot,
                0.,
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
                row.left_center() + Vec2::new(11., 0.),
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
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}
