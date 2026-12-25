//! 所有按钮、工具栏操作、行内动作与焦点轮廓。
use super::*;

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
    /// 危险确认：错误色实底，只用于确认后不可撤销的弹窗主键
    Danger,
}

pub struct ButtonState {
    pub hover: f32,
    pub press: bool,
    pub enabled: bool,
}

/// 按钮绘制内核。只画视觉，不处理交互与命中区。
pub fn paint_button(
    painter: &egui::Painter,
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
                let fill = if press {
                    p.accent_pressed()
                } else {
                    theme::mix(p.primary, p.primary_ink, hover * 0.055)
                };
                (fill, fill, p.primary_ink)
            }
            BtnKind::Secondary => {
                let fill = theme::mix(p.card_alt, p.hover_strong, hover);
                (fill, Color32::TRANSPARENT, p.text)
            }
            BtnKind::Ghost => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                theme::mix(p.text2, p.accent, hover),
            ),
            BtnKind::Danger => {
                let fill = p.danger_fill(press, hover);
                (fill, fill, p.on_status())
            }
        }
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(r, radius, bg);
    }
    if bd != Color32::TRANSPARENT {
        painter.rect_stroke(r, radius, Stroke::new(1.0, bd), StrokeKind::Inside);
    }
    let font = match kind {
        BtnKind::Primary | BtnKind::Danger => theme::semibold(14.),
        _ => theme::ui(13.),
    };
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let tw = galley.size().x;
    let iw = if ic.is_some() { 20.0 } else { 0.0 };
    let left = r.center().x - (tw + iw) / 2.0;
    if let Some(i) = ic {
        let tint = match kind {
            BtnKind::Primary | BtnKind::Danger => fg,
            _ if enabled => p.accent,
            _ => theme::alpha(p.text3, 160),
        };
        icon(
            painter,
            Pos2::new(left + 7.5, r.center().y),
            15.0,
            i,
            tint,
            1.8,
            bg,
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
    icon(
        ui.painter(),
        r.left_center() + Vec2::new(18., 0.),
        16.,
        ic,
        color,
        1.5,
        p.bg,
    );
    let text = ui.painter().text(
        r.left_center() + Vec2::new(32., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        color,
    );
    underline(ui.painter(), text, color, h);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn focus_ring(ui: &Ui, p: &Pal, response: &Response) {
    if response.has_focus() && response.enabled() {
        ui.painter().rect_stroke(
            response.rect,
            theme::RADIUS,
            Stroke::new(1.5, p.accent),
            StrokeKind::Inside,
        );
    }
}

/// 行内文字链接（表单里的「从密码库选择」「填入匹配密码」）：和 field_label 同字号，
/// 只用强调色区分可点，悬停加深并浮出下划线。
pub fn inline_link(ui: &mut Ui, p: &Pal, label: &str) -> Response {
    let font = theme::ui(13.);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.accent)
        .size()
        .x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w + 4., 24.), Sense::click());
    let h = action_motion(&resp);
    let text = ui.painter().text(
        r.left_center() + egui::vec2(2., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        theme::mix(p.accent, p.accent_hover, h),
    );
    underline(ui.painter(), text, p.accent, h);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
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
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, active, title));
    let bg = if active {
        theme::mix(
            p.primary,
            p.primary_ink,
            0.055 * action_motion(&hit) + 0.075 * press_motion(&hit),
        )
    } else {
        theme::mix(p.panel(), p.text, 0.11)
    };
    let ink = if active { p.primary_ink } else { p.text3 };
    ui.painter().rect_filled(r, theme::RADIUS, bg);
    let painted = ui.painter().text(
        r.left_center() + egui::vec2(16., 0.),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(15.),
        ink,
    );
    if active && r.right() - painted.right() > 108. {
        ui.painter().text(
            r.right_center() - egui::vec2(16., 0.),
            Align2::RIGHT_CENTER,
            hotkey,
            theme::mono(11.),
            theme::mix(ink, bg, 0.2),
        );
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
                egui::StrokeKind::Inside,
            );
        }
        hit.on_hover_text(hint)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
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
        BtnKind::Primary | BtnKind::Danger => theme::semibold(14.),
        _ => theme::ui(13.),
    };
    let galley_w = ui
        .fonts(|f| f.layout_no_wrap(label.to_owned(), font, Color32::WHITE))
        .size()
        .x;
    let icon_w = if ic.is_some() { 20.0 } else { 0.0 };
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
    let resp = if enabled {
        resp
    } else {
        resp.on_hover_text("当前不可用")
    };
    let t = if kind == BtnKind::Ghost && enabled {
        action_motion(&resp)
    } else {
        anim_bool(
            ui.ctx(),
            resp.id.with("h"),
            (resp.hovered() || resp.has_focus()) && enabled,
            0.14,
        )
    };
    let press = enabled && resp.is_pointer_button_down_on();
    paint_button(
        ui.painter(),
        slot,
        p,
        label,
        ic,
        kind,
        ButtonState {
            hover: t,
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
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 可点的筛选胶囊（任务窗口「只看失败」之类）。
/// 未选中是灰字透明底，选中后染上对应语义色，一眼能看出筛选生效了。
pub fn chip_button(ui: &mut Ui, p: &Pal, text: &str, color: Color32, on: bool) -> Response {
    let font = theme::ui(11.0);
    let tw = ui
        .fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE))
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 20.0, 22.0), Sense::click());
    let h = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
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
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn toolbar_action(ui: &mut Ui, p: &Pal, ic: Ic, label: &str, compact: bool) -> Response {
    let font = theme::ui(13.);
    let (rect, slot) = if compact {
        ui.allocate_exact_size(Vec2::new(32., 32.), Sense::click())
    } else {
        let tw = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text)
            .size()
            .x;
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
        icon(ui.painter(), rect.center(), 16., ic, color, 1.5, p.bg);
        return slot
            .on_hover_text(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let res = ghost_action_at(ui, rect, p, ic, label, matches!(ic, Ic::Trash), true);
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    res
}

/// 文字级轻量动作：平时无底无框，悬停时从左向右展开细线。
/// `danger` 用错误色提示不可逆（清空、移除），其余用正文色。
pub fn quiet_action(ui: &mut Ui, p: &Pal, label: &str, danger: bool) -> Response {
    quiet_sized(ui, p, label, danger, 26.)
}
pub fn quiet_sized(ui: &mut Ui, p: &Pal, label: &str, danger: bool, height: f32) -> Response {
    let font = theme::ui(13.);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text)
        .size()
        .x
        + 16.;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    let h = action_motion(&resp);
    let text = ui.painter().text(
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
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 列表行尾的文字入口（重新载入 / 载入重试）：比状态文字亮一档，
/// 悬停染主题色，让「可点」和「只读状态」一眼分得开。
pub fn link_action(ui: &mut Ui, p: &Pal, label: &str, enabled: bool) -> Response {
    let font = theme::ui(13.);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text)
        .size()
        .x
        + 18.;
    let (r, resp) = ui.allocate_exact_size(
        Vec2::new(w, 28.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let h = if enabled { action_motion(&resp) } else { 0. };
    let text = ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if enabled {
            theme::mix(p.text2, p.accent, h)
        } else {
            fade(p.text3, 120.0 / 255.0)
        },
    );
    underline(ui.painter(), text, p.accent, h);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}
