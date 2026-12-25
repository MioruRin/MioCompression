//! 侧栏、标签页与分段选择。
use super::*;

/// 工作区的工具标签，共用统一选中标记和焦点。
pub fn archive_tab(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    index: usize,
    on: bool,
    closable: bool,
) -> (Response, bool) {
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
    let width = (tw + 53.).clamp(112., 213.);
    let tail = if closable { 26. } else { 0. };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width + tail, 34.), Sense::hover());
    let body = rect.with_max_x(rect.right() - tail - if closable { 6. } else { 0. });
    let id = ui.id().with(("archive-tab", index));
    let resp = ui.interact(body, id, Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            on,
            label,
        )
    });
    let h = action_motion(&resp);
    let selected = motion(ui.ctx(), id.with("active"), on, Motion::Control);
    let col = theme::mix(p.text2, p.text, selected.max(h));
    let fill = theme::mix(p.sidebar, p.text, h * 0.045);
    ui.painter()
        .rect_filled(rect, 8, theme::mix(fill, p.bg, selected));
    let title = compact_filename(ui, label, &font, (body.width() - 44.).max(1.));
    icon(
        ui.painter(),
        rect.left_center() + egui::vec2(19., 0.),
        16.,
        Ic::Zip,
        col,
        1.45,
        p.bg,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(34., 0.),
        Align2::LEFT_CENTER,
        &title,
        font,
        col,
    );
    focus_ring(ui, p, &resp);
    let close = closable && {
        let button =
            Rect::from_center_size(rect.right_center() - egui::vec2(17., 0.), Vec2::splat(30.));
        let mut close = pane(ui, id.with("close"), button);
        file_action(&mut close, p, Some(Ic::Close), "关闭归档", 0., false).clicked()
    };
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), close)
}

/// 窗口内的图标按钮（32 见方）：开启用强调短线，未开启悬停浮灰。
pub fn icon_button(sk: &mut crate::layout::Sk, r: Rect, ic: Ic, on: bool, tip: &str) -> bool {
    let id = sk
        .ui
        .id()
        .with(("icon-btn", r.left().to_bits(), r.top().to_bits()));
    let resp = sk.ui.interact(r, id, Sense::click()).on_hover_text(tip);
    let hv = motion(
        sk.ui.ctx(),
        resp.id.with("h"),
        resp.hovered(),
        Motion::Hover,
    );
    let p = sk.pal;
    if on {
        sk.fill(r, theme::RADIUS as f32, theme::mix(p.sidebar, p.text, 0.09));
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
    icon(&sk.painter(), r.center(), 17., ic, color, 1.5, bg);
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
    let hv = motion(
        sk.ui.ctx(),
        resp.id.with("h"),
        resp.hovered(),
        Motion::Hover,
    );
    let selected = motion(sk.ui.ctx(), resp.id.with("selected"), on, Motion::Control);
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
struct RailItem {
    r: Rect,
    label: &'static str,
    ic: Ic,
    count: usize,
    intent: f32,
    on: bool,
}
impl RailItem {
    fn paint(&self, painter: &egui::Painter, c: Color32, opacity: f32) {
        let Self {
            r,
            label,
            ic,
            count,
            intent,
            on,
        } = *self;
        let x = r.left() + 22.;
        animated_icon(
            painter,
            Pos2::new(x, r.center().y),
            19.,
            ic,
            c,
            1.45,
            intent,
        );
        if opacity > 0. {
            painter
                .with_clip_rect(r.intersect(painter.clip_rect()))
                .text(
                    Pos2::new(r.left() + 42., r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    if on {
                        theme::semibold(13.)
                    } else {
                        theme::ui(13.)
                    },
                    fade(c, opacity),
                );
        }
        if count > 0 && opacity > 0. {
            let text = if count > 999 {
                "999+".into()
            } else {
                count.to_string()
            };
            let painter = painter.with_clip_rect(r.intersect(painter.clip_rect()));
            let w = (text.len() as f32 * 6.5 + 10.).max(20.);
            let badge = Rect::from_center_size(
                r.right_center() - egui::vec2(10. + w / 2., 0.),
                egui::vec2(w, 18.),
            );
            painter.rect_filled(
                badge,
                6,
                fade(theme::alpha(c, if on { 21 } else { 13 }), opacity),
            );
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                text,
                theme::ui(11.5),
                fade(c, opacity),
            );
        } else if count > 0 {
            painter.circle_filled(r.right_top() + egui::vec2(-8., 8.), 2.5, c);
        }
    }
}

/// Page markers travel only within a contiguous group. Commands do not
/// participate in selection, even when drawn on the same rail.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum RailRole {
    Work,
    Library,
    Settings,
}

pub fn selection(p: &Pal, tile: Rect, t: f32) -> egui::Shape {
    let shade = theme::surface_shade(p.sidebar);
    let face = theme::mix(
        theme::mix(p.sidebar, p.card, 0.94),
        theme::mix(p.sidebar, p.text, 0.106),
        shade,
    );
    let fill = theme::mix(face, p.accent, 0.055 * theme::accent_strength(p.mark));
    let blur = egui::epaint::Shadow {
        offset: [0, 1],
        blur: 4,
        spread: 0,
        color: fade(theme::alpha(p.shadow, (16. + 24. * shade) as u8), t),
    };
    egui::Shape::Vec(vec![
        blur.as_shape(tile, 8).into(),
        egui::Shape::rect_filled(tile, 8, fade(fill, t)),
        egui::Shape::rect_stroke(
            tile,
            8,
            Stroke::new(1., fade(theme::alpha(p.text, (10. + 5. * shade) as u8), t)),
            StrokeKind::Inside,
        ),
    ])
}

pub struct NavRail<'a> {
    p: &'a Pal,
    opacity: f32,
    active: RailRole,
    underlay: egui::layers::ShapeIdx,
}
impl<'a> NavRail<'a> {
    pub fn new(ui: &Ui, p: &'a Pal, opacity: f32, active: RailRole) -> Self {
        Self {
            p,
            opacity,
            active,
            underlay: ui.painter().add(egui::Shape::Noop),
        }
    }

    pub fn item(
        &self,
        ui: &mut Ui,
        role: RailRole,
        label: &'static str,
        ic: Ic,
        on: bool,
        count: usize,
    ) -> bool {
        let p = self.p;
        let (r, res) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), RAIL_ROW), Sense::click());
        res.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                on,
                label,
            )
        });
        let hover = action_motion(&res);
        let group = Id::new(("main-rail", role));
        let t = motion(
            ui.ctx(),
            group.with("visibility"),
            self.active == role,
            Motion::Control,
        );
        if !on {
            ui.painter()
                .rect_filled(r, theme::RADIUS, fade(p.hover, hover));
        }
        let local = if role == RailRole::Settings { t } else { 0. };
        if local > 0. {
            ui.painter().add(selection(p, r, local));
        }
        if on && matches!(role, RailRole::Work | RailRole::Library) {
            let tile = slide_rect(ui.ctx(), group, label, ui.max_rect().min, r);
            ui.painter().set(self.underlay, selection(p, tile, t));
        }
        let item = RailItem {
            r,
            label,
            ic,
            count,
            intent: icon_intent(&res),
            on,
        };
        item.paint(
            ui.painter(),
            theme::mix(p.text2, p.text, if on { 1. } else { hover }),
            self.opacity,
        );
        focus_ring(ui, p, &res);
        let res = if self.opacity < 0.9 {
            res.on_hover_text(if count == 0 {
                label.to_owned()
            } else {
                format!("{label}  ·  {count} 项")
            })
        } else {
            res
        };
        res.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }
    pub fn footer(&self, ui: &mut Ui, settings_on: bool) -> (bool, bool) {
        let size = ui.available_width();
        // The button first clears the settings icon horizontally, then
        // descends alongside the label as the rail opens. Keep both hits disjoint.
        let travel = egui::remap_clamp(size, 90.0..=144.0, 0.0..=1.0);
        let (area, _) = ui.allocate_exact_size(
            egui::vec2(size, RAIL_ROW + (RAIL_ROW + 6.) * (1. - travel)),
            Sense::hover(),
        );
        let row = Rect::from_min_size(
            area.left_bottom() - egui::vec2(0., RAIL_ROW),
            egui::vec2((size - RAIL_ROW - 6.).max(44.), RAIL_ROW),
        );
        let mut slot = pane(ui, "rail-settings", row);
        let open = self.item(
            &mut slot,
            RailRole::Settings,
            "设置",
            Ic::Gear,
            settings_on,
            0,
        );
        let bw = RAIL_ROW + 4. * (1. - travel);
        let btn = area
            .with_min_x(area.right() - bw)
            .with_max_y(area.top() + RAIL_ROW);
        let hit = ui.interact(btn, ui.id().with("toggle-theme"), Sense::click());
        let p = self.p;
        let (ic, tip) = if p.dark {
            (Ic::Sun, "切换到浅色模式")
        } else {
            (Ic::Moon, "切换到深色模式")
        };
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tip)
        });
        let h = action_motion(&hit);
        let face = Rect::from_center_size(btn.center(), Vec2::splat(34. - press_motion(&hit) * 2.));
        ui.painter()
            .rect_filled(face, 8, theme::mix(p.sidebar, p.text, h * 0.075));
        animated_icon(
            ui.painter(),
            face.center(),
            18.,
            ic,
            theme::mix(p.text2, p.text, h),
            1.5,
            icon_intent(&hit),
        );
        focus_ring(ui, p, &hit);
        (
            open,
            hit.on_hover_text(tip)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked(),
        )
    }
}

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
        tile.translate(egui::vec2(0., 1.)),
        theme::RADIUS - 2,
        theme::alpha(p.shadow, 16),
    );
    painter.rect_filled(
        tile,
        theme::RADIUS - 2,
        if p.dark {
            theme::mix(p.card, p.text, 0.12)
        } else {
            p.card
        },
    );
    painter.rect_stroke(
        tile,
        theme::RADIUS - 2,
        Stroke::new(
            controls::hairline_width(ui),
            theme::mix(p.divider, p.mark, 0.06),
        ),
        StrokeKind::Inside,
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

pub fn segmented_choice(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    options: &[&str],
    selected: usize,
    cell_w: Option<f32>,
) -> Option<usize> {
    option_strip(ui, p, key, options, selected, cell_w, StripKind::Choice)
}

pub fn page_tabs(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    options: &[&str],
    selected: usize,
    cell_w: Option<f32>,
) -> Option<usize> {
    option_strip(ui, p, key, options, selected, cell_w, StripKind::Tabs)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StripKind {
    Choice,
    Tabs,
}

fn option_strip(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    options: &[&str],
    selected: usize,
    cell_w: Option<f32>,
    kind: StripKind,
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let avail = ui.available_width().max(0.);
    let w = cell_w.map_or(avail, |c| (c * options.len() as f32).min(avail));
    let (inner, _) = ui.allocate_exact_size(Vec2::new(w, theme::CONTROL_H), Sense::hover());
    let choice = kind == StripKind::Choice;
    if choice {
        ui.painter().rect_filled(
            inner,
            theme::RADIUS,
            theme::mix(p.surface, p.text, if p.dark { 0.060 } else { 0.036 }),
        );
    }
    let cell_w = inner.width() / options.len() as f32;
    if choice {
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
        let h = motion(
            ui.ctx(),
            resp.id.with("h"),
            resp.hovered() && !on,
            Motion::Hover,
        );
        if choice {
            segment_surface(ui, p, &resp, on, h);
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
            (theme::semibold(13.), if choice { p.accent } else { p.text })
        } else {
            (theme::ui(13.), theme::mix(p.text2, p.text, h))
        };
        {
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
