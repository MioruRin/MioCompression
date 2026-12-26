//! Retention applies to pure layout and drawing only. Interaction, accessibility,
//! input, timers and actions remain live. Owners decide when a scope ends.
use crate::*;
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Invalidation {
    #[default]
    Clean,
    Composition,
    Paint,
    Layout,
}
/// Dependencies of the measured result and its appearance. Include every
/// measurement input in layout, including placement for absolute coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Revision {
    pub layout: Id,
    pub paint: Id,
}
#[derive(Clone, Copy, PartialEq)]
struct Placement {
    clip: Rect,
    opacity: f32,
    layer: LayerId,
    transition: Option<render::Transition>,
}
/// One leaf's measured layout and immutable paint commands. Own this together
/// with the model. No application callback or OS object is retained.
pub struct Retained<T> {
    layout: Option<T>,
    drawing: Option<Arc<Drawing>>,
    revision: Option<Revision>,
    placement: Option<Placement>,
    dirty: Invalidation,
    fonts: Option<Fonts>,
}
impl<T> Default for Retained<T> {
    fn default() -> Self {
        Self {
            layout: None,
            drawing: None,
            revision: None,
            placement: None,
            dirty: Invalidation::Layout,
            fonts: None,
        }
    }
}
impl<T> Retained<T> {
    pub fn invalidate(&mut self, change: Invalidation) {
        self.dirty = self.dirty.max(change);
        if change >= Invalidation::Paint {
            self.drawing = None;
        }
        if change == Invalidation::Layout {
            self.layout = None;
            self.fonts = None;
        }
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn layout(&self) -> Option<&T> {
        self.layout.as_ref()
    }
    /// A clean or composition-only update reuses the commands while taking
    /// the current clip, opacity and transition from the painter.
    pub fn show(
        &mut self,
        painter: &Painter,
        revision: Revision,
        measure: impl FnOnce() -> T,
        draw: impl FnOnce(&T) -> Vec<Shape>,
    ) -> Invalidation {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Retain);
        let placement = Placement {
            clip: painter.clip_rect(),
            opacity: painter.opacity,
            layer: painter.layer,
            transition: painter.transition,
        };
        let mut change = self.dirty;
        if self.placement != Some(placement) {
            change = change.max(Invalidation::Composition);
        }
        if self.revision.is_none_or(|k| k.paint != revision.paint) || self.drawing.is_none() {
            change = change.max(Invalidation::Paint);
        }
        if self.revision.is_none_or(|k| k.layout != revision.layout)
            || self
                .fonts
                .as_ref()
                .is_none_or(|old| !painter.ctx.fonts(|f| f.dpi == old.dpi && f.same_book(old)))
        {
            change = Invalidation::Layout;
        }
        if change == Invalidation::Layout {
            self.layout = Some(measure());
            self.fonts = Some(painter.ctx.fonts(Clone::clone));
        }
        if change >= Invalidation::Paint {
            let shapes = draw(self.layout.as_ref().unwrap());
            if shapes
                .iter()
                .try_fold(4096usize, |n, s| n.checked_sub(crate::paint::cost(s)))
                .is_some()
            {
                self.drawing = Some(Drawing::group(shapes));
            } else {
                self.drawing = None;
                painter.add(Shape::Vec(shapes));
            }
        }
        self.revision = Some(revision);
        self.placement = Some(placement);
        self.dirty = Invalidation::Clean;
        if let Some(group) = &self.drawing {
            painter.add(Shape::Cached(group.clone()));
        }
        change
    }
}

/// Opt-in display text, scoped to a view or document. Never attach to secrets,
/// logs, editors or arbitrary preview bodies. Entries die with the last handle.
#[derive(Clone, Default)]
pub struct DisplayCache(Arc<Mutex<Lines>>);
struct Line {
    font: FontId,
    width: f32,
    rows: usize,
    galley: Arc<Galley>,
    painted: Option<(Pos2, Arc<Drawing>)>,
}
#[derive(Default)]
struct Lines {
    fonts: Option<Fonts>,
    lines: Vec<Line>,
    pass: u64,
    next: usize,
}
const LIMIT: usize = 384;
struct Caption<'a> {
    text: Cow<'a, str>,
    font: FontId,
    color: Color32,
    wrap: text::Wrap,
}
impl DisplayCache {
    pub fn clear(&self) {
        *self.0.lock().unwrap() = Lines::default();
    }
    /// Slots follow emission order for locality. Always verify the original
    /// string and exact layout inputs, including after scrolling or reordering.
    fn resolve<R>(
        &self,
        p: &Painter,
        job: Caption<'_>,
        finish: impl FnOnce(&mut Line, bool) -> R,
    ) -> R {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Retain);
        let pass = p.ctx.cumulative_pass_nr();
        let mut state = self.0.lock().unwrap();
        let cache = &mut *state;
        p.ctx.fonts(|f| {
            if cache
                .fonts
                .as_ref()
                .is_none_or(|v| !v.same_book(f) || v.dpi != f.dpi)
            {
                cache.lines.clear();
                cache.fonts = Some(f.clone());
                cache.next = 0;
            }
            if cache.pass != pass {
                cache.lines.truncate(cache.next);
                cache.next = 0;
                cache.pass = pass;
            }
            let i = cache.next;
            let make = |job: Caption<'_>| Line {
                font: job.font.clone(),
                width: job.wrap.max_width,
                rows: job.wrap.max_rows,
                galley: f.layout_job(text::LayoutJob {
                    text: job.text.into_owned(),
                    font: job.font,
                    color: job.color,
                    wrap: job.wrap,
                }),
                painted: None,
            };
            if i >= LIMIT || job.text.len() > 256 {
                return finish(&mut make(job), false);
            }
            cache.next += 1;
            if let Some(slot) = cache.lines.get_mut(i) {
                if slot.font != job.font
                    || slot.width != job.wrap.max_width
                    || slot.rows != job.wrap.max_rows
                    || slot.galley.color != job.color
                    || slot.galley.text() != job.text
                {
                    *slot = make(job);
                }
                return finish(slot, true);
            }
            cache.lines.push(make(job));
            finish(cache.lines.last_mut().unwrap(), true)
        })
    }
    pub(crate) fn layout(&self, p: &Painter, job: text::LayoutJob) -> Arc<Galley> {
        self.resolve(
            p,
            Caption {
                text: Cow::Owned(job.text),
                font: job.font,
                color: job.color,
                wrap: job.wrap,
            },
            |line, _| line.galley.clone(),
        )
    }
    pub(crate) fn text(
        &self,
        p: &Painter,
        at: Pos2,
        a: Align2,
        text: Cow<'_, str>,
        font: FontId,
        color: Color32,
    ) -> Rect {
        let job = Caption {
            text,
            font,
            color,
            wrap: text::Wrap {
                max_width: f32::INFINITY,
                max_rows: usize::MAX,
            },
        };
        let (rect, command) = self.resolve(p, job, |line, retain| {
            let rect = a.anchor_size(at, line.galley.size());
            if !retain {
                return (
                    rect,
                    Shape::Text(TextShape {
                        pos: rect.min,
                        galley: line.galley.clone(),
                        color: line.galley.color,
                    }),
                );
            }
            if line
                .painted
                .as_ref()
                .is_none_or(|(pos, _)| *pos != rect.min)
            {
                let shape = Shape::Text(TextShape {
                    pos: rect.min,
                    galley: line.galley.clone(),
                    color: line.galley.color,
                });
                line.painted = Some((rect.min, Drawing::group(vec![shape])));
            }
            (
                rect,
                Shape::Cached(line.painted.as_ref().unwrap().1.clone()),
            )
        });
        p.add(command);
        rect
    }
}

/// Per-viewport bounded leaf slots. Serial numbers never establish identity:
/// every slot verifies the full layout and paint dependencies before replay.
pub(crate) struct Slots<T> {
    entries: Vec<Retained<T>>,
    pass: u64,
    next: usize,
}
impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            pass: 0,
            next: 0,
        }
    }
}
impl<T> Slots<T> {
    pub(crate) fn next(&mut self, pass: u64) -> Option<&mut Retained<T>> {
        if self.pass != pass {
            self.entries.truncate(self.next);
            self.next = 0;
            self.pass = pass;
        }
        if self.next >= 128 {
            return None;
        }
        if self.next == self.entries.len() {
            self.entries.push(Default::default())
        }
        let i = self.next;
        self.next += 1;
        self.entries.get_mut(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn painter(c: &Context) -> Painter {
        Painter::new(
            c.clone(),
            LayerId::default(),
            Rect::from_min_size(Pos2::ZERO, vec2(400., 300.)),
        )
    }
    #[test]
    fn separate_layout_paint_and_composition_revisions() {
        let c = Context::default();
        let mut slot = Retained::default();
        let measured = Cell::new(0);
        let drawn = Cell::new(0);
        let run = |slot: &mut Retained<f32>, p: &Painter, n: u32, color: Color32| {
            slot.show(
                p,
                Revision {
                    layout: Id::new(n),
                    paint: Id::new(color),
                },
                || {
                    measured.set(measured.get() + 1);
                    n as f32
                },
                |w| {
                    drawn.set(drawn.get() + 1);
                    vec![Shape::rect_filled(
                        Rect::from_min_size(Pos2::ZERO, vec2(*w, 12.)),
                        0,
                        color,
                    )]
                },
            )
        };
        let mut p = painter(&c);
        use Invalidation::*;
        assert_eq!(run(&mut slot, &p, 32, Color32::BLUE), Layout);
        assert_eq!(run(&mut slot, &p, 32, Color32::BLUE), Clean);
        p.set_opacity(0.5);
        assert_eq!(run(&mut slot, &p, 32, Color32::BLUE), Composition);
        p = p.with_clip_rect(Rect::from_min_size(Pos2::ZERO, vec2(8., 8.)));
        assert_eq!(run(&mut slot, &p, 32, Color32::BLUE), Composition);
        assert_eq!(run(&mut slot, &p, 32, Color32::BLACK), Paint);
        assert_eq!((measured.get(), drawn.get()), (1, 2));
        assert_eq!(run(&mut slot, &p, 48, Color32::BLACK), Layout);
        assert_eq!(slot.layout(), Some(&48.));
        c.set_pixels_per_point(1.75);
        assert_eq!(run(&mut slot, &p, 48, Color32::BLACK), Layout);
        c.set_fonts(FontDefinitions::default());
        assert_eq!(run(&mut slot, &p, 48, Color32::BLACK), Layout);
        slot.invalidate(Layout);
        slot.invalidate(Composition);
        assert!(slot.layout().is_none());
        assert_eq!(run(&mut slot, &p, 48, Color32::BLACK), Layout);
        assert_eq!((measured.get(), drawn.get()), (5, 6));
    }
    #[test]
    fn line_slots_validate_text_geometry_style_and_lifetime() {
        let c = Context::default();
        let cache = DisplayCache::default();
        let run = |text: &str, x: f32, color: Color32| {
            let o = c.run(Default::default(), |c| {
                let mut ui = Ui::new(c.clone(), Id::NULL, Default::default());
                ui.set_display_cache(Some(&cache));
                let sub = ui.new_child(Default::default());
                sub.painter().text_ref(
                    pos2(x, 5.),
                    Align2::LEFT_TOP,
                    text,
                    FontId::proportional(13.),
                    color,
                );
            });
            let Shape::Cached(g) = &o.shapes[0].shape else {
                panic!()
            };
            let Shape::Text(t) = &g.shapes()[0] else {
                panic!()
            };
            assert_eq!(t.galley.text(), text);
            assert_eq!(t.pos.x, x);
            assert_eq!(t.color, color);
            (g.serial(), Arc::downgrade(&t.galley))
        };
        let (a, font) = run("row 1", 4., Color32::BLUE);
        assert_eq!(a, run("row 1", 4., Color32::BLUE).0);
        let (b, moved) = run("row 1", 15., Color32::BLUE);
        assert_ne!(a, b);
        assert!(font.ptr_eq(&moved));
        let (d, _) = run("row 2", 15., Color32::BLUE);
        assert!(font.upgrade().is_none());
        assert_ne!(b, d);
        let (e, _) = run("row 2", 15., Color32::WHITE);
        assert_ne!(d, e);
        c.set_pixels_per_point(2.);
        let (f, _) = run("row 2", 15., Color32::WHITE);
        assert_ne!(e, f);
        c.set_fonts(FontDefinitions::default());
        let (g, last) = run("row 2", 15., Color32::WHITE);
        assert_ne!(g, f);
        cache.clear();
        assert!(last.upgrade().is_none());
        let (_, closed) = run("row 2", 15., Color32::WHITE);
        drop(cache);
        assert!(closed.upgrade().is_none());
    }
    #[test]
    fn wrapping_capacity_and_uncached_bypass() {
        let c = Context::default();
        let cache = DisplayCache::default();
        let job = |w| {
            text::LayoutJob::simple(
                "a long line".into(),
                FontId::proportional(12.),
                Color32::BLACK,
                w,
            )
        };
        let mut size = Vec::new();
        for width in [160., 15., 160.] {
            c.run(Default::default(), |c| {
                size.push(cache.layout(&painter(c), job(width)).size())
            });
        }
        assert_eq!(size[0], size[2]);
        assert!(size[1].y > size[0].y);
        let o = c.run(Default::default(), |c| {
            let mut p = painter(c);
            p.display = Some(cache.clone());
            let paint = |v: &str| {
                p.text_ref(
                    Pos2::ZERO,
                    Align2::LEFT_TOP,
                    v,
                    FontId::proportional(12.),
                    Color32::BLACK,
                )
            };
            paint(&"a".repeat(257));
            for _ in 0..=LIMIT {
                paint("caption");
            }
        });
        assert_eq!(cache.0.lock().unwrap().lines.len(), LIMIT);
        assert!(matches!(o.shapes[0].shape, Shape::Text(_)));
        assert!(matches!(o.shapes.last().unwrap().shape, Shape::Text(_)));
    }
    #[test]
    fn retained_control_keeps_hit_tests_live_and_reuses_damage() {
        let c = Context::default();
        let mut damage = crate::damage::Damage::default();
        let frame = |pointer: Pos2, color| {
            let mut hovered = false;
            let out = c.run(
                RawInput {
                    events: vec![Event::PointerMoved(pointer)],
                    ..Default::default()
                },
                |c| {
                    let mut ui = Ui::new(c.clone(), Id::NULL, Default::default());
                    let (r, hit) = ui.allocate_exact_size(vec2(48., 48.), Sense::click());
                    hovered = hit.hovered();
                    design::icons::icon(
                        ui.painter(),
                        r.center(),
                        16.,
                        design::icons::Ic::Gear,
                        color,
                        1.5,
                        Color32::WHITE,
                    );
                },
            );
            (out.shapes, hovered)
        };
        let (a, first) = frame(pos2(80., 80.), Color32::BLACK);
        let (b, second) = frame(pos2(24., 24.), Color32::BLACK);
        assert!(!first && second);
        let mut update = |s: &[ClippedShape]| damage.update([256, 128], 1., [1.; 4], s, false);
        assert!(!update(&a).is_empty());
        assert!(update(&b).is_empty());
        assert!(!update(&frame(pos2(24., 24.), Color32::BLUE).0).is_empty());
        assert!(!update(&[]).is_empty());
    }
}
