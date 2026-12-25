//! 文件拖放区域和覆盖层共享的绘制逻辑。
use super::*;
use egui::vec2;
/// 叠放的文件与文件夹用调色板绘制，随主题和 DPI 变化。
fn drop_symbol(painter: &egui::Painter, p: &Pal, c: Pos2, ext: bool, t: f32) {
    let ink = theme::mix(p.accent, p.text, 0.24);
    let tint = theme::mix(p.card, p.mark, if p.dark { 0.22 } else { 0.12 });
    let edge = Stroke::new(1.6, ink);
    let box_at = |x, y, w, h| Rect::from_min_size(c + vec2(x, y), vec2(w, h));
    let back = box_at(-33., -15., 65., 39.);
    painter.rect_filled(back, 5, tint);
    painter.rect_stroke(back, 5, edge, egui::StrokeKind::Inside);
    let sheet = box_at(-20., -29. - 3. * t, 40., 46.);
    painter.rect_filled(sheet, 4, p.card);
    painter.rect_stroke(sheet, 4, edge, egui::StrokeKind::Inside);
    if ext {
        for i in 0..6 {
            let at =
                sheet.center_top() + vec2(if i % 2 == 0 { -2. } else { 2. }, 4. + 2.8 * i as f32);
            painter.rect_filled(Rect::from_center_size(at, vec2(4., 2.6)), 0, ink);
        }
    } else {
        for (i, w) in [18., 26.].iter().enumerate() {
            let left = sheet.left() + 7.;
            painter.hline(
                left..=left + w,
                sheet.top() + 8. + 6. * i as f32,
                Stroke::new(1.5, ink),
            );
        }
    }
    let face = box_at(-33., -6., 66., 34.);
    painter.rect_filled(face, 5, theme::mix(p.card, p.mark, 0.16 + 0.08 * t));
    painter.rect_stroke(face, 5, edge, egui::StrokeKind::Inside);
    icon(
        painter,
        face.center(),
        19.,
        if ext { Ic::ArrowUp } else { Ic::Plus },
        ink,
        1.8,
        tint,
    );
}

pub fn drop_zone(ui: &mut Ui, p: &Pal, ext: bool, empty: bool) -> bool {
    let rect = ui.available_rect_before_wrap().shrink(1.);
    if rect.height() < 60. {
        return false;
    }
    let hit = ui
        .interact(rect, ui.id().with("drop-area"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = action_motion(&hit);
    let painter = ui.painter().with_clip_rect(rect.expand(1.));
    let bg = theme::mix(p.bg, p.card, if empty { 0.58 } else { 0.34 });
    painter.rect_filled(rect, theme::PANEL_RADIUS, theme::mix(bg, p.sel, 0.34 * t));
    let stroke = Stroke::new(1., theme::mix(theme::dash(p), p.accent, t));
    dashed(&painter, rect, theme::PANEL_RADIUS as f32, stroke);
    let c = rect.center();
    if empty {
        let nx = ((rect.width() - 24.) / 44.) as i32;
        let ny = ((rect.height() - 24.) / 44.) as i32;
        for x in -nx..=nx {
            for y in -ny..=ny {
                let offset = vec2(22. * x as f32, 22. * y as f32);
                let fade = ((offset.length() - 116.) / 108.).clamp(0., 1.);
                if fade > 0. {
                    painter.circle_filled(c + offset, 0.85, theme::mix(bg, p.text3, fade * 0.23));
                }
            }
        }
        drop_symbol(&painter, p, c - vec2(0., 38.), ext, t);
        painter.text(
            c + vec2(0., 24.),
            Align2::CENTER_CENTER,
            if ext {
                "拖入压缩包"
            } else {
                "拖入文件或文件夹"
            },
            theme::semibold(21.),
            p.text,
        );
        painter.text(
            c + vec2(0., 56.),
            Align2::CENTER_CENTER,
            if ext {
                "点击选择压缩包，支持批量解压"
            } else {
                "点击选择文件，支持多选"
            },
            theme::ui(13.),
            p.text3,
        );
    } else {
        painter.text(
            c,
            Align2::CENTER_CENTER,
            if ext {
                "拖入或点击添加更多压缩包"
            } else {
                "拖入或点击添加更多文件"
            },
            theme::ui(13.),
            theme::mix(p.text3, p.accent, t),
        );
    }
    focus_ring(ui, p, &hit);
    ui.advance_cursor_after_rect(rect);
    hit.clicked()
}

/// 虚线圆角矩形：egui 没有 stroke-dasharray，只能沿着周长自己排段。
///
/// 先把圆角矩形的周长采样成折线，再按弧长交替「画 / 跳过」，
/// 这样四个圆角都是连续的小段，不会出现半截弧线拼出来的毛刺。
pub fn dashed(p: &egui::Painter, r: Rect, radius: f32, stroke: Stroke) {
    const DASH: f32 = 6.0;
    const GAP: f32 = 4.0;
    const STEP: f32 = 1.2;

    let (l, t, rr, b) = (r.left(), r.top(), r.right(), r.bottom());
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut path: Vec<Pos2> = Vec::new();
    // 顺时针：上边 → 右上角 → 右边 → 右下角 → 下边 → 左下角 → 左边 → 左上角
    let mut x = l + rad;
    while x < rr - rad {
        path.push(Pos2::new(x, t));
        x += STEP;
    }
    push_arc(&mut path, Pos2::new(rr - rad, t + rad), rad, -90.0, 0.0);
    let mut y = t + rad;
    while y < b - rad {
        path.push(Pos2::new(rr, y));
        y += STEP;
    }
    push_arc(&mut path, Pos2::new(rr - rad, b - rad), rad, 0.0, 90.0);
    let mut x = rr - rad;
    while x > l + rad {
        path.push(Pos2::new(x, b));
        x -= STEP;
    }
    push_arc(&mut path, Pos2::new(l + rad, b - rad), rad, 90.0, 180.0);
    let mut y = b - rad;
    while y > t + rad {
        path.push(Pos2::new(l, y));
        y -= STEP;
    }
    push_arc(&mut path, Pos2::new(l + rad, t + rad), rad, 180.0, 270.0);
    path.push(Pos2::new(l + rad, t));

    let mut acc = 0.0f32;
    let mut on = true;
    let mut seg: Vec<Pos2> = vec![path[0]];
    for w in path.windows(2) {
        acc += w[0].distance(w[1]);
        if on {
            seg.push(w[1]);
        }
        let limit = if on { DASH } else { GAP };
        if acc >= limit {
            if on && seg.len() >= 2 {
                p.add(egui::Shape::line(std::mem::take(&mut seg), stroke));
            }
            seg.clear();
            seg.push(w[1]);
            acc = 0.0;
            on = !on;
        }
    }
    if on && seg.len() >= 2 {
        p.add(egui::Shape::line(seg, stroke));
    }
}

fn push_arc(path: &mut Vec<Pos2>, c: Pos2, rad: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() / 6.0).ceil().max(2.0) as usize;
    for i in 0..=steps {
        let a = (from + (to - from) * (i as f32 / steps as f32)).to_radians();
        path.push(Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin()));
    }
}
