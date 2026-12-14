use super::*;
pub(super) fn appearance(app: &mut App, sk: &mut Sk) -> f32 {
    // 整份复制：下面要调 `edit_field`（&mut Sk），不能带着对 sk 的借用
    let p = *sk.pal;
    sk.head("外观", "选择配色与明暗模式。");

    // ---- 主题（浅色 / 深色 / 跟随系统） ----
    for (i, name) in ["暖灰", "樱粉"].iter().enumerate() {
        let pink = i == 1;
        let sw = theme::palette(p.dark, pink);
        let x = i as f32 * 508.;
        let r = sk.rect(x, 68., 492., 96.);
        let hit = sk
            .ui
            .interact(r, egui::Id::new(("palette", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = app.ui.prefs.pink == pink;
        sk.fill(r, theme::RADIUS as f32, sw.surface);
        sk.stroke(
            r,
            theme::RADIUS as f32,
            if selected || hit.hovered() {
                sw.accent
            } else {
                sw.border
            },
            if selected { 1.8 } else { 1. },
        );
        sk.text(
            x + 20.,
            97.,
            Align2::LEFT_CENTER,
            *name,
            theme::semibold(18.),
            sw.text,
        );
        sk.text(
            x + 20.,
            132.,
            Align2::LEFT_CENTER,
            if pink {
                "MIO   /   BLOSSOM"
            } else {
                "MIO   /   WARM GREY"
            },
            theme::mono(11.),
            sw.text2,
        );
        for (j, c) in [sw.card, sw.border, sw.accent_dim, sw.accent]
            .iter()
            .enumerate()
        {
            sk.fill(sk.rect(x + 245. + j as f32 * 40., 99., 39., 34.), theme::RADIUS as f32, *c);
        }
        if selected {
            sk.icon(x + 455., 116., 20., Ic::Check, sw.accent, 1.6, sw.surface);
        }
        if hit.clicked() && !selected {
            app.ui.prefs.pink = pink;
            app.retarget(sk.ui.ctx(), 0.24);
        }
    }
    let y1 = 180.0;
    let t1 = y1 + TITLE_DY;
    let sub1 = t1 + 22.0;
    let row1 = sub1 + 34.0;
    sk.card_auto(0.0, y1, DW, row1);
    sk.text(
        PAD_X,
        t1,
        Align2::LEFT_CENTER,
        "主题",
        theme::semibold(13.0),
        p.text,
    );
    sk.text(
        PAD_X,
        sub1,
        Align2::LEFT_CENTER,
        "跟随系统时，深浅由 Windows 的「应用模式」决定。",
        theme::ui(11.5),
        p.text3,
    );
    sk.text(
        DW - PAD_X,
        sub1,
        Align2::RIGHT_CENTER,
        "两套配色均支持深浅模式",
        theme::ui(11.5),
        p.text3,
    );

    // 分段（手写而不是 sk.seg：跟随系统时要把两格画成不可点）
    let follow_dark = app.ui.prefs.follow_dark;
    let seg_r = sk.rect(PAD_X, row1 - 14.0, 132.0, 28.0);
    sk.fill(seg_r, theme::RADIUS as f32, p.card_alt);
    for (i, lb) in ["浅色", "深色"].iter().enumerate() {
        let on = (i == 0) == !app.ui.dark;
        let cr = Rect::from_min_size(
            Pos2::new(
                seg_r.left() + 2.0 + i as f32 * sk.w(64.0),
                seg_r.top() + 2.0,
            ),
            Vec2::new(sk.w(64.0), 24.0),
        );
        let resp = sk
            .ui
            .interact(cr, egui::Id::new(("appearance-thm", i)), Sense::click());
        if on {
            sk.fill(cr, theme::RADIUS as f32, p.sel);
        } else if resp.hovered() && !follow_dark {
            sk.fill(cr, theme::RADIUS as f32, p.hover_strong);
        }
        sk.painter().text(
            cr.center(),
            Align2::CENTER_CENTER,
            *lb,
            theme::ui(11.5),
            if on {
                if follow_dark {
                    p.text3
                } else {
                    p.text
                }
            } else {
                p.text3
            },
        );
        if resp.clicked() && !on && !follow_dark {
            let next = i == 1;
            app.fade_to(next, sk.ui.ctx());
            app.ui.prefs.dark = next;
        }
        if resp.hovered() && !follow_dark {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    // 右端：跟随系统开关
    let lb = "跟随系统";
    let f = theme::ui(12.0);
    let lw = sk.measure(lb, &f);
    let sw_x = DW - PAD_X - lw - 10.0 - 34.0;
    if sk.switch(sw_x, row1, follow_dark).clicked() {
        app.ui.prefs.follow_dark = !follow_dark;
        // 打开时立刻对齐系统；关掉回到上次手动选的那一档
        if app.ui.prefs.follow_dark {
            if let Some(d) = app.ui.sys_dark {
                app.fade_to(d, sk.ui.ctx());
            }
        } else {
            app.fade_to(app.ui.prefs.dark, sk.ui.ctx());
        }
    }
    sk.text(
        sw_x + 42.0,
        row1,
        Align2::LEFT_CENTER,
        lb,
        f.clone(),
        p.text2,
    );

    row1 + TAIL_DY
}
