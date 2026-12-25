//! 侧栏、标签页与分段选择。
use super::*;

/// 工作区的工具标签，共用统一选中标记和焦点。
pub fn tool_tab(
    ui: &mut Ui,
    p: &Pal,
    index: usize,
    selected: bool,
    width: f32,
    item: (Ic, &str, &str),
) -> bool {
    let (ic, title, detail) = item;
    let (r, res) = ui.allocate_exact_size(egui::vec2(width, 38.), Sense::click());
    let paint = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let active = selected || res.hovered() || res.has_focus();
    let color = if active { p.accent } else { p.text2 };
    let x = r.center().x - 38.;
    icon(
        &paint,
        egui::pos2(x + 8., r.center().y),
        16.,
        ic,
        color,
        1.65,
        p.surface,
    );
    paint.text(
        egui::pos2(x + 23., r.center().y),
        Align2::LEFT_CENTER,
        title,
        if active {
            theme::semibold(13.)
        } else {
            theme::ui(13.)
        },
        color,
    );
    if selected {
        let line = egui::Rect::from_min_size(egui::pos2(x, r.bottom() - 2.), egui::vec2(75., 2.));
        sliding_line(
            ui,
            ui.id().with("tools-line"),
            index,
            ui.min_rect().min,
            line,
            p.mark,
        );
    } else if active {
        paint.hline(x..=x + 75., r.bottom() - 1., egui::Stroke::new(1., color));
    }
    focus_ring(ui, p, &res);
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(detail)
        .clicked()
}
/// 二级工具带 / 标签行上的文字切换钮：无底，选中用强调色文字 + 2px 下划线。
pub fn archive_tab(ui: &mut Ui, p: &Pal, label: &str, index: usize, on: bool) -> Response {
    let font = if on {
        theme::semibold(13.)
    } else {
        theme::ui(13.)
    };
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(13.), p.text)
        .size()
        .x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(tw + 20., 32.), Sense::click());
    let h = motion(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.12);
    let col = theme::mix(p.text2, p.text, if on { 1. } else { h });
    if !on {
        ui.painter().rect_filled(r, theme::RADIUS, fade(p.hover, h));
    }
    ui.painter().text(
        r.center() - Vec2::new(0., if on { 1. } else { 0. }),
        Align2::CENTER_CENTER,
        label,
        font,
        col,
    );
    if on {
        let mark =
            Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 2.), Vec2::new(tw, 2.));
        sliding_line(
            ui,
            ui.id().with("archive-tabs"),
            index,
            ui.min_rect().min,
            mark,
            p.mark,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 窗口内的图标按钮（32 见方）：开启用强调短线，未开启悬停浮灰。
pub fn icon_button(sk: &mut crate::layout::Sk, r: Rect, ic: Ic, on: bool, tip: &str) -> bool {
    let id = sk
        .ui
        .id()
        .with(("icon-btn", r.left().to_bits(), r.top().to_bits()));
    let resp = sk.ui.interact(r, id, Sense::click()).on_hover_text(tip);
    let hv = anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    let p = sk.pal;
    if on {
        sk.fill(
            Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 2.), Vec2::new(14., 2.)),
            0.,
            p.accent,
        );
    } else if hv > 0.001 {
        sk.fill(
            r,
            theme::RADIUS as f32,
            theme::alpha(p.text, (15.0 * hv) as u8),
        );
    }
    let (color, bg) = if on {
        (p.accent, p.bg)
    } else {
        (p.text3, p.bg)
    };
    icon(&sk.painter(), r.center(), 15.0, ic, color, 1.8, bg);
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 分段控件格子（列表 / 网格视图切换）：只画图标，选中动画由外层滑块承担。
pub fn seg_cell(sk: &mut crate::layout::Sk, r: Rect, ic: Ic, on: bool, tip: &str) -> bool {
    let rr = r.shrink(2.0);
    let id = sk
        .ui
        .id()
        .with(("seg", r.left().to_bits(), r.top().to_bits()));
    let resp = sk.ui.interact(rr, id, Sense::click()).on_hover_text(tip);
    let hv = motion(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let selected = motion(sk.ui.ctx(), resp.id.with("selected"), on, 0.16);
    sk.fill(
        rr,
        theme::RADIUS as f32,
        theme::alpha(sk.pal.text, (12. * hv * (1. - selected)) as u8),
    );
    sk.icon(
        rr.center(),
        13.0,
        ic,
        theme::mix(sk.pal.text3, sk.pal.text, selected.max(hv)),
        1.7,
        sk.pal.card_alt,
    );
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// The reserved layer keeps the moving background behind all labels and icons.
pub fn nav_item(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Ic,
    layer: Option<egui::layers::ShapeIdx>,
    opacity: f32,
    count: usize,
) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.), Sense::click());
    let hover = motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    let selected = motion(ui.ctx(), res.id.with("selected"), layer.is_some(), 0.16);
    ui.painter()
        .rect_filled(r, theme::RADIUS, fade(p.hover, hover * (1. - selected)));
    if let Some(slot) = layer {
        let moving = slide_rect(ui.ctx(), Id::new("main-rail-marker"), label, Pos2::ZERO, r);
        let mark = Rect::from_center_size(
            Pos2::new(moving.left() + 2., moving.center().y),
            Vec2::new(3., 18.),
        );
        ui.painter().set(
            slot,
            egui::Shape::Vec(vec![
                egui::Shape::rect_filled(moving, theme::RADIUS, theme::mix(p.bg, p.card, 0.82)),
                egui::Shape::rect_filled(mark, 0, p.mark),
            ]),
        );
    }
    let c = theme::mix(p.text2, p.accent, selected);
    icon(
        ui.painter(),
        Pos2::new(r.left() + 22., r.center().y),
        20.,
        ic,
        c,
        1.6,
        p.bg,
    );
    if opacity > 0. {
        ui.painter().with_clip_rect(r).text(
            Pos2::new(r.left() + 44., r.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::semibold(14.),
            fade(theme::mix(p.text2, p.text, selected), opacity),
        );
    }
    if count > 0 && opacity > 0. {
        let text = if count > 999 {
            "999+".into()
        } else {
            count.to_string()
        };
        ui.painter().with_clip_rect(r).text(
            r.right_center() - egui::vec2(10., 0.),
            Align2::RIGHT_CENTER,
            text,
            theme::mono(12.),
            fade(p.text2, opacity),
        );
    } else if count > 0 {
        ui.painter()
            .circle_filled(r.right_top() + egui::vec2(-8., 8.), 2.5, p.accent);
    }
    focus_ring(ui, p, &res);
    let tip = if count == 0 {
        label.to_string()
    } else {
        format!("{label}  ·  {count} 项")
    };
    res.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// 以格为单位滑动，滚动面板、改变窗口宽度时跟随当前布局。
/// 自定义参数没有选中档位，重新选中时直接落在目标格。
pub fn segment_indicator(
    ui: &Ui,
    p: &Pal,
    key: &str,
    group: Rect,
    unit: f32,
    count: usize,
    selected: usize,
) {
    if selected >= count || unit <= 6. {
        return;
    }
    let left = group.left() + unit * selected as f32;
    let right = if selected + 1 == count {
        group.right()
    } else {
        left + unit
    };
    let cell = group.with_min_x(left).with_max_x(right);
    let tile = slide_rect(
        ui.ctx(),
        ui.id().with(("segment", key, count)),
        selected,
        group.min,
        cell,
    )
    .shrink(3.);
    let painter = ui.painter().with_clip_rect(group);
    painter.rect_filled(
        tile,
        theme::RADIUS,
        theme::mix(p.card, p.mark, if p.dark { 0.15 } else { 0.10 }),
    );
    painter.rect_filled(
        Rect::from_min_size(
            tile.min + egui::vec2(0., 5.),
            egui::vec2(2.5, tile.height() - 10.),
        ),
        0,
        p.mark,
    );
}

pub fn segment_surface(ui: &Ui, p: &Pal, resp: &Response, on: bool, h: f32) {
    let tile = resp.rect.shrink(3.);
    if !on && h > 0. {
        ui.painter()
            .rect_filled(tile, theme::RADIUS, theme::alpha(p.text, (14. * h) as u8));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            tile,
            theme::RADIUS,
            Stroke::new(1., p.accent),
            StrokeKind::Inside,
        );
    }
}

pub fn segmented_ex(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    options: &[&str],
    selected: usize,
    cell_w: Option<f32>,
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let avail = ui.available_width().max(0.);
    let w = cell_w.map_or(avail, |c| (c * options.len() as f32).min(avail));
    let (inner, _) = ui.allocate_exact_size(Vec2::new(w, 34.), Sense::hover());
    let preference = matches!(key, "level" | "tool-format");
    if preference {
        ui.painter().rect_filled(inner, theme::RADIUS, p.card);
    }
    let cell_w = inner.width() / options.len() as f32;
    if preference {
        segment_indicator(ui, p, key, inner, cell_w, options.len(), selected);
    }
    let mut out = None;
    for (i, label) in options.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(inner.left() + i as f32 * cell_w, inner.top()),
            Vec2::new(cell_w, inner.height()),
        );
        let id = ui.id().with((key, i));
        let resp = ui.interact(cell, id, Sense::click());
        let on = i == selected;
        let h = motion(ui.ctx(), resp.id.with("h"), resp.hovered() && !on, 0.12);
        if preference {
            segment_surface(ui, p, &resp, on, h);
        } else if key == "assoc-tab" {
            let pos = Pos2::new(cell.left(), cell.center().y);
            let font = if on {
                theme::semibold(12.5)
            } else {
                theme::ui(12.5)
            };
            let color = if on {
                p.accent
            } else {
                theme::mix(p.text3, p.text, h)
            };
            let text = ui
                .painter()
                .text(pos, Align2::LEFT_CENTER, *label, font, color);
            if on {
                let line = Rect::from_min_size(
                    Pos2::new(text.left(), cell.bottom() - 3.),
                    Vec2::new(text.width(), 2.),
                );
                sliding_line(ui, ui.id().with(key), i, inner.min, line, color);
            } else if resp.has_focus() {
                ui.painter()
                    .hline(text.x_range(), cell.bottom() - 2., Stroke::new(1., color));
            }
        } else if on || resp.has_focus() {
            let mark = Rect::from_center_size(
                Pos2::new(cell.center().x, cell.bottom() - 2.),
                Vec2::new(cell.width().min(40.), if on { 2. } else { 1. }),
            );
            if on {
                sliding_line(ui, ui.id().with(key), i, inner.min, mark, p.mark);
            } else {
                ui.painter().rect_filled(mark, 0, p.text2);
            }
        }
        let (font, col) = if on {
            (theme::semibold(13.), p.text)
        } else {
            (theme::ui(13.), theme::mix(p.text2, p.text, h))
        };
        if key != "assoc-tab" {
            ui.painter()
                .text(cell.center(), Align2::CENTER_CENTER, *label, font, col);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !on {
            out = Some(i);
        }
    }
    out
}
