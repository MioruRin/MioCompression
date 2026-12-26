//! One device owns its caches. CPU assets stay in the application, lookups
//! use weak identities so evicted resources cannot alias a new allocation.
use super::*;
use ab_glyph::Font;
use std::mem::ManuallyDrop;
struct Texture {
    owner: Weak<ColorImage>,
    bitmap: ID2D1Bitmap1,
    bytes: usize,
    touched: u64,
}
struct Path {
    points: Vec<Pos2>,
    closed: bool,
    geometry: ID2D1PathGeometry,
}
type ShadowProfile = Arc<[(f32, Color32)]>;
struct Illustration {
    id: u64,
    dpi: f32,
    owner: Weak<Drawing>,
    pixels: u32,
    bitmap: ID2D1Bitmap1,
}
pub(super) struct Resources {
    art: std::collections::VecDeque<Illustration>,
    paths: Vec<Option<Path>>,
    corners: HashMap<[u32; 8], ID2D1PathGeometry>,
    shadows: HashMap<(u8, Color32), ShadowProfile>,
    pub factory: ID2D1Factory,
    pub stroke: ID2D1StrokeStyle,
    // All drawing contexts come from this one D2D device and thread.
    pub brush: Option<ID2D1SolidColorBrush>,
    writer: IDWriteFactory,
    loader: IDWriteFontFileLoader,
    source: font_source::Source,
    faces: HashMap<usize, (Weak<FontData>, IDWriteFontFace, u64)>,
    textures: HashMap<(usize, Color32), Texture>,
    used: usize,
    clock: u64,
    indices: Vec<u16>,
    advances: Vec<f32>,
}
impl Drop for Resources {
    fn drop(&mut self) {
        self.faces.clear();
        unsafe {
            let _ = self.writer.UnregisterFontFileLoader(&self.loader);
        }
    }
}
impl Resources {
    pub fn shadow(&mut self, blur: u8, color: Color32) -> ShadowProfile {
        if let Some(profile) = self.shadows.get(&(blur, color)) {
            return profile.clone();
        }
        let n = blur.clamp(1, 14);
        let profile: ShadowProfile = (0..n)
            .filter_map(|i| {
                let t = (i as f32 + 0.5) / n as f32 - 0.5;
                let c = color.gamma_multiply((1.5 - 6. * t * t) / n as f32);
                (c.a() != 0).then_some((t * blur as f32, c))
            })
            .collect();
        if self.shadows.len() >= 64 {
            self.shadows.clear();
        }
        self.shadows.insert((blur, color), profile.clone());
        profile
    }
    pub fn path(&mut self, v: &[Pos2], closed: bool) -> Result<ID2D1PathGeometry> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Geometry);
        use super::draw::point;
        use std::hash::{DefaultHasher, Hash, Hasher};
        let slot = (v.len() <= 128).then(|| {
            let mut h = DefaultHasher::new();
            closed.hash(&mut h);
            for p in v {
                h.write_u32(p.x.to_bits());
                h.write_u32(p.y.to_bits());
            }
            h.finish() as usize % 256
        });
        if let Some(Some(path)) = slot.and_then(|i| self.paths.get(i)) {
            if path.closed == closed && path.points == v {
                return Ok(path.geometry.clone());
            }
        }
        unsafe {
            let geom = self.factory.CreatePathGeometry()?;
            let sink = geom.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            sink.BeginFigure(point(v[0]), D2D1_FIGURE_BEGIN_FILLED);
            for p in &v[1..] {
                sink.AddLine(point(*p))
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close()?;
            if let Some(i) = slot {
                self.paths.resize_with(256, || None);
                self.paths[i] = Some(Path {
                    points: v.to_vec(),
                    closed,
                    geometry: geom.clone(),
                });
            }
            Ok(geom)
        }
    }
    pub fn corners(&mut self, r: Rect, [a, b, c, d]: [f32; 4]) -> Result<ID2D1PathGeometry> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Geometry);
        let key = [r.left(), r.top(), r.right(), r.bottom(), a, b, c, d].map(f32::to_bits);
        if let Some(path) = self.corners.get(&key) {
            return Ok(path.clone());
        }
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let [l, t, x, y] = [r.left(), r.top(), r.right(), r.bottom()];
            let k = 0.447715;
            let at = |x, y| D2D_POINT_2F { x, y };
            let bend = |point1, point2, point3| {
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1,
                    point2,
                    point3,
                })
            };
            sink.BeginFigure(at(l + a, t), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(at(x - b, t));
            bend(at(x - b * k, t), at(x, t + b * k), at(x, t + b));
            sink.AddLine(at(x, y - c));
            bend(at(x, y - c * k), at(x - c * k, y), at(x - c, y));
            sink.AddLine(at(l + d, y));
            bend(at(l + d * k, y), at(l, y - d * k), at(l, y - d));
            sink.AddLine(at(l, t + a));
            bend(at(l, t + a * k), at(l + a * k, t), at(l + a, t));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            if self.corners.len() >= 96 {
                self.corners.clear();
            }
            self.corners.insert(key, path.clone());
            Ok(path)
        }
    }
    pub fn new(factory: ID2D1Factory) -> Result<Self> {
        unsafe {
            let stroke = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.,
                    ..Default::default()
                },
                None,
            )?;
            let writer: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let source = font_source::Source::default();
            let loader = source.loader();
            writer.RegisterFontFileLoader(&loader)?;
            Ok(Self {
                factory,
                stroke,
                art: Default::default(),
                paths: Vec::new(),
                shadows: Default::default(),
                corners: Default::default(),
                brush: None,
                writer,
                loader,
                source,
                faces: Default::default(),
                textures: Default::default(),
                used: 0,
                clock: 0,
                indices: Vec::new(),
                advances: Vec::new(),
            })
        }
    }
    pub fn illustration(&mut self, id: u64, dpi: f32) -> Option<ID2D1Bitmap1> {
        let i = self.art.iter().position(|a| a.id == id && a.dpi == dpi)?;
        let entry = self.art.remove(i)?;
        let bitmap = entry.bitmap.clone();
        self.art.push_front(entry);
        Some(bitmap)
    }
    pub fn keep_illustration(&mut self, owner: &Arc<Drawing>, dpi: f32, bitmap: ID2D1Bitmap1) {
        let size = unsafe { bitmap.GetPixelSize() };
        let pixels = size.width * size.height;
        let mut total = pixels + self.art.iter().map(|a| a.pixels).sum::<u32>();
        while total > 2 * 1024 * 1024 {
            let Some(old) = self.art.pop_back() else {
                return;
            };
            total -= old.pixels;
        }
        self.art.push_front(Illustration {
            pixels,
            id: owner.serial(),
            dpi,
            owner: Arc::downgrade(owner),
            bitmap,
        });
        self.art.truncate(8);
    }
    pub fn collect(&mut self) {
        self.art.retain(|a| a.owner.strong_count() != 0);
        self.faces.retain(|_, (weak, _, key)| {
            if weak.strong_count() != 0 {
                return true;
            }
            self.source.remove(*key);
            false
        });
        self.textures.retain(|_, entry| {
            if entry.owner.strong_count() != 0 {
                return true;
            }
            self.used -= entry.bytes;
            false
        });
    }
    fn face(&mut self, owner: &Arc<FontData>, font: &ab_glyph::FontArc) -> Result<IDWriteFontFace> {
        let id = Arc::as_ptr(owner) as usize;
        if let Some((_, face, _)) = self.faces.get(&id) {
            return Ok(face.clone());
        }
        let key = self.source.insert(font.clone());
        let face = self
            .create_face(key)
            .inspect_err(|_| self.source.remove(key))?;
        self.faces
            .insert(id, (Arc::downgrade(owner), face.clone(), key));
        Ok(face)
    }
    fn create_face(&self, key: u64) -> Result<IDWriteFontFace> {
        unsafe {
            let file = self.writer.CreateCustomFontFileReference(
                std::ptr::from_ref(&key).cast(),
                size_of::<u64>() as u32,
                &self.loader,
            )?;
            let mut ok = BOOL::default();
            let mut kind = Default::default();
            let mut format = Default::default();
            let mut count = 0;
            file.Analyze(&mut ok, &mut format, Some(&mut kind), &mut count)?;
            if !ok.as_bool() || count == 0 {
                return Err(E_INVALIDARG.into());
            }
            self.writer
                .CreateFontFace(kind, &[Some(file)], 0, DWRITE_FONT_SIMULATIONS_NONE)
        }
    }
    pub fn text(
        &mut self,
        dc: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        t: &TextShape,
    ) -> Result<()> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Glyphs);
        for row in &t.galley.rows {
            let mut glyphs = row.glyphs.as_slice();
            while let Some((g, rest)) = glyphs.split_first() {
                glyphs = rest;
                let Some(data) = &g.face else { continue };
                let Some(font) = &data.font else { continue };
                let face = self.face(data, font)?;
                self.indices.clear();
                self.advances.clear();
                let mut cur = g;
                loop {
                    self.indices.push(cur.glyph_id);
                    let next = glyphs.first().filter(|v| {
                        v.face.as_ref().is_some_and(|d| Arc::ptr_eq(d, data))
                            && v.scale == g.scale
                            && v.pos.y == g.pos.y
                            && v.baseline == g.baseline
                    });
                    self.advances
                        .push(next.map_or(cur.width, |v| v.pos.x - cur.pos.x));
                    let Some(n) = next else { break };
                    cur = n;
                    glyphs = &glyphs[1..];
                }
                let mut run = DWRITE_GLYPH_RUN {
                    fontFace: ManuallyDrop::new(Some(face)),
                    fontEmSize: g.scale * font.units_per_em().unwrap_or(font.height_unscaled())
                        / font.height_unscaled(),
                    glyphCount: self.indices.len() as u32,
                    glyphIndices: self.indices.as_ptr(),
                    glyphAdvances: self.advances.as_ptr(),
                    ..Default::default()
                };
                let origin = D2D_POINT_2F {
                    x: t.pos.x + g.pos.x,
                    y: t.pos.y + g.pos.y + g.baseline,
                };
                unsafe {
                    dc.DrawGlyphRun(origin, &run, None, brush, DWRITE_MEASURING_MODE_NATURAL);
                    ManuallyDrop::drop(&mut run.fontFace);
                }
            }
        }
        Ok(())
    }
    pub fn image(
        &mut self,
        dc: &ID2D1DeviceContext,
        img: &Arc<ColorImage>,
        tint: Color32,
    ) -> Result<ID2D1Bitmap1> {
        const BUDGET: usize = 64 * 1024 * 1024;
        let id = (Arc::as_ptr(img) as usize, tint);
        self.clock = self.clock.wrapping_add(1);
        if let Some(entry) = self.textures.get_mut(&id) {
            entry.touched = self.clock;
            return Ok(entry.bitmap.clone());
        }
        let [w, h] = img.size;
        if w.checked_mul(h) != Some(img.pixels.len())
            || w > u32::MAX as usize / 4
            || h > u32::MAX as usize
        {
            return Err(E_INVALIDARG.into());
        }
        // Color32 has a transparent [u8;4] representation. Untinted textures
        // upload directly. Do not allocate and swap channels on every upload.
        let mut properties = props(D2D1_BITMAP_OPTIONS_NONE);
        properties.pixelFormat.format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let scratch: Vec<[u8; 4]>;
        let ptr = if tint == Color32::WHITE {
            img.pixels.as_ptr().cast()
        } else {
            let tint = tint.to_array();
            scratch = img
                .pixels
                .iter()
                .map(|p| {
                    let c = p.to_array();
                    [0, 1, 2, 3].map(|i| ((c[i] as u16 * tint[i] as u16 + 127) / 255) as u8)
                })
                .collect();
            scratch.as_ptr().cast()
        };
        let bitmap = unsafe {
            dc.CreateBitmap(
                D2D_SIZE_U {
                    width: w as u32,
                    height: h as u32,
                },
                Some(ptr),
                w as u32 * 4,
                &properties,
            )?
        };
        let bytes = img.pixels.len() * 4;
        if bytes <= BUDGET {
            while self.used + bytes > BUDGET {
                let Some(victim) = self
                    .textures
                    .iter()
                    .min_by_key(|(_, t)| t.touched)
                    .map(|(k, _)| *k)
                else {
                    break;
                };
                if let Some(old) = self.textures.remove(&victim) {
                    self.used -= old.bytes;
                }
            }
            self.textures.insert(
                id,
                Texture {
                    owner: Arc::downgrade(img),
                    bitmap: bitmap.clone(),
                    bytes,
                    touched: self.clock,
                },
            );
            self.used += bytes;
        }
        Ok(bitmap)
    }
}

#[cfg(test)]
#[test]
fn warp_reuses_geometry_and_profiles_but_never_mixes_open_and_closed_paths() {
    let mut device = Device::new(Options {
        mode: Acceleration::Software,
        adapter: None,
    })
    .unwrap();
    let r = &mut device.resources;
    let p = [pos2(1., 1.), pos2(7., 1.), pos2(3., 5.)];
    let path = r.path(&p, true).unwrap();
    assert_eq!(path, r.path(&p, true).unwrap());
    assert_ne!(path, r.path(&p, false).unwrap());
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(80., 30.));
    let rounded = r.corners(rect, [2., 0., 4., 5.]).unwrap();
    assert_eq!(rounded, r.corners(rect, [2., 0., 4., 5.]).unwrap());
    let profile = r.shadow(10, Color32::BLACK);
    assert!(Arc::ptr_eq(&profile, &r.shadow(10, Color32::BLACK)));
    assert!(!Arc::ptr_eq(&profile, &r.shadow(9, Color32::BLACK)));
    for a in 1..=255 {
        r.shadow(8, Color32::from_black_alpha(a));
    }
    assert!(r.shadows.len() <= 64);
}
