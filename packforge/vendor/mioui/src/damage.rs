//! Ordered, clipped tile fingerprints. Do not retain previous display lists (in
//! particular text or decoded image data). A moved object invalidates both ends.
use crate::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Weak},
};

const TILE: u32 = 64;
#[derive(Default)]
pub(crate) struct Damage {
    size: [u32; 2],
    scale: f32,
    clear: [f32; 4],
    // Last classification pass, parallel to the current list. Reuse for
    // every draw region without retaining strings, glyphs or textures.
    bounds: Vec<Rect>,
    prev: Vec<u64>,
    next: Vec<u64>,
    // Weak pins prevent address reuse while comparing successive frames.
    images: Vec<Weak<ColorImage>>,
    faces: Vec<Weak<FontData>>,
}

pub(crate) fn extent(shape: &Shape) -> Rect {
    crate::paint::drawing_extent(shape)
}
fn pos(h: &mut DefaultHasher, p: Pos2) {
    h.write_u32(p.x.to_bits());
    h.write_u32(p.y.to_bits())
}
fn rect(h: &mut DefaultHasher, r: Rect) {
    pos(h, r.min);
    pos(h, r.max)
}
fn corners(h: &mut DefaultHasher, c: CornerRadius) {
    h.write(&[c.nw, c.ne, c.sw, c.se])
}
fn line(h: &mut DefaultHasher, s: Stroke) {
    h.write_u32(s.width.to_bits());
    s.color.hash(h)
}
impl Damage {
    fn stamp(&mut self, s: &Shape, h: &mut DefaultHasher) {
        std::mem::discriminant(s).hash(h);
        match s {
            Shape::Noop => (),
            Shape::Rect(r) => {
                rect(h, r.rect);
                corners(h, r.corner_radius);
                r.fill.hash(h);
                line(h, r.stroke);
                h.write_u8(r.stroke_kind as u8)
            }
            Shape::Path(v, c, f, l) => {
                v.len().hash(h);
                for p in v {
                    pos(h, *p)
                }
                c.hash(h);
                f.hash(h);
                line(h, *l)
            }
            Shape::Circle(p, r, f, l) => {
                pos(h, *p);
                h.write_u32(r.to_bits());
                f.hash(h);
                line(h, *l)
            }
            Shape::Shadow(r, c, s) => {
                rect(h, *r);
                corners(h, *c);
                s.color.hash(h);
                s.offset.hash(h);
                h.write(&[s.blur, s.spread])
            }
            Shape::Image(i, r, uv, t) => {
                rect(h, *r);
                rect(h, *uv);
                t.hash(h);
                Arc::as_ptr(i).hash(h);
                self.images.push(Arc::downgrade(i))
            }
            Shape::Mesh(m) => {
                m.indices.hash(h);
                for (p, c) in &m.vertices {
                    pos(h, *p);
                    c.hash(h)
                }
            }
            Shape::Text(t) => {
                pos(h, t.pos);
                t.color.hash(h);
                let mut previous = std::ptr::null();
                for g in t.galley.rows.iter().flat_map(|r| &r.glyphs) {
                    g.glyph_id.hash(h);
                    pos(h, g.pos);
                    h.write_u32(g.scale.to_bits());
                    h.write_u32(g.baseline.to_bits());
                    let ptr = g.face.as_ref().map_or(std::ptr::null(), Arc::as_ptr);
                    ptr.hash(h);
                    if ptr != previous {
                        if let Some(f) = &g.face {
                            self.faces.push(Arc::downgrade(f))
                        }
                        previous = ptr;
                    }
                }
            }
            Shape::Cached(v) => v.serial().hash(h),
            Shape::Vec(v) => {
                v.len().hash(h);
                for sub in v {
                    self.stamp(sub, h)
                }
            }
        }
    }
    pub(crate) fn visible<'a>(
        &'a self,
        list: &'a [ClippedShape],
        area: [u32; 4],
    ) -> impl Iterator<Item = &'a ClippedShape> {
        debug_assert_eq!(self.bounds.len(), list.len());
        let [l, t, r, b] = area.map(|v| v as f32 / self.scale);
        let region = Rect::from_min_max(pos2(l, t), pos2(r, b));
        list.iter()
            .zip(&self.bounds)
            .filter_map(move |(item, bound)| bound.intersects(region).then_some(item))
    }
    /// Disjoint physical rectangles. Collapsing fragmentation bounds the number
    /// of driver calls even during a large scroll or a theme change.
    pub(crate) fn update(
        &mut self,
        size: [u32; 2],
        dpi: f32,
        clear: [f32; 4],
        list: &[ClippedShape],
        force: bool,
    ) -> Vec<[u32; 4]> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Damage);
        let [w, h] = size;
        let (cols, rows) = (w.div_ceil(TILE), h.div_ceil(TILE));
        let full = force || size != self.size || self.scale != dpi || self.clear != clear;
        self.next.clear();
        self.next.resize((cols * rows) as usize, 0);
        self.images.clear();
        self.faces.clear();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32) / dpi);
        self.bounds.clear();
        self.bounds.resize(list.len(), Rect::NOTHING);
        for (i, item) in list.iter().enumerate() {
            if item.opacity <= 0. {
                continue;
            }
            let r = extent(&item.shape)
                .expand(2. / dpi)
                .intersect(item.clip_rect)
                .intersect(screen);
            if !r.is_positive() {
                continue;
            }
            self.bounds[i] = r;
            let mut hash = DefaultHasher::new();
            rect(&mut hash, item.clip_rect);
            hash.write_u32(item.opacity.to_bits());
            self.stamp(&item.shape, &mut hash);
            let tag = hash.finish();
            let start = |v: f32| (v * dpi) as u32 / TILE;
            let end = |v: f32| ((v * dpi).ceil() as u32).div_ceil(TILE);
            for y in start(r.top())..end(r.bottom()).min(rows) {
                for x in start(r.left())..end(r.right()).min(cols) {
                    let key = &mut self.next[(y * cols + x) as usize];
                    *key = key.wrapping_mul(0x9e3779b185ebca87).wrapping_add(tag);
                }
            }
        }
        self.size = size;
        self.scale = dpi;
        self.clear = clear;
        std::mem::swap(&mut self.next, &mut self.prev);
        if full {
            return vec![[0, 0, w, h]];
        }
        let mut out: Vec<[u32; 4]> = Vec::new();
        for y in 0..rows {
            let diff = |x: u32| {
                let i = (y * cols + x) as usize;
                self.prev[i] != self.next[i]
            };
            let mut x = 0;
            while x < cols {
                if !diff(x) {
                    x += 1;
                    continue;
                }
                let left = x * TILE;
                while x < cols && diff(x) {
                    x += 1
                }
                let right = (x * TILE).min(w);
                let bottom = ((y + 1) * TILE).min(h);
                if let Some(r) = out
                    .iter_mut()
                    .find(|a| a[0] == left && a[2] == right && a[3] == y * TILE)
                {
                    r[3] = bottom
                } else {
                    out.push([left, y * TILE, right, bottom]);
                }
                if out.len() > 12 {
                    return vec![[0, 0, w, h]];
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_and_new_tiles_and_no_idle_damage() {
        let mut d = Damage::default();
        let item = |x| ClippedShape {
            shape: Shape::rect_filled(
                Rect::from_min_size(pos2(x, 10.), vec2(20., 20.)),
                4,
                Color32::WHITE,
            ),
            clip_rect: Rect::from_min_size(Pos2::ZERO, vec2(400., 200.)),
            opacity: 1.,
        };
        let mut pass = |v: &[ClippedShape], s| d.update([400, 200], s, [0.; 4], v, false);
        assert_eq!(pass(&[item(10.)], 1.), [[0, 0, 400, 200]]);
        assert!(pass(&[item(10.)], 1.).is_empty());
        assert_eq!(pass(&[item(270.)], 1.), [[0, 0, 64, 64], [256, 0, 320, 64]]);
        assert_eq!(pass(&[], 1.), [[256, 0, 320, 64]]);
        assert_eq!(pass(&[], 1.5), [[0, 0, 400, 200]]);
    }
    #[test]
    fn replay_reuses_clipped_bounds_in_paint_order_at_fractional_dpi() {
        let mut damage = Damage::default();
        let item = |x| ClippedShape {
            shape: Shape::rect_filled(
                Rect::from_min_size(pos2(x, 2.), vec2(6., 6.)),
                0,
                Color32::WHITE,
            ),
            clip_rect: Rect::from_min_size(Pos2::ZERO, vec2(200., 200.)),
            opacity: 1.,
        };
        let list = [
            item(60.),
            item(10.),
            ClippedShape {
                opacity: 0.,
                ..item(20.)
            },
            ClippedShape {
                clip_rect: Rect::NOTHING,
                ..item(12.)
            },
            item(40.),
        ];
        damage.update([256, 128], 1.5, [0.; 4], &list, false);
        let indices = |area| {
            damage
                .visible(&list, area)
                .map(|item| list.iter().position(|v| std::ptr::eq(v, item)).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(indices([0, 0, 64, 64]), [1, 4]);
        assert_eq!(indices([64, 0, 128, 64]), [0, 4]);
        assert!(indices([128, 0, 256, 128]).is_empty());
        damage.update([256, 128], 1.5, [0.; 4], &[], false);
        assert_eq!(damage.visible(&[], [0, 0, 256, 128]).count(), 0);
    }
    #[test]
    fn clip_shadow_and_z_order_invalidate() {
        let mut d = Damage::default();
        let mut list = vec![ClippedShape {
            clip_rect: Rect::from_min_size(Pos2::ZERO, vec2(180., 128.)),
            opacity: 1.,
            shape: Shape::Shadow(
                Rect::from_min_size(pos2(6., 6.), vec2(52., 20.)),
                CornerRadius::ZERO,
                Shadow {
                    color: Color32::BLACK,
                    blur: 16,
                    ..Default::default()
                },
            ),
        }];
        let mut pass = |v: &[ClippedShape]| d.update([180, 128], 1., [0.; 4], v, false);
        pass(&list);
        list[0].opacity = 0.5;
        assert_eq!(pass(&list), [[0, 0, 128, 64]]);
        list[0].clip_rect.max.x = 30.;
        assert_eq!(pass(&list), [[0, 0, 128, 64]]);
        list.push(ClippedShape {
            opacity: 0.2,
            ..list[0].clone()
        });
        pass(&list);
        list.reverse();
        assert_eq!(pass(&list), [[0, 0, 64, 64]]);
    }
}
