//! A backend-independent display list, grouped by ordered layers.
use crate::*;
use std::{collections::BTreeMap, ops::RangeInclusive, sync::Arc};
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct TextureId(pub u64);
#[derive(Clone)]
pub struct ColorImage {
    pub size: [usize; 2],
    pub pixels: Vec<Color32>,
}
impl ColorImage {
    pub fn from_rgba_unmultiplied(size: [usize; 2], rgba: &[u8]) -> Self {
        assert_eq!(size[0] * size[1] * 4, rgba.len());
        Self {
            size,
            pixels: rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3]))
                .collect(),
        }
    }
    pub fn width(&self) -> usize {
        self.size[0]
    }
    pub fn height(&self) -> usize {
        self.size[1]
    }
}
#[derive(Clone, Copy, Default)]
pub struct TextureOptions {
    pub linear: bool,
}
impl TextureOptions {
    pub const LINEAR: Self = Self { linear: true };
}
#[derive(Clone)]
pub struct TextureHandle {
    pub(crate) id: TextureId,
    pub(crate) pixels: Arc<ColorImage>,
}
impl TextureHandle {
    pub fn id(&self) -> TextureId {
        self.id
    }
    pub fn size(&self) -> [usize; 2] {
        self.pixels.size
    }
    pub fn size_vec2(&self) -> Vec2 {
        Vec2::from(self.size().map(|v| v as f32))
    }
}
#[derive(Default, Clone)]
pub struct Mesh {
    pub vertices: Vec<(Pos2, Color32)>,
    pub indices: Vec<u32>,
}
impl Mesh {
    pub fn colored_vertex(&mut self, p: Pos2, c: Color32) {
        self.vertices.push((p, c))
    }
    pub fn add_triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c])
    }
}
#[derive(Clone, Copy)]
pub struct RectShape {
    pub rect: Rect,
    pub corner_radius: CornerRadius,
    pub fill: Color32,
    pub stroke: Stroke,
    pub stroke_kind: StrokeKind,
}
impl RectShape {
    pub fn new(
        rect: Rect,
        r: impl Into<CornerRadius>,
        fill: Color32,
        s: impl Into<Stroke>,
        stroke_kind: StrokeKind,
    ) -> Self {
        Self {
            rect,
            corner_radius: r.into(),
            fill,
            stroke: s.into(),
            stroke_kind,
        }
    }
}
#[derive(Clone)]
pub struct TextShape {
    pub pos: Pos2,
    pub galley: Arc<Galley>,
    pub color: Color32,
}
/// Immutable, bounded command group for non-interactive vector artwork.
pub struct Drawing {
    #[cfg(feature = "native-surfaces")]
    pub(crate) surface: Option<surface::Surface>,
    pub(crate) serial: u64,
    shapes: Vec<Shape>,
    bounds: Rect,
}
impl Drawing {
    pub(crate) fn group(shapes: Vec<Shape>) -> Arc<Self> {
        let bounds = shapes
            .iter()
            .map(drawing_extent)
            .fold(Rect::NOTHING, Rect::union);
        Self::with_bounds(shapes, bounds)
    }
    fn with_bounds(shapes: Vec<Shape>, bounds: Rect) -> Arc<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        Arc::new(Self {
            #[cfg(feature = "native-surfaces")]
            surface: None,
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
            shapes,
            bounds,
        })
    }
    pub fn serial(&self) -> u64 {
        self.serial
    }
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }
}
pub(crate) fn drawing_extent(shape: &Shape) -> Rect {
    match shape {
        Shape::Rect(r) => r.rect.expand(r.stroke.width),
        Shape::Vec(v) => v
            .iter()
            .map(drawing_extent)
            .fold(Rect::NOTHING, Rect::union),
        Shape::Text(t) => {
            let mut r = shape.visual_bounding_rect();
            for g in t.galley.rows.iter().flat_map(|r| &r.glyphs) {
                let p = t.pos + g.pos.to_vec2() + vec2(0., g.baseline);
                r = r.union(Rect::from_center_size(p, Vec2::splat(g.scale * 3.)));
            }
            r
        }
        _ => shape.visual_bounding_rect(),
    }
}
pub(crate) fn cost(s: &Shape) -> usize {
    match s {
        Shape::Image(..) | Shape::Cached(..) => usize::MAX,
        Shape::Vec(v) => v.iter().fold(1usize, |n, s| n.saturating_add(cost(s))),
        Shape::Path(v, ..) => 1 + v.len(),
        Shape::Mesh(m) => 1 + m.vertices.len() + m.indices.len(),
        Shape::Text(t) => 1 + t.galley.text().len(),
        _ => 1,
    }
}
#[derive(Clone)]
pub enum Shape {
    Cached(Arc<Drawing>),
    Noop,
    Rect(RectShape),
    Text(TextShape),
    Vec(Vec<Shape>),
    Shadow(Rect, CornerRadius, Shadow),
    Path(Vec<Pos2>, bool, Color32, Stroke),
    Circle(Pos2, f32, Color32, Stroke),
    Mesh(Mesh),
    Image(Arc<ColorImage>, Rect, Rect, Color32),
}
impl Shadow {
    pub fn as_shape(self, r: Rect, radius: impl Into<CornerRadius>) -> Shape {
        Shape::Shadow(r, radius.into(), self)
    }
}
impl From<RectShape> for Shape {
    fn from(r: RectShape) -> Self {
        Self::Rect(r)
    }
}
impl Shape {
    pub fn line(points: Vec<Pos2>, stroke: impl Into<Stroke>) -> Self {
        Self::Path(points, false, Color32::TRANSPARENT, stroke.into())
    }
    pub fn closed_line(points: Vec<Pos2>, stroke: impl Into<Stroke>) -> Self {
        Self::Path(points, true, Color32::TRANSPARENT, stroke.into())
    }
    pub fn convex_polygon(points: Vec<Pos2>, color: Color32, stroke: impl Into<Stroke>) -> Self {
        Self::Path(points, true, color, stroke.into())
    }
    pub fn rect_filled(r: Rect, radius: impl Into<CornerRadius>, color: Color32) -> Self {
        RectShape::new(r, radius, color, Stroke::NONE, StrokeKind::Inside).into()
    }
    pub fn rect_stroke(
        r: Rect,
        radius: impl Into<CornerRadius>,
        stroke: impl Into<Stroke>,
        kind: StrokeKind,
    ) -> Self {
        RectShape::new(r, radius, Color32::TRANSPARENT, stroke, kind).into()
    }
    pub fn mesh(mesh: Mesh) -> Self {
        Self::Mesh(mesh)
    }
    pub fn translate(&mut self, d: Vec2) {
        match self {
            Self::Noop => (),
            Self::Rect(r) => r.rect = r.rect.translate(d),
            Self::Text(t) => t.pos += d,
            Self::Circle(p, ..) => *p += d,
            Self::Shadow(r, ..) | Self::Image(_, r, ..) => *r = r.translate(d),
            Self::Path(v, ..) => v.iter_mut().for_each(|p| *p += d),
            Self::Mesh(m) => m.vertices.iter_mut().for_each(|(p, _)| *p += d),
            Self::Cached(group) => {
                #[cfg(feature = "native-surfaces")]
                if let Some(surface) = group.surface {
                    let mut parts = group.shapes.clone();
                    for part in &mut parts {
                        part.translate(d);
                    }
                    *self = surface.attach(parts);
                    return;
                }
                *self = Self::Vec(group.shapes.clone());
                self.translate(d);
            }
            Self::Vec(v) => v.iter_mut().for_each(|s| s.translate(d)),
        }
    }
}
#[derive(Clone)]
pub struct ClippedShape {
    pub clip_rect: Rect,
    pub shape: Shape,
    pub opacity: f32,
}
pub mod layers {
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct ShapeIdx(pub usize);
}
use layers::ShapeIdx;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Default)]
pub enum Order {
    #[default]
    Background,
    Middle,
    Foreground,
    Tooltip,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Default)]
pub struct LayerId {
    pub order: Order,
    pub id: Id,
}
impl LayerId {
    pub fn new(order: Order, id: Id) -> Self {
        Self { order, id }
    }
}
#[derive(Default)]
pub struct PaintList(Vec<ClippedShape>, Vec<render::Plane>);
impl PaintList {
    pub fn all_entries(&self) -> impl Iterator<Item = &ClippedShape> {
        self.0.iter()
    }
}
#[derive(Default)]
pub struct Graphics {
    base: PaintList,
    other: BTreeMap<LayerId, PaintList>,
    reserve: usize,
}
impl Graphics {
    pub fn get(&self, l: LayerId) -> Option<&PaintList> {
        if l == LayerId::default() {
            return (!self.base.0.is_empty()).then_some(&self.base);
        }
        self.other.get(&l)
    }
    fn list(&mut self, layer: LayerId) -> &mut PaintList {
        if layer == LayerId::default() {
            if self.base.0.capacity() == 0 && self.reserve > 0 {
                self.base.0.reserve_exact(self.reserve);
            }
            &mut self.base
        } else {
            self.other.entry(layer).or_default()
        }
    }
    pub(crate) fn take(&mut self, planes: &mut Vec<render::Plane>) -> Vec<ClippedShape> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Flatten);
        let mut list = Vec::new();
        // The default background (order 0, id 0) sorts before every other layer.
        self.reserve = (self.base.0.len() + 8).min(2048);
        let base = std::mem::take(&mut self.base);
        for layer in std::iter::once(base).chain(std::mem::take(&mut self.other).into_values()) {
            if layer.0.is_empty() {
                continue;
            }
            let base = list.len();
            if planes.last().is_some_and(|p| p.transition.is_some())
                && layer.1.first().is_none_or(|p| p.start != 0)
            {
                planes.push(render::Plane {
                    start: base,
                    transition: None,
                });
            }
            for mut plane in layer.1 {
                if plane.start >= layer.0.len() {
                    break;
                }
                plane.start += base;
                if plane.transition.is_some()
                    || planes.last().is_some_and(|p| p.transition.is_some())
                {
                    planes.push(plane);
                }
            }
            if base == 0 {
                list = layer.0;
            } else {
                list.extend(layer.0);
            }
        }
        list
    }
}
#[derive(Clone)]
pub struct Painter {
    pub(crate) ctx: Context,
    pub(crate) layer: LayerId,
    pub(crate) clip: Rect,
    pub(crate) opacity: f32,
    pub(crate) transition: Option<render::Transition>,
    pub(crate) display: Option<DisplayCache>,
}
impl Painter {
    pub fn new(ctx: Context, layer: LayerId, clip: Rect) -> Self {
        Self {
            ctx,
            layer,
            clip,
            transition: None,
            display: None,
            opacity: 1.,
        }
    }
    pub fn pixels_per_point(&self) -> f32 {
        self.ctx.pixels_per_point()
    }
    pub fn clip_rect(&self) -> Rect {
        self.clip
    }
    pub fn with_clip_rect(&self, clip: Rect) -> Self {
        Self {
            clip: clip.intersect(self.clip),
            ..self.clone()
        }
    }
    pub fn set_opacity(&mut self, n: f32) {
        self.opacity = n.clamp(0., 1.)
    }
    fn entry(&self, shape: Shape) -> ClippedShape {
        ClippedShape {
            shape,
            opacity: self.opacity,
            clip_rect: self.clip,
        }
    }
    /// Commands from this painter form an independent visual. Adjacent
    /// commands with the same transition share one surface.
    pub fn with_transition(&self, transition: render::Transition) -> Self {
        let mut paint = self.clone();
        if self.ctx.compositor() {
            paint.transition = Some(transition);
        }
        paint
    }
    pub fn add(&self, shape: impl Into<Shape>) -> ShapeIdx {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Commands);
        let item = self.entry(shape.into());
        self.ctx.graphics_mut(|g| {
            let list = g.list(self.layer);
            if list.1.last().and_then(|p| p.transition) != self.transition {
                list.1.push(render::Plane {
                    start: list.0.len(),
                    transition: self.transition,
                });
            }
            let v = &mut list.0;
            let idx = ShapeIdx(v.len());
            v.push(item);
            idx
        })
    }
    pub fn set(&self, id: ShapeIdx, shape: impl Into<Shape>) {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Commands);
        self.ctx
            .graphics_mut(|g| g.list(self.layer).0[id.0] = self.entry(shape.into()))
    }
    pub fn rect_filled(&self, r: Rect, rad: impl Into<CornerRadius>, c: Color32) -> ShapeIdx {
        self.add(Shape::rect_filled(r, rad, c))
    }
    pub fn rect_stroke(
        &self,
        r: Rect,
        rad: impl Into<CornerRadius>,
        s: impl Into<Stroke>,
        k: StrokeKind,
    ) -> ShapeIdx {
        self.add(Shape::rect_stroke(r, rad, s, k))
    }
    pub fn line_segment(&self, pts: [Pos2; 2], s: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::line(pts.into(), s))
    }
    pub fn hline(&self, x: RangeInclusive<f32>, y: f32, s: impl Into<Stroke>) -> ShapeIdx {
        self.line_segment([pos2(*x.start(), y), pos2(*x.end(), y)], s)
    }
    pub fn vline(&self, x: f32, y: RangeInclusive<f32>, s: impl Into<Stroke>) -> ShapeIdx {
        self.line_segment([pos2(x, *y.start()), pos2(x, *y.end())], s)
    }
    pub fn circle_filled(&self, p: Pos2, r: f32, c: Color32) -> ShapeIdx {
        self.add(Shape::Circle(p, r, c, Stroke::NONE))
    }
    pub fn circle_stroke(&self, p: Pos2, r: f32, s: impl Into<Stroke>) -> ShapeIdx {
        self.add(Shape::Circle(p, r, Color32::TRANSPARENT, s.into()))
    }
    pub fn text_width(&self, text: &str, id: &FontId) -> f32 {
        self.ctx.fonts(|fonts| fonts.text_width(text, id))
    }
    pub fn layout_label(&self, s: &str, font: FontId, color: Color32) -> Arc<Galley> {
        self.ctx.fonts(|f| f.layout_label(s, font, color))
    }
    pub(crate) fn display_job(&self, job: text::LayoutJob) -> Arc<Galley> {
        if let Some(cache) = &self.display {
            return cache.layout(self, job);
        }
        self.ctx.fonts(|f| f.layout_job(job))
    }
    pub fn label(&self, p: Pos2, a: Align2, s: &str, font: FontId, c: Color32) -> Rect {
        let g = self.layout_label(s, font, c);
        let r = a.anchor_size(p, g.size());
        self.galley(r.min, g, c);
        r
    }
    /// Static, non-sensitive decoration only. Include all geometry, style and
    /// content inputs in key. Use the supplied painter, no UI or side effects.
    /// Clip and opacity are evaluated on each replay. Font/DPI scope is automatic.
    pub fn cached_drawing(&self, key: Id, draw: impl FnOnce(&Painter)) {
        let key = key.with(self.pixels_per_point().to_bits());
        if let Some(group) = self.ctx.fonts(|f| f.drawing(key)) {
            self.add(Shape::Cached(group));
            return;
        }
        let start = self
            .ctx
            .graphics(|g| g.get(self.layer).map_or(0, |l| l.0.len()));
        // A persistent decorative group owns its commands. Never consume
        // per-document line slots on just its cold pass.
        let mut recorder = self.clone();
        recorder.display = None;
        draw(&recorder);
        let group = self.ctx.graphics_mut(|g| {
            let list = g.list(self.layer);
            let added = list.0.get(start..)?;
            if added.is_empty() || list.1.last().is_some_and(|p| p.start > start) {
                return None;
            }
            let mut budget = 4096usize;
            let mut bounds = Rect::NOTHING;
            for v in added {
                if v.clip_rect != self.clip || v.opacity != self.opacity {
                    return None;
                }
                budget = budget.checked_sub(cost(&v.shape))?;
                bounds = bounds.union(drawing_extent(&v.shape));
            }
            let shapes = list.0.drain(start..).map(|v| v.shape).collect();
            let group = Drawing::with_bounds(shapes, bounds);
            list.0.push(self.entry(Shape::Cached(group.clone())));
            Some(group)
        });
        if let Some(group) = group {
            self.ctx.fonts(|f| f.remember(key, group));
        }
    }
    pub fn layout_no_wrap(&self, s: String, font: FontId, c: Color32) -> Arc<Galley> {
        self.ctx.fonts(|f| f.layout_no_wrap(s, font, c))
    }
    pub fn galley(&self, pos: Pos2, galley: Arc<Galley>, color: Color32) {
        self.add(Shape::Text(TextShape { pos, galley, color }));
    }
    pub fn text(&self, p: Pos2, a: Align2, s: impl ToString, font: FontId, c: Color32) -> Rect {
        self.text_owned(p, a, s.to_string(), font, c)
    }
    /// Borrow the caption on a scoped cache hit.
    pub fn text_ref(&self, p: Pos2, a: Align2, s: &str, font: FontId, c: Color32) -> Rect {
        if let Some(cache) = &self.display {
            return cache.text(self, p, a, std::borrow::Cow::Borrowed(s), font, c);
        }
        self.text_owned(p, a, s.to_owned(), font, c)
    }
    pub fn text_owned(&self, p: Pos2, a: Align2, s: String, font: FontId, c: Color32) -> Rect {
        if let Some(cache) = &self.display {
            return cache.text(self, p, a, std::borrow::Cow::Owned(s), font, c);
        }
        let g = self.layout_no_wrap(s, font, c);
        let r = a.anchor_size(p, g.size());
        self.galley(r.min, g, c);
        r
    }
    pub fn image(&self, id: TextureId, r: Rect, uv: Rect, tint: Color32) {
        if let Some(image) = self.ctx.texture(id) {
            self.add(Shape::Image(image, r, uv, tint));
        }
    }
}

impl Painter {
    pub fn is_visible(&self) -> bool {
        self.opacity > 0. && self.clip.is_positive()
    }
    pub fn rect(
        &self,
        r: Rect,
        c: impl Into<CornerRadius>,
        fill: Color32,
        s: impl Into<Stroke>,
        kind: StrokeKind,
    ) -> layers::ShapeIdx {
        self.add(RectShape::new(r, c, fill, s, kind))
    }
}

impl Painter {
    pub fn layout(&self, text: String, font: FontId, c: Color32, width: f32) -> Arc<Galley> {
        self.ctx
            .fonts(|f| f.layout_job(text::LayoutJob::simple(text, font, c, width)))
    }
}
impl From<Mesh> for Shape {
    fn from(m: Mesh) -> Self {
        Self::Mesh(m)
    }
}
impl Shape {
    pub fn visual_bounding_rect(&self) -> Rect {
        let bounds = |r: Rect, p: Pos2| r.union(Rect::from_min_size(p, Vec2::ZERO));
        match self {
            Self::Rect(r) => r.rect,
            Self::Text(t) => Rect::from_min_size(t.pos, t.galley.size()),
            Self::Noop => Rect::NOTHING,
            Self::Cached(d) => d.bounds,
            Self::Vec(v) => v
                .iter()
                .map(Self::visual_bounding_rect)
                .fold(Rect::NOTHING, Rect::union),
            Self::Path(v, _, _, s) => v
                .iter()
                .copied()
                .fold(Rect::NOTHING, bounds)
                .expand(s.width * 0.5),
            Self::Shadow(r, _, s) => r
                .translate(vec2(s.offset[0] as f32, s.offset[1] as f32))
                .expand(s.blur as f32 * 0.5 + s.spread as f32),
            Self::Image(_, r, ..) => *r,
            Self::Circle(c, r, _, s) => Rect::from_center_size(*c, Vec2::splat(2. * r + s.width)),
            Self::Mesh(m) => m.vertices.iter().map(|v| v.0).fold(Rect::NOTHING, bounds),
        }
    }
}

#[cfg(test)]
mod retention_tests {
    use super::*;
    #[test]
    fn labels_use_the_active_book_dpi_and_ink_only() {
        let c = Context::default();
        let layout =
            |n, color| c.fonts(|f| f.layout_label("Settings", FontId::proportional(n), color));
        let a = layout(13., Color32::WHITE);
        assert!(Arc::ptr_eq(&a, &layout(13., Color32::WHITE)));
        assert!(!Arc::ptr_eq(&a, &layout(14., Color32::WHITE)));
        assert!(!Arc::ptr_eq(&a, &layout(13., Color32::BLACK)));
        c.set_pixels_per_point(2.);
        let b = layout(13., Color32::WHITE);
        assert!(!Arc::ptr_eq(&a, &b));
        c.set_fonts(FontDefinitions::default());
        assert!(!Arc::ptr_eq(&b, &layout(13., Color32::WHITE)));
        c.fonts(|f| {
            let raw = || {
                f.layout_no_wrap(
                    "input".to_owned(),
                    FontId::proportional(13.),
                    Color32::WHITE,
                )
            };
            assert!(!Arc::ptr_eq(&raw(), &raw()));
        })
    }
    #[test]
    fn illustrations_invalidate_and_evict_without_baking_clip_or_opacity() {
        let ctx = Context::default();
        let render = |x, dark, opacity| {
            let o = ctx.run(Default::default(), |c| {
                let mut p = c.layer_painter(LayerId::default());
                p.set_opacity(opacity);
                design::paper::illustration(
                    &p,
                    &design::pal(dark),
                    pos2(x, 180.),
                    1.,
                    design::paper::Paper::Unknown,
                    0.,
                );
            });
            assert_eq!(o.shapes.len(), 1);
            assert_eq!(o.shapes[0].opacity, opacity);
            let Shape::Cached(d) = &o.shapes[0].shape else {
                panic!()
            };
            assert!(d.shapes.len() > 5);
            d.serial()
        };
        let a = render(180., false, 1.);
        assert_eq!(a, render(180., false, 0.5));
        assert_ne!(a, render(180., true, 1.));
        for i in 0..17 {
            render(190. + i as f32, false, 1.);
        }
        let b = render(180., false, 1.);
        assert_ne!(a, b);
        ctx.set_pixels_per_point(1.5);
        assert_ne!(b, render(180., false, 1.));
    }
    #[test]
    fn compositor_spans_do_not_absorb_siblings_or_higher_layers() {
        let c = Context::default();
        c.0.compositor
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if !c.compositor() {
            return;
        }
        let m = motion::Motion::Dialog.dialog(Id::new("a"));
        let out = c.run(Default::default(), |c| {
            let base = c.layer_painter(LayerId::default());
            base.add(Shape::Noop);
            let child = base.with_transition(m);
            child.add(Shape::Noop);
            child.add(Shape::Noop);
            base.add(Shape::Noop);
            child.add(Shape::Noop);
            c.layer_painter(LayerId::new(Order::Tooltip, Id::new("tip")))
                .add(Shape::Noop);
        });
        let spans = out
            .planes
            .iter()
            .map(|p| (p.start, p.transition))
            .collect::<Vec<_>>();
        assert_eq!(
            spans,
            vec![(1, Some(m)), (3, None), (4, Some(m)), (5, None)]
        );
    }
}
