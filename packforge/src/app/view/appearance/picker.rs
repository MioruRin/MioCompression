use super::*;
use egui::{ecolor::Hsva, vec2, Color32, Id, Ui};

// The picker operates on display RGB, matching the hex and byte fields.
fn hsv(c: Color32) -> Hsva {
    Hsva::from_rgb([c.r(), c.g(), c.b()].map(|v| v as f32 / 255.))
}

fn rgb(h: Hsva) -> Color32 {
    let [r, g, b] = h.to_rgb().map(|v| (v * 255.).round() as u8);
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy)]
struct Session {
    original: Color32,
    inherited: bool,
    hsv: Hsva,
}

impl Session {
    fn set(&mut self, c: Color32) {
        let mut next = hsv(c);
        // A grey or black sample has no hue. Keep the last chosen hue for the next drag.
        if next.s == 0. {
            next.h = self.hsv.h;
        }
        if next.v == 0. {
            next.s = self.hsv.s;
        }
        self.hsv = next;
    }
}

/// Return true when reverting an inherited value must also remove its new page override.
pub(super) fn swatch(
    ui: &mut Ui,
    p: &Pal,
    uid: Id,
    name: &str,
    color: &mut Color32,
    local: bool,
) -> bool {
    let id = uid.with("picker");
    let (r, mut hit) = ui.allocate_exact_size(Vec2::splat(theme::CONTROL_H), Sense::click());
    hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if hit.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    #[cfg(feature = "shot")]
    if name == "侧栏背景" && std::env::var("MIO_OPEN").as_deref() == Ok("color-picker") {
        ui.memory_mut(|m| m.open_popup(id));
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    ui.painter().rect_filled(r, crate::theme::RADIUS, *color);
    ui.painter().rect_stroke(
        r,
        theme::RADIUS,
        Stroke::new(
            1.,
            theme::mix(
                p.divider,
                p.accent,
                if open {
                    1.
                } else {
                    widgets::action_motion(&hit)
                },
            ),
        ),
        egui::StrokeKind::Inside,
    );
    if !open || !ui.is_rect_visible(r) {
        if open {
            ui.memory_mut(|m| m.close_popup());
        }
        ui.data_mut(|d| d.remove::<Session>(id));
        return false;
    }
    let mut state = ui.data(|d| d.get_temp::<Session>(id)).unwrap_or(Session {
        original: *color,
        inherited: !local,
        hsv: hsv(*color),
    });
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let screen = ui.ctx().screen_rect();
    let above = r.top() - screen.top();
    let below = screen.bottom() - r.bottom();
    let side = if below < 310. && above > below {
        egui::AboveOrBelow::Above
    } else {
        egui::AboveOrBelow::Below
    };
    hit.rect = hit.rect.expand2(vec2(0., 5.));
    let mut restore = escape;
    egui::popup::popup_above_or_below_widget(
        ui,
        id,
        &hit,
        side,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            egui::Frame::new().inner_margin(9).show(ui, |ui| {
                ui.set_width(248.);
                ui.spacing_mut().item_spacing = vec2(8., 10.);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(name)
                            .font(theme::semibold(14.))
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (rect, close) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                        widgets::icon(
                            ui.painter(),
                            rect.center(),
                            14.,
                            Ic::Close,
                            if close.hovered() { p.text } else { p.text2 },
                            1.5,
                            p.card,
                        );
                        if close
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            ui.memory_mut(|m| m.close_popup());
                        }
                    });
                });
                spectrum(ui, &mut state.hsv);
                *color = rgb(state.hsv);
                ui.horizontal(|ui| {
                    let (pair, hit) =
                        ui.allocate_exact_size(vec2(56., theme::CONTROL_H), Sense::click());
                    ui.painter()
                        .rect_filled(pair.with_max_x(pair.center().x), 0, state.original);
                    ui.painter()
                        .rect_filled(pair.with_min_x(pair.center().x), 0, *color);
                    ui.painter().rect_stroke(
                        pair,
                        theme::RADIUS,
                        Stroke::new(1., p.divider),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter()
                        .vline(pair.center().x, pair.y_range(), Stroke::new(1., p.card));
                    if hit
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("左侧为原色，右侧为当前颜色。点击恢复原色")
                        .clicked()
                    {
                        restore = true;
                    }
                    if let Some(next) = edit(
                        ui,
                        p,
                        id.with("hex"),
                        format!("#{}", theme::hex(*color)),
                        120.,
                        theme::parse_hex,
                    ) {
                        state.set(next);
                        *color = next;
                    }
                    let stamp = id.with("copied");
                    let now = ui.input(|i| i.time);
                    let copied = ui
                        .data(|d| d.get_temp::<f64>(stamp))
                        .is_some_and(|t| now - t < 1.2);
                    if copied {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(150));
                    }
                    if widgets::quiet_action(ui, p, if copied { "已复制" } else { "复制" }, false)
                        .on_hover_text("复制 HEX 色值")
                        .clicked()
                    {
                        ui.ctx().copy_text(format!("#{}", theme::hex(*color)));
                        ui.data_mut(|d| d.insert_temp(stamp, now));
                    }
                });
                ui.horizontal(|ui| {
                    for (i, label) in ["R", "G", "B"].iter().enumerate() {
                        let mut bytes = color.to_array();
                        ui.label(
                            egui::RichText::new(*label)
                                .font(theme::mono(12.))
                                .color(p.text2),
                        );
                        if let Some(n) = edit(ui, p, id.with(i), bytes[i].to_string(), 59., |s| {
                            s.trim().parse::<u8>().ok()
                        }) {
                            bytes[i] = n;
                            *color = Color32::from_rgb(bytes[0], bytes[1], bytes[2]);
                            state.set(*color);
                        }
                    }
                });
            });
        },
    );
    if escape {
        ui.memory_mut(|m| m.close_popup());
    }
    if restore {
        *color = state.original;
        state.hsv = hsv(*color);
    }
    if !ui.memory(|m| m.is_popup_open(id)) || restore {
        ui.data_mut(|data| {
            data.remove::<String>(id.with("hex"));
            for channel in 0usize..3 {
                data.remove::<String>(id.with(channel));
            }
            data.remove::<f64>(id.with("copied"));
        });
    }
    if ui.memory(|m| m.is_popup_open(id)) {
        ui.data_mut(|d| d.insert_temp(id, state));
    } else {
        ui.data_mut(|d| d.remove::<Session>(id));
    }
    restore && state.inherited
}

fn edit<T>(
    ui: &mut Ui,
    p: &Pal,
    id: Id,
    value: String,
    width: f32,
    parse: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or(value);
    let field = widgets::sized_edit(
        ui,
        p,
        width,
        egui::TextEdit::singleline(&mut text).id(id).char_limit(9),
    );
    let parsed = parse(&text);
    if field.has_focus() {
        if parsed.is_none() {
            widgets::field_error(ui, p, field.interact_rect);
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    parsed.filter(|_| field.changed())
}

fn gradient(ui: &Ui, r: Rect, left: Color32, right: Color32, vertical: bool) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), left);
    mesh.colored_vertex(r.right_top(), if vertical { left } else { right });
    mesh.colored_vertex(r.right_bottom(), right);
    mesh.colored_vertex(r.left_bottom(), if vertical { right } else { left });
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
}

fn spectrum(ui: &mut Ui, hsv: &mut Hsva) {
    let (area, sv) = ui.allocate_exact_size(vec2(248., 132.), Sense::click_and_drag());
    let (strip, hue) = ui.allocate_exact_size(vec2(248., 14.), Sense::click_and_drag());
    if let Some(pos) = sv
        .on_hover_cursor(egui::CursorIcon::Crosshair)
        .interact_pointer_pos()
    {
        hsv.s = egui::remap_clamp(pos.x, area.x_range(), 0.0..=1.);
        hsv.v = egui::remap_clamp(pos.y, area.y_range(), 1.0..=0.);
    }
    if let Some(pos) = hue
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .interact_pointer_pos()
    {
        hsv.h = egui::remap_clamp(pos.x, strip.x_range(), 0.0..=1.);
    }
    let pure = |h| rgb(Hsva::new(h, 1., 1., 1.));
    gradient(ui, area, Color32::WHITE, pure(hsv.h), false);
    gradient(ui, area, Color32::TRANSPARENT, Color32::BLACK, true);
    for i in 0..6 {
        let (a, b) = (i as f32 / 6., (i + 1) as f32 / 6.);
        let r = strip
            .with_min_x(strip.left() + strip.width() * a)
            .with_max_x(strip.left() + strip.width() * b);
        gradient(ui, r, pure(a), pure(b), false);
    }
    let center = area
        .shrink(7.)
        .clamp(area.lerp_inside(vec2(hsv.s, 1. - hsv.v)));
    let painter = ui.painter();
    painter.circle_stroke(center, 5.5, Stroke::new(3., Color32::from_black_alpha(155)));
    painter.circle_stroke(center, 5.5, Stroke::new(1.6, Color32::WHITE));
    let x = strip
        .lerp_inside(vec2(hsv.h, 0.))
        .x
        .clamp(strip.left() + 2., strip.right() - 2.);
    painter.vline(
        x,
        strip.y_range(),
        Stroke::new(4., Color32::from_black_alpha(180)),
    );
    painter.vline(x, strip.y_range(), Stroke::new(2., Color32::WHITE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_rgb_round_trips_and_grey_retains_hue() {
        for i in 0..=255 {
            for c in [
                Color32::from_gray(i),
                Color32::from_rgb(i, 255 - i, 91),
                Color32::from_rgb(235, i, 41),
            ] {
                assert_eq!(rgb(hsv(c)), c);
            }
        }
        let mut s = Session {
            original: Color32::BLUE,
            inherited: false,
            hsv: hsv(Color32::BLUE),
        };
        s.set(Color32::from_gray(127));
        s.hsv.s = 1.;
        assert_eq!(rgb(s.hsv), Color32::from_rgb(0, 0, 127));
    }

    #[test]
    fn escape_restores_inherited_color_and_outside_click_keeps_edits() {
        use egui::{Event, Key, Modifiers, PointerButton, RawInput};
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let p = theme::palette(false, theme::Preset::Mint);
        theme::apply_style(&ctx, &p);
        let uid = Id::new("test-color");
        let popup = uid.with("picker");
        let frame = |color: &mut Color32, events| {
            let mut restore = false;
            let _ = ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700., 600.))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            restore = swatch(ui, &p, uid, "页面背景", color, false);
                        });
                    });
                },
            );
            restore
        };
        let click = |pos| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        let mut color = p.bg;
        frame(&mut color, vec![]);
        for cancel in [true, false] {
            ctx.memory_mut(|m| m.open_popup(popup));
            frame(&mut color, vec![]);
            frame(&mut color, vec![]);
            frame(&mut color, click(egui::pos2(155., 180.)));
            assert_ne!(color, p.bg);
            let edited = color;
            if cancel {
                assert!(frame(
                    &mut color,
                    vec![Event::Key {
                        key: Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE
                    }]
                ));
                assert_eq!(color, p.bg);
            } else {
                assert!(!frame(&mut color, click(egui::pos2(550., 490.))));
                assert_eq!(color, edited);
            }
            assert!(!ctx.memory(|m| m.is_popup_open(popup)));
        }
    }
}
