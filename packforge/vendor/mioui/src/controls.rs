use crate::*;
use std::{hash::Hash, ops::Range};

#[derive(Clone, Copy)]
pub struct Frame {
    pub fill: Color32,
    pub stroke: Stroke,
    pub corner_radius: CornerRadius,
    pub inner_margin: Margin,
    pub shadow: Shadow,
    /// Optional directional highlight inside the top edge. Never affects layout.
    pub top_light: Stroke,
}
impl Default for Frame {
    fn default() -> Self {
        Self::NONE
    }
}
impl Frame {
    pub const NONE: Self = Self {
        fill: Color32::TRANSPARENT,
        stroke: Stroke::NONE,
        corner_radius: CornerRadius::ZERO,
        inner_margin: Margin::same(0),
        shadow: Shadow::NONE,
        top_light: Stroke::NONE,
    };
    pub fn new() -> Self {
        Self::NONE
    }
    pub fn fill(mut self, c: Color32) -> Self {
        self.fill = c;
        self
    }
    pub fn stroke(mut self, s: impl Into<Stroke>) -> Self {
        self.stroke = s.into();
        self
    }
    pub fn shadow(mut self, s: Shadow) -> Self {
        self.shadow = s;
        self
    }
    pub fn top_light(mut self, light: Stroke) -> Self {
        self.top_light = light;
        self
    }
    pub fn corner_radius(mut self, r: impl Into<CornerRadius>) -> Self {
        self.corner_radius = r.into();
        self
    }
    pub fn inner_margin(mut self, m: impl Into<Margin>) -> Self {
        self.inner_margin = m.into();
        self
    }
    pub fn total_margin(&self) -> Margin {
        self.inner_margin
    }
    pub fn popup(s: &Style) -> Self {
        Self {
            fill: s.visuals.window_fill,
            stroke: s.visuals.window_stroke,
            corner_radius: s.visuals.menu_corner_radius,
            inner_margin: s.spacing.menu_margin,
            shadow: s.visuals.popup_shadow,
            top_light: Stroke::NONE,
        }
    }
    pub fn paint(&self, content: Rect) -> Shape {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Frame);
        let r = content + self.inner_margin;
        let rect = RectShape::new(
            r,
            self.corner_radius,
            self.fill,
            self.stroke,
            StrokeKind::Inside,
        )
        .into();
        let light = self.top_light;
        let lit = light.color.a() > 0 && light.width > 0. && r.height() >= light.width;
        let shadowed = self.shadow.color.a() > 0;
        if !lit && !shadowed {
            return rect;
        }
        let mut shapes = Vec::with_capacity(3);
        if shadowed {
            shapes.push(self.shadow.as_shape(r, self.corner_radius));
        }
        shapes.push(rect);
        if lit {
            let stripe = Rect::from_min_max(
                pos2(r.left() + self.corner_radius.nw as f32, r.top()),
                pos2(
                    r.right() - self.corner_radius.ne as f32,
                    r.top() + light.width,
                ),
            );
            if stripe.is_positive() {
                shapes.push(Shape::rect_filled(stripe, 0, light.color));
            }
        }
        Shape::Vec(shapes)
    }
    pub fn show<T>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        let idx = ui.painter().add(Shape::Noop);
        let mut c = ui.new_child(UiBuilder::new().max_rect(ui.cursor() - self.inner_margin));
        let inner = f(&mut c);
        let r = c.min_rect();
        ui.painter().set(idx, self.paint(r));
        let response = ui.allocate_rect(r + self.inner_margin, Sense::hover());
        InnerResponse { inner, response }
    }
}
#[derive(Clone, Copy, Default)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
    #[default]
    Center,
}
#[derive(Default)]
pub struct Panel {
    id: Id,
    edge: Edge,
    size: f32,
    frame: Option<Frame>,
    line: bool,
    separator: Option<Color32>,
}
pub type SidePanel = Panel;
pub type TopBottomPanel = Panel;
pub type CentralPanel = Panel;
impl Panel {
    fn at(id: impl Hash, edge: Edge) -> Self {
        Self {
            id: Id::new(id),
            edge,
            size: 100.,
            line: true,
            ..Default::default()
        }
    }
    pub fn top(id: impl Hash) -> Self {
        Self::at(id, Edge::Top)
    }
    pub fn bottom(id: impl Hash) -> Self {
        Self::at(id, Edge::Bottom)
    }
    pub fn left(id: impl Hash) -> Self {
        Self::at(id, Edge::Left)
    }
    pub fn right(id: impl Hash) -> Self {
        Self::at(id, Edge::Right)
    }
    pub fn exact_width(mut self, n: f32) -> Self {
        self.size = n;
        self
    }
    pub fn exact_height(mut self, n: f32) -> Self {
        self.size = n;
        self
    }
    pub fn frame(mut self, v: Frame) -> Self {
        self.frame = Some(v);
        self
    }
    pub fn separator_color(mut self, color: Color32) -> Self {
        self.separator = Some(color);
        self.line = true;
        self
    }
    pub fn show_separator_line(mut self, b: bool) -> Self {
        self.line = b;
        self
    }
    pub fn show<T>(self, ctx: &Context, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        let a = ctx.available_rect();
        let n = self.size;
        let (r, rest) = match self.edge {
            Edge::Left => (a.with_max_x(a.left() + n), a.with_min_x(a.left() + n)),
            Edge::Right => (a.with_min_x(a.right() - n), a.with_max_x(a.right() - n)),
            Edge::Top => (a.with_max_y(a.top() + n), a.with_min_y(a.top() + n)),
            Edge::Bottom => (a.with_min_y(a.bottom() - n), a.with_max_y(a.bottom() - n)),
            Edge::Center => (a, Rect::NOTHING),
        };
        ctx.set_available(rest);
        let frame = self.frame.unwrap_or_else(|| {
            Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .inner_margin(Margin::same(8))
        });
        let region = r - frame.total_margin();
        let mut ui = Ui::new(ctx.clone(), self.id, UiBuilder::new().max_rect(region));
        ui.shrink_clip_rect(r);
        ui.painter().add(frame.paint(region));
        if self.line {
            // The separator belongs to the shared edge, not the window perimeter.
            let hair = 1. / ctx.pixels_per_point().max(1.);
            let color = self.separator.unwrap_or(ui.visuals().window_stroke.color);
            let strip = match self.edge {
                Edge::Top => r.with_min_y(r.bottom() - hair),
                Edge::Bottom => r.with_max_y(r.top() + hair),
                Edge::Left => r.with_min_x(r.right() - hair),
                Edge::Right => r.with_max_x(r.left() + hair),
                Edge::Center => Rect::NOTHING,
            };
            if strip.is_positive() {
                ui.painter().rect_filled(strip, 0, color);
            }
        }
        let inner = f(&mut ui);
        let response = ui.interact(r, self.id, Sense::hover());
        InnerResponse { inner, response }
    }
}
#[derive(Clone, Default)]
pub struct RichText {
    pub text: String,
    pub color: Option<Color32>,
    pub font: Option<FontId>,
}
impl RichText {
    pub fn new(t: impl Into<String>) -> Self {
        Self {
            text: t.into(),
            ..Default::default()
        }
    }
    pub fn font(mut self, font: FontId) -> Self {
        self.font = Some(font);
        self
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = Some(c);
        self
    }
    pub fn size(self, size: f32) -> Self {
        self.font(FontId::proportional(size))
    }
}
impl From<&str> for RichText {
    fn from(t: &str) -> Self {
        Self::new(t)
    }
}
impl From<String> for RichText {
    fn from(t: String) -> Self {
        Self::new(t)
    }
}
impl From<&String> for RichText {
    fn from(t: &String) -> Self {
        Self::new(t)
    }
}
pub struct Label {
    content: RichText,
    sense: Sense,
    truncate: bool,
    selectable: bool,
}
impl Label {
    pub fn new(s: impl Into<RichText>) -> Self {
        Self {
            content: s.into(),
            sense: Sense::hover(),
            truncate: false,
            selectable: false,
        }
    }
    pub fn sense(mut self, s: Sense) -> Self {
        self.sense = s;
        self
    }
    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.truncate = false;
        self
    }
    pub fn selectable(mut self, v: bool) -> Self {
        self.selectable = v;
        self
    }
}
impl Widget for Label {
    fn ui(self, ui: &mut Ui) -> Response {
        let color = self
            .content
            .color
            .unwrap_or_else(|| ui.visuals().text_color());
        let font = self
            .content
            .font
            .unwrap_or_else(|| ui.style().text_styles[&TextStyle::Body].clone());
        let width = ui.available_width();
        let mut job = text::LayoutJob::simple(self.content.text, font, color, width);
        if self.truncate {
            job.wrap.max_rows = 1
        }
        let g = ui.painter().display_job(job);
        let (r, resp) = ui.allocate_exact_size(
            g.size(),
            if self.selectable {
                Sense::click_and_drag()
            } else {
                self.sense
            },
        );
        if self.selectable && resp.has_focus() {
            ui.painter()
                .rect_filled(r, 1, ui.visuals().selection.bg_fill);
            if ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy))) {
                ui.ctx().copy_text(g.text().into())
            }
        }
        ui.painter().galley(r.min, g, color);
        resp
    }
}
impl Ui {
    pub fn label(&mut self, t: impl Into<RichText>) -> Response {
        self.add(Label::new(t))
    }
    pub fn colored_label(&mut self, c: Color32, t: impl Into<RichText>) -> Response {
        self.label(t.into().color(c))
    }
}
#[derive(Default)]
pub struct Spinner(f32);
impl Spinner {
    pub fn new() -> Self {
        Self(16.)
    }
    pub fn size(self, size: f32) -> Self {
        Self(size)
    }
}
impl Widget for Spinner {
    fn ui(self, ui: &mut Ui) -> Response {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(self.0), Sense::hover());
        let a = if motion::noanim() {
            0.
        } else {
            ui.ctx().request_repaint();
            ui.input(|i| i.time as f32 * 6.)
        };
        let path = (0..20)
            .map(|i| {
                let t = a + i as f32 * 0.24;
                r.center() + vec2(t.sin(), -t.cos()) * (self.0 * 0.4)
            })
            .collect();
        ui.painter().add(Shape::line(
            path,
            Stroke::new(1.5, ui.visuals().text_color()),
        ));
        response
    }
}
pub enum AboveOrBelow {
    Above,
    Below,
}
pub enum PopupCloseBehavior {
    CloseOnClickOutside,
}
pub mod popup {
    use super::*;
    pub fn popup_below_widget<T>(
        ui: &Ui,
        id: Id,
        hit: &Response,
        close: PopupCloseBehavior,
        f: impl FnOnce(&mut Ui) -> T,
    ) -> Option<T> {
        popup_above_or_below_widget(ui, id, hit, AboveOrBelow::Below, close, f)
    }
    pub fn popup_above_or_below_widget<T>(
        ui: &Ui,
        id: Id,
        hit: &Response,
        side: AboveOrBelow,
        _: PopupCloseBehavior,
        f: impl FnOnce(&mut Ui) -> T,
    ) -> Option<T> {
        if !ui.memory(|m| m.is_popup_open(id)) {
            return None;
        }
        let ctx = ui.ctx();
        let screen = ctx.screen_rect();
        let key = id.with("popup-size");
        let last = ctx
            .data(|d| d.get_temp::<Vec2>(key))
            .unwrap_or(vec2(hit.rect.width(), 0.));
        let mut pos = match side {
            AboveOrBelow::Above => hit.rect.left_top() - vec2(0., last.y),
            AboveOrBelow::Below => hit.rect.left_bottom(),
        };
        pos = pos.min(screen.max - last).max(screen.min);
        let mut c = Ui::new(
            ctx.clone(),
            id,
            UiBuilder::new()
                .layer_id(LayerId::new(Order::Foreground, id))
                .max_rect(Rect::from_min_max(pos, screen.max)),
        );
        *c.visuals_mut() = ui.visuals().clone();
        *c.spacing_mut() = ui.spacing().clone();
        let res = Frame::popup(c.style()).show(&mut c, f);
        let r = res.response.rect;
        if r.size() != last {
            ctx.request_repaint();
            ctx.data_mut(|d| d.insert_temp(key, r.size()))
        }
        if ctx.input(|i| {
            i.key_pressed(Key::Escape)
                || (i.pointer.any_click()
                    && i.pointer
                        .hover_pos()
                        .is_some_and(|p| !r.contains(p) && !hit.rect.contains(p)))
        }) {
            ctx.memory_mut(|m| m.close_popup());
            ctx.request_repaint()
        }
        Some(res.inner)
    }
}
pub struct Modal {
    id: Id,
    frame: Frame,
    backdrop: Color32,
}
pub struct ModalResponse<T> {
    pub inner: T,
    pub response: Response,
    close: bool,
}
impl<T> ModalResponse<T> {
    pub fn should_close(&self) -> bool {
        self.close
    }
}
impl Modal {
    pub fn new(id: Id) -> Self {
        Self {
            id,
            frame: Frame::new(),
            backdrop: Color32::from_black_alpha(90),
        }
    }
    pub fn frame(mut self, v: Frame) -> Self {
        self.frame = v;
        self
    }
    pub fn backdrop_color(mut self, c: Color32) -> Self {
        self.backdrop = c;
        self
    }
    pub fn show<T>(self, ctx: &Context, f: impl FnOnce(&mut Ui) -> T) -> ModalResponse<T> {
        let screen = ctx.screen_rect();
        let layer = LayerId::new(Order::Middle, self.id);
        ctx.memory_mut(|m| m.modal(layer));
        ctx.layer_painter(layer)
            .with_transition(motion::Motion::Dialog.scrim(self.id))
            .rect_filled(screen, 0, self.backdrop);
        let key = self.id.with("modal-size");
        let measured = ctx.data(|d| d.get_temp::<Vec2>(key));
        let last = measured.unwrap_or(vec2(404., 220.));
        let r = Rect::from_center_size(screen.center(), last);
        let mut ui = Ui::new(
            ctx.clone(),
            self.id,
            UiBuilder::new()
                .layer_id(layer)
                .max_rect(Rect::from_min_max(r.min, screen.max)),
        );
        ui.set_transition(motion::Motion::Dialog.dialog(self.id));
        let out = self.frame.show(&mut ui, f);
        let r = out.response.rect;
        if last != r.size() {
            ctx.data_mut(|d| d.insert_temp(key, r.size()));
            if measured.is_none() && ctx.compositor() {
                ctx.request_discard("measure the modal before animating its final bounds");
            } else {
                ctx.request_repaint()
            }
        }
        let close = !ctx.memory(|m| m.any_popup_open())
            && ctx.input(|i| {
                i.key_pressed(Key::Escape)
                    || (i.pointer.any_click()
                        && i.pointer.hover_pos().is_some_and(|p| !r.contains(p)))
            });
        ModalResponse {
            inner: out.inner,
            response: out.response,
            close,
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct ScrollState {
    pub offset: Vec2,
}
pub struct ScrollOutput<T> {
    pub inner: T,
    pub state: ScrollState,
    pub inner_rect: Rect,
    pub content_size: Vec2,
}
pub struct ScrollArea {
    horizontal: bool,
    id: Option<Id>,
    offset: Option<f32>,
    shrink: [bool; 2],
    max: f32,
}
impl ScrollArea {
    pub fn vertical() -> Self {
        Self {
            horizontal: false,
            id: None,
            offset: None,
            shrink: [true, true],
            max: f32::INFINITY,
        }
    }
    pub fn horizontal() -> Self {
        Self {
            horizontal: true,
            ..Self::vertical()
        }
    }
    pub fn auto_shrink(mut self, v: [bool; 2]) -> Self {
        self.shrink = v;
        self
    }
    pub fn id_salt(mut self, k: impl Hash) -> Self {
        self.id = Some(Id::new(k));
        self
    }
    pub fn vertical_scroll_offset(mut self, y: f32) -> Self {
        self.offset = Some(y);
        self
    }
    pub fn max_height(mut self, v: f32) -> Self {
        self.max = v;
        self
    }
    pub fn show_rows<T>(
        self,
        ui: &mut Ui,
        h: f32,
        count: usize,
        f: impl FnOnce(&mut Ui, Range<usize>) -> T,
    ) -> ScrollOutput<T> {
        self.show(ui, |c| {
            let gap = c.spacing().item_spacing.y;
            let step = h + gap;
            let bounds = c.max_rect();
            let clip = c.clip_rect();
            let start = (((clip.top() - bounds.top()) / step).floor() as usize).min(count);
            let end =
                (((clip.bottom() - bounds.top()) / step).ceil() as usize + 1).clamp(start, count);
            c.add_space(start as f32 * step);
            let result = f(c, start..end);
            c.set_min_height((step * count as f32 - gap).max(0.));
            result
        })
    }
    pub fn show<T>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> T) -> ScrollOutput<T> {
        let id = ui
            .id()
            .with(("scroll", self.id.unwrap_or_else(|| ui.next_auto_id())));
        let horizontal = self.horizontal;
        let axis = |v: Vec2| if horizontal { v.x } else { v.y };
        let vector = |n: f32| if horizontal { vec2(n, 0.) } else { vec2(0., n) };
        let mut visible = ui.cursor();
        visible.max.y = visible.max.y.min(visible.min.y + self.max);
        let style = ui.spacing().scroll.clone();
        let (prev, total) = ui
            .data(|d| d.get_temp::<(f32, f32)>(id))
            .unwrap_or_default();
        let mut offset = self.offset.unwrap_or(prev);
        if ui.rect_contains_pointer(visible) {
            let delta = ui.input(|i| i.smooth_scroll_delta);
            let step = if horizontal && delta.x != 0. {
                delta.x
            } else {
                delta.y
            };
            if step != 0. && total > axis(visible.size()) {
                let next = (offset - step).clamp(0., total - axis(visible.size()));
                // Preserve unconsumed motion at a boundary so a platform
                // scroller can stop and an enclosing view can handle it.
                if next != offset {
                    offset = next;
                    ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
                    ui.ctx().request_repaint()
                }
            }
        }
        let mut bounds = visible.translate(-vector(offset));
        if total > axis(visible.size()) {
            if horizontal {
                bounds.max.y -= style.floating_allocated_width
            } else {
                bounds.max.x -= style.floating_allocated_width
            }
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(bounds).id_salt(id));
        child.shrink_clip_rect(visible);
        let inner = f(&mut child);
        let content = child.min_rect().size();
        let length = axis(content);
        let view = axis(visible.size());
        let max = (length - view).max(0.);
        if self.shrink[0] {
            visible.max.x = visible.max.x.min(
                visible.min.x
                    + content.x
                    + if !horizontal && max > 0. {
                        style.floating_allocated_width
                    } else {
                        0.
                    },
            )
        }
        if self.shrink[1] {
            visible.max.y = visible.max.y.min(
                visible.min.y
                    + content.y
                    + if horizontal && max > 0. {
                        style.floating_allocated_width
                    } else {
                        0.
                    },
            )
        }
        let painted = offset;
        if let Some((r, align)) = ui.memory_mut(|m| m.scroll_target.take()) {
            let a = axis(r.min - visible.min);
            let b = axis(r.max - visible.max);
            offset += align.map_or_else(
                || if a < 0. { a } else { b.max(0.) },
                |v| a + (b - a) * v.factor(),
            )
        }
        if max > 0. && view > 0. {
            let track = if horizontal {
                visible.with_min_y(visible.bottom() - 10.)
            } else {
                visible.with_min_x(visible.right() - 10.)
            };
            let hit = ui.interact(track, id.with("bar"), Sense::click_and_drag());
            let len = (view * view / length).max(18.).min(view);
            let span = (view - len).max(1.);
            if let Some(p) = hit.interact_pointer_pos() {
                if hit.dragged() {
                    offset += axis(ui.input(|i| i.pointer.delta())) * max / span
                } else if hit.clicked() {
                    offset = (axis(p - track.min) - len * 0.5) * max / span
                }
            }
            let active = hit.hovered() || hit.dragged();
            let width = if active {
                style.bar_width
            } else {
                style.floating_width
            };
            let begin = track.min + vector(offset.clamp(0., max) / max * span);
            let thickness = if horizontal {
                vec2(0., width)
            } else {
                vec2(width, 0.)
            };
            let thumb = Rect::from_min_size(
                begin + (track.size() - vector(view) - thickness) * 0.5,
                vector(len) + thickness,
            );
            let alpha = if hit.dragged() {
                style.interact_handle_opacity
            } else if active {
                style.active_handle_opacity
            } else {
                style.dormant_handle_opacity
            };
            ui.painter().rect_filled(
                thumb,
                width * 0.5,
                ui.visuals().text_color().gamma_multiply(alpha),
            );
        }
        offset = offset.clamp(0., max);
        if offset != painted || (total > view) != (length > view) {
            ui.ctx().request_repaint()
        }
        ui.data_mut(|d| d.insert_temp(id, (offset, length)));
        ui.advance_cursor_after_rect(visible);
        ScrollOutput {
            inner,
            state: ScrollState {
                offset: vector(offset),
            },
            inner_rect: visible,
            content_size: content,
        }
    }
}
