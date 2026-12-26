//! Direct2D translation only. Geometry stays in logical units until execution.
use super::*;
pub(super) fn point(p: Pos2) -> D2D_POINT_2F {
    D2D_POINT_2F { x: p.x, y: p.y }
}
fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left(),
        top: r.top(),
        right: r.right(),
        bottom: r.bottom(),
    }
}
fn color(c: Color32, opacity: f32) -> D2D1_COLOR_F {
    let [r, g, b, a] = c.to_srgba_unmultiplied().map(|v| v as f32 / 255.);
    D2D1_COLOR_F {
        r,
        g,
        b,
        a: a * opacity,
    }
}
fn patch(
    [(a, ca), (b, cb), (c, cc)]: [(Pos2, Color32); 3],
    alpha: f32,
) -> D2D1_GRADIENT_MESH_PATCH {
    // A triangular patch is a bilinear quad with its bottom edge collapsed.
    let at = |i: f32, j: f32| {
        let top = a + (b - a) * (j / 3.);
        point(top + (c - top) * (i / 3.))
    };
    D2D1_GRADIENT_MESH_PATCH {
        point00: at(0., 0.),
        point01: at(0., 1.),
        point02: at(0., 2.),
        point03: at(0., 3.),
        point10: at(1., 0.),
        point11: at(1., 1.),
        point12: at(1., 2.),
        point13: at(1., 3.),
        point20: at(2., 0.),
        point21: at(2., 1.),
        point22: at(2., 2.),
        point23: at(2., 3.),
        point30: point(c),
        point31: point(c),
        point32: point(c),
        point33: point(c),
        color00: color(ca, alpha),
        color03: color(cb, alpha),
        color30: color(cc, alpha),
        color33: color(cc, alpha),
        ..Default::default()
    }
}
struct Canvas<'a> {
    dc: &'a ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    res: &'a mut Resources,
    dpi: f32,
    opacity: f32,
}
impl Canvas<'_> {
    fn ink(&self, c: Color32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color(c, self.opacity)) }
        &self.brush
    }
    fn geometry(&self, g: &ID2D1PathGeometry, fill: Color32, line: Stroke) {
        unsafe {
            if fill.a() != 0 {
                self.dc.FillGeometry(g, self.ink(fill), None)
            }
            if line.width > 0. && line.color.a() != 0 {
                self.dc
                    .DrawGeometry(g, self.ink(line.color), line.width, &self.res.stroke)
            }
        }
    }
    fn rounded(
        &mut self,
        r: Rect,
        radius: CornerRadius,
        fill: Color32,
        line: Stroke,
    ) -> Result<()> {
        if !r.is_positive() {
            return Ok(());
        }
        let stroke = line.width > 0. && line.color.a() != 0;
        let [a, b, c, d] = [radius.nw, radius.ne, radius.se, radius.sw]
            .map(|v| (v as f32).min(r.width().min(r.height()) * 0.5));
        unsafe {
            if a == b && b == c && c == d {
                let shape = D2D1_ROUNDED_RECT {
                    rect: rect(r),
                    radiusX: a,
                    radiusY: a,
                };
                if a == 0. {
                    if fill.a() != 0 {
                        self.dc.FillRectangle(&shape.rect, self.ink(fill))
                    }
                    if stroke {
                        self.dc.DrawRectangle(
                            &shape.rect,
                            self.ink(line.color),
                            line.width,
                            &self.res.stroke,
                        )
                    }
                } else {
                    if fill.a() != 0 {
                        self.dc.FillRoundedRectangle(&shape, self.ink(fill))
                    }
                    if stroke {
                        self.dc.DrawRoundedRectangle(
                            &shape,
                            self.ink(line.color),
                            line.width,
                            &self.res.stroke,
                        )
                    }
                }
                return Ok(());
            }
            let path = self.res.corners(r, [a, b, c, d])?;
            self.geometry(&path, fill, line)
        }
        Ok(())
    }
    // A transparent, pixel-aligned tile can replay a large drawing in one
    // call. Per-primitive opacity must not be replaced by group opacity.
    fn illustration(&mut self, group: &Arc<Drawing>, bounds: Rect) -> Result<bool> {
        if self.opacity != 1. || !bounds.is_positive() {
            return Ok(false);
        }
        let dpi = self.dpi;
        let l = (bounds.left() * dpi).floor() - 2.;
        let t = (bounds.top() * dpi).floor() - 2.;
        let w = (bounds.right() * dpi).ceil() + 2. - l;
        let h = (bounds.bottom() * dpi).ceil() + 2. - t;
        if !(1.0..=524288.).contains(&(w * h)) {
            return Ok(false);
        }
        unsafe {
            let bitmap = if let Some(bitmap) = self.res.illustration(group.serial(), dpi) {
                bitmap
            } else {
                let dc = self
                    .dc
                    .GetDevice()?
                    .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
                let bitmap = dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: w as u32,
                        height: h as u32,
                    },
                    None,
                    0,
                    &props(D2D1_BITMAP_OPTIONS_TARGET),
                )?;
                dc.SetTarget(&bitmap);
                dc.SetDpi(96. * dpi, 96. * dpi);
                dc.SetTransform(&Matrix3x2 {
                    M11: 1.,
                    M22: 1.,
                    M31: -l / dpi,
                    M32: -t / dpi,
                    ..Default::default()
                });
                dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let mut tile = Canvas {
                    dc: &dc,
                    brush: self.brush.clone(),
                    res: self.res,
                    opacity: 1.,
                    dpi,
                };
                dc.BeginDraw();
                dc.Clear(None);
                let drawn = group
                    .shapes()
                    .iter()
                    .try_for_each(|shape| tile.shape(shape));
                dc.EndDraw(None, None)?;
                drawn?;
                self.res.keep_illustration(group, dpi, bitmap.clone());
                bitmap
            };
            let dst = D2D_RECT_F {
                left: l / dpi,
                top: t / dpi,
                right: (l + w) / dpi,
                bottom: (t + h) / dpi,
            };
            self.dc.DrawBitmap(
                &bitmap,
                Some(&dst),
                1.,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
                None,
            );
        }
        Ok(true)
    }
    fn shape(&mut self, s: &Shape) -> Result<()> {
        let dc = self.dc;
        unsafe {
            match s {
                Shape::Noop => (),
                Shape::Cached(group) => {
                    if group.shapes().len() >= 64
                        && self
                            .illustration(group, s.visual_bounding_rect())
                            .unwrap_or(false)
                    {
                        return Ok(());
                    }
                    for child in group.shapes() {
                        self.shape(child)?
                    }
                }
                Shape::Vec(v) => {
                    for child in v {
                        self.shape(child)?
                    }
                }
                Shape::Rect(r) => {
                    let d = match r.stroke_kind {
                        StrokeKind::Inside => -0.5,
                        StrokeKind::Middle => 0.,
                        StrokeKind::Outside => 0.5,
                    };
                    self.rounded(
                        r.rect.expand(d * r.stroke.width),
                        r.corner_radius,
                        r.fill,
                        r.stroke,
                    )?
                }
                Shape::Circle(p, r, f, l) => {
                    if *r <= 0. {
                        return Ok(());
                    }
                    let e = D2D1_ELLIPSE {
                        point: point(*p),
                        radiusX: *r,
                        radiusY: *r,
                    };
                    if f.a() != 0 {
                        dc.FillEllipse(&e, self.ink(*f))
                    }
                    if l.width > 0. && l.color.a() != 0 {
                        dc.DrawEllipse(&e, self.ink(l.color), l.width, &self.res.stroke)
                    }
                }
                Shape::Shadow(r, rad, s) => {
                    let base = r
                        .translate(vec2(s.offset[0] as f32, s.offset[1] as f32))
                        .expand(s.spread as f32);
                    for &(spread, c) in self.res.shadow(s.blur, s.color).iter() {
                        self.rounded(base.expand(spread), *rad, c, Stroke::NONE)?
                    }
                }
                Shape::Text(t) => {
                    self.ink(t.color);
                    self.res.text(dc, &self.brush, t)?
                }
                Shape::Path(v, closed, f, l) => {
                    if v.len() < 2 {
                        return Ok(());
                    }
                    if v.len() == 2 && !*closed && f.a() == 0 {
                        if l.width > 0. && l.color.a() > 0 {
                            dc.DrawLine(
                                point(v[0]),
                                point(v[1]),
                                self.ink(l.color),
                                l.width,
                                &self.res.stroke,
                            )
                        }
                    } else {
                        let geom = self.res.path(v, *closed)?;
                        self.geometry(&geom, *f, *l)
                    }
                }
                Shape::Mesh(m) => {
                    let mut patches = Vec::with_capacity(m.indices.len() / 3);
                    for ids in m.indices.as_chunks::<3>().0 {
                        let [Some(a), Some(b), Some(c)] =
                            ids.map(|i| m.vertices.get(i as usize).copied())
                        else {
                            continue;
                        };
                        patches.push(patch([a, b, c], self.opacity))
                    }
                    if !patches.is_empty() {
                        let context: ID2D1DeviceContext2 = dc.cast()?;
                        let mesh = context.CreateGradientMesh(&patches)?;
                        context.DrawGradientMesh(&mesh);
                    }
                }
                Shape::Image(i, r, uv, tint) => {
                    if i.size.contains(&0) || !r.is_positive() {
                        return Ok(());
                    }
                    let a = tint.a();
                    let (tint, alpha) = if tint.to_array() == [a; 4] {
                        (Color32::WHITE, a as f32 / 255.)
                    } else {
                        (*tint, 1.)
                    };
                    let source = self.res.image(dc, i, tint)?;
                    let uv = rect(*uv);
                    let [w, h] = i.size.map(|v| v as f32);
                    let src = D2D_RECT_F {
                        left: uv.left * w,
                        top: uv.top * h,
                        right: uv.right * w,
                        bottom: uv.bottom * h,
                    };
                    dc.DrawBitmap(
                        &source,
                        Some(&rect(*r)),
                        self.opacity * alpha,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        Some(&src),
                        None,
                    )
                }
            }
        }
        Ok(())
    }
}
impl Resources {
    pub fn draw<'a>(
        &mut self,
        dc: &ID2D1DeviceContext,
        list: impl IntoIterator<Item = &'a ClippedShape>,
        dpi: f32,
        clear: [f32; 4],
        area: [u32; 4],
        offset: POINT,
    ) -> Result<()> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Draw);
        let [l, t, r, b] = area.map(|v| v as f32 / dpi);
        let region = Rect::from_min_max(pos2(l, t), pos2(r, b));
        unsafe {
            dc.SetDpi(96. * dpi, 96. * dpi);
            dc.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                M31: offset.x as f32 / dpi - l,
                M32: offset.y as f32 / dpi - t,
                ..Default::default()
            });
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = if let Some(brush) = &self.brush {
                brush.clone()
            } else {
                let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
                self.brush = Some(brush.clone());
                brush
            };
            let mut canvas = Canvas {
                dc,
                brush,
                res: self,
                dpi,
                opacity: 1.,
            };
            dc.PushAxisAlignedClip(&rect(region), D2D1_ANTIALIAS_MODE_ALIASED);
            let [r, g, b, a] = clear;
            dc.Clear(Some(&D2D1_COLOR_F { r, g, b, a }));
            let mut last = region;
            let mut result = Ok(());
            for item in list {
                let clip = item.clip_rect.intersect(region);
                if item.opacity <= 0. || !clip.is_positive() {
                    continue;
                }
                if last != clip {
                    if last != region {
                        dc.PopAxisAlignedClip()
                    }
                    if clip != region {
                        let snap = |v: f32| (v * dpi).round() / dpi;
                        dc.PushAxisAlignedClip(
                            &D2D_RECT_F {
                                left: snap(clip.left()),
                                right: snap(clip.right()),
                                top: snap(clip.top()),
                                bottom: snap(clip.bottom()),
                            },
                            D2D1_ANTIALIAS_MODE_ALIASED,
                        )
                    }
                    last = clip
                }
                canvas.opacity = item.opacity;
                result = canvas.shape(&item.shape);
                if result.is_err() {
                    break;
                }
            }
            if last != region {
                dc.PopAxisAlignedClip()
            }
            dc.PopAxisAlignedClip();
            result
        }
    }
}
