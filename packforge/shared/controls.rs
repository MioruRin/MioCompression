//! 共享控件只依赖 eframe，两套可执行程序由同一份源代码构建。
#[path = "address.rs"]
mod address;
#[path = "objects.rs"]
mod objects;
pub use objects::{object, object_row, LABEL_START, SOURCE_H};
#[path = "icons.rs"]
pub mod icons;
#[path = "motion.rs"]
pub mod motion;
pub use address::{address, Address};
#[path = "palette.rs"]
mod palette;
pub use palette::{mix, pal, Pal};
/// Prefer the regular Windows text faces. Keep bundled families as fallbacks.
pub fn system_body(fonts: &mut egui::FontDefinitions) {
    use std::sync::{Arc, OnceLock};
    static FACES: OnceLock<Vec<(&str, Arc<egui::FontData>)>> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        let Some(root) = std::env::var_os("WINDIR") else {
            return Vec::new();
        };
        let dir = std::path::PathBuf::from(root).join("Fonts");
        ["msyh.ttc", "segoeui.ttf", "seguisb.ttf", "msyhbd.ttc"]
            .into_iter()
            .filter_map(|file| {
                let bytes = std::fs::read(dir.join(file)).ok()?;
                // Centre Han strokes and Latin capitals on the same optical axis as icons.
                let font = egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
                    y_offset_factor: if file.starts_with("msyh") {
                        -0.074
                    } else {
                        -0.043
                    },
                    ..Default::default()
                });
                Some((file, Arc::new(font)))
            })
            .collect()
    });
    for (name, data) in faces {
        fonts.font_data.insert((*name).into(), Arc::clone(data));
        if matches!(*name, "seguisb.ttf" | "msyhbd.ttc") {
            continue;
        }
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, (*name).into());
    }
    let mut heading = fonts.families[&egui::FontFamily::Proportional].clone();
    for name in ["msyhbd.ttc", "seguisb.ttf"] {
        if fonts.font_data.contains_key(name) {
            heading.insert(0, name.into());
        }
    }
    fonts
        .families
        .entry(egui::FontFamily::Name("heading".into()))
        .or_insert(heading);
}

pub const RADIUS: u8 = 6;
pub const CONTROL_H: f32 = 32.;
pub const FORM_GAP: f32 = 12.;
pub const LABEL_GAP: f32 = 5.;
pub const NOTE_GAP: f32 = 4.;

pub fn form_spacing(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = egui::vec2(12., FORM_GAP);
    ui.spacing_mut().interact_size.y = CONTROL_H;
}

pub fn field_title(ui: &mut Ui, p: &Pal, name: &str, font: egui::FontId) -> egui::Response {
    let (r, hit) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 18.), Sense::hover());
    ui.painter().text(
        r.left_center(),
        egui::Align2::LEFT_CENTER,
        name,
        font,
        p.text2,
    );
    ui.add_space(LABEL_GAP - ui.spacing().item_spacing.y);
    hit
}

pub const TEXT_INSET: f32 = 10.;

pub fn idle_outline(p: &Pal) -> Color32 {
    mix(p.card, p.field, 0.86)
}

/// Snap the outline to physical pixels even at fractional Windows scaling.
pub fn hairline_width(ui: &egui::Ui) -> f32 {
    let scale = ui.ctx().pixels_per_point();
    1. / scale.max(1.)
}
use eframe::egui::{self, Color32, Rect, Stroke};
pub const FOOTER: f32 = 60.;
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
    let scale = ui.ctx().pixels_per_point();
    use egui::emath::GuiRounding;
    let r = r.round_to_pixels(scale);
    let stroke = Stroke::new(
        hairline_width(ui) + t * 0.45,
        color.gamma_multiply(1. - 0.18 * t),
    );
    if t > 0.001 {
        ui.painter().rect_stroke(
            r.expand(2.),
            RADIUS + 2,
            Stroke::new(2_f32, color.gamma_multiply(t * 0.075)),
            StrokeKind::Inside,
        );
    }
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
    let points =
        [(-1.8, -3.6), (1.8, 0.), (-1.8, 3.6)].map(|(x, y)| center + rot * Vec2::new(x, y));
    ui.painter().add(egui::Shape::line(
        points.to_vec(),
        Stroke::new(1.4_f32, color),
    ));
}

pub const MENU_ROW: f32 = CONTROL_H;

pub fn menu_background(ui: &Ui, p: &Pal, row: Rect, selected: bool, hover: f32, press: f32) {
    let painter = ui.painter();
    if hover > 0.001 {
        painter.rect_filled(
            row,
            5,
            p.hover.gamma_multiply(hover * (0.82 + 0.18 * press)),
        );
    }
    if selected {
        icons::icon(
            painter,
            row.right_center() - egui::vec2(17., 0.),
            15.,
            icons::Ic::Check,
            p.accent,
            1.55,
            p.card,
        );
    }
}

pub fn progress(ui: &Ui, rect: Rect, p: &Pal, ratio: f32, running: bool) {
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, p.divider);
    let ratio = motion::progress(ui.ctx(), ui.next_auto_id(), ratio, running);
    if ratio <= 0.001 {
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

pub fn task_panel(ctx: &egui::Context, p: &Pal, contents: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(p.sidebar))
        .show(ctx, |ui| {
            let r = ui.available_rect_before_wrap().shrink2(egui::vec2(9., 1.));
            let panel = egui::Frame::NONE
                .fill(p.bg)
                .corner_radius(12)
                .stroke(Stroke::new(hairline_width(ui), mix(p.bg, p.text, 0.065)))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 2],
                    blur: 6,
                    spread: 0,
                    color: Color32::from_black_alpha(if p.dark { 32 } else { 12 }),
                });
            ui.painter().add(panel.paint(r));
            let bounds = r.shrink2(egui::vec2(19., 17.));
            let mut page = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
            page.shrink_clip_rect(bounds.expand(3.));
            contents(&mut page);
        });
}

pub fn task_symbol(ui: &Ui, p: &Pal, r: Rect, ic: icons::Ic, color: Color32) {
    let c = r.center();
    let d = r.height().min(r.width());
    if matches!(
        ic,
        icons::Ic::Zip | icons::Ic::Archive | icons::Ic::Folder | icons::Ic::File
    ) {
        object(ui.painter(), p, c, d, ic);
        return;
    }
    let status = color != p.accent;
    let bg = mix(p.bg, color, if p.dark { 0.12 } else { 0.075 });
    let tile = Rect::from_center_size(c, Vec2::splat(d));
    if status {
        ui.painter().circle_filled(c, d * 0.48, bg);
    } else {
        ui.painter().rect_filled(tile, 9, p.surface);
    }
    icons::icon(ui.painter(), c, d * 0.55, ic, color, 1.55, bg);
}
/// Center the phase and the numeric value on the icon's optical axis.
/// Only the phase may truncate. Its full value remains available on hover.
pub struct TaskHeading<'a> {
    pub icon: icons::Ic,
    pub color: Color32,
    pub title: &'a str,
    pub detail: Option<&'a str>,
    pub ratio: Option<f32>,
    pub font: egui::FontId,
}

pub fn task_heading(ui: &mut Ui, p: &Pal, h: f32, heading: TaskHeading<'_>) {
    let TaskHeading {
        icon,
        color,
        title,
        detail,
        ratio,
        font,
    } = heading;
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let tile = Rect::from_center_size(r.left_center() + egui::vec2(19., 0.), Vec2::splat(38.));
    task_symbol(ui, p, tile, icon, color);
    let x = tile.right() + 12.;
    let center = r.center().y;
    let right = if let Some(progress) = ratio {
        let amount = format!("{:.0}%", progress.clamp(0., 1.) * 100.);
        let value = ui.painter().text(
            r.right_center(),
            Align2::RIGHT_CENTER,
            amount,
            egui::FontId::new(22., font.family.clone()),
            p.accent,
        );
        value.left() - 14.
    } else {
        r.right()
    };
    let width = (right - x).max(1.);
    let line = compact_destination(ui, title, &font, width);
    let mut truncated = line != title;
    ui.painter().text(
        Pos2::new(x, center - if detail.is_some() { 10. } else { 0. }),
        Align2::LEFT_CENTER,
        line,
        font,
        p.text,
    );
    if let Some(detail) = detail {
        let font = egui::FontId::proportional(12.);
        let content = compact_destination(ui, detail, &font, width);
        truncated |= content != detail;
        ui.painter().text(
            Pos2::new(x, center + 12.),
            Align2::LEFT_CENTER,
            content,
            font,
            p.text3,
        );
    }
    if truncated {
        resp.on_hover_text(if let Some(detail) = detail {
            format!("{title}\n{detail}")
        } else {
            title.to_owned()
        });
    }
}

pub fn task_header(
    ctx: &egui::Context,
    logo: egui::TextureId,
    title: &str,
    font: egui::FontId,
    p: &Pal,
    close: impl FnOnce(&mut Ui, Rect) -> bool,
) -> bool {
    let (bg, fg) = (p.sidebar, p.text2);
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
            close(ui, close_rect)
        })
        .inner
}
pub fn task_footer(ctx: &egui::Context, height: f32, p: &Pal, contents: impl FnOnce(&mut Ui)) {
    egui::TopBottomPanel::bottom("task-foot")
        .show_separator_line(false)
        .exact_height(height)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar)
                .inner_margin(egui::Margin {
                    left: PAD as i8,
                    right: PAD as i8,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), height - 1.0),
                egui::Layout::left_to_right(egui::Align::Center),
                contents,
            );
        });
}

pub const MENU_PAD: i8 = 5;
const MENU_GAP: f32 = 5.;
const MENU_RADIUS: u8 = 9;

pub struct Dropdown<'a> {
    pub id: egui::Id,
    pub width: f32,
    pub height: f32,
    pub title: &'a str,
    pub search: bool,
}

struct MenuPlacement {
    up: bool,
    height: f32,
    anchor: Rect,
}

fn placement(
    screen: Rect,
    clip: Rect,
    r: Rect,
    height: f32,
    width: f32,
    phase: f32,
) -> MenuPlacement {
    let inset = 2. * f32::from(MENU_PAD);
    let margin = MENU_GAP + inset + 6.;
    // Prefer a full menu inside its scroll pane. Keep the fixed action bar visible
    // whenever possible, but allow small filter bars to open into the window.
    let pane = screen.intersect(clip);
    let room = (pane.bottom() - r.bottom()).max(r.top() - pane.top());
    let viewport = if room >= height + margin {
        pane
    } else {
        screen
    };
    let below = viewport.bottom() - r.bottom() - margin;
    let above = r.top() - viewport.top() - margin;
    let up = below < height && above > below;
    let height = height.min((if up { above } else { below }).max(MENU_ROW));
    let gap = MENU_GAP - 3. * (1. - phase);
    let width = width.min(screen.width() - 8.);
    let left = r.left().clamp(
        screen.left() + 4.,
        (screen.right() - width - 4.).max(screen.left() + 4.),
    );
    let anchor = r
        .expand2(egui::vec2(0., gap))
        .with_min_x(left)
        .with_max_x(left + width);
    MenuPlacement { up, height, anchor }
}

impl Dropdown<'_> {
    pub fn show(
        self,
        ui: &mut Ui,
        p: &Pal,
        value: impl FnOnce(&Ui, Rect),
        menu: impl FnOnce(&mut Ui),
    ) -> egui::Response {
        let Self {
            id,
            width,
            height,
            title,
            search,
        } = self;
        let (r, resp) = ui.allocate_exact_size(egui::vec2(width, CONTROL_H), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), title)
        });
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        let open = ui.memory(|m| m.is_popup_open(id));
        let phase = motion::state(ui.ctx(), id.with("arrow"), open, motion::Motion::Menu);
        let hover = motion::state(
            ui.ctx(),
            id.with("hover"),
            resp.hovered(),
            motion::Motion::Hover,
        );
        let focus = motion::state(
            ui.ctx(),
            id.with("focus"),
            open || resp.has_focus(),
            motion::Motion::Focus,
        );
        ui.painter().rect_filled(r, RADIUS, p.card);
        field_outline(
            ui,
            r,
            focus,
            mix(idle_outline(p), p.accent, focus.max(hover * 0.32)),
        );
        value(ui, r);
        chevron(
            ui,
            r.right_center() - egui::vec2(17., 0.),
            mix(p.text2, p.accent, hover),
            1. + phase * 2.,
        );
        MenuPanel {
            id,
            width,
            height,
            search,
            phase,
        }
        .show(ui, p, &resp, menu);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Fields and compact action menus share one popup surface and placement policy.
pub struct MenuPanel {
    pub id: egui::Id,
    pub width: f32,
    pub height: f32,
    pub search: bool,
    pub phase: f32,
}
impl MenuPanel {
    pub fn show(self, ui: &mut Ui, p: &Pal, resp: &egui::Response, menu: impl FnOnce(&mut Ui)) {
        let Self {
            id,
            width,
            height,
            search,
            phase,
        } = self;
        let open = ui.memory(|m| m.is_popup_open(id));
        let r = resp.rect;
        if !open {
            motion::dismiss_menu(ui, id, r, phase);
        } else if !ui.is_enabled() || !ui.is_rect_visible(r) {
            ui.memory_mut(|m| m.close_popup());
        } else {
            let screen = ui.ctx().screen_rect();
            let layout = placement(
                screen,
                ui.clip_rect(),
                r,
                height,
                if search { width.max(212.) } else { width },
                phase,
            );
            let side = if layout.up {
                egui::AboveOrBelow::Above
            } else {
                egui::AboveOrBelow::Below
            };
            // A separate anchor keeps the original hit rect and focus outline fixed.
            let mut anchor = resp.clone();
            anchor.rect = layout.anchor;
            let mut host = ui.new_child(egui::UiBuilder::new().id_salt(id));
            host.spacing_mut().menu_margin = egui::Margin::same(MENU_PAD);
            let style = host.visuals_mut();
            style.popup_shadow = Default::default();
            style.window_fill = Color32::TRANSPARENT;
            style.window_stroke = Stroke::NONE;
            egui::popup::popup_above_or_below_widget(
                &host,
                id,
                &anchor,
                side,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    let pad = f32::from(MENU_PAD);
                    ui.visuals_mut().window_fill = p.card;
                    ui.set_width((layout.anchor.width() - 2. * pad).max(1.));
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.spacing_mut().scroll.floating_allocated_width = 0.;
                    ui.multiply_opacity(0.24 + 0.76 * phase);
                    let painter = ui.painter().with_clip_rect(screen);
                    let shade = painter.add(egui::Shape::Noop);
                    let shell = painter.add(egui::Shape::Noop);
                    if search {
                        menu(ui);
                    } else {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, true])
                            .max_height(layout.height)
                            .show(ui, menu);
                    }
                    let bounds = ui.min_rect().expand(pad);
                    let shadow = egui::epaint::Shadow {
                        offset: [0, if layout.up { -3 } else { 3 }],
                        blur: 15,
                        spread: 0,
                        color: p.shadow,
                    };
                    painter.set(shade, shadow.as_shape(bounds, MENU_RADIUS));
                    painter.set(
                        shell,
                        egui::epaint::RectShape::new(
                            bounds,
                            MENU_RADIUS,
                            p.card,
                            Stroke::new(hairline_width(ui), p.border),
                            StrokeKind::Inside,
                        ),
                    );
                    motion::remember_menu(ui, id, r, bounds, shell);
                },
            );
        }
    }
}
#[test]
fn menu_avoids_fixed_footer_without_clipping_filter_menus() {
    let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 820.));
    let pane = screen.with_min_y(125.).with_max_y(710.);
    let r = Rect::from_min_size(egui::pos2(430., 648.), egui::vec2(320., CONTROL_H));
    let height = 2. * MENU_ROW;
    let menu = placement(screen, pane, r, height, r.width(), 1.);
    assert!(menu.up);
    assert_eq!(menu.height, height);
    let filter = r.translate(egui::vec2(0., -570.));
    let menu = placement(screen, filter, filter, height, filter.width(), 1.);
    assert!(!menu.up);
    assert_eq!(menu.height, height);
}

#[test]
fn menus_preserve_gap_and_flip_within_the_viewport() {
    for h in [384., 580., 820.] {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(520., h));
        for y in [18., h / 2., h - 72.] {
            let r = Rect::from_min_size(egui::pos2(22., y), egui::vec2(300., CONTROL_H));
            let pos = placement(screen, screen, r, 8. * MENU_ROW, r.width(), 1.);
            let full = pos.height + 2. * f32::from(MENU_PAD);
            let top = if pos.up {
                pos.anchor.top() - full
            } else {
                pos.anchor.bottom()
            };
            assert!(top >= 5. && top + full <= h - 5.);
            assert_eq!(pos.anchor.width(), r.width());
            assert_eq!(
                if pos.up {
                    r.top() - top - full
                } else {
                    top - r.bottom()
                },
                MENU_GAP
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
    let h = motion::state(
        ui.ctx(),
        response.id.with("start-hot"),
        enabled && response.hovered(),
        motion::Motion::Hover,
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
    icons::animated_icon(
        painter,
        c,
        16.,
        icons::Ic::Play,
        fg,
        1.45,
        if enabled {
            motion::icon_intent(&response)
        } else {
            0.
        },
    );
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

/// A password edit has a single text hit area and a separate eye action.
/// Each caller supplies a stable, non-secret control id.
pub fn password(
    ui: &mut Ui,
    p: &Pal,
    value: &mut String,
    visible: &mut bool,
    hint: &str,
    font: egui::FontId,
) -> egui::Response {
    let id = ui.next_auto_id().with("password");
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CONTROL_H), Sense::hover());
    let inner = field_content(r, TEXT_INSET, r.right() - 36.);
    ui.painter().rect_filled(r, RADIUS, p.card);
    let mut field = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    field.shrink_clip_rect(inner);
    let response = field.add(
        egui::TextEdit::singleline(value)
            .id(id)
            .frame(false)
            .margin(0.)
            .vertical_align(egui::Align::Center)
            .font(font)
            .text_color(p.text)
            .password(!*visible)
            .desired_width(f32::INFINITY)
            .hint_text(egui::RichText::new(hint).color(p.text3)),
    );
    reveal(ui, p, r, visible);
    let t = motion::state(
        ui.ctx(),
        id.with("focus"),
        response.has_focus(),
        motion::Motion::Focus,
    );
    field_outline(ui, r, t, mix(idle_outline(p), p.accent, t));
    response
}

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
    let hover = motion::state(
        ui.ctx(),
        res.id.with("hot"),
        res.hovered() || res.has_focus(),
        motion::Motion::Hover,
    );
    if hover > 0. {
        painter.rect_filled(r, RADIUS, p.hover.gamma_multiply(hover));
    }
    let color = mix(p.text2, p.text, if *visible { 1. } else { hover });
    icons::animated_icon(
        painter,
        c,
        18.,
        if *visible {
            icons::Ic::Eye
        } else {
            icons::Ic::EyeOff
        },
        color,
        1.35,
        motion::icon_intent(&res),
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
}

pub fn check_cell(
    ui: &mut Ui,
    p: &Pal,
    value: &mut bool,
    label: &str,
    width: f32,
    font: egui::FontId,
) -> egui::Response {
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(width, 26.), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    let t = motion::state(
        ui.ctx(),
        resp.id.with("fill"),
        *value,
        motion::Motion::Control,
    );
    let h = motion::state(
        ui.ctx(),
        resp.id.with("hover"),
        resp.hovered() || resp.has_focus(),
        motion::Motion::Hover,
    );
    let painter = ui.painter();
    let center = r.left_center() + Vec2::new(11., 0.);
    let square = Rect::from_center_size(center, Vec2::splat(15.));
    let enabled = ui.is_enabled();
    let accent = if enabled { p.accent } else { p.text3 };
    let ink = mix(p.text3, accent, t.max(h));
    painter.rect_filled(r, RADIUS, p.hover.gamma_multiply(h));
    painter.rect_filled(square, 4, mix(p.card, accent, t));
    painter.rect_stroke(square, 4, Stroke::new(1_f32, ink), StrokeKind::Inside);
    if t > 0. {
        icons::icon(
            painter,
            center,
            13.,
            icons::Ic::Check,
            p.on_accent.gamma_multiply(t),
            1.7,
            accent,
        );
    }
    painter.with_clip_rect(r.intersect(ui.clip_rect())).text(
        r.left_center() + Vec2::new(27., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        if enabled { p.text2 } else { p.text3 },
    );
    if resp.has_focus() {
        painter.rect_stroke(r, RADIUS, Stroke::new(1_f32, p.accent), StrokeKind::Inside);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
