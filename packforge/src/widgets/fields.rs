//! 表单输入、数字、密码、开关和复选框。
use super::*;

/// 整行开关：标签左对齐、开关右对齐并贴齐输入框右缘。返回是否被点击。
pub fn switch_row(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.), Sense::click());
    let changed = res.clicked();
    if changed {
        *value = !*value;
    }
    let t = motion(ui.ctx(), res.id, *value, 0.16);
    let hover = motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    focus_ring(ui, p, &res);
    paint_switch(ui.painter(), r.right_center() - Vec2::new(14., 0.), p, t);
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        theme::mix(p.text2, p.text, hover),
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand);
    changed
}

/// 表单字段标签：全应用统一 13 号、次要色。
pub fn field_label(ui: &mut Ui, p: &Pal, label: &str) {
    ui.label(egui::RichText::new(label).size(13.).color(p.text2));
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
    let t = motion(ui.ctx(), id.with("focus-line"), focused, 0.16);
    let stroke = if idle == p.field {
        theme::mix(p.card, idle, 0.64)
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
    let margin = egui::Margin {
        left: 10,
        right: 34,
        top: 8,
        bottom: 8,
    };
    let response = line_edit(
        ui,
        p,
        egui::TextEdit::singleline(value)
            .password(!*visible)
            .hint_text(hint)
            .margin(margin)
            .desired_width(f32::INFINITY),
    );
    reveal(
        ui,
        p,
        response
            .rect
            .with_max_x(response.rect.right() + margin.rightf()),
        visible,
    );
    response
}

pub fn search_field(ui: &mut Ui, p: &Pal, value: &mut String, hint: &str, width: f32) -> Response {
    let margin = egui::Margin {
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
    let resp = ui.add(edit.frame(false));
    field_surface(ui, p, bg, &resp);
    resp
}

pub fn paint_switch(painter: &egui::Painter, center: Pos2, p: &theme::Pal, t: f32) {
    let track = Rect::from_center_size(center, Vec2::new(28., 14.));
    painter.rect_filled(track, theme::RADIUS, theme::mix(p.card_alt, p.mark, t));
    painter.rect_stroke(
        track,
        theme::RADIUS,
        Stroke::new(1., theme::mix(p.border, p.mark, t)),
        StrokeKind::Inside,
    );
    let knob = Rect::from_center_size(center + Vec2::new(14. * t - 7., 0.), Vec2::splat(10.));
    painter.rect_filled(
        knob,
        theme::RADIUS,
        theme::mix(p.text2, theme::contrast_ink(p.mark), t),
    );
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
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(width, 26.), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    let t = anim_bool(ui.ctx(), resp.id.with("fill"), *value, 0.14);
    let h = anim_bool(
        ui.ctx(),
        resp.id.with("hover"),
        resp.hovered() || resp.has_focus(),
        0.12,
    );
    let painter = ui.painter();
    let center = r.left_center() + Vec2::new(11., 0.);
    let square = Rect::from_center_size(center, Vec2::splat(15.));
    let enabled = ui.is_enabled();
    let accent = if enabled { p.accent } else { p.text3 };
    let ink = theme::mix(p.text3, accent, t.max(h));
    painter.rect_filled(r, theme::RADIUS, p.hover.gamma_multiply(h));
    painter.rect_filled(square, theme::RADIUS, theme::mix(p.card, accent, t));
    painter.rect_stroke(
        square,
        theme::RADIUS,
        Stroke::new(1., ink),
        StrokeKind::Inside,
    );
    if t > 0. {
        let tick = [
            center + Vec2::new(-4., 0.),
            center + Vec2::new(-1.25, 2.75),
            center + Vec2::new(4., -3.),
        ];
        painter.add(egui::Shape::line(
            tick.to_vec(),
            Stroke::new(1.8, p.on_accent.gamma_multiply(t)),
        ));
    }
    painter.with_clip_rect(r.intersect(ui.clip_rect())).text(
        r.left_center() + Vec2::new(27., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        if enabled { p.text2 } else { p.text3 },
    );
    if resp.has_focus() {
        painter.rect_stroke(
            r,
            theme::RADIUS,
            Stroke::new(1., p.accent),
            StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Reserve space inside the field so the eye never covers editable text.
pub fn reveal(ui: &mut Ui, p: &Pal, field: Rect, visible: &mut bool) {
    let c = field.right_center() - Vec2::new(17., 0.);
    let r = Rect::from_center_size(c, Vec2::splat(28.));
    let res = ui.interact(r, ui.next_auto_id().with("eye"), Sense::click());
    if res.clicked() {
        *visible = !*visible;
    }
    let label = if *visible {
        "隐藏密码"
    } else {
        "显示密码"
    };
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let painter = ui.painter();
    let hover = action_motion(&res);
    if hover > 0. {
        painter.rect_filled(r, theme::RADIUS, fade(p.hover, hover));
    }
    let color = theme::mix(p.text2, p.text, if *visible { 1. } else { hover });
    let stroke = Stroke::new(1.35, color);
    for sign in [-1., 1.] {
        painter.add(egui::Shape::line(
            (-8..=8)
                .map(|i| {
                    let x = i as f32;
                    c + Vec2::new(x, sign * 5. * (1. - x * x / 64.))
                })
                .collect(),
            stroke,
        ));
    }
    painter.circle_filled(c, 2.2, color);
    if !*visible {
        painter.line_segment([c - Vec2::new(6., 7.), c + Vec2::new(6., 7.)], stroke);
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
}
