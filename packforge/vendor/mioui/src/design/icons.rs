//! 统一使用 24 格矢量母版。只有意图明确的操作图标才响应悬停。
use crate::{Color32, Pos2, Shape, Stroke, Vec2};
struct Part {
    index: u8,
    fill: bool,
    closed: bool,
    points: &'static [[i16; 2]],
}
include!(concat!(env!("OUT_DIR"), "/ui_icons.rs"));

pub fn icon(
    p: &crate::Painter,
    center: Pos2,
    size: f32,
    ic: Ic,
    color: Color32,
    sw: f32,
    _bg: Color32,
) {
    animated_icon(p, center, size, ic, color, sw, 0.);
}
pub fn animated_icon(
    p: &crate::Painter,
    center: Pos2,
    size: f32,
    ic: Ic,
    color: Color32,
    sw: f32,
    intent: f32,
) {
    #[cfg(feature = "profiling")]
    let _phase = crate::profile::span(crate::profile::Phase::Icon);
    if color.a() == 0 || !p.is_visible() {
        return;
    }
    let optical = match ic {
        Ic::Lock | Ic::Unlock => 1.035,
        Ic::Queue => 1.085,
        Ic::Gear => 1.04,
        Ic::Layers => 0.975,
        Ic::Plus | Ic::Check | Ic::Close if size <= 16. => 0.96,
        Ic::Folder | Ic::FolderOutput | Ic::File | Ic::Doc if size <= 18. => 1.04,
        Ic::ChevronLeft | Ic::ChevronRight | Ic::ChevronDown | Ic::ChevronUp => 1.025,
        Ic::Eye | Ic::EyeOff if size <= 16. => 1.025,
        Ic::OpenArchive => 0.96,
        _ => 1.,
    };
    let scale = size * optical / 2400.;
    let device = p.pixels_per_point();
    let center = crate::pos2(
        (center.x * device).round() / device,
        (center.y * device).round() / device,
    );
    let sw = match ic {
        Ic::Pause => sw * 1.36,
        Ic::FilePlus | Ic::FolderPlus => size * 1.8 / 24.,
        Ic::Layers | Ic::Gear | Ic::OpenArchive => sw.min(if size <= 16. { 1.3 } else { 1.46 }),
        Ic::Check | Ic::WinMin | Ic::WinRestore | Ic::WinMax | Ic::Close => sw,
        _ => sw.min(if size <= 14. {
            1.25
        } else if size < 19. {
            1.4
        } else {
            1.55
        }),
    };
    // Avoid fractional stroke weights drifting between adjacent glyphs at desktop DPI.
    let sw = ((sw * device * 4.).round() / 4.).max(1.) / device;
    let stroke = Stroke::new(sw, color);
    let revision = crate::Revision {
        layout: crate::Id::new((
            ic as usize,
            center.x.to_bits(),
            center.y.to_bits(),
            size.to_bits(),
            intent.to_bits(),
        )),
        paint: crate::Id::new((color, sw.to_bits())),
    };
    let mut pool = p.ctx.0.icons.lock().unwrap();
    if let Some(slot) = pool.next(p.ctx.cumulative_pass_nr()) {
        slot.show(
            p,
            revision,
            || geometry(ic, center, size, scale, intent),
            |g| g.commands(color, stroke),
        );
    } else {
        drop(pool);
        p.add(Shape::Vec(
            geometry(ic, center, size, scale, intent).commands(color, stroke),
        ));
    }
}
pub(crate) struct Geometry(Vec<(&'static Part, Vec<Pos2>)>);
fn geometry(ic: Ic, center: Pos2, size: f32, scale: f32, intent: f32) -> Geometry {
    let mut paths = Vec::with_capacity(ic.paths().len());
    for (path, part) in ic.paths().iter().enumerate() {
        let (dx, dy, angle) = match ic {
            Ic::FilePlus | Ic::FolderPlus if part.index == 1 => (0., -0.85, 0.),
            Ic::Trash if path < 2 => (0., -1.2, 0.),
            Ic::Archive if part.index == 1 => (0., 1.1, 0.),
            Ic::Extract if part.index == 1 => (0., -1.1, 0.),
            Ic::Queue if part.index == 1 => (0., 0., 0.38),
            Ic::OpenArchive | Ic::Folder | Ic::FolderOutput => (0., -0.8, 0.),
            Ic::Layers => (0., (path as f32 - 1.) * 0.85, 0.),
            Ic::Gear | Ic::Sun | Ic::Refresh => (0., 0., 0.32),
            Ic::Lock | Ic::Unlock if part.index == 1 => (0., -0.7, 0.),
            Ic::Moon => (0., 0., -0.13),
            Ic::Sliders if part.index == 1 => (1.5, 0., 0.),
            Ic::Sliders if part.index == 2 => (-1.5, 0., 0.),
            Ic::Play | Ic::ChevronRight => (1.2, 0., 0.),
            Ic::ChevronLeft => (-1.2, 0., 0.),
            Ic::Copy if part.index == 1 => (-0.9, 0.9, 0.),
            Ic::Plus => (0., 0., 0.13),
            Ic::Eye if part.index == 1 => (0.85, 0., 0.),
            _ => (0., 0., 0.),
        };
        let origin = center + Vec2::new(dx, dy) * intent * size / 24.;
        let rot = crate::math::Rot2::from_angle(angle * intent);
        let mut points: Vec<_> = part
            .points
            .iter()
            .map(|[x, y]| origin + rot * Vec2::new(*x as f32, *y as f32) * scale)
            .collect();
        points.dedup();
        if points.len() < 2 {
            continue;
        }
        paths.push((part, points));
    }
    Geometry(paths)
}
impl Geometry {
    fn commands(&self, color: Color32, stroke: Stroke) -> Vec<Shape> {
        let mut out = Vec::with_capacity(self.0.len() * 3);
        for (part, points) in &self.0 {
            if part.fill {
                out.push(Shape::convex_polygon(points.clone(), color, Stroke::NONE));
            } else if part.closed {
                out.push(Shape::closed_line(points.clone(), stroke));
            } else {
                for pt in [points[0], points[points.len() - 1]] {
                    out.push(Shape::Circle(pt, stroke.width * 0.5, color, Stroke::NONE));
                }
                out.push(Shape::line(points.clone(), stroke));
            }
        }
        out
    }
}
#[test]
fn icon_masters_have_valid_geometry() {
    assert_eq!(ALL.len(), if cfg!(feature = "mobile") { 63 } else { 58 });
    for ic in ALL {
        assert!(!ic.paths().is_empty());
        for path in ic.paths() {
            assert!(path.points.len() >= if path.fill { 3 } else { 2 });
            assert!(
                path.points.iter().flatten().all(|n| n.abs() <= 1200),
                "{ic:?}"
            );
        }
    }
}
