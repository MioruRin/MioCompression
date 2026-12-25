//! 表单输入、数字、密码、开关和复选框。
use super::*;

/// 整行开关：标签左对齐、开关右对齐并贴齐输入框右缘。返回是否被点击。
pub fn switch_row(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str) -> bool {
    let (id, r) = ui.allocate_space(Vec2::new(ui.available_width(), theme::CONTROL_H));
    let res = Row::field_hit(ui, id, r);
    let changed = res.clicked();
    if changed {
        *value = !*value;
    }
    let t = motion(ui.ctx(), res.id, *value, Motion::Control);
    let row = Row::field(ui, r);
    let hover = row.feedback(ui, p, &res);
    paint_switch(ui.painter(), row.switch(), p, t);
    let (title, detail) = label.split_once("   ·   ").unwrap_or((label, ""));
    let name = ui.painter().text(
        row.content.left_center(),
        Align2::LEFT_CENTER,
        title,
        theme::ui(13.),
        theme::mix(p.text2, p.text, hover),
    );
    if !detail.is_empty() {
        ui.painter().text(
            name.right_center() + Vec2::new(9., 0.),
            Align2::LEFT_CENTER,
            detail,
            theme::ui(12.),
            p.text3,
        );
    }
    res.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    res.on_hover_cursor(egui::CursorIcon::PointingHand);
    changed
}

/// Keep a separate draft while editing so partial numbers never resize the field.
pub fn integer_field<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    width: f32,
    zero_hint: &str,
) -> Response {
    let id = ui.next_auto_id().with("integer");
    let focused = ui.memory(|m| m.has_focus(id));
    let current = value.to_f64() as i64;
    let mut draft = focused
        .then(|| ui.data(|d| d.get_temp::<String>(id)))
        .flatten()
        .unwrap_or_else(|| {
            if current == 0 && !zero_hint.is_empty() {
                String::new()
            } else {
                current.to_string()
            }
        });
    let resp = sized_edit(
        ui,
        p,
        width,
        egui::TextEdit::singleline(&mut draft)
            .id(id)
            .hint_text(zero_hint)
            .clip_text(true),
    );
    let lo = range.start().to_f64() as i64;
    let hi = range.end().to_f64() as i64;
    let number = if draft.is_empty() && !zero_hint.is_empty() {
        Some(0)
    } else {
        draft.trim().parse::<i64>().ok()
    };
    if let Some(n) = number.filter(|n| (lo..=hi).contains(n)) {
        if resp.changed() {
            *value = N::from_f64(n as f64);
        }
    } else if resp.has_focus() {
        field_error(ui, p, resp.interact_rect);
    }
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, draft));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    resp.on_hover_text(format!("整数范围 {lo}–{hi}，无效输入失焦后恢复上次有效值"))
}

/// TextEdit 的 rect 只包含文字，交互区还包括左右留白和密码显示按钮。
fn field_surface(ui: &Ui, p: &Pal, bg: egui::layers::ShapeIdx, resp: &Response) {
    let rect = resp.interact_rect;
    if !rect.is_positive() {
        return;
    }
    ui.painter()
        .set(bg, egui::Shape::rect_filled(rect, theme::RADIUS, p.card));
    field_line(ui, p, rect, resp.id, resp.has_focus(), p.field);
}

pub fn field_error(ui: &Ui, p: &Pal, r: Rect) {
    ui.painter()
        .hline(r.x_range(), r.bottom() - 1., Stroke::new(2., p.err));
}

pub fn field_line(ui: &Ui, p: &Pal, r: Rect, id: Id, focused: bool, idle: Color32) {
    let t = motion(ui.ctx(), id.with("focus-line"), focused, Motion::Control);
    let stroke = if idle == p.field {
        controls::idle_outline(p)
    } else {
        idle
    };
    controls::field_outline(ui, r, t, theme::mix(stroke, p.accent, t));
}

pub fn password_field(
    ui: &mut Ui,
    p: &Pal,
    value: &mut String,
    visible: &mut bool,
    hint: &str,
) -> Response {
    controls::password(ui, p, value, visible, hint, theme::ui(13.))
}

pub fn search_field(ui: &mut Ui, p: &Pal, value: &mut String, hint: &str, width: f32) -> Response {
    let margin = egui::Margin {
        left: 32,
        right: 34,
        ..theme::FIELD_PAD
    };
    let mut field = line_edit(
        ui,
        p,
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .margin(margin)
            .desired_width((width - margin.sum().x).max(1.)),
    );
    icon(
        ui.painter(),
        field.interact_rect.left_center() + Vec2::new(16., 0.),
        16.,
        Ic::Search,
        p.text3,
        1.35,
        p.card,
    );
    if ui.is_enabled()
        && !ui.memory(|m| m.any_popup_open())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F))
    {
        field.request_focus();
    }
    if !value.is_empty() {
        let r = Rect::from_center_size(
            field.rect.right_center() + Vec2::new(17., 0.),
            Vec2::splat(32.),
        );
        let mut clear = ui.new_child(egui::UiBuilder::new().max_rect(r));
        let clicked = file_action(&mut clear, p, Some(Ic::Close), "清空搜索", 0., false).clicked();
        if clicked || field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            value.clear();
            field.mark_changed();
            field.request_focus();
        }
    }
    field
}

pub fn fixed_edit(
    ui: &mut Ui,
    p: &Pal,
    r: Rect,
    inner: Rect,
    edit: egui::TextEdit<'_>,
) -> Response {
    ui.painter().rect_filled(r, theme::RADIUS, p.card);
    let resp = ui.put(inner, edit.frame(false));
    field_line(ui, p, r, resp.id, resp.has_focus(), p.field);
    resp
}

pub fn sized_edit(ui: &mut Ui, p: &Pal, width: f32, edit: egui::TextEdit<'_>) -> Response {
    line_edit(
        ui,
        p,
        edit.min_size(Vec2::new(width, theme::CONTROL_H))
            .margin(theme::FIELD_PAD)
            .desired_width(width - theme::FIELD_PAD.sum().x),
    )
}

pub fn line_edit(ui: &mut Ui, p: &Pal, edit: egui::TextEdit<'_>) -> Response {
    let bg = ui.painter().add(egui::Shape::Noop);
    let resp = ui.add(
        edit.frame(false)
            .min_size(Vec2::new(0., theme::CONTROL_H))
            .vertical_align(egui::Align::Center),
    );
    field_surface(ui, p, bg, &resp);
    resp
}

pub fn paint_switch(painter: &egui::Painter, center: Pos2, p: &theme::Pal, t: f32) {
    let track = Rect::from_center_size(center, Vec2::new(32., 18.));
    let off = theme::mix(p.surface, p.text, if p.dark { 0.19 } else { 0.24 });
    let fill = theme::mix(off, p.mark, t);
    painter.rect_filled(track, 9, fill);
    painter.rect_stroke(
        track,
        9,
        Stroke::new(1., theme::alpha(p.text, 14)),
        StrokeKind::Inside,
    );
    let c = center + Vec2::new(14. * t - 7., 0.);
    let knob = theme::mix(Color32::WHITE, theme::contrast_ink(p.mark), t);
    painter.circle_filled(c + Vec2::new(0., 0.7), 6.85, Color32::from_black_alpha(32));
    painter.circle_filled(c, 6.55, knob);
}

pub fn check(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str) -> Response {
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::ui(13.), p.text2)
        .size()
        .x
        + 32.;
    check_cell(ui, p, value, label, w)
}
pub fn check_cell(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str, width: f32) -> Response {
    controls::check_cell(ui, p, value, label, width, theme::ui(13.))
}
/// A set of extensions is a single multi-choice group. Keep the same
/// checkbox semantics while lowering the weight of large selections.
pub fn format_check(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str, width: f32) -> Response {
    let mut tone = *p;
    tone.accent = theme::mix(p.bg, p.mark, if p.dark { 0.15 } else { 0.09 });
    tone.on_accent = p.text;
    controls::check_cell(ui, &tone, value, label, width, theme::ui(13.))
}

pub use controls::reveal;
