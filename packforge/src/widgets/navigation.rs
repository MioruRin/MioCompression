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
    let tw = ui.painter().text_width(label, &theme::semibold(13.));
    let width = (tw + 53.).clamp(112., 213.);
    let tail = if closable { 26. } else { 0. };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width + tail, 34.), Sense::hover());
    let body = rect.with_max_x(rect.right() - tail - if closable { 6. } else { 0. });
    let id = ui.id().with(("archive-tab", index));
    let resp = ui.interact(body, id, Sense::click());
    resp.widget_info(|| {
        mioui::WidgetInfo::selected(
            mioui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            on,
            label,
        )
    });
    let state = Feedback::for_response(&resp, on);
    let col = theme::mix(p.text2, p.text, state.selection.max(state.hover));
    state.paint(ui.painter(), p, rect, SurfaceRole::Tab);
    let title = compact_filename(ui, label, &font, (body.width() - 44.).max(1.));
    icon(
        ui.painter(),
        rect.left_center() + mioui::vec2(19., 0.),
        16.,
        Ic::Zip,
        col,
        1.45,
        p.bg,
    );
    ui.painter().text(
        rect.left_center() + mioui::vec2(34., 0.),
        Align2::LEFT_CENTER,
        &title,
        font,
        col,
    );
    let close = closable && {
        let button =
            Rect::from_center_size(rect.right_center() - mioui::vec2(17., 0.), Vec2::splat(30.));
        let mut close = pane(ui, id.with("close"), button);
        file_action(&mut close, p, Some(Ic::Close), "关闭归档", 0., false).clicked()
    };
    (resp.on_hover_cursor(mioui::CursorIcon::PointingHand), close)
}

/// 窗口内的图标按钮（32 见方）：开启用强调短线，未开启悬停浮灰。
pub fn icon_button(sk: &mut crate::layout::Sk, r: Rect, ic: Ic, on: bool, tip: &str) -> bool {
    let id = sk
        .ui
        .id()
        .with(("icon-btn", r.left().to_bits(), r.top().to_bits()));
    let resp = sk.ui.interact(r, id, Sense::click()).on_hover_text(tip);
    let p = sk.pal;
    Feedback::for_response(&resp, on).paint(&sk.painter(), p, r, SurfaceRole::Mode);
    let (color, bg) = if on {
        (p.accent, p.bg)
    } else {
        (p.text3, p.bg)
    };
    icon(&sk.painter(), r.center(), 17., ic, color, 1.5, bg);
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(mioui::CursorIcon::PointingHand);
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
    let state = Feedback::for_response(&resp, on);
    hover_surface(
        &sk.painter(),
        sk.pal,
        rr,
        state.hover * (1. - state.selection),
    );
    sk.icon(
        rr.center(),
        13.0,
        ic,
        theme::mix(sk.pal.text3, sk.pal.text, state.selection.max(state.hover)),
        1.7,
        sk.pal.card_alt,
    );
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(mioui::CursorIcon::PointingHand);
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
    fn paint(&self, painter: &mioui::Painter, c: Color32, opacity: f32) {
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
                r.right_center() - mioui::vec2(10. + w / 2., 0.),
                mioui::vec2(w, 18.),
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
            painter.circle_filled(r.right_top() + mioui::vec2(-8., 8.), 2.5, c);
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

pub struct NavRail<'a> {
    p: &'a Pal,
    opacity: f32,
    active: RailRole,
    underlay: mioui::layers::ShapeIdx,
}
impl<'a> NavRail<'a> {
    pub fn new(ui: &Ui, p: &'a Pal, opacity: f32, active: RailRole) -> Self {
        Self {
            p,
            opacity,
            active,
            underlay: ui.painter().add(mioui::Shape::Noop),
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
            mioui::WidgetInfo::selected(
                mioui::WidgetType::SelectableLabel,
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
            hover_surface(ui.painter(), p, r, hover);
        }
        let local = if role == RailRole::Settings { t } else { 0. };
        if local > 0. {
            ui.painter()
                .add(selection(p, r, local, ui.ctx().pixels_per_point()));
        }
        if on && matches!(role, RailRole::Work | RailRole::Library) {
            let tile = slide_rect(ui.ctx(), group, label, ui.max_rect().min, r);
            ui.painter().set(
                self.underlay,
                selection(p, tile, t, ui.ctx().pixels_per_point()),
            );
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
        res.on_hover_cursor(mioui::CursorIcon::PointingHand)
            .clicked()
    }
    pub fn footer(&self, ui: &mut Ui, settings_on: bool) -> (bool, bool) {
        let size = ui.available_width();
        // The button first clears the settings icon horizontally, then
        // descends alongside the label as the rail opens. Keep both hits disjoint.
        let travel = mioui::remap_clamp(size, 90.0..=144.0, 0.0..=1.0);
        let (area, _) = ui.allocate_exact_size(
            mioui::vec2(size, RAIL_ROW + (RAIL_ROW + 6.) * (1. - travel)),
            Sense::hover(),
        );
        let row = Rect::from_min_size(
            area.left_bottom() - mioui::vec2(0., RAIL_ROW),
            mioui::vec2((size - RAIL_ROW - 6.).max(44.), RAIL_ROW),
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
            mioui::WidgetInfo::labeled(mioui::WidgetType::Button, ui.is_enabled(), tip)
        });
        let h = action_motion(&hit);
        let face = Rect::from_center_size(btn.center(), Vec2::splat(34. - press_motion(&hit) * 2.));
        ui.painter().rect_filled(face, 8, fade(p.text, h * 0.075));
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
                .on_hover_cursor(mioui::CursorIcon::PointingHand)
                .clicked(),
        )
    }
}
