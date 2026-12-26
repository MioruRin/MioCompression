use crate::design::theme;
use crate::design::{
    self as controls,
    icons::{icon, Ic},
    motion::{noanim, state as motion, Motion},
    Pal,
};
use crate::*;
pub fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    fit_label(ui, text, font, max_w, false)
}

/// 保留文件名两端，便于区分带相同前缀的文件、版本和分卷。
pub fn compact_filename(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    fit_label(ui, text, font, max_w, true)
}

fn fit_label(ui: &Ui, text: &str, font: &FontId, max_w: f32, keep_end: bool) -> String {
    let width = |v: &str| ui.painter().text_width(v, font);
    let w = width(text);
    if w <= max_w {
        return text.to_owned();
    }
    let remaining = max_w - width("…");
    if remaining < 0. {
        return String::new();
    }
    let mut suffix = "";
    let mut space = remaining;
    let cleaned;
    let text = if text.contains('\r') {
        cleaned = text.replace('\r', "");
        cleaned.as_str()
    } else {
        text
    };
    let mut prefix = if text.contains('\n') {
        // Explicit line breaks still need the row-aware layout.
        let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE));
        galley
            .rows
            .iter()
            .flat_map(|r| &r.glyphs)
            .take_while(|g| g.max_x() <= space)
            .map(|g| g.chr)
            .collect::<String>()
    } else {
        if keep_end {
            let budget = (remaining * 0.42).min(112.);
            let index = ui.fonts(|f| f.suffix_start(text, font, w, budget));
            let end = &text[index..];
            if !end.is_empty() {
                let available = max_w - width(&format!("…{end}"));
                if available > 0. {
                    space = available;
                    suffix = end;
                }
            }
        }
        let end = ui.fonts(|f| f.prefix_end(text, font, space));
        text[..end].to_owned()
    };
    loop {
        let result = format!("{}…{suffix}", prefix.trim_end());
        if width(&result) <= max_w || prefix.pop().is_none() {
            return result;
        }
    }
}

/// One painted marker per selection group. Coordinates are relative to the
/// group so scrolling never changes the destination or starts an animation.
#[derive(Clone, Copy)]
struct Slide {
    key: Id,
    offset: Vec2,
    size_delta: Vec2,
    start: f64,
    pass: u64,
}
impl Slide {
    fn rect(self, target: Rect, now: f64) -> Rect {
        let t = ((now - self.start) / f64::from(Motion::Control.seconds())).clamp(0., 1.) as f32;
        let remaining = 1. - t * t * (3. - 2. * t);
        Rect::from_min_size(
            target.min + self.offset * remaining,
            target.size() + self.size_delta * remaining,
        )
    }
}

pub fn slide_rect(
    ctx: &Context,
    group: Id,
    selection: impl std::hash::Hash,
    origin: Pos2,
    target: Rect,
) -> Rect {
    if noanim() {
        return target;
    }
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let key = Id::new(selection);
    let local = target.translate(-origin.to_vec2());
    let id = group.with(("slide", ctx.viewport_id()));
    let (rect, moving) = ctx.data_mut(|data| {
        let (mut slide, prior) = data.get_temp::<(Slide, Rect)>(id).unwrap_or((
            Slide {
                key,
                offset: Vec2::ZERO,
                size_delta: Vec2::ZERO,
                start: now - 1.,
                pass,
            },
            local,
        ));
        if pass.saturating_sub(slide.pass) > 1 {
            slide = Slide {
                key,
                offset: Vec2::ZERO,
                size_delta: Vec2::ZERO,
                start: now - 1.,
                pass,
            };
        } else if slide.key != key {
            let from = slide.rect(prior, now);
            slide = Slide {
                key,
                offset: from.min - local.min,
                size_delta: from.size() - local.size(),
                start: now,
                pass,
            };
        }
        slide.pass = pass;
        data.insert_temp(id, (slide, local));
        (
            slide.rect(local, now),
            now - slide.start < f64::from(Motion::Control.seconds()),
        )
    });
    if moving {
        ctx.request_repaint();
    }
    rect.translate(origin.to_vec2())
}

pub fn sliding_line(ui: &Ui, group: Id, item: usize, origin: Pos2, rect: Rect, color: Color32) {
    let line = slide_rect(ui.ctx(), group, item, origin, rect);
    ui.painter().rect_filled(line, 0, color);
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
    let face = controls::selected_face(p, p.panel());
    painter.add(
        controls::Elevation::Card
            .frame(p, face, painter.pixels_per_point())
            .corner_radius(theme::RADIUS - 2)
            .paint(tile),
    );
}

pub fn segment_surface(ui: &Ui, p: &Pal, resp: &Response, on: bool, h: f32) {
    let tile = resp.rect.shrink(3.);
    if !on && h > 0. {
        controls::feedback::hover_surface(ui.painter(), p, tile, h);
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
    let height = theme::CONTROL_H.max(ui.ctx().touch_target());
    let (inner, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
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
            resp.widget_info(|| {
                crate::WidgetInfo::selected(
                    crate::WidgetType::RadioButton,
                    resp.enabled(),
                    on,
                    *label,
                )
            });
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
            ui.ctx().set_cursor_icon(crate::CursorIcon::PointingHand);
        }
        if resp.clicked() && !on {
            out = Some(i);
        }
    }
    out
}
pub fn preference_copy(
    ui: &Ui,
    p: &Pal,
    at: Pos2,
    last: f32,
    label: &str,
    note: Option<(&str, Color32)>,
) -> bool {
    let x = at.x + 34.;
    let text = |dy, value: &str, font: FontId, color| {
        let line = ellipsize(ui, value, &font, (last - x).max(1.));
        ui.painter().text_ref(
            Pos2::new(x, at.y + dy),
            Align2::LEFT_CENTER,
            &line,
            font,
            color,
        );
        line != value
    };
    let mut clipped = text(
        if note.is_some() { -10. } else { 0. },
        label,
        theme::semibold(13.),
        p.text,
    );
    if let Some((hint, color)) = note {
        clipped |= text(10., hint, theme::ui(12.), color);
    }
    clipped
}

pub struct ChoicePreference<'a> {
    pub icon: Ic,
    pub label: &'a str,
    pub note: &'a str,
    pub options: &'a [&'a str],
    pub selected: usize,
}

/// 标题与说明沿用偏好行。仅行尾的各分段接收点击与键盘操作。
pub fn preference_choice(
    ui: &mut Ui,
    p: &Pal,
    bounds: Rect,
    key: &str,
    item: ChoicePreference<'_>,
) -> Option<usize> {
    let at = bounds.left_center();
    icon(
        ui.painter(),
        at + crate::vec2(10., 0.),
        18.,
        item.icon,
        p.text2,
        1.45,
        p.bg,
    );
    let width = (item.options.len() as f32 * 80.).min(bounds.width() * 0.48);
    let strip = Rect::from_center_size(
        bounds.right_center() - crate::vec2(width * 0.5, 0.),
        crate::vec2(width, theme::CONTROL_H),
    );
    let copy = bounds.with_max_x(strip.left() - theme::GAP_4);
    if preference_copy(
        ui,
        p,
        at,
        copy.right(),
        item.label,
        Some((item.note, p.text3)),
    ) {
        ui.interact(copy, ui.id().with((key, "note")), Sense::hover())
            .on_hover_text(format!("{}\n{}", item.label, item.note));
    }
    let mut buttons = pane(ui, key, strip);
    segmented_choice(&mut buttons, p, key, item.options, item.selected, None)
}

pub fn pane(ui: &mut Ui, id: impl std::hash::Hash, rect: Rect) -> Ui {
    let mut child = ui.new_child(
        crate::UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(crate::Layout::top_down(crate::Align::Min)),
    );
    child.shrink_clip_rect(rect);
    child.spacing_mut().scroll.floating_allocated_width = 0.;
    child.spacing_mut().interact_size.y = theme::CONTROL_H;
    child
}
