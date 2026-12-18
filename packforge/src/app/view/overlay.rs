//! 覆盖层：轻提示与拖拽落点遮罩

use super::*;

pub(super) fn toast(ctx: &egui::Context, p: &Pal, msg: &str, err: bool, t0: Instant) {
    let dt = t0.elapsed().as_secs_f32();
    let a = if dt < 0.16 {
        dt / 0.16
    } else if dt > 3.7 {
        ((4.0 - dt) / 0.3).max(0.0)
    } else {
        1.0
    };
    if a <= 0.0 {
        return;
    }
    // 淡入 / 淡出都按时间算，交给自己催帧，否则收尾会「停一下再消失」
    if a < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    let screen = ctx.screen_rect();
    let font = theme::ui(13.0);
    // 按窗口宽度限宽并换行：RAR 密码错误那种带长文件名的消息，
    // 原先按整串算宽度会撑出窗口，居中后左边被裁、文字还断开。
    let max_w = (screen.width() - 32.0).clamp(120.0, 560.0);
    let text_w = max_w - 52.0;
    // 成功绿、失败红，统一实心底 + 白字。
    // galley 必须直接用 fg 排版：已排好版的 galley 再传 tint 给 painter.galley 不生效，
    // 之前浅底白字的根因就是这里。
    let (bg, fg, icbg) = if err {
        (
            p.err,
            Color32::WHITE,
            Color32::from_rgba_unmultiplied(255, 255, 255, 40),
        )
    } else {
        (
            p.ok,
            Color32::WHITE,
            Color32::from_rgba_unmultiplied(255, 255, 255, 34),
        )
    };
    let mut text = msg.to_string();
    let mut galley = ctx.fonts(|f| f.layout(text.clone(), font.clone(), fg, text_w));
    if galley.size().y > 120.0 {
        // 再长就截短，免得提示盖住半个窗口
        text = format!("{}…", text.chars().take(90).collect::<String>());
        galley = ctx.fonts(|f| f.layout(text.clone(), font.clone(), fg, text_w));
    }
    let w = galley.size().x + 52.0;
    let h = (galley.size().y + 22.0).max(40.0);
    let x = screen.center().x - w / 2.0;
    let y = screen.bottom() - 94.0 - h + (1.0 - a) * 10.0;

    {
        let mut ui = overlay_ui(
            ctx,
            "toast",
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)),
        );
        {
            ui.set_opacity(a);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
            let painter = ui.painter().clone();
            painter.rect_filled(r, CornerRadius::same(theme::RADIUS), bg);
            let cr =
                Rect::from_center_size(Pos2::new(r.left() + 20.0, r.center().y), Vec2::splat(18.0));
            painter.circle_filled(cr.center(), 9.0, icbg);
            widgets::icon(
                &painter,
                cr.center(),
                9.0,
                if err { Ic::Warn } else { Ic::Check },
                fg,
                1.8,
                bg,
            );
            painter.galley(
                Pos2::new(r.left() + 36.0, r.center().y - galley.size().y / 2.0),
                galley,
                Color32::WHITE,
            );
        }
    }
}

pub(super) fn drop_overlay(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty()) || app.ui.demo_drop;
    let key = egui::Id::new("drop-veil");
    let t = if app.ui.demo_drop {
        1.0
    } else {
        widgets::anim_bool(ctx, key, hovering, 0.12)
    };
    if t <= 0.001 {
        return;
    }
    let screen = ctx.screen_rect();
    // 视觉中心对准内容区（标题栏 44 + 标签栏 48 之下），而不是整个窗口
    let mid = (screen.top() + TITLE_H + TAB_H + screen.bottom()) / 2.0;
    {
        let mut ui = overlay_ui(ctx, "drop-veil", screen);
        {
            ui.set_opacity(t);
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            let painter = ui.painter().clone();
            painter.rect_filled(
                r,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(15, 17, 23, (176.0 * t) as u8),
            );
            let card = r.shrink(22.0);
            painter.rect_filled(
                card,
                CornerRadius::same(theme::RADIUS),
                theme::alpha(p.bg, 245),
            );
            dashed(
                &painter,
                card,
                theme::RADIUS as f32,
                Stroke::new(2.0, p.accent),
            );

            let archives = !app.quick
                && app.files.comp_inputs.is_empty()
                && ctx.input(|i| {
                    !i.raw.hovered_files.is_empty()
                        && i.raw.hovered_files.iter().all(|file| {
                            file.path.as_ref().is_some_and(|path| {
                                matches!(
                                    crate::preview::kind_of(&path.to_string_lossy(), false),
                                    crate::preview::Kind::Archive
                                )
                            })
                        })
                });
            let (action, hint) = if app.ui.page == Page::Extract {
                ("松开添加到解压列表", "添加后可以浏览归档或选择解压位置")
            } else if archives {
                ("松开选择归档操作", "可以选择解压或再次压缩")
            } else {
                ("松开添加到压缩列表", "确认输出设置后再开始压缩")
            };
            let cx = card.center().x;
            let cy = mid;
            let tile = Rect::from_center_size(Pos2::new(cx, cy - 64.0), Vec2::splat(56.0));
            painter.rect_filled(tile, CornerRadius::same(theme::RADIUS), p.accent);
            widgets::icon(
                &painter,
                tile.center(),
                26.0,
                Ic::FilePlus,
                p.on_accent,
                1.8,
                p.accent,
            );
            painter.text(
                Pos2::new(cx, cy + 20.0),
                Align2::CENTER_CENTER,
                action,
                theme::semibold(17.0),
                p.text,
            );
            painter.text(
                Pos2::new(cx, cy + 48.0),
                Align2::CENTER_CENTER,
                hint,
                theme::ui(12.5),
                p.text2,
            );
        }
    }
    let _ = app;
}

/// 虚线圆角矩形：egui 没有 stroke-dasharray，只能沿着周长自己排段。
///
/// 先把圆角矩形的周长采样成折线，再按弧长交替「画 / 跳过」，
/// 这样四个圆角都是连续的小段，不会出现半截弧线拼出来的毛刺。
pub(super) fn dashed(p: &egui::Painter, r: Rect, radius: f32, stroke: Stroke) {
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

pub(super) fn push_arc(path: &mut Vec<Pos2>, c: Pos2, rad: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() / 6.0).ceil().max(2.0) as usize;
    for i in 0..=steps {
        let a = (from + (to - from) * (i as f32 / steps as f32)).to_radians();
        path.push(Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin()));
    }
}
