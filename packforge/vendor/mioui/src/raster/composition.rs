//! Only this adapter translates portable layer spans into system timelines.
use super::*;
pub(super) struct Plane {
    pub visual: IDCompositionVisual2,
    pub surface: IDCompositionSurface,
    pub area: [u32; 4],
    pub damage: damage::Damage,
    pub transition: Option<render::Transition>,
    pub dpi: f32,
}

pub(super) fn bounds(size: [u32; 2], dpi: f32, list: &[ClippedShape]) -> [u32; 4] {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32) / dpi);
    let mut bounds = Rect::NOTHING;
    for item in list {
        let r = damage::extent(&item.shape)
            .expand(2. / dpi)
            .intersect(item.clip_rect)
            .intersect(screen);
        if r.is_positive() {
            bounds = bounds.union(r);
        }
    }
    if !bounds.is_positive() {
        return [0, 0, 1, 1];
    }
    [
        (bounds.left() * dpi) as u32,
        (bounds.top() * dpi) as u32,
        ((bounds.right() * dpi).ceil() as u32).min(size[0]),
        ((bounds.bottom() * dpi).ceil() as u32).min(size[1]),
    ]
}

impl Plane {
    pub fn new(
        comp: &IDCompositionDesktopDevice,
        area: [u32; 4],
        dpi: f32,
        transition: Option<render::Transition>,
        play: bool,
    ) -> Result<Self> {
        let [l, t, r, b] = area;
        unsafe {
            let visual = comp.CreateVisual()?;
            let surface = comp.CreateSurface(
                r - l,
                b - t,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )?;
            visual.SetContent(&surface)?;
            visual.SetOffsetX2(l as f32)?;
            visual.SetOffsetY2(t as f32)?;
            let mut plane = Self {
                visual,
                surface,
                area,
                damage: Default::default(),
                transition,
                dpi,
            };
            if let Some(m) =
                transition.filter(|m| play && m.duration.is_finite() && m.duration > 0.)
            {
                if plane.animate(comp, m).is_err() {
                    // A driver can reject a property. Keep the contents visible
                    // with an unmodified visual, without rebuilding the device.
                    plane.visual = comp.CreateVisual()?;
                    plane.visual.SetContent(&plane.surface)?;
                    plane.visual.SetOffsetX2(l as f32)?;
                    plane.visual.SetOffsetY2(t as f32)?;
                }
            }
            Ok(plane)
        }
    }
    fn animate(&self, comp: &IDCompositionDesktopDevice, m: render::Transition) -> Result<()> {
        let [l, t, r, b] = self.area;
        let seconds = m.duration.clamp(0.001, 60.);
        unsafe {
            let curve = |a: f32, b: f32| -> Result<IDCompositionAnimation> {
                let (a, b) = if m.reverse { (b, a) } else { (a, b) };
                let anim = comp.CreateAnimation()?;
                let k = (b - a) / (seconds * seconds);
                anim.AddCubic(0., a, 0., 3. * k, -2. * k / seconds)?;
                anim.End(seconds as f64, b)?;
                Ok(anim)
            };
            if m.offset.x != 0. {
                self.visual
                    .SetOffsetX(&curve(l as f32 + m.offset.x * self.dpi, l as f32)?)?
            }
            if m.offset.y != 0. {
                self.visual
                    .SetOffsetY(&curve(t as f32 + m.offset.y * self.dpi, t as f32)?)?
            }
            if m.opacity != 1. {
                let opacity = comp.CreateEffectGroup()?;
                opacity.SetOpacity(&curve(m.opacity.clamp(0., 1.), 1.)?)?;
                self.visual.SetEffect(&opacity)?;
            }
            if m.scale != 1. {
                let scale = comp.CreateScaleTransform()?;
                scale.SetCenterX2((r - l) as f32 * 0.5)?;
                scale.SetCenterY2((b - t) as f32 * 0.5)?;
                scale.SetScaleX(&curve(m.scale, 1.)?)?;
                scale.SetScaleY(&curve(m.scale, 1.)?)?;
                self.visual.SetTransform(&scale)?;
            }
            Ok(())
        }
    }
}
