//! File artwork in logical units. The tab, paper insert and recessed handle
//! stay recognizable at tree, list, grid and task sizes.
use super::{icons::Ic, mix, Pal};
use crate::{vec2, Painter, Pos2, Rect, Stroke, StrokeKind};
pub const SOURCE_H: f32 = 58.;
pub const LABEL_START: f32 = 48.;
pub fn object_row(
    ui: &crate::Ui,
    p: &Pal,
    r: Rect,
    ic: Ic,
    title: &str,
    detail: &str,
    font: crate::FontId,
) {
    let paint = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    object(&paint, p, r.left_center() + vec2(20., 0.), 32., ic);
    let label = r.left_center() + vec2(LABEL_START, 0.);
    paint.text(
        label - vec2(0., 10.),
        crate::Align2::LEFT_CENTER,
        title,
        font,
        p.text,
    );
    paint.text(
        label + vec2(0., 11.),
        crate::Align2::LEFT_CENTER,
        detail,
        crate::FontId::proportional(12.),
        p.text3,
    );
}

pub fn object(paint: &Painter, p: &Pal, center: Pos2, size: f32, kind: Ic) {
    let revision = crate::Revision {
        layout: crate::Id::new((
            kind as usize,
            center.x.to_bits(),
            center.y.to_bits(),
            size.to_bits(),
        )),
        paint: crate::Id::new((p.dark, p.bg, p.text)),
    };
    let mut pool = paint.ctx.0.objects.lock().unwrap();
    if let Some(slot) = pool.next(paint.ctx.cumulative_pass_nr()) {
        slot.show(paint, revision, || (), |_| commands(p, center, size, kind));
    } else {
        drop(pool);
        paint.add(crate::Shape::Vec(commands(p, center, size, kind)));
    }
}
fn commands(p: &Pal, center: Pos2, size: f32, kind: Ic) -> Vec<crate::Shape> {
    let output = std::cell::RefCell::new(Vec::with_capacity(8));
    let emit = |shape| output.borrow_mut().push(shape);
    let circle = |at, r, c| emit(crate::Shape::Circle(at, r, c, Stroke::NONE));
    let scale = size / 24.;
    let at = |x, y| center + vec2(x, y) * scale;
    let rect = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h) * scale);
    let big = size >= 26.;
    let width = (scale * 0.76).clamp(1., 1.35);
    let ink = |t| mix(p.bg, p.text, t);
    let tint = |rgb: u32| {
        let [_, r, g, b] = rgb.to_be_bytes();
        mix(
            crate::Color32::from_rgb(r, g, b),
            p.text,
            if p.dark { 0.40 } else { 0.12 },
        )
    };
    let rose = tint(0xe6a4a1);
    let edge = ink(if big { 0.37 } else { 0.6 });
    let frame = |area: Rect, r: f32, fill, line| {
        emit(
            crate::RectShape::new(
                area,
                r * scale,
                fill,
                Stroke::new(width, line),
                StrokeKind::Inside,
            )
            .into(),
        );
    };
    let face = ink(if p.dark { 0.24 } else { 0.10 });
    let sheet = ink(if p.dark { 0.59 } else { 0.008 });
    let slot = |x, y, w, h, c| {
        emit(crate::Shape::rect_filled(rect(x, y, w, h), scale * 1.1, c));
    };
    if big {
        let w = if matches!(kind, Ic::Folder | Ic::Zip | Ic::Archive) {
            19.
        } else {
            15.
        };
        emit(
            crate::Shadow {
                offset: [0, 1],
                blur: 3,
                spread: 0,
                color: crate::Color32::from_black_alpha(if p.dark { 44 } else { 22 }),
            }
            .as_shape(rect(-w / 2., 6., w, 3.), 3),
        );
    }
    match kind {
        Ic::Folder | Ic::FolderOutput => {
            slot(-10.6, -8.3, 9.3, 5., edge);
            frame(rect(-10.6, -6.6, 21.2, 15.), 2., ink(0.3), edge);
            slot(-9., -5.5, 18., 8., mix(rose, sheet, 0.24));
            slot(-8., -4., 16., 7., sheet);
            frame(rect(-10.6, -2.1, 21.2, 11.), 2.2, face, edge);
            if big {
                slot(-9.5, -1.4, 19., 0.55, sheet);
            }
        }
        Ic::Lock => {
            frame(
                rect(-8., -8., 18., 13.),
                2.,
                mix(rose, p.bg, 0.62),
                mix(rose, edge, 0.60),
            );
            frame(rect(-10., -5., 19., 13.), 2., ink(0.05), edge);
            for x in [-5.5, -2., 1.5, 5.] {
                circle(at(x, 2.), scale * 0.96, ink(0.78));
            }
        }
        Ic::Archive | Ic::Zip => {
            frame(rect(-9.4, -6., 18.8, 15.), 2., face, edge);
            slot(-8.4, -5., 16.8, 2.8, rose);
            frame(rect(-10.6, -8.5, 21.2, 5.2), 1.4, ink(0.055), edge);
            slot(-3.7, 0.7, 7.4, 2.2, ink(0.78));
        }
        _ => {
            let c = match kind {
                Ic::Image => tint(0x378473),
                Ic::Doc => tint(0x487cb7),
                Ic::Video | Ic::Music => tint(0x8c6eb5),
                _ => ink(0.63),
            };
            let border = mix(c, p.text, if big { 0.01 } else { 0.18 });
            let folded = vec![
                at(-7., -10.),
                at(2., -10.),
                at(8., -4.),
                at(8., 9.),
                at(7., 10.),
                at(-7., 10.),
                at(-8., 9.),
                at(-8., -9.),
            ];
            emit(crate::Shape::convex_polygon(
                folded,
                mix(p.bg, c, 0.105),
                Stroke::new(width, border),
            ));
            emit(crate::Shape::convex_polygon(
                vec![at(2., -9.8), at(2., -4.), at(7.8, -4.)],
                c,
                Stroke::NONE,
            ));
            match kind {
                Ic::Image => {
                    circle(at(-3.5, -2.7), 1.55 * scale, c);
                    emit(crate::Shape::convex_polygon(
                        vec![at(-5.6, 5.), at(1., -1.2), at(5.5, 5.)],
                        c,
                        Stroke::NONE,
                    ));
                }
                Ic::Music => {
                    circle(at(-2., 4.), 2.45 * scale, c);
                    slot(-1.25, -2., 1.75, 6.3, c);
                    slot(-1.25, -2., 5., 1.75, c);
                }
                Ic::Video => {
                    emit(crate::Shape::convex_polygon(
                        vec![at(-2.6, -2.), at(4., 2.), at(-2.6, 6.)],
                        c,
                        Stroke::NONE,
                    ));
                }
                Ic::Doc => {
                    slot(-4.7, -0.6, 9.4, 1.6, c);
                    slot(-4.7, 3.3, 6.6, 1.6, c);
                }
                _ => {}
            }
        }
    }
    output.into_inner()
}
