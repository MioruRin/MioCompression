//! Paper, archive and file illustrations, drawn in logical points.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Paper {
    Folder,
    Preview,
    Archive,
    Digest,
    Manifest,
    Checklist,
    Volumes,
    Vault,
}

fn bevel(
    paint: &egui::Painter,
    rect: Rect,
    rad: f32,
    flare: f32,
    top: Color32,
    base: Color32,
    edge: Color32,
) {
    let mut mesh = egui::Mesh::default();
    let shade = |at: Pos2| theme::mix(top, base, (at.y - rect.top()) / rect.height());
    mesh.colored_vertex(rect.center(), shade(rect.center()));
    let mut path = Vec::with_capacity(36);
    for (i, corner) in [
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
        rect.right_top(),
    ]
    .into_iter()
    .enumerate()
    {
        let origin = rect.shrink(rad).clamp(corner);
        for step in 0..=8 {
            let a = (i as f32 + step as f32 / 8.) * std::f32::consts::FRAC_PI_2;
            let mut pos = origin + vec2(a.cos(), a.sin()) * rad;
            pos.x += flare
                * ((pos.x - rect.center().x) * 2. / rect.width())
                * ((rect.bottom() - pos.y) / rect.height());
            mesh.colored_vertex(pos, shade(pos));
            path.push(pos);
        }
    }
    let n = path.len() as u32;
    for i in 1..=n {
        mesh.add_triangle(0, i, i % n + 1);
    }
    paint.add(egui::Shape::mesh(mesh));
    paint.add(egui::Shape::closed_line(path, Stroke::new(1., edge)));
}

pub(super) fn illustration(
    paint: &egui::Painter,
    p: &Pal,
    center: Pos2,
    scale: f32,
    kind: Paper,
    hover: f32,
) {
    let at = |x, y| center + vec2(x, y) * scale;
    let panel = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h) * scale);
    let mix = theme::mix;
    let white = Color32::WHITE;
    let shade = theme::surface_shade(p.bg);
    let tone = |day: f32, night: f32| day + (night - day) * shade;
    let ink = mix(
        Color32::from_rgb(55, 56, 64),
        Color32::from_rgb(15, 16, 20),
        shade,
    );
    let paper = mix(white, ink, tone(0., 0.28));
    let edge = mix(paper, ink, tone(0.21, 0.59));
    let rose = Color32::from_rgb(238, 155, 150);
    let tint = mix(rose, p.mark, theme::accent_strength(p.mark));
    let blush = mix(paper, tint, tone(0.47, 0.68));
    let front = mix(paper, ink, tone(0.032, 0.40));
    let base = mix(front, ink, tone(0.10, 0.28));
    let shadow = |r: Rect, dy, blur, opacity| {
        paint.add(
            egui::epaint::Shadow {
                offset: [0, dy],
                blur,
                spread: 0,
                color: theme::alpha(p.shadow, opacity),
            }
            .as_shape(r, 9),
        );
    };
    let dot = theme::alpha(p.text, tone(59., 49.) as u8);
    for i in -14..=14 {
        for j in -8..=5 {
            let (x, y) = (i as f32 * 15., j as f32 * 15.);
            let d = (x / 212.).powi(2) + (y / 108.).powi(2);
            if (scale >= 1. || x < 92.) && d < 1. && (y < 48. || x.abs() > 64.) {
                paint.circle_filled(at(x, y), scale * 0.98, fade(dot, (1. - d).powi(2)));
            }
        }
    }
    if matches!(kind, Paper::Folder | Paper::Archive) {
        shadow(panel(-49., 25., 98., 12.), 6, 14, tone(24., 80.) as u8);
        shadow(panel(-43., 31., 86., 8.), 2, 5, tone(19., 61.) as u8);
    }
    let draw_sheet = |offset: f32, angle: f32, dy: f32, fill, detail: bool| {
        let rot = egui::emath::Rot2::from_angle(angle * (1. + hover * 0.16));
        let origin = at(offset, dy - hover * if detail { 6. } else { 3. });
        let point = |x, y| origin + rot * vec2(x, y) * scale;
        let mut sheet = Vec::with_capacity(24);
        for (i, (x, y)) in [(30., 27.), (-30., 27.), (-30., -27.), (30., -27.)]
            .into_iter()
            .enumerate()
        {
            for j in 0..=5 {
                let a = (i as f32 + j as f32 / 5.) * std::f32::consts::FRAC_PI_2;
                sheet.push(point(x + 4. * a.cos(), y + 4. * a.sin()));
            }
        }
        paint.add(egui::Shape::convex_polygon(
            sheet,
            fill,
            Stroke::new(1., mix(fill, ink, 0.24)),
        ));
        if detail {
            for (y, w) in [(-20., 20.), (-13., 46.), (-7., 38.)] {
                paint.line_segment(
                    [point(-23., y), point(-23. + w, y)],
                    Stroke::new(
                        2. * scale,
                        mix(fill, ink, if y < -18. { 0.40 } else { 0.20 }),
                    ),
                );
            }
        }
    };
    match kind {
        Paper::Preview => {
            draw_sheet(-10., -0.16, -3., blush, false);
            let rect = panel(-30., -38., 73., 84.);
            shadow(rect, 3, 7, 18);
            bevel(paint, rect, 6. * scale, 0., paper, front, edge);
            let frame = panel(-19., -26., 51., 36.);
            paint.rect_filled(frame, 4, mix(front, ink, 0.09));
            paint.circle_filled(at(-6., -15.), 4. * scale, mix(front, ink, 0.4));
            paint.add(egui::Shape::convex_polygon(
                vec![at(-14., 4.), at(14., -14.), at(28., 4.)],
                mix(front, ink, 0.30),
                Stroke::NONE,
            ));
            for (y, width) in [(20., 48.), (29., 32.)] {
                paint.rect_filled(panel(-19., y, width, 3.), 1, mix(front, ink, 0.24));
            }
        }
        Paper::Vault => {
            let shadow_card = panel(-43., -31., 92., 62.);
            bevel(
                paint,
                shadow_card,
                8. * scale,
                0.,
                blush,
                mix(blush, ink, 0.14),
                edge,
            );
            let card = panel(-49., -21. - hover * 4., 92., 62.);
            shadow(card, 3, 8, 26);
            bevel(
                paint,
                card,
                8. * scale,
                0.,
                paper,
                mix(paper, ink, 0.105),
                edge,
            );
            let stroke = mix(paper, ink, 0.61);
            let line = card.left_top() + vec2(12., 16.) * scale;
            paint.rect_filled(Rect::from_min_size(line, vec2(24., 4.) * scale), 2, stroke);
            paint.rect_filled(
                Rect::from_min_size(line + vec2(0., 10.) * scale, vec2(46., 3.) * scale),
                2,
                mix(paper, ink, 0.24),
            );
            for i in 0..7 {
                paint.circle_filled(
                    line + vec2(3. + 10. * i as f32, 28.) * scale,
                    2.6 * scale,
                    stroke,
                );
            }
        }
        Paper::Digest | Paper::Manifest | Paper::Checklist | Paper::Volumes => {
            if kind == Paper::Volumes {
                for (i, name) in ["003", "002", "001"].iter().enumerate() {
                    let y = (i as f32 - 1.) * (28. + hover * 3.) - 13.;
                    let layer = panel(-45., y, 90., 24.);
                    shadow(layer, 2, 5, 18);
                    bevel(paint, layer, 5. * scale, 0., paper, front, edge);
                    paint.rect_filled(
                        panel(-36., y + 6., 5., 12.),
                        2,
                        if i == 2 { blush } else { base },
                    );
                    paint.text(
                        layer.right_center() - vec2(10. * scale, 0.),
                        Align2::RIGHT_CENTER,
                        *name,
                        theme::mono(13. * scale),
                        mix(paper, ink, 0.74),
                    );
                }
            } else {
                draw_sheet(-11., -0.16, -5., blush, false);
                let top = -45. - hover * 5.;
                let page = panel(-30., top, 74., 86.);
                shadow(page, 2, 7, 20);
                bevel(
                    paint,
                    page,
                    7. * scale,
                    0.,
                    paper,
                    mix(paper, ink, 0.07),
                    edge,
                );
                let rule = |x, y, w, h, tone| {
                    paint.rect_filled(panel(x, y, w, h), 1, tone);
                };
                let stroke = mix(paper, ink, 0.59);
                if kind == Paper::Digest {
                    for offset in [-7., 6.] {
                        paint.line_segment(
                            [at(10. + offset, top + 13.), at(4. + offset, top + 45.)],
                            Stroke::new(3. * scale, stroke),
                        );
                        paint.line_segment(
                            [at(-9., top + 29. + offset), at(23., top + 29. + offset)],
                            Stroke::new(3. * scale, stroke),
                        );
                    }
                    for i in 0..15 {
                        let x = -18. + 3.4 * i as f32;
                        rule(
                            x,
                            top + 59.,
                            if i % 3 == 0 { 2.3 } else { 1.3 },
                            13.,
                            stroke,
                        );
                    }
                } else {
                    rule(-17., top + 16., 28., 4., stroke);
                    for i in 0..3 {
                        let y = top + 33. + (i as f32) * 15.;
                        if kind == Paper::Manifest {
                            rule(-17., y, 5., 5., stroke);
                        } else {
                            paint.add(egui::Shape::line(
                                vec![at(-18., y + 2.), at(-15., y + 5.), at(-10., y - 1.)],
                                Stroke::new(2. * scale, stroke),
                            ));
                        }
                        rule(
                            -4.,
                            y + 1.,
                            if i == 2 { 24. } else { 34. },
                            3.,
                            mix(paper, ink, 0.27),
                        );
                    }
                }
            }
        }
        Paper::Folder => {
            let back = mix(base, ink, 0.21);
            paint.rect_filled(panel(-53., -35., 46., 29.), 7, back);
            paint.rect_filled(panel(-53., -27., 106., 60.), 8, back);
            draw_sheet(-14., -0.14, -11., blush, false);
            draw_sheet(9., 0.105, -14., paper, true);
            let face = panel(-53., -10. + hover * 3., 106., 49. - hover * 3.);
            bevel(
                paint,
                face.translate(vec2(0., -1.8 * scale)),
                8. * scale,
                5. * scale,
                mix(paper, ink, 0.16),
                base,
                theme::alpha(ink, 46),
            );
            bevel(paint, face, 8. * scale, 5. * scale, front, base, edge);
            paint.hline(
                at(-49., 0.).x..=at(49., 0.).x,
                face.top() + scale,
                Stroke::new(scale, theme::alpha(white, tone(222., 64.) as u8)),
            );
        }
        Paper::Archive => {
            bevel(
                paint,
                panel(-49., -18., 98., 57.),
                7. * scale,
                0.,
                front,
                base,
                edge,
            );
            let slot = panel(-17., 4., 34., 10.);
            paint.rect_filled(slot.translate(vec2(0., scale)), 5, theme::alpha(white, 146));
            paint.rect_filled(slot, 5, mix(base, ink, 0.64));
            paint.rect_filled(panel(-48., -17., 96., 10.), 0, mix(base, ink, 0.18));
            paint.rect_filled(panel(-47., -22., 94., 10.), 3, blush);
            let lid = panel(-54., -35. - hover * 6., 108., 21.);
            shadow(lid, 3, 4, 28);
            bevel(
                paint,
                lid,
                5. * scale,
                0.,
                mix(paper, front, shade * 0.78),
                mix(front, base, 0.5),
                edge,
            );
            paint.hline(
                at(-48., 0.).x..=at(48., 0.).x,
                lid.top() + scale,
                Stroke::new(scale, theme::alpha(white, 108)),
            );
        }
    }
}
