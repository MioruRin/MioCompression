//! Font data is installed by the host. Measurements and glyph placement use the same face.
use crate::*;
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
#[derive(Default, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontFamily {
    #[default]
    Proportional,
    Monospace,
    Name(Arc<str>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct FontId {
    pub family: FontFamily,
    pub size: f32,
}
impl FontId {
    pub fn new(size: f32, family: FontFamily) -> Self {
        Self { size, family }
    }
    pub fn proportional(size: f32) -> Self {
        Self::new(size, FontFamily::Proportional)
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct FontTweak {
    pub y_offset_factor: f32,
    pub y_offset: f32,
}
#[derive(Clone)]
pub struct FontData {
    pub(crate) font: Option<FontArc>,
    tweak: FontTweak,
}
impl FontData {
    pub fn from_owned(data: Vec<u8>) -> Self {
        Self {
            font: FontArc::try_from_vec(data).ok(),
            tweak: Default::default(),
        }
    }
    pub fn from_static(data: &'static [u8]) -> Self {
        Self {
            font: FontArc::try_from_slice(data).ok(),
            tweak: Default::default(),
        }
    }
    pub fn tweak(mut self, tweak: FontTweak) -> Self {
        self.tweak = tweak;
        self
    }
}
#[derive(Clone)]
pub struct FontDefinitions {
    pub font_data: BTreeMap<String, Arc<FontData>>,
    pub families: BTreeMap<FontFamily, Vec<String>>,
}
impl Default for FontDefinitions {
    fn default() -> Self {
        Self {
            font_data: BTreeMap::new(),
            families: [
                (FontFamily::Proportional, Vec::new()),
                (FontFamily::Monospace, Vec::new()),
            ]
            .into(),
        }
    }
}
pub mod text {
    use super::*;
    pub struct Wrap {
        pub max_rows: usize,
        pub max_width: f32,
    }
    pub struct LayoutJob {
        pub text: String,
        pub font: FontId,
        pub color: Color32,
        pub wrap: Wrap,
    }
    impl LayoutJob {
        pub fn simple(text: String, font: FontId, color: Color32, max_width: f32) -> Self {
            Self {
                text,
                font,
                color,
                wrap: Wrap {
                    max_width,
                    max_rows: usize::MAX,
                },
            }
        }
    }
}
#[derive(Clone)]
pub struct Glyph {
    pub pos: Pos2,
    pub chr: char,
    pub glyph_id: u16,
    pub width: f32,
    pub face: Option<Arc<FontData>>,
    pub scale: f32,
    pub baseline: f32,
}
impl Glyph {
    pub fn max_x(&self) -> f32 {
        self.pos.x + self.width
    }
}
#[derive(Clone, Default)]
pub struct Row {
    pub glyphs: Vec<Glyph>,
}
#[derive(Clone)]
pub struct Galley {
    pub rows: Vec<Row>,
    font: FontId,
    text: String,
    size: Vec2,
    pub color: Color32,
}
impl Galley {
    /// Original logical font, including its role, for native text backends.
    pub fn font(&self) -> &FontId {
        &self.font
    }
    pub fn size(&self) -> Vec2 {
        self.size
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}
// Resolve fallback chains only when a new font collection is installed. No
// application text, filenames or editing buffers are retained in this cache.
#[derive(Default)]
struct Family {
    faces: Vec<Arc<FontData>>,
    slots: Mutex<Vec<Option<(u32, Glyph)>>>,
}
struct LabelLayout {
    font: FontId,
    dpi: f32,
    galley: Arc<Galley>,
}
#[derive(Default)]
struct FontBook {
    labels: Mutex<Vec<Option<LabelLayout>>>,
    drawings: Mutex<std::collections::VecDeque<(Id, Arc<Drawing>)>>,
    families: BTreeMap<FontFamily, Family>,
    missing: Family,
}
impl From<FontDefinitions> for FontBook {
    fn from(defs: FontDefinitions) -> Self {
        let mut book = Self::default();
        for (family, names) in &defs.families {
            let mut faces = Vec::new();
            let fallback = defs
                .families
                .get(&FontFamily::Proportional)
                .filter(|_| *family != FontFamily::Proportional);
            for name in names.iter().chain(fallback.into_iter().flatten()) {
                if let Some(data) = defs.font_data.get(name) {
                    if !faces.iter().any(|f| Arc::ptr_eq(f, data)) {
                        faces.push(data.clone());
                    }
                }
            }
            book.families.insert(
                family.clone(),
                Family {
                    faces,
                    ..Default::default()
                },
            );
        }
        book
    }
}

struct Metrics<'a> {
    faces: &'a [Arc<FontData>],
    id: &'a FontId,
    slots: std::sync::MutexGuard<'a, Vec<Option<(u32, Glyph)>>>,
}

impl Metrics<'_> {
    fn get(&mut self, ch: char) -> &Glyph {
        // Direct mapping bounds memory during long scrolls and arbitrary font
        // sizes. Collisions replace one entry. Both keys must match exactly.
        let size = self.id.size.to_bits();
        let index =
            (ch as u32 ^ size.rotate_left(13) ^ size.rotate_right(11)) as usize % self.slots.len();
        let slot = &mut self.slots[index];
        if slot.as_ref().is_none_or(|(s, g)| *s != size || g.chr != ch) {
            *slot = Some((size, Fonts::glyph(self.faces, self.id, ch)));
        }
        &slot.as_ref().unwrap().1
    }
}

#[derive(Default, Clone)]
pub struct Fonts {
    book: Arc<FontBook>,
    pub(crate) dpi: f32,
}
impl Fonts {
    pub(crate) fn install(&mut self, defs: FontDefinitions) {
        self.book = Arc::new(defs.into());
    }
    pub(crate) fn same_book(&self, other: &Fonts) -> bool {
        Arc::ptr_eq(&self.book, &other.book)
    }
    pub(crate) fn inherit(&mut self, parent: &Fonts) {
        if !self.same_book(parent) {
            self.book = parent.book.clone();
        }
        if self.dpi == 0. {
            self.dpi = if parent.dpi == 0. { 1. } else { parent.dpi };
        }
    }
    fn metrics<'a>(&'a self, id: &'a FontId) -> Metrics<'a> {
        let families = &self.book.families;
        let family = families
            .get(&id.family)
            .or_else(|| families.get(&FontFamily::Proportional))
            .unwrap_or(&self.book.missing);
        let mut slots = family.slots.lock().unwrap();
        if slots.is_empty() {
            slots.resize(1024, None);
        }
        Metrics {
            faces: &family.faces,
            id,
            slots,
        }
    }
    fn glyph(faces: &[Arc<FontData>], id: &FontId, c: char) -> Glyph {
        let mut g = Glyph {
            pos: Pos2::ZERO,
            chr: c,
            glyph_id: 0,
            width: id.size * if c.is_ascii() { 0.55 } else { 1. },
            face: None,
            scale: id.size,
            baseline: id.size,
        };
        for data in faces {
            let Some(font) = &data.font else { continue };
            let glyph = font.glyph_id(c);
            if glyph.0 == 0 {
                continue;
            }
            let scale = id.size * font.height_unscaled()
                / font.units_per_em().unwrap_or(font.height_unscaled());
            let face = font.as_scaled(PxScale::from(scale));
            g.glyph_id = glyph.0;
            g.width = face.h_advance(glyph);
            g.scale = scale;
            g.baseline = face.ascent()
                + (id.size * 1.26 - scale) * 0.5
                + data.tweak.y_offset_factor * id.size
                + data.tweak.y_offset;
            g.face = Some(Arc::clone(data));
            break;
        }
        g
    }
    pub fn glyph_width(&self, id: &FontId, c: char) -> f32 {
        self.metrics(id).get(c).width
    }
    /// Byte boundaries for single-line truncation. Accumulate in layout
    /// order to keep rounding at glyph edges identical to the painted text.
    pub(crate) fn prefix_end(&self, text: &str, id: &FontId, budget: f32) -> usize {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Measure);
        let mut metrics = self.metrics(id);
        let mut x = 0.;
        for (i, ch) in text.char_indices() {
            x += metrics.get(ch).width;
            if x > budget {
                return i;
            }
        }
        text.len()
    }
    pub(crate) fn suffix_start(&self, text: &str, id: &FontId, width: f32, budget: f32) -> usize {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Measure);
        let mut metrics = self.metrics(id);
        let mut x = 0.;
        for (i, ch) in text.char_indices() {
            if width - x <= budget {
                return i;
            }
            x += metrics.get(ch).width;
        }
        text.len()
    }
    /// Width of the widest unwrapped line, without building or retaining a galley.
    pub fn text_width(&self, text: &str, id: &FontId) -> f32 {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Measure);
        let mut metrics = self.metrics(id);
        let (mut widest, mut x) = (0f32, 0f32);
        for ch in text.chars() {
            match ch {
                '\r' => (),
                '\n' => {
                    widest = widest.max(x);
                    x = 0.;
                }
                _ => x += metrics.get(ch).width,
            }
        }
        widest.max(x)
    }
    /// Opt in only for public control captions. Edit buffers, filenames,
    /// logs and other application content use layout_job/layout_no_wrap.
    pub fn layout_label(&self, s: &str, font: FontId, color: Color32) -> Arc<Galley> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Cache);
        use std::hash::{DefaultHasher, Hash, Hasher};
        if s.len() > 96 {
            return self.layout_no_wrap(s.to_owned(), font, color);
        }
        let mut hash = DefaultHasher::new();
        (
            s,
            &font.family,
            font.size.to_bits(),
            self.dpi.to_bits(),
            color,
        )
            .hash(&mut hash);
        const LIMIT: usize = 256;
        let i = hash.finish() as usize % LIMIT;
        {
            let labels = self.book.labels.lock().unwrap();
            if let Some(Some(v)) = labels.get(i) {
                if v.dpi == self.dpi
                    && v.font == font
                    && v.galley.color == color
                    && v.galley.text() == s
                {
                    return v.galley.clone();
                }
            }
        }
        let galley = self.layout_no_wrap(s.to_owned(), font.clone(), color);
        let mut labels = self.book.labels.lock().unwrap();
        labels.resize_with(LIMIT, || None);
        labels[i] = Some(LabelLayout {
            font,
            dpi: self.dpi,
            galley: galley.clone(),
        });
        galley
    }
    pub(crate) fn drawing(&self, key: Id) -> Option<Arc<Drawing>> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Cache);
        let mut cache = self.book.drawings.lock().unwrap();
        let i = cache.iter().position(|(id, _)| *id == key)?;
        let v = cache.remove(i)?;
        let drawing = v.1.clone();
        cache.push_front(v);
        Some(drawing)
    }
    pub(crate) fn remember(&self, key: Id, drawing: Arc<Drawing>) {
        let mut cache = self.book.drawings.lock().unwrap();
        cache.push_front((key, drawing));
        cache.truncate(16);
    }
    pub fn layout_no_wrap(&self, s: String, id: FontId, color: Color32) -> Arc<Galley> {
        self.layout_job(text::LayoutJob::simple(s, id, color, f32::INFINITY))
    }
    pub fn layout_job(&self, job: text::LayoutJob) -> Arc<Galley> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Text);
        let mut rows = vec![Row {
            glyphs: Vec::with_capacity(job.text.chars().count().min(96)),
        }];
        let mut width = 0f32;
        let mut x = 0.;
        let dpi = self.dpi.max(1.);
        let height = (job.font.size * 1.26 * dpi).round() / dpi;
        let mut metrics = self.metrics(&job.font);
        for ch in job.text.chars() {
            if ch == '\r' {
                continue;
            }
            let mut g = metrics.get(ch).clone();
            if ch == '\n' || (x > 0. && x + g.width > job.wrap.max_width) {
                if rows.len() >= job.wrap.max_rows {
                    let last = rows.last_mut().unwrap();
                    let mut dots = metrics.get('…').clone();
                    while x + dots.width > job.wrap.max_width {
                        let Some(old) = last.glyphs.pop() else { break };
                        x = old.pos.x
                    }
                    dots.pos = pos2(x, (job.wrap.max_rows - 1) as f32 * height);
                    x += dots.width;
                    last.glyphs.push(dots);
                    break;
                }
                width = width.max(x);
                x = 0.;
                rows.push(Row::default());
                if ch == '\n' {
                    continue;
                }
            }
            g.pos = pos2(x, height * (rows.len() - 1) as f32);
            x += g.width;
            rows.last_mut().unwrap().glyphs.push(g);
        }
        let size = vec2(width.max(x), height * rows.len() as f32);
        Arc::new(Galley {
            rows,
            font: job.font.clone(),
            text: job.text,
            size,
            color: job.color,
        })
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    #[test]
    fn mixed_text_width_matches_actual_layout_after_collisions_and_resize() {
        let mut fonts = Fonts::default();
        for dpi in [1., 1.25, 2.] {
            fonts.dpi = dpi;
            for size in [12., 18., 12.25, 12.] {
                let id = FontId::new(size, FontFamily::Name("unknown".into()));
                for text in ["", "a\n", "ab\r\n归档\t😀", "AсA", "多语言.txt"] {
                    let g = fonts.layout_no_wrap(text.into(), id.clone(), Color32::WHITE);
                    assert_eq!(fonts.text_width(text, &id), g.size().x);
                }
                // U+0041 and U+0441 use the same direct-mapped slot.
                assert_eq!(fonts.glyph_width(&id, 'A'), 0.55 * size);
                assert_eq!(fonts.glyph_width(&id, 'с'), size);
                assert_eq!(fonts.glyph_width(&id, 'A'), 0.55 * size);
            }
        }
        assert_eq!(fonts.book.missing.slots.lock().unwrap().len(), 1024);
    }
    #[test]
    fn child_inherits_new_fonts_but_keeps_its_own_dpi() {
        let mut root = Fonts {
            dpi: 1.25,
            ..Default::default()
        };
        let mut child = Fonts::default();
        child.inherit(&root);
        assert_eq!(child.dpi, 1.25);
        child.dpi = 2.;
        root.glyph_width(&FontId::proportional(15.), 'A');
        assert!(root.same_book(&child));
        root.install(FontDefinitions::default());
        assert!(!root.same_book(&child));
        child.inherit(&root);
        assert!(root.same_book(&child));
        assert!(child.book.missing.slots.lock().unwrap().is_empty());
        assert_eq!(child.dpi, 2.);
    }
}
