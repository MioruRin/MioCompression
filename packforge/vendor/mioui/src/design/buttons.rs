//! 所有按钮、工具栏操作、行内动作与焦点轮廓。
use crate::design::{
    self as controls,
    icons::{animated_icon, Ic},
    motion::{icon_intent, state as motion, Motion},
    theme, underline, Pal,
};
use crate::*;
/// 给颜色套一个 0..1 的透明度系数（保留原 alpha 比例）。
pub fn fade(c: Color32, t: f32) -> Color32 {
    c.gamma_multiply(t.clamp(0., 1.))
}

pub fn action_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("text-action"),
        resp.enabled() && (resp.hovered() || resp.has_focus()),
        Motion::Hover,
    ) * (1. - 0.28 * press_motion(resp))
}
pub fn press_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("press"),
        resp.enabled() && resp.is_pointer_button_down_on(),
        Motion::Press,
    )
}

/// 按钮语义：唯一一套填充、描边、文字色规则。
/// 主窗口（Sk::button / Sk::mbtn）与任务窗口（widgets::button）共用同一内核。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    /// 强调色实心：每个操作区最多一颗
    Primary,
    /// 浅底 + 描边：弹窗次键、卡片内次要按钮
    Secondary,
    /// 无底无框，悬停才浮底色：工具栏、行内动作
    Ghost,
    /// 不可撤销操作：以文字和轻量悬停作为提示，保留安全返回操作的主次关系
    Danger,
}

pub struct ButtonState {
    pub hover: f32,
    pub press: f32,
    pub intent: f32,
    pub enabled: bool,
}

/// 按钮绘制内核。只画视觉，不处理交互与命中区。
pub fn paint_button(
    painter: &crate::Painter,
    r: Rect,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    kind: BtnKind,
    state: ButtonState,
) {
    let ButtonState {
        hover,
        press,
        intent,
        enabled,
    } = state;
    let radius = theme::RADIUS;
    let (bg, bd, fg) = if !enabled {
        match kind {
            BtnKind::Primary => (p.accent_dim, p.accent_dim, theme::alpha(p.text3, 170)),
            BtnKind::Secondary => (p.card_alt, Color32::TRANSPARENT, theme::alpha(p.text3, 170)),
            BtnKind::Ghost => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                theme::alpha(p.text3, 150),
            ),
            BtnKind::Danger => (
                theme::alpha(p.err, 70),
                theme::alpha(p.err, 70),
                theme::alpha(p.text3, 170),
            ),
        }
    } else {
        match kind {
            BtnKind::Primary => {
                let fill = theme::mix(
                    theme::mix(p.primary, p.primary_ink, hover * 0.055),
                    p.accent_pressed(),
                    press,
                );
                (fill, fill, p.primary_ink)
            }
            BtnKind::Secondary => {
                let fill = theme::mix(p.card, p.hover_strong, press.max(hover * 0.6));
                (fill, theme::mix(p.border, p.text3, hover * 0.4), p.text)
            }
            BtnKind::Ghost => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                theme::mix(p.text2, p.accent, hover),
            ),
            BtnKind::Danger => {
                let fill = p.danger_fill(press, hover);
                (fill, Color32::TRANSPARENT, p.err)
            }
        }
    };
    let stroke = if bd == Color32::TRANSPARENT {
        Stroke::NONE
    } else {
        Stroke::new(1. / painter.pixels_per_point().max(1.), bd)
    };
    if enabled && matches!(kind, BtnKind::Primary | BtnKind::Secondary) {
        let surface = controls::Elevation::Card
            .interactive(p, bg, painter.pixels_per_point(), hover, press)
            .corner_radius(radius)
            .stroke(stroke);
        painter.add(surface.paint(r));
    } else if bg.a() > 0 || stroke.color.a() > 0 {
        painter.rect(r, radius, bg, stroke, StrokeKind::Inside);
    }
    let font = match kind {
        BtnKind::Primary => theme::semibold(14.),
        _ => theme::ui(13.),
    };
    let galley = painter.layout_label(label, font, fg);
    let tw = galley.size().x;
    let iw = if ic.is_some() { 23.0 } else { 0.0 };
    let left = r.center().x - (tw + iw) / 2.0;
    if let Some(i) = ic {
        let tint = match kind {
            BtnKind::Primary | BtnKind::Danger => fg,
            BtnKind::Secondary if enabled => p.text2,
            _ if enabled => p.accent,
            _ => theme::alpha(p.text3, 160),
        };
        animated_icon(
            painter,
            Pos2::new(left + 8., r.center().y),
            16.,
            i,
            tint,
            1.4,
            intent,
        );
    }
    if kind == BtnKind::Ghost && enabled {
        underline(
            painter,
            Rect::from_center_size(Pos2::new(left + iw + tw / 2., r.center().y), galley.size()),
            p.accent,
            hover,
        );
    }
    painter.galley(
        Pos2::new(left + iw, r.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
}

/// 图标 + 文字的行内 ghost 动作（工具栏 / 标签行 / 归档工具栏共用）。
pub fn ghost_action_at(
    ui: &mut Ui,
    r: Rect,
    p: &Pal,
    ic: Ic,
    label: &str,
    danger: bool,
    enabled: bool,
) -> Response {
    let id = ui
        .id()
        .with((r.left().to_bits(), r.top().to_bits(), r.width().to_bits()));
    let resp = ui.interact(
        r,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let h = if enabled { action_motion(&resp) } else { 0. };
    let color = if !enabled {
        theme::alpha(p.text3, 140)
    } else if danger {
        theme::mix(p.text2, p.err, h)
    } else {
        theme::mix(p.text2, p.accent, h)
    };
    let hot = if danger { p.err } else { p.accent };
    ui.painter().rect_filled(
        r,
        theme::RADIUS,
        theme::alpha(hot, (h * if p.dark { 24. } else { 16. }) as u8),
    );
    focus_ring(ui, p, &resp);
    animated_icon(
        ui.painter(),
        r.left_center() + Vec2::new(18., 0.),
        16.,
        ic,
        color,
        1.5,
        icon_intent(&resp),
    );
    ui.painter().label(
        r.left_center() + Vec2::new(32., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        color,
    );
    if enabled {
        resp.on_hover_cursor(crate::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn focus_ring(ui: &Ui, p: &Pal, response: &Response) {
    if response.has_focus() && response.enabled() {
        super::feedback::focus(ui.painter(), p, response.rect);
    }
}

/// A labelled, keyboard-focusable action at a known location in an illustration or sheet.
pub fn button_at(
    ui: &Ui,
    p: &Pal,
    r: Rect,
    id: Id,
    label: &str,
    ic: Ic,
    kind: BtnKind,
) -> Response {
    let hit = ui.interact(r, id, Sense::click());
    hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    paint_button(
        ui.painter(),
        r,
        p,
        label,
        Some(ic),
        kind,
        ButtonState {
            hover: action_motion(&hit),
            press: press_motion(&hit),
            intent: icon_intent(&hit),
            enabled: ui.is_enabled(),
        },
    );
    focus_ring(ui, p, &hit);
    if ui.is_enabled() {
        hit.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        hit
    }
}

/// 行内文字链接（表单里的「从密码库选择」「填入匹配密码」）：和 field_label 同字号，
/// 只用强调色区分可点，悬停加深并浮出下划线。
pub fn inline_link(ui: &mut Ui, p: &Pal, label: &str) -> Response {
    let font = theme::ui(13.);
    let w = ui.painter().text_width(label, &font);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w + 4., 24.), Sense::click());
    let h = action_motion(&resp);
    let text = ui.painter().text(
        r.left_center() + crate::vec2(2., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        theme::mix(p.accent, p.accent_hover, h),
    );
    underline(ui.painter(), text, p.accent, h);
    resp.on_hover_cursor(crate::CursorIcon::PointingHand)
}

pub fn primary_action(
    ui: &mut Ui,
    p: &Pal,
    r: Rect,
    title: &str,
    hotkey: &str,
    hint: String,
    reason: Option<&str>,
) -> bool {
    let active = reason.is_none();
    let sense = if active {
        Sense::click()
    } else {
        Sense::hover()
    };
    let hit = ui.interact(r, ui.id().with("start"), sense);
    hit.widget_info(|| crate::WidgetInfo::labeled(crate::WidgetType::Button, active, title));
    let bg = if active {
        theme::mix(
            p.primary,
            p.primary_ink,
            0.055 * action_motion(&hit) + 0.075 * press_motion(&hit),
        )
    } else {
        theme::mix(p.panel(), p.text, 0.042)
    };
    let ink = if active { p.primary_ink } else { p.text3 };
    if active {
        ui.painter().add(
            controls::Elevation::Card
                .interactive(
                    p,
                    bg,
                    ui.ctx().pixels_per_point(),
                    action_motion(&hit),
                    press_motion(&hit),
                )
                .corner_radius(theme::RADIUS)
                .stroke(Stroke::NONE)
                .paint(r),
        );
    } else {
        ui.painter().rect_filled(r, theme::RADIUS, bg);
    }
    animated_icon(
        ui.painter(),
        r.left_center() + Vec2::new(22., 0.),
        16.,
        Ic::Play,
        ink,
        1.5,
        if active { icon_intent(&hit) } else { 0. },
    );
    let painted = ui.painter().label(
        r.left_center() + crate::vec2(40., 0.),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(14.),
        ink,
    );
    let hint_font = theme::ui(11.5);
    let key = ui
        .painter()
        .layout_label(hotkey, hint_font, theme::mix(ink, bg, 0.14));
    let w = key.size().x + 16.;
    if r.right() - painted.right() > w + 24. {
        let cap = Rect::from_center_size(
            r.right_center() - Vec2::new(12. + w / 2., 0.),
            Vec2::new(w, 21.),
        );
        ui.painter().rect_filled(
            cap,
            5,
            theme::mix(bg, ink, if active { 0.115 } else { 0.055 }),
        );
        ui.painter()
            .galley(cap.center() - key.size() * 0.5, key, ink);
    }
    if let Some(why) = reason {
        hit.on_hover_text(why);
        false
    } else {
        if hit.has_focus() {
            ui.painter().rect_stroke(
                r.shrink(3.),
                theme::RADIUS,
                Stroke::new(1., ink),
                crate::StrokeKind::Inside,
            );
        }
        hit.on_hover_text(hint)
            .on_hover_cursor(crate::CursorIcon::PointingHand)
            .clicked()
    }
}

pub fn quick_start(ui: &mut Ui, p: &Pal, enabled: bool) -> Response {
    controls::start_button(
        ui,
        enabled,
        if enabled { p.primary } else { p.accent_dim },
        if enabled { p.primary_ink } else { p.text3 },
        theme::semibold(14.),
    )
}
pub fn button(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    primary: bool,
    enabled: bool,
    height: f32,
) -> Response {
    let kind = if primary {
        BtnKind::Primary
    } else {
        BtnKind::Ghost
    };
    button_ex(ui, p, label, ic, kind, enabled, height)
}

/// 指定语义的按钮入口：需要描边次键（Secondary）或危险确认（Danger）时用它。
pub fn button_ex(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    kind: BtnKind,
    enabled: bool,
    height: f32,
) -> Response {
    let primary = kind == BtnKind::Primary;
    let font = match kind {
        BtnKind::Primary => theme::semibold(14.),
        _ => theme::ui(13.),
    };
    let galley_w = ui.painter().text_width(label, &font);
    let icon_w = if ic.is_some() { 23.0 } else { 0.0 };
    let min_w = if primary {
        112.0
    } else if kind == BtnKind::Secondary {
        84.0
    } else {
        72.0
    };
    let w = (galley_w + icon_w + 36.0).max(min_w);
    let (slot, resp) = ui.allocate_exact_size(
        Vec2::new(w, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let t = action_motion(&resp);
    let press = if enabled { press_motion(&resp) } else { 0. };
    paint_button(
        ui.painter(),
        slot,
        p,
        label,
        ic,
        kind,
        ButtonState {
            hover: t,
            intent: if enabled && ic.is_some() {
                icon_intent(&resp)
            } else {
                0.
            },
            press,
            enabled,
        },
    );
    if enabled {
        if resp.has_focus() && kind != BtnKind::Ghost {
            ui.painter().hline(
                slot.x_range(),
                slot.bottom() - 1.,
                Stroke::new(1., p.accent),
            );
        }
        resp.on_hover_cursor(crate::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 可点的筛选胶囊（任务窗口「只看失败」之类）。
/// 未选中是灰字透明底，选中后染上对应语义色，一眼能看出筛选生效了。
pub fn chip_button(ui: &mut Ui, p: &Pal, text: &str, color: Color32, on: bool) -> Response {
    let font = theme::ui(11.0);
    let tw = ui.painter().text_width(text, &font);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 20.0, 22.0), Sense::click());
    let h = motion(ui.ctx(), resp.id.with("h"), resp.hovered(), Motion::Hover);
    let painter = ui.painter().clone();
    if on || resp.has_focus() {
        painter.hline(
            rect.shrink(8.).x_range(),
            rect.bottom() - 1.,
            Stroke::new(2., color),
        );
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        if on {
            color
        } else {
            theme::mix(p.text3, p.text2, h)
        },
    );
    resp.on_hover_cursor(crate::CursorIcon::PointingHand)
}

pub fn toolbar_action(ui: &mut Ui, p: &Pal, ic: Ic, label: &str, compact: bool) -> Response {
    let font = theme::ui(13.);
    let (rect, slot) = if compact {
        ui.allocate_exact_size(Vec2::new(32., 32.), Sense::click())
    } else {
        let tw = ui.painter().text_width(label, &font);
        ui.allocate_exact_size(Vec2::new((44. + tw).max(44.), 32.), Sense::hover())
    };
    if compact {
        let danger = matches!(ic, Ic::Trash);
        focus_ring(ui, p, &slot);
        let hover = action_motion(&slot);
        let color = theme::mix(p.text2, if danger { p.err } else { p.accent }, hover);
        let bg = if danger {
            theme::alpha(p.err, 28)
        } else {
            p.hover
        };
        ui.painter()
            .rect_filled(rect, theme::RADIUS, fade(bg, hover));
        animated_icon(
            ui.painter(),
            rect.center(),
            16.,
            ic,
            color,
            1.4,
            icon_intent(&slot),
        );
        return slot
            .on_hover_text(label)
            .on_hover_cursor(crate::CursorIcon::PointingHand);
    }
    let res = ghost_action_at(ui, rect, p, ic, label, matches!(ic, Ic::Trash), true);
    res.widget_info(|| crate::WidgetInfo::labeled(crate::WidgetType::Button, true, label));
    res
}

/// 文字级轻量动作：平时无底无框，悬停时从左向右展开细线。
/// `danger` 用错误色提示不可逆（清空、移除），其余用正文色。
pub fn quiet_action(ui: &mut Ui, p: &Pal, label: &str, danger: bool) -> Response {
    quiet_sized(ui, p, label, danger, 26.)
}
pub fn quiet_sized(ui: &mut Ui, p: &Pal, label: &str, danger: bool, height: f32) -> Response {
    let font = theme::ui(13.);
    let w = ui.painter().text_width(label, &font) + 16.;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    let h = action_motion(&resp);
    let text = ui.painter().label(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if danger {
            p.err
        } else {
            theme::mix(p.text3, p.text, h)
        },
    );
    underline(ui.painter(), text, if danger { p.err } else { p.accent }, h);
    resp.on_hover_cursor(crate::CursorIcon::PointingHand)
}

pub fn paint_switch(painter: &crate::Painter, center: Pos2, p: &theme::Pal, t: f32) {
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
