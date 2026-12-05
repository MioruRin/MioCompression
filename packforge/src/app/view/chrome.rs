//! 窗口骨架的自绘件：标题栏、标签导航、「更多」菜单、底部状态行

use super::*;

pub(super) fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let drag = ui.interact(bar, egui::Id::new("titlebar"), Sense::click_and_drag());
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
            }

            let logo = Rect::from_min_size(
                Pos2::new(bar.left() + 12.0, bar.center().y - 10.0),
                Vec2::splat(20.0),
            );
            paint_logo(&ui.painter().clone(), &app.sys.logo, logo);
            ui.painter().text(
                Pos2::new(bar.left() + 38.0, bar.center().y),
                Align2::LEFT_CENTER,
                "MioCompression",
                theme::semibold(12.5),
                p.text2,
            );

            let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            let mut x = bar.right();
            for (id, ic, close) in [
                ("close", Ic::Close, true),
                ("max", if maxed { Ic::WinRestore } else { Ic::WinMax }, false),
                ("min", Ic::WinMin, false),
            ] {
                x -= 46.0;
                let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(46.0, TITLE_H));
                if window_button(ui, p, r, ic, close, id) {
                    match id {
                        "close" => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        "max" => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)),
                        _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    }
                }
            }
        });
}

pub(super) fn tabbar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("tabs")
        .exact_height(TAB_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TAB_H));
            let mut x = bar.left() + 16.0;
            for (pg, label) in [
                (Page::Compress, "压缩"),
                (Page::Extract, "解压"),
                (Page::Vault, "密码库"),
            ] {
                let w = ui
                    .fonts(|f| f.layout_no_wrap(label.into(), theme::ui(13.0), p.text).size().x)
                    + 24.0;
                let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(w, TAB_H));
                if nav_tab(ui, p, r, label, app.ui.page == pg, false) {
                    app.ui.page = pg;
                }
                x += w + 4.0;
            }

            let more_on = matches!(
                app.ui.page,
                Page::Engine | Page::Appearance | Page::Integrate | Page::About
            );
            let w = ui
                .fonts(|f| f.layout_no_wrap("更多".into(), theme::ui(13.0), p.text).size().x)
                + 24.0
                + 14.0;
            let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(w, TAB_H));
            if nav_tab(ui, p, r, "更多", more_on, true) {
                let key = egui::Id::new("more-open");
                let cur = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
                ui.data_mut(|d| d.insert_temp(key, !cur));
            }
            more_menu(app, ui, p, r);

            // 主题切换：描边方块，30×30
            let tr = Rect::from_min_size(
                Pos2::new(bar.right() - 46.0, bar.center().y - 15.0),
                Vec2::splat(30.0),
            );
            let resp = ui.interact(tr, egui::Id::new("theme-btn"), Sense::click());
            let hov = widgets::anim_bool(ctx, resp.id.with("h"), resp.hovered(), 0.12);
            let fill = theme::mix(p.bg, p.card_alt, hov);
            ui.painter()
                .rect_filled(tr, CornerRadius::same(10), fill);
            ui.painter().rect_stroke(
                tr,
                CornerRadius::same(10),
                Stroke::new(1.0, theme::mix(p.border, p.accent, hov * 0.5)),
                egui::StrokeKind::Inside,
            );
            widgets::icon(
                &ui.painter().clone(),
                tr.center(),
                15.0,
                if app.ui.dark { Ic::Sun } else { Ic::Moon },
                if app.ui.dark { p.text2 } else { p.text2 },
                1.7,
                fill,
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                // 跟随系统时这一下以前「只闪一下」：fade_to 改了 ui.dark，可 prefs.dark
                // 下一帧就被 sync_sys_theme 用系统值盖回去。所以点它就是**关掉跟随**，
                // 按当前眼睛看到的深浅取反并固定下来。
                app.ui.prefs.follow_dark = false;
                let next = !app.ui.dark;
                app.fade_to(next, ctx);
                app.ui.prefs.dark = next;
            }
        });
}

pub(super) fn nav_tab(ui: &mut egui::Ui, p: &Pal, r: Rect, label: &str, on: bool, chev: bool) -> bool {
    let resp = ui.interact(r, egui::Id::new(("tab", label)), Sense::click());
    let t = widgets::anim_bool(ui.ctx(), resp.id.with("s"), on, 0.16);
    let h = widgets::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let painter = ui.painter().clone();
    if h > 0.001 && t < 0.5 {
        painter.rect_filled(
            r.shrink2(Vec2::new(0.0, 8.0)),
            CornerRadius::same(8),
            theme::alpha(p.text3, (20.0 * h) as u8),
        );
    }
    let font = if on {
        theme::semibold(13.0)
    } else {
        theme::ui(13.0)
    };
    let col = theme::mix(theme::mix(p.text2, p.text, h), p.text, t);
    let tw = ui
        .fonts(|f| f.layout_no_wrap(label.into(), font.clone(), p.text).size().x);
    let cx = if chev {
        r.center().x - 6.0
    } else {
        r.center().x
    };
    painter.text(Pos2::new(cx, r.center().y), Align2::CENTER_CENTER, label, font, col);
    if chev {
        widgets::icon(
            &painter,
            Pos2::new(cx + tw * 0.5 + 8.0, r.center().y + 1.0),
            8.0,
            Ic::ChevronDown,
            theme::mix(p.text3, p.text, t),
            1.6,
            p.bg,
        );
    }
    if t > 0.001 {
        let bw = (tw + if chev { 12.0 } else { 0.0 }) * t;
        painter.rect_filled(
            Rect::from_center_size(
                Pos2::new(cx, r.bottom() - 4.0),
                Vec2::new(bw, 2.0),
            ),
            CornerRadius::same(2),
            p.accent,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

pub(super) fn more_menu(app: &mut App, ui: &mut egui::Ui, p: &Pal, tab: Rect) {
    let key = egui::Id::new("more-open");
    let mut open = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    if !open {
        return;
    }
    let items = [
        (Page::Engine, "引擎与硬件", Ic::Gear),
        (Page::Appearance, "外观", Ic::Palette),
        (Page::Integrate, "系统集成", Ic::Layers),
        (Page::About, "关于", Ic::Info),
    ];
    const PW: f32 = 186.0;
    const IH: f32 = 32.0;
    const PAD: f32 = 6.0;
    let menu = Rect::from_min_size(
        Pos2::new(tab.left(), tab.bottom() + 4.0),
        Vec2::new(PW, PAD * 2.0 + IH * items.len() as f32),
    );
    let ctx = ui.ctx().clone();
    let mut hit = None;
    let a = widgets::anim_bool(&ctx, egui::Id::new("more-a"), true, 0.12);
    let mut oui = overlay_ui(&ctx, "more-menu", menu.expand(24.0));
    oui.set_opacity(a);
    let painter = oui.painter().clone();
    painter.rect_filled(menu, CornerRadius::same(12), p.card);
    painter.rect_stroke(
        menu,
        CornerRadius::same(12),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    for (i, (pg, label, ic)) in items.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(menu.left() + PAD, menu.top() + PAD + i as f32 * IH),
            Vec2::new(PW - PAD * 2.0, IH),
        );
        let resp = oui.interact(r, egui::Id::new(("more-item", i)), Sense::click());
        // 指针自己判命中：弹层在 Foreground 层，行边缘的 hovered() 会来回跳，
        // 动画反复重启就成了「闪」。渐变只走 alpha，不经过黑色。
        let hot = ctx.pointer_latest_pos().is_some_and(|q| r.contains(q));
        let h = widgets::anim_bool(&ctx, resp.id.with("h"), hot, 0.12);
        if h > 0.001 {
            painter.rect_filled(r, CornerRadius::same(8), widgets::fade(p.card_alt, h));
        }
        let on = app.ui.page == *pg;
        widgets::icon(
            &painter,
            Pos2::new(r.left() + 16.0, r.center().y),
            15.0,
            *ic,
            if on { p.accent } else { p.text3 },
            1.7,
            p.card,
        );
        painter.text(
            Pos2::new(r.left() + 32.0, r.center().y),
            Align2::LEFT_CENTER,
            *label,
            theme::ui(12.5),
            if on { p.accent } else { p.text2 },
        );
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            hit = Some(*pg);
        }
    }
    let out = ui.ctx().input(|i| i.pointer.any_click())
        && ui
            .ctx()
            .pointer_latest_pos()
            .map(|pos| !menu.contains(pos) && !tab.contains(pos))
            .unwrap_or(false);
    if let Some(pg) = hit {
        app.ui.page = pg;
        if pg == Page::Integrate {
            app.ui.assoc_cache = None;
        }
        open = false;
    }
    if out {
        open = false;
    }
    ui.data_mut(|d| d.insert_temp(key, open));
}

pub(super) fn dock(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let running = app.running();
    let busy = app.busy();
    egui::TopBottomPanel::bottom("dock")
        .exact_height(30.0)
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(egui::Margin {
                    left: 20,
                    right: 20,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), 30.0));
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width(), 1.0)),
                CornerRadius::ZERO,
                p.divider,
            );
            let time = ui.input(|i| i.time) as f32;
            let a = if running {
                // 呼吸点按 33ms 催帧；跟着进度的 80ms 走会一格一格跳
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
                0.55 + 0.45 * (time * 4.0).sin().abs()
            } else {
                1.0
            };
            ui.painter().circle_filled(
                Pos2::new(bar.left() + 3.5, bar.center().y),
                3.5,
                widgets::fade(if running { p.accent } else { p.ok }, a),
            );
            let line = if running {
                app.task.prog
                    .as_ref()
                    .map(|pr| pr.phase())
                    .unwrap_or_else(|| "进行中…".into())
            } else {
                "就绪".into()
            };
            ui.painter().text(
                Pos2::new(bar.left() + 14.0, bar.center().y),
                Align2::LEFT_CENTER,
                line,
                theme::ui(12.0),
                p.text2,
            );

            let mut rx = bar.right();
            let th = format!("{} 线程", app.opt.threads);
            let tw = ui.fonts(|f| f.layout_no_wrap(th.clone(), theme::ui(11.5), p.text3).size().x);
            ui.painter().text(
                Pos2::new(rx, bar.center().y),
                Align2::RIGHT_CENTER,
                &th,
                theme::ui(11.5),
                p.text3,
            );
            rx -= tw + 12.0;

            if busy || app.task.last.is_some() {
                let label = if busy { "查看进度" } else { "查看结果" };
                let bw = ui
                    .fonts(|f| f.layout_no_wrap(label.into(), theme::ui(11.5), p.text2).size().x)
                    + 20.0;
                let r = Rect::from_min_size(
                    Pos2::new(rx - bw, bar.center().y - 10.0),
                    Vec2::new(bw, 20.0),
                );
                let resp = ui.interact(r, egui::Id::new("dock-task"), Sense::click());
                let h = widgets::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
                ui.painter().rect_filled(
                    r,
                    CornerRadius::same(6),
                    widgets::fade(p.card_alt, h),
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    theme::ui(11.5),
                    theme::mix(p.text2, p.text, h),
                );
                if resp.clicked() {
                    app.taskwin.open = true;
                }
                rx -= bw + 12.0;
            }
            if busy {
                if let Some(pr) = &app.task.prog {
                    let s = format!("{}/s", widgets::human_bytes(pr.speed() as u64));
                    ui.painter().text(
                        Pos2::new(rx, bar.center().y),
                        Align2::RIGHT_CENTER,
                        s,
                        theme::mono(11.5),
                        p.accent,
                    );
                }
            } else if let Some(s) = &app.task.last {
                let t = format!(
                    "上次 · {} → {}",
                    widgets::human_bytes(s.in_bytes),
                    widgets::human_bytes(s.out_bytes)
                );
                ui.painter().text(
                    Pos2::new(rx, bar.center().y),
                    Align2::RIGHT_CENTER,
                    t,
                    theme::ui(11.5),
                    p.text3,
                );
            }
        });
}
