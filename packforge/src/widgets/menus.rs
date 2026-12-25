//! 菜单、下拉选择及展开动画。
use super::*;

pub use controls::MENU_ROW;

fn paint_menu_row(
    ui: &Ui,
    p: &Pal,
    res: &Response,
    item: (&str, Option<Ic>, &str),
    selected: bool,
) {
    let (label, ic, hint) = item;
    let row = res.rect.shrink2(egui::vec2(0., 1.));
    let enabled = res.enabled();
    let hot = enabled && (res.hovered() || res.has_focus());
    let t = motion(ui.ctx(), res.id.with("highlight"), hot, 0.12);
    let press = motion(
        ui.ctx(),
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        0.07,
    );
    let painter = ui.painter();
    let y = row.center().y;
    controls::menu_background(ui, p, row, selected, t, press);
    let fg = if !enabled {
        theme::alpha(p.text3, 130)
    } else if selected {
        p.text
    } else {
        theme::mix(p.text2, p.text, t)
    };
    // 有图标的行留出图标槽；没有图标的取值列表文字直接贴左，不再空一列。
    let text_x = if ic.is_some() {
        row.left() + 36.
    } else {
        row.left() + 11.
    };
    if let Some(ic) = ic {
        icon(
            painter,
            Pos2::new(row.left() + 18., y),
            16.,
            ic,
            if !enabled {
                theme::alpha(p.text3, 120)
            } else if selected {
                p.accent
            } else {
                theme::mix(p.text3, p.accent, t)
            },
            1.5,
            p.card,
        );
    }
    let small = theme::ui(11.);
    let reserve = if hint.is_empty() {
        0.
    } else {
        painter
            .text(
                Pos2::new(row.right() - 12., y),
                Align2::RIGHT_CENTER,
                hint,
                small.clone(),
                if enabled {
                    p.text3
                } else {
                    theme::alpha(p.text3, 130)
                },
            )
            .width()
            + 12.
    };
    let right = row.right() - 6. - reserve;
    value_text(ui, p, label, Pos2::new(text_x, y), right, fg);
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

pub fn menu_item(ui: &mut Ui, p: &Pal, label: &str, ic: Option<Ic>, selected: bool) -> Response {
    let (_, res) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), MENU_ROW), Sense::click());
    paint_menu_row(ui, p, &res, (label, ic, ""), selected);
    res
}

/// 菜单 / 弹层里的分组线：两侧内缩 10，上下各留 5，节奏与行高一致。
pub fn menu_separator(ui: &mut Ui, p: &Pal) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 11.), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_max(
            Pos2::new(r.left() + 10., r.center().y - 0.5),
            Pos2::new(r.right() - 10., r.center().y + 0.5),
        ),
        CornerRadius::ZERO,
        p.divider,
    );
}

/// 通用右键菜单：在屏幕坐标 `at` 处弹出一列选项。
///
/// 返回 `(是否还开着, 被点中的下标)`。调用方自己保存「开着」这件事——
/// 菜单的位置是打开那一刻定下的，不能每帧跟着指针走。
/// 点菜单外、按 Esc、选中一项都会收起。
pub fn popup_menu(
    ctx: &Context,
    p: &Pal,
    at: Pos2,
    header: &str,
    items: &[(&str, Option<Ic>, &str)],
) -> (bool, Option<usize>) {
    const W: f32 = 196.0;
    const ROW: f32 = MENU_ROW;
    const HEAD: f32 = 27.0;
    let frame = egui::Frame::popup(&ctx.style());
    let pad = frame.inner_margin.leftf();
    let h = HEAD + items.len() as f32 * ROW + pad * 2.0;
    let screen = ctx.screen_rect();
    // 贴边时往回夹：菜单不能被挤出窗口
    let x = at.x.min(screen.right() - W - 8.0).max(screen.left() + 8.0);
    let y = at.y.min(screen.bottom() - h - 8.0).max(screen.top() + 8.0);
    let mr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(W, h));

    let ui = crate::layout::overlay_ui(ctx, "popup-menu", mr.expand(40.0));
    let painter = ui.painter().clone();
    painter.add(frame.paint(mr - frame.total_margin()));
    painter.text(
        Pos2::new(mr.left() + 12.0, mr.top() + HEAD * 0.5),
        Align2::LEFT_CENTER,
        // 标题只当提示用：超长文件名必须省略，不能顶出弹窗边界
        ellipsize(&ui, header, &theme::ui(10.5), W - 24.0),
        theme::ui(10.5),
        p.text3,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(mr.left() + pad, mr.top() + HEAD),
            Pos2::new(mr.right() - pad, mr.top() + HEAD + 1.0),
        ),
        CornerRadius::ZERO,
        p.divider,
    );

    let mut chosen = None;
    for (i, (label, ic, hint)) in items.iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(mr.left() + pad, mr.top() + HEAD + pad + i as f32 * ROW),
            Vec2::new(mr.width() - pad * 2.0, ROW),
        );
        let resp = ui.interact(row, Id::new(("pmi", i)), Sense::click());
        paint_menu_row(&ui, p, &resp, (*label, *ic, *hint), false);
        if resp.clicked() {
            chosen = Some(i);
        }
    }

    let outside = ctx.input(|i| i.pointer.any_click())
        && ctx
            .pointer_latest_pos()
            .map(|q| !mr.contains(q))
            .unwrap_or(false);
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    (!(outside || esc || chosen.is_some()), chosen)
}

// 触发框与列表共用首列宽度，格式说明不参与主标签的对齐。
fn value_text(ui: &Ui, p: &Pal, label: &str, at: Pos2, right: f32, fg: Color32) {
    let width = (right - at.x).max(0.);
    let pair = label
        .split_once(" · ")
        .map(|(name, detail)| (name.trim(), detail.trim()));
    let title = pair.map_or(label, |(name, _)| name);
    let font = if pair.is_some() {
        theme::semibold(13.)
    } else {
        theme::ui(13.)
    };
    let text = ellipsize(ui, title, &font, width);
    ui.painter().text(at, Align2::LEFT_CENTER, text, font, fg);
    if let Some((_, detail)) = pair {
        let font = theme::ui(12.);
        if width >= 100. {
            let text = ellipsize(ui, detail, &font, width - 68.);
            ui.painter().text(
                at + Vec2::new(68., 0.),
                Align2::LEFT_CENTER,
                text,
                font,
                p.text3,
            );
        }
    }
}

fn menu_arrow(ui: &Ui, r: Rect, color: Color32, phase: f32) {
    let c = r.right_center() - Vec2::new(17., 0.5);
    chevron(ui, c, color, 1. + phase * 2.);
}

pub fn show_dropdown(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    width: f32,
    title: &str,
    height: f32,
    menu: impl FnOnce(&mut Ui),
) -> Response {
    let id = ui.make_persistent_id(key).with("popup");
    #[cfg(feature = "shot")]
    if std::env::var("MIO_OPEN").is_ok_and(|v| v.split(',').any(|x| x.trim() == key)) {
        ui.memory_mut(|m| m.open_popup(id));
    }
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, theme::CONTROL_H), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), title)
    });
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    let phase = motion(ui.ctx(), id.with("arrow"), open, 0.14);
    let hover = action_motion(&resp);
    let text = theme::mix(p.text2, p.accent, hover);
    let header = |ui: &Ui| {
        value_text(
            ui,
            p,
            title,
            r.left_center() + Vec2::new(12., 0.),
            r.right() - 30.,
            p.text,
        );
        menu_arrow(ui, r, text, phase);
    };
    ui.painter().rect_filled(r, theme::RADIUS, p.card);
    field_line(
        ui,
        p,
        r,
        resp.id,
        resp.has_focus(),
        theme::mix(p.field, p.accent, 0.32 * hover),
    );
    header(ui);
    controls::Popup {
        phase,
        id,
        height,
        search: key == "archive-extension",
        card: p.card,
        border: p.border,
    }
    .show(ui, &resp, header, menu);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn choice<V: PartialEq + Copy>(ui: &mut Ui, p: &Pal, key: &str, v: &mut V, all: &[(V, &str)]) {
    let title = all
        .iter()
        .find(|a| a.0 == *v)
        .map(|a| a.1)
        .unwrap_or("自定义");
    let width = ui.available_width();
    let height = all.len().min(8) as f32 * MENU_ROW;
    let selected = all.iter().position(|(value, _)| v == value).unwrap_or(0);
    let id = ui.make_persistent_id(key).with("popup");
    let (cursor, accept) = controls::menu_keyboard(ui, id, selected, all.len());
    show_dropdown(ui, p, key, width, title, height, |ui| {
        for (i, (value, label)) in all.iter().enumerate() {
            let row = menu_item(ui, p, label, None, *v == *value);
            if cursor == Some(i) {
                row.scroll_to_me(None);
                ui.painter().rect_stroke(
                    row.rect.shrink(1.),
                    theme::RADIUS,
                    Stroke::new(1., p.accent),
                    StrokeKind::Inside,
                );
            }
            if row.clicked() || (accept && cursor == Some(i)) {
                *v = *value;
                ui.memory_mut(|m| m.close_popup());
            }
        }
    });
}
