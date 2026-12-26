//! Flow layout in logical points. Explicit child regions do not consume their parent's cursor.
use crate::*;
use std::{hash::Hash, sync::Arc};
#[derive(Clone, Copy, Default)]
pub struct Layout {
    horizontal: bool,
    reverse: bool,
    align: Align,
    wrap: bool,
}
impl Layout {
    pub fn top_down(align: Align) -> Self {
        Self {
            align,
            ..Default::default()
        }
    }
    pub fn bottom_up(align: Align) -> Self {
        Self {
            reverse: true,
            ..Self::top_down(align)
        }
    }
    pub fn left_to_right(align: Align) -> Self {
        Self {
            horizontal: true,
            ..Self::top_down(align)
        }
    }
    pub fn right_to_left(align: Align) -> Self {
        Self {
            reverse: true,
            ..Self::left_to_right(align)
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct UiBuilder {
    salt: Option<Id>,
    max: Option<Rect>,
    layout: Option<Layout>,
    layer: Option<LayerId>,
    disabled: bool,
}
impl UiBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn id_salt(mut self, id: impl Hash) -> Self {
        self.salt = Some(Id::new(id));
        self
    }
    pub fn max_rect(mut self, r: Rect) -> Self {
        self.max = Some(r);
        self
    }
    pub fn layout(mut self, l: Layout) -> Self {
        self.layout = Some(l);
        self
    }
    pub fn layer_id(mut self, l: LayerId) -> Self {
        self.layer = Some(l);
        self
    }
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}
pub struct InnerResponse<T> {
    pub inner: T,
    pub response: Response,
}
pub trait Widget {
    fn ui(self, ui: &mut Ui) -> Response;
}
impl<F: FnOnce(&mut Ui) -> Response> Widget for F {
    fn ui(self, ui: &mut Ui) -> Response {
        self(ui)
    }
}
pub struct Ui {
    id: Id,
    index: usize,
    bounds: Rect,
    extent: Rect,
    cursor: Rect,
    layout: Layout,
    paint: Painter,
    #[cfg(feature = "mobile")]
    interaction_clip: Rect,
    style: Arc<Style>,
    enabled: bool,
}
impl Ui {
    pub fn new(ctx: Context, id: Id, b: UiBuilder) -> Self {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Layout);
        let bounds = b.max.unwrap_or_else(|| ctx.screen_rect());
        let layout = b.layout.unwrap_or_default();
        let layer = b.layer.unwrap_or_default();
        Self::from_parts(
            id,
            bounds,
            layout,
            ctx.layer_painter(layer),
            ctx.style(),
            !b.disabled,
        )
    }
    fn from_parts(
        id: Id,
        bounds: Rect,
        layout: Layout,
        paint: Painter,
        style: Arc<Style>,
        enabled: bool,
    ) -> Self {
        let mut origin = bounds.min;
        if layout.reverse {
            origin = if layout.horizontal {
                bounds.right_top()
            } else {
                bounds.left_bottom()
            }
        }
        Self {
            id,
            index: 0,
            bounds,
            extent: Rect::from_min_size(origin, Vec2::ZERO),
            cursor: bounds,
            layout,
            paint,
            #[cfg(feature = "mobile")]
            interaction_clip: Rect::from_min_max(
                pos2(f32::NEG_INFINITY, f32::NEG_INFINITY),
                pos2(f32::INFINITY, f32::INFINITY),
            ),
            style,
            enabled,
        }
    }
    pub fn new_child(&mut self, b: UiBuilder) -> Self {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Layout);
        let id = b
            .salt
            .map_or_else(|| self.next_auto_id(), |v| self.id.with(v));
        self.index += 1;
        // Inherit the existing visual state directly. Re-reading screen and
        // default style here would acquire two locks only to discard both.
        let mut paint = self.paint.clone();
        if let Some(layer) = b.layer.filter(|l| *l != paint.layer) {
            paint.layer = layer;
            paint.transition = None;
        }
        let child = Self::from_parts(
            id,
            b.max.unwrap_or(self.cursor),
            b.layout.unwrap_or(self.layout),
            paint,
            self.style.clone(),
            self.enabled && !b.disabled,
        );
        #[cfg(feature = "mobile")]
        let child = Self {
            interaction_clip: self.interaction_clip,
            ..child
        };
        child
    }
    /// Inherited by every child, even when its paint clip is expanded under a fixed bar.
    #[cfg(feature = "mobile")]
    pub fn shrink_interaction_clip(&mut self, visible: Rect) {
        self.interaction_clip = self.interaction_clip.intersect(visible);
    }
    pub fn interaction_clip(&self) -> Rect {
        #[cfg(feature = "mobile")]
        {
            self.clip_rect().intersect(self.interaction_clip)
        }
        #[cfg(not(feature = "mobile"))]
        {
            self.clip_rect()
        }
    }
    pub fn ctx(&self) -> &Context {
        &self.paint.ctx
    }
    /// Limit this to a subtree of non-sensitive display labels. The cache
    /// follows child widgets. Editors and ordinary font layout bypass it.
    pub fn set_display_cache(&mut self, cache: Option<&DisplayCache>) {
        self.paint.display = cache.cloned();
    }
    pub fn set_transition(&mut self, m: render::Transition) {
        self.paint = self.paint.with_transition(m);
    }
    pub fn painter(&self) -> &Painter {
        &self.paint
    }
    pub fn layer_id(&self) -> LayerId {
        self.paint.layer
    }
    pub fn opacity(&self) -> f32 {
        self.paint.opacity
    }
    pub fn multiply_opacity(&mut self, a: f32) {
        self.paint.set_opacity(self.paint.opacity * a)
    }
    pub fn id(&self) -> Id {
        self.id
    }
    pub fn make_persistent_id(&self, s: impl Hash) -> Id {
        self.id.with(s)
    }
    pub fn next_auto_id(&self) -> Id {
        self.id.with(self.index)
    }
    pub fn spacing(&self) -> &Spacing {
        &self.style.spacing
    }
    pub fn spacing_mut(&mut self) -> &mut Spacing {
        &mut Arc::make_mut(&mut self.style).spacing
    }
    pub fn visuals(&self) -> &Visuals {
        &self.style.visuals
    }
    pub fn visuals_mut(&mut self) -> &mut Visuals {
        &mut Arc::make_mut(&mut self.style).visuals
    }
    pub fn style(&self) -> &Style {
        &self.style
    }
    pub fn disable(&mut self) {
        self.enabled = false
    }
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
    pub fn min_rect(&self) -> Rect {
        self.extent
    }
    pub fn max_rect(&self) -> Rect {
        self.bounds
    }
    pub fn clip_rect(&self) -> Rect {
        self.paint.clip
    }
    pub fn set_clip_rect(&mut self, r: Rect) {
        self.paint.clip = r
    }
    pub fn shrink_clip_rect(&mut self, r: Rect) {
        self.paint.clip = self.paint.clip.intersect(r)
    }
    pub fn is_rect_visible(&self, r: Rect) -> bool {
        r.intersects(self.clip_rect())
    }
    pub fn rect_contains_pointer(&self, r: Rect) -> bool {
        self.ctx()
            .pointer_latest_pos()
            .is_some_and(|p| self.interaction_clip().intersect(r).contains(p))
    }
    pub fn available_rect_before_wrap(&self) -> Rect {
        self.cursor
    }
    pub fn cursor(&self) -> Rect {
        self.cursor
    }
    pub fn next_widget_position(&self) -> Pos2 {
        self.placement(Vec2::ZERO).min
    }
    pub fn available_width(&self) -> f32 {
        self.cursor.width().max(0.)
    }
    pub fn available_height(&self) -> f32 {
        self.cursor.height().max(0.)
    }
    pub fn set_min_height(&mut self, h: f32) {
        if self.layout.reverse && !self.layout.horizontal {
            self.extent.min.y = self.extent.min.y.min(self.bounds.bottom() - h)
        } else {
            self.extent.max.y = self.extent.max.y.max(self.bounds.top() + h)
        }
    }
    pub fn set_min_width(&mut self, w: f32) {
        if self.layout.reverse && self.layout.horizontal {
            self.extent.min.x = self.extent.min.x.min(self.bounds.right() - w)
        } else {
            self.extent.max.x = self.extent.max.x.max(self.bounds.left() + w)
        }
    }
    pub fn set_height(&mut self, h: f32) {
        self.bounds.max.y = self.bounds.top() + h;
        self.cursor.max.y = self.bounds.max.y;
        self.set_min_height(h)
    }
    pub fn set_width(&mut self, w: f32) {
        self.bounds.max.x = self.bounds.left() + w;
        self.cursor.max.x = self.bounds.max.x;
        self.set_min_width(w)
    }
    pub fn input<T>(&self, f: impl FnOnce(&InputState) -> T) -> T {
        self.ctx().input(f)
    }
    pub fn input_mut<T>(&self, f: impl FnOnce(&mut InputState) -> T) -> T {
        self.ctx().input_mut(f)
    }
    pub fn data<T>(&self, f: impl FnOnce(&Data) -> T) -> T {
        self.ctx().data(f)
    }
    pub fn data_mut<T>(&self, f: impl FnOnce(&mut Data) -> T) -> T {
        self.ctx().data_mut(f)
    }
    pub fn memory<T>(&self, f: impl FnOnce(&Memory) -> T) -> T {
        self.ctx().memory(f)
    }
    pub fn memory_mut<T>(&self, f: impl FnOnce(&mut Memory) -> T) -> T {
        self.ctx().memory_mut(f)
    }
    pub fn fonts<T>(&self, f: impl FnOnce(&Fonts) -> T) -> T {
        self.ctx().fonts(f)
    }
    pub fn scroll_to_rect(&self, r: Rect, a: Option<Align>) {
        self.ctx().scroll_to(r, a)
    }
    pub fn interact(&self, r: Rect, id: Id, sense: Sense) -> Response {
        self.ctx().hit(
            self.layer_id(),
            id,
            r,
            r.intersect(self.interaction_clip()),
            sense,
            self.enabled,
        )
    }
    fn placement(&self, size: Vec2) -> Rect {
        let l = self.layout;
        let shift = if l.horizontal {
            vec2(
                if l.reverse {
                    self.cursor.width() - size.x
                } else {
                    0.
                },
                (self.cursor.height() - size.y).max(0.) * l.align.factor(),
            )
        } else {
            vec2(
                (self.cursor.width() - size.x).max(0.) * l.align.factor(),
                if l.reverse {
                    self.cursor.height() - size.y
                } else {
                    0.
                },
            )
        };
        Rect::from_min_size(self.cursor.min + shift, size)
    }
    pub fn advance_cursor_after_rect(&mut self, r: Rect) -> Id {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Layout);
        let id = self.next_auto_id();
        self.index += 1;
        self.extent = self.extent.union(r);
        let gap = self.spacing().item_spacing;
        match (self.layout.horizontal, self.layout.reverse) {
            (true, true) => self.cursor.max.x = r.left() - gap.x,
            (true, false) => self.cursor.min.x = r.right() + gap.x,
            (false, true) => self.cursor.max.y = r.top() - gap.y,
            (false, false) => self.cursor.min.y = r.bottom() + gap.y,
        }
        id
    }
    pub fn add_space(&mut self, v: f32) {
        let mut end = self.next_widget_position();
        match (self.layout.horizontal, self.layout.reverse) {
            (true, false) => {
                self.cursor.min.x += v;
                end.x += v
            }
            (true, true) => {
                self.cursor.max.x -= v;
                end.x -= v
            }
            (false, false) => {
                self.cursor.min.y += v;
                end.y += v
            }
            (false, true) => {
                self.cursor.max.y -= v;
                end.y -= v
            }
        }
        self.extent = self.extent.union(Rect::from_min_size(end, Vec2::ZERO))
    }
    pub fn allocate_space(&mut self, s: Vec2) -> (Id, Rect) {
        if self.layout.wrap && s.x > self.available_width() && self.cursor.min.x > self.bounds.min.x
        {
            let h = self.cursor.height();
            self.cursor.min.x = self.bounds.left();
            self.cursor.min.y = self.extent.bottom() + self.spacing().item_spacing.y;
            self.cursor.max.y = self.cursor.min.y + h
        }
        let r = self.placement(s.max(Vec2::ZERO));
        (self.advance_cursor_after_rect(r), r)
    }
    pub fn allocate_exact_size(&mut self, size: Vec2, sense: Sense) -> (Rect, Response) {
        let (id, r) = self.allocate_space(size);
        (r, self.interact(r, id, sense))
    }
    pub fn allocate_rect(&mut self, r: Rect, sense: Sense) -> Response {
        let id = self.advance_cursor_after_rect(r);
        self.interact(r, id, sense)
    }
    pub fn add(&mut self, w: impl Widget) -> Response {
        w.ui(self)
    }
    pub fn put(&mut self, r: Rect, w: impl Widget) -> Response {
        let mut c = self.new_child(
            UiBuilder::new()
                .max_rect(r)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let out = c.add(w);
        self.advance_cursor_after_rect(r);
        out
    }
    pub fn scope_builder<T>(
        &mut self,
        b: UiBuilder,
        f: impl FnOnce(&mut Ui) -> T,
    ) -> InnerResponse<T> {
        let mut child = self.new_child(b);
        let inner = f(&mut child);
        let r = child.min_rect();
        let response = self.allocate_rect(r, Sense::hover());
        InnerResponse { inner, response }
    }
    pub fn scope<T>(&mut self, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.scope_builder(UiBuilder::new(), f)
    }
    pub fn push_id<T>(&mut self, id: impl Hash, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.scope_builder(UiBuilder::new().id_salt(id), f)
    }
    pub fn add_enabled_ui<T>(
        &mut self,
        enabled: bool,
        f: impl FnOnce(&mut Ui) -> T,
    ) -> InnerResponse<T> {
        self.scope(|ui| {
            if !enabled {
                ui.disable();
                ui.multiply_opacity(0.5)
            }
            f(ui)
        })
    }
    pub fn allocate_ui_with_layout<T>(
        &mut self,
        size: Vec2,
        layout: Layout,
        f: impl FnOnce(&mut Ui) -> T,
    ) -> InnerResponse<T> {
        let rect = self.placement(size);
        self.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), f)
    }
    pub fn allocate_ui<T>(&mut self, s: Vec2, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.allocate_ui_with_layout(s, self.layout, f)
    }
    pub fn with_layout<T>(&mut self, l: Layout, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.scope_builder(UiBuilder::new().layout(l), f)
    }
    fn row<T>(
        &mut self,
        align: Align,
        wrap: bool,
        f: impl FnOnce(&mut Ui) -> T,
    ) -> InnerResponse<T> {
        let mut layout = Layout::left_to_right(align);
        layout.wrap = wrap;
        let size = vec2(self.available_width(), self.spacing().interact_size.y);
        self.allocate_ui_with_layout(size, layout, f)
    }
    pub fn horizontal<T>(&mut self, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.row(Align::Center, false, f)
    }
    pub fn horizontal_top<T>(&mut self, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.row(Align::Min, false, f)
    }
    pub fn horizontal_wrapped<T>(&mut self, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.row(Align::Center, true, f)
    }
    pub fn vertical<T>(&mut self, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.with_layout(Layout::top_down(Align::Min), f)
    }
    pub fn vertical_centered<T>(&mut self, f: impl FnOnce(&mut Ui) -> T) -> InnerResponse<T> {
        self.with_layout(Layout::top_down(Align::Center), f)
    }
    pub fn columns<T>(&mut self, count: usize, f: impl FnOnce(&mut [Ui]) -> T) -> T {
        let gap = self.spacing().item_spacing.x;
        let step = (self.available_width() + gap) / count as f32;
        let r = self.cursor;
        let mut children: Vec<_> = (0..count)
            .map(|i| {
                self.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            r.min + vec2(i as f32 * step, 0.),
                            vec2(step - gap, r.height()),
                        ))
                        .layout(Layout::default()),
                )
            })
            .collect();
        let result = f(&mut children);
        let h = children
            .iter()
            .map(|c| c.min_rect().height())
            .fold(0., f32::max);
        self.advance_cursor_after_rect(r.with_max_y(r.top() + h));
        result
    }
    pub fn separator(&mut self) {
        let s = if self.layout.horizontal {
            vec2(1., self.available_height())
        } else {
            vec2(self.available_width(), 1.)
        };
        let (_, r) = self.allocate_space(s);
        self.painter()
            .rect_filled(r, 0, self.visuals().widgets.noninteractive.bg_stroke.color);
    }
}
pub fn run_test_ui(f: impl FnOnce(&mut Ui)) {
    let ctx = Context::default();
    ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, f);
    });
}
impl Ui {
    pub fn set_opacity(&mut self, a: f32) {
        self.paint.set_opacity(a)
    }
}
