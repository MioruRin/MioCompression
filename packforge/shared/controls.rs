//! 共享控件只依赖 eframe，两套可执行程序由同一份源代码构建。
#[path = "address.rs"]
mod address;
pub use address::{address, Address};
#[path = "palette.rs"]
mod palette;
pub use palette::{mix, pal, Pal};
pub const RADIUS: u8 = 4;
use eframe::egui::{self, Color32, Rect, Stroke};
pub const FOOTER: f32 = 64.;
pub const START: egui::Vec2 = egui::vec2(96., 34.);
pub fn underline(painter: &egui::Painter, rect: Rect, color: Color32, h: f32) {
    if h > 0.001 {
        painter.hline(
            rect.left()..=rect.left() + rect.width() * h,
            rect.bottom() + 1.,
            Stroke::new(1_f32, color.gamma_multiply(h)),
        );
    }
}
pub fn field_outline(ui: &egui::Ui, r: Rect, t: f32, color: Color32) {
    let stroke = Stroke::new(1. + t, color);
    ui.painter()
        .rect_stroke(r, RADIUS, stroke, StrokeKind::Inside);
}

pub fn compact_destination(ui: &Ui, line: &str, font: &egui::FontId, width: f32) -> String {
    let fits = |v: &str| {
        ui.painter()
            .layout_no_wrap(v.into(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= width
    };
    if fits(line) {
        return line.into();
    }
    let (summary, path) = line.split_once("    →    ").unwrap_or(("", line));
    let mut prefix = if summary.is_empty() {
        String::new()
    } else {
        format!("{summary}    →    ")
    };
    let leaf = path.rsplit(['/', char::from(92)]).next().unwrap_or(path);
    if !fits(&format!("{prefix}…{leaf}")) {
        prefix.clear();
    }
    // 优先按完整目录折叠，保留盘符与文件名。只有单个文件名也超长时才按字截断。
    let separator = |c| c == '/' || c == '\\';
    let root = path.find(separator).map_or("", |i| &path[..=i]);
    if !root.is_empty() {
        let mut compact = None;
        for (i, _) in path.rmatch_indices(separator) {
            if i < root.len() {
                break;
            }
            let trial = format!("{prefix}{root}…{}", &path[i..]);
            if !fits(&trial) {
                break;
            }
            compact = Some(trial);
        }
        if let Some(short) = compact {
            return short;
        }
    }
    let offsets: Vec<_> = path.char_indices().map(|(i, _)| i).collect();
    let start = offsets.partition_point(|&i| !fits(&format!("{prefix}…{}", &path[i..])));
    if let Some(&i) = offsets.get(start) {
        format!("{prefix}…{}", &path[i..])
    } else {
        String::new()
    }
}

/// 同一根折线旋转，展开期间始终保留尖角。
pub fn chevron(ui: &Ui, center: Pos2, color: Color32, turns: f32) {
    let rot = egui::emath::Rot2::from_angle(turns * std::f32::consts::FRAC_PI_2);
    let points = [(-2., -4.), (2., 0.), (-2., 4.)].map(|(x, y)| center + rot * Vec2::new(x, y));
    ui.painter().add(egui::Shape::line(
        points.to_vec(),
        Stroke::new(1.5_f32, color),
    ));
}

pub const MENU_ROW: f32 = 34.;

pub fn menu_background(ui: &Ui, p: &Pal, row: Rect, selected: bool, hover: f32, press: f32) {
    let painter = ui.painter();
    if selected {
        painter.rect_filled(
            row,
            RADIUS,
            mix(p.card, p.sel, 0.72 + 0.16 * hover + 0.12 * press),
        );
        let mark =
            Rect::from_center_size(row.left_center() + Vec2::new(2., 0.), Vec2::new(3., 18.));
        painter.rect_filled(mark, 1, p.mark);
    } else if hover > 0.001 {
        painter.rect_filled(
            row,
            RADIUS,
            p.hover.gamma_multiply(hover * (0.78 + 0.22 * press)),
        );
    }
}

pub fn progress(ui: &Ui, rect: Rect, p: &Pal, ratio: f32, running: bool) {
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, p.divider);
    let phase = (ui.input(|i| i.time) as f32 * 0.64).fract();
    if running {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    if ratio <= 0.001 {
        if running {
            let x = rect.left() + (rect.width() * 0.72) * (1. - (phase * 2. - 1.).abs());
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x, rect.top()),
                    Vec2::new(rect.width() * 0.28, rect.height()),
                ),
                RADIUS,
                p.accent,
            );
        }
        return;
    }
    let width = (rect.width() * ratio.min(1.))
        .max(rect.height())
        .min(rect.width());
    let bar = rect.with_max_x(rect.left() + width);
    painter.rect_filled(
        bar,
        RADIUS,
        if ratio >= 1. && !running {
            p.ok
        } else {
            p.accent
        },
    );
    if running && ratio < 0.999 {
        let band = width * 0.28;
        let x = bar.left() - band + (width + band) * phase;
        let highlight = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(band, bar.height()));
        painter
            .with_clip_rect(bar)
            .rect_filled(highlight, RADIUS, Color32::from_white_alpha(34));
    }
}

/// 打开时以当前值定位。方向键仅移动光标，回车确认，Esc 交给弹层关闭。
pub fn menu_keyboard(
    ui: &mut Ui,
    id: egui::Id,
    selected: usize,
    count: usize,
) -> (Option<usize>, bool) {
    let state = id.with("cursor");
    if count == 0 || !ui.memory(|m| m.is_popup_open(id)) {
        ui.data_mut(|d| d.remove::<usize>(state));
        return (None, false);
    }
    let old = ui.data(|d| d.get_temp::<usize>(state));
    let initial = old.unwrap_or(selected).min(count - 1);
    let (index, accept) = ui.input_mut(|i| {
        use egui::{Key, Modifiers};
        let mut current = old;
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            current = Some((initial + 1) % count);
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            current = Some((initial + count - 1) % count);
        }
        if i.consume_key(Modifiers::NONE, Key::Home) {
            current = Some(0);
        }
        if i.consume_key(Modifiers::NONE, Key::End) {
            current = Some(count - 1);
        }
        if i.pointer.delta().length_sq() > 0. {
            current = None;
        }
        (current, i.consume_key(Modifiers::NONE, Key::Enter))
    });
    ui.data_mut(|d| {
        if let Some(index) = index {
            d.insert_temp(state, index)
        } else {
            d.remove::<usize>(state)
        }
    });
    (
        if accept {
            Some(index.unwrap_or(initial))
        } else {
            index
        },
        accept,
    )
}

use egui::{Align2, Pos2, Sense, StrokeKind, Ui, Vec2};
pub const PAD: f32 = 22.;
pub const TITLE_H: f32 = 44.;
pub fn task_header(
    ctx: &egui::Context,
    logo: egui::TextureId,
    title: &str,
    font: egui::FontId,
    colors: [Color32; 3],
    close: impl FnOnce(&mut Ui, Rect) -> bool,
) -> bool {
    let [bg, fg, divider] = colors;
    egui::TopBottomPanel::top("task-title")
        .show_separator_line(false)
        .exact_height(TITLE_H)
        .frame(egui::Frame::NONE.fill(bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let close_rect = bar.with_min_x(bar.right() - 46.);
            let drag = ui.interact(
                bar.with_max_x(close_rect.left()),
                egui::Id::new("task-title-drag"),
                Sense::click_and_drag(),
            );
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            let painter = ui.painter();
            painter.image(
                logo,
                Rect::from_center_size(bar.left_center() + egui::vec2(PAD, 0.), Vec2::splat(22.)),
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
            painter
                .with_clip_rect(bar.with_max_x(close_rect.left() - 4.))
                .text(
                    bar.left_center() + egui::vec2(38., 0.),
                    Align2::LEFT_CENTER,
                    title,
                    font,
                    fg,
                );
            painter.hline(
                bar.x_range(),
                bar.bottom() - 0.5,
                Stroke::new(1_f32, divider),
            );
            close(ui, close_rect)
        })
        .inner
}
pub fn task_footer(
    ctx: &egui::Context,
    height: f32,
    setup: bool,
    bg: Color32,
    divider: Color32,
    contents: impl FnOnce(&mut Ui),
) {
    egui::TopBottomPanel::bottom("task-foot")
        .show_separator_line(false)
        .exact_height(height)
        .frame(egui::Frame::new().fill(bg).inner_margin(egui::Margin {
            left: PAD as i8,
            right: PAD as i8 + if setup { 14 } else { 0 },
            top: 0,
            bottom: 0,
        }))
        .show(ctx, |ui| {
            let top = ui.min_rect().top();
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(ui.min_rect().left(), top),
                    Vec2::new(ui.available_width(), 1.0),
                ),
                egui::CornerRadius::ZERO,
                divider,
            );
            // 内容在底栏里垂直居中
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), height - 1.0),
                egui::Layout::left_to_right(egui::Align::Center),
                contents,
            );
        });
}

pub struct Popup {
    pub phase: f32,
    pub id: egui::Id,
    pub height: f32,
    pub search: bool,
    pub card: Color32,
    pub border: Color32,
}
impl Popup {
    pub fn show(
        self,
        ui: &mut Ui,
        resp: &egui::Response,
        header: impl Fn(&Ui),
        menu: impl FnOnce(&mut Ui),
    ) {
        let Self {
            phase,
            id,
            height,
            search,
            card,
            border,
        } = self;
        let r = resp.rect;
        let open = ui.memory(|m| m.is_popup_open(id));
        if open && !ui.is_rect_visible(r) {
            ui.memory_mut(|m| m.close_popup());
        } else if open {
            let screen = ui.ctx().screen_rect();
            let below = screen.bottom() - r.bottom() - 8.;
            let above = r.top() - screen.top() - 8.;
            let up = below < height + 2. && above > below;
            let size = height.min(((if up { above } else { below }) - 2.).max(34.));
            let side = if up {
                egui::AboveOrBelow::Above
            } else {
                egui::AboveOrBelow::Below
            };
            let shadow = ui.visuals().popup_shadow;
            // Preserve egui popup focus, escape and outside-click handling. Paint one
            // silhouette around both parts instead of stacking two framed surfaces.
            let mut host = ui.new_child(egui::UiBuilder::new().id_salt(id));
            host.spacing_mut().menu_margin = egui::Margin::same(1);
            let style = host.visuals_mut();
            style.popup_shadow = Default::default();
            style.window_fill = Color32::TRANSPARENT;
            style.window_stroke = Stroke::NONE;
            egui::popup::popup_above_or_below_widget(
                &host,
                id,
                resp,
                side,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.visuals_mut().window_fill = card;
                    ui.visuals_mut().window_stroke = Stroke::new(1_f32, border);
                    ui.visuals_mut().popup_shadow = shadow;
                    ui.set_width((r.width() - 2.).max(1.));
                    ui.spacing_mut().item_spacing.y = 0.;
                    // Reveal from the shared edge without changing menu geometry or scroll offset.
                    let extent = size + 4. - 12. * (1. - phase);
                    let reveal = if phase >= 1. {
                        screen
                    } else if up {
                        screen.with_min_y(r.top() - extent)
                    } else {
                        screen.with_max_y(r.bottom() + extent)
                    };
                    ui.set_clip_rect(ui.clip_rect().intersect(reveal));
                    let opacity = ui.opacity();
                    ui.multiply_opacity(0.65 + 0.35 * phase);
                    let painter = ui.painter().with_clip_rect(screen);
                    let shade = painter.add(egui::Shape::Noop);
                    let shell = painter.add(egui::Shape::Noop);
                    if search {
                        menu(ui);
                    } else {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, true])
                            .max_height(size)
                            .show(ui, menu);
                    }
                    let bounds = r.union(ui.min_rect().expand(1.)).intersect(reveal);
                    painter.set(shade, shadow.as_shape(bounds, RADIUS));
                    painter.set(
                        shell,
                        egui::epaint::RectShape::new(
                            bounds,
                            RADIUS,
                            card,
                            Stroke::new(1_f32, border),
                            StrokeKind::Inside,
                        ),
                    );
                    ui.set_opacity(opacity);
                    ui.set_clip_rect(screen);
                    header(ui);
                },
            );
        }
    }
}

pub fn start_button(
    ui: &mut Ui,
    enabled: bool,
    bg: Color32,
    fg: Color32,
    font: egui::FontId,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        START,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let painter = ui.painter();
    let h = ui.ctx().animate_bool_with_time(
        response.id.with("start-hot"),
        enabled && response.hovered(),
        ui.style().animation_time,
    );
    painter.rect_filled(rect, RADIUS, bg);
    painter.rect_filled(
        rect,
        RADIUS,
        fg.gamma_multiply(if response.is_pointer_button_down_on() {
            0.17
        } else {
            0.08 * h
        }),
    );
    let c = rect.center() - egui::vec2(19., 0.);
    painter.add(egui::Shape::closed_line(
        vec![
            c + egui::vec2(-3., -5.),
            c + egui::vec2(5., 0.),
            c + egui::vec2(-3., 5.),
        ],
        Stroke::new(1.35_f32, fg),
    ));
    painter.text(
        rect.center() + egui::vec2(9., 0.),
        Align2::CENTER_CENTER,
        "开始",
        font,
        fg,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, "开始"));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}
pub fn field_content(rect: Rect, pad: f32, right: f32) -> Rect {
    Rect::from_min_max(
        egui::pos2(rect.left() + pad, rect.top() + 5.),
        egui::pos2(right.max(rect.left() + pad), rect.bottom() - 5.),
    )
}
