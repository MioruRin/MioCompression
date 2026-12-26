//! 弹窗、遮罩和确认操作。
use super::*;

pub fn dialog_frame(ctx: &Context, p: &Pal) -> mioui::Frame {
    controls::Elevation::Overlay
        .frame(p, p.form_surface(), ctx.pixels_per_point())
        .inner_margin(controls::PAD as i8)
}

/// 只有明确点击危险按钮才提交。Esc、取消和点到遮罩均放弃。
pub fn confirm_danger(
    ctx: &Context,
    p: &Pal,
    id: &str,
    title: &str,
    detail: &str,
    action: &str,
) -> Option<bool> {
    let mut answer = None;
    let modal = dialog(ctx, p, id, title, |ui| {
        ui.label(detail);
        dialog_actions(ui, |ui| {
            if button(ui, p, "取消", None, true, true, theme::CONTROL_H).clicked() {
                answer = Some(false);
            }
            if button_ex(ui, p, action, None, BtnKind::Danger, true, theme::CONTROL_H).clicked() {
                answer = Some(true);
            }
        });
    });
    if modal.should_close() {
        Some(false)
    } else {
        answer
    }
}

pub fn dialog_backdrop(p: &Pal) -> Color32 {
    p.modal_scrim()
}

// Retain only timing, never the contents of a password dialog.
fn scrim_id(ctx: &Context) -> Id {
    Id::new(("dialog-scrim", ctx.viewport_id()))
}
fn mark_dialog(ctx: &Context) {
    if !noanim() {
        let id = scrim_id(ctx);
        let stamp = (ctx.cumulative_pass_nr(), ctx.input(|i| i.time));
        ctx.data_mut(|d| d.insert_temp(id, stamp));
    }
}
pub fn fade_scrim(ctx: &Context, p: &Pal) {
    let id = scrim_id(ctx);
    let Some((frame, time)) = ctx.data(|d| d.get_temp::<(u64, f64)>(id)) else {
        return;
    };
    if frame == ctx.cumulative_pass_nr() {
        return;
    }
    let remaining = (1. - (ctx.input(|i| i.time) - time) / f64::from(Motion::Hover.seconds()))
        .clamp(0., 1.) as f32;
    if noanim() || remaining <= 0. {
        ctx.data_mut(|d| d.remove::<(u64, f64)>(id));
        return;
    }
    let paint = ctx.layer_painter(mioui::LayerId::new(mioui::Order::Foreground, id));
    if ctx.compositor() {
        let mut m = Motion::Hover.scrim(id);
        m.reverse = true;
        paint
            .with_transition(m)
            .rect_filled(ctx.screen_rect(), 0, dialog_backdrop(p));
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(remaining * m.duration));
        return;
    }
    paint.rect_filled(
        ctx.screen_rect(),
        0,
        dialog_backdrop(p).gamma_multiply(remaining * remaining),
    );
    ctx.request_repaint();
}
pub fn modal_layer(ctx: &Context, p: &Pal, id: &str, size: Vec2) -> (Ui, Rect) {
    let screen = ctx.screen_rect();
    let phase = if ctx.compositor() {
        1.
    } else {
        arrival(ctx, Id::new(id), Motion::Dialog)
    };
    let mut ui = crate::layout::overlay_ui(ctx, id, screen);
    ui.memory_mut(|m| m.modal(ui.layer_id()));
    ui.multiply_opacity(phase);
    ui.allocate_rect(screen, Sense::click());
    let card = Rect::from_center_size(screen.center() + Vec2::new(0., (1. - phase) * 4.), size);
    paint_dialog(&mut ui, p, card);
    (ui, card)
}
fn paint_dialog(ui: &mut Ui, p: &Pal, card: Rect) {
    mark_dialog(ui.ctx());
    let frame = dialog_frame(ui.ctx(), p);
    let key = ui.id();
    ui.painter()
        .with_transition(Motion::Dialog.scrim(key))
        .rect_filled(ui.ctx().screen_rect(), 0, dialog_backdrop(p));
    ui.set_transition(Motion::Dialog.dialog(key));
    ui.painter().add(frame.paint(card - frame.total_margin()));
}

pub fn dialog(
    ctx: &Context,
    p: &Pal,
    id: &str,
    title: &str,
    body: impl FnOnce(&mut Ui),
) -> mioui::ModalResponse<()> {
    mark_dialog(ctx);
    let phase = if ctx.compositor() {
        1.
    } else {
        arrival(ctx, Id::new(id), Motion::Dialog)
    };
    mioui::Modal::new(Id::new(id))
        .frame(dialog_frame(ctx, p))
        .backdrop_color(dialog_backdrop(p).gamma_multiply(phase))
        .show(ctx, |ui| {
            ui.multiply_opacity(phase);
            ui.set_width((ctx.screen_rect().width() - 72.).clamp(220., 360.));
            ui.spacing_mut().item_spacing = mioui::vec2(8., 10.);
            ui.label(
                mioui::RichText::new(title)
                    .font(theme::semibold(17.))
                    .color(p.text),
            );
            ui.visuals_mut().override_text_color = Some(p.text2);
            body(ui);
        })
}

/// 主操作先传入，固定在对话框右下方。
pub fn dialog_actions(ui: &mut Ui, actions: impl FnOnce(&mut Ui)) {
    ui.add_space(theme::GAP_2);
    ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = theme::GAP_2;
        actions(ui);
    });
}

pub fn dialog_option(ui: &mut Ui, p: &Pal, ic: Ic, label: &str, detail: &str) -> Response {
    let (r, res) = ui.allocate_exact_size(mioui::vec2(ui.available_width(), 62.), Sense::click());
    let row = Row::new(r, false);
    let painter = ui.painter();
    let bg = p.surface;
    painter.rect_filled(row.face, theme::RADIUS, bg);
    row.feedback(ui, p, &res);
    let y = row.content.center().y;
    symbol(ui, p, Pos2::new(row.content.left() + 10., y), ic);
    let x = row.content.left() + 32.;
    painter.text(
        Pos2::new(x, y - 10.),
        Align2::LEFT_CENTER,
        label,
        theme::semibold(14.),
        p.text,
    );
    painter.text(
        Pos2::new(x, y + 10.),
        Align2::LEFT_CENTER,
        detail,
        theme::ui(12.),
        p.text2,
    );
    icon(
        painter,
        Pos2::new(row.content.right() - 7., y),
        15.,
        Ic::ChevronRight,
        p.text3,
        1.5,
        bg,
    );
    res.on_hover_cursor(mioui::CursorIcon::PointingHand)
}
