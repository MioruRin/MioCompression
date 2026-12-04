//! 外观页：主题的深浅、主题色（种子 → 整套蓝）

use super::*;

/// 预选色。第一格就是内置蓝：选中它等于「恢复默认」。
const PRESETS: [[u8; 3]; 8] = [
    [0x15, 0x6D, 0xF5],
    [0x0E, 0x8F, 0xD8],
    [0x0F, 0x9E, 0x8A],
    [0x14, 0xA0, 0x5A],
    [0xC0, 0x8A, 0x12],
    [0xE0, 0x57, 0x1F],
    [0xDC, 0x3F, 0x4E],
    [0x8B, 0x5C, 0xF6],
];

pub(super) fn appearance(app: &mut App, sk: &mut Sk) -> f32 {
    // 整份复制：下面要调 `edit_field`（&mut Sk），不能带着对 sk 的借用
    let p = *sk.pal;
    sk.head("外观", "主题的深浅与主题色；改一处，整套界面跟着变。");

    // ---- 主题（浅色 / 深色 / 跟随系统） ----
    let y1 = 62.0;
    let t1 = y1 + TITLE_DY;
    let sub1 = t1 + 22.0;
    let row1 = sub1 + 34.0;
    sk.card_auto(0.0, y1, DW, row1);
    sk.text(PAD_X, t1, Align2::LEFT_CENTER, "主题", theme::semibold(13.0), p.text);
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
        "标题栏与内容同色",
        theme::ui(11.5),
        p.text3,
    );

    // 分段（手写而不是 sk.seg：跟随系统时要把两格画成不可点）
    let follow_dark = app.ui.prefs.follow_dark;
    let seg_r = sk.rect(PAD_X, row1 - 14.0, 132.0, 28.0);
    sk.fill(seg_r, 8.0, p.card_alt);
    for (i, lb) in ["浅色", "深色"].iter().enumerate() {
        let on = (i == 0) == !app.ui.dark;
        let cr = Rect::from_min_size(
            Pos2::new(seg_r.left() + 2.0 + i as f32 * sk.w(64.0), seg_r.top() + 2.0),
            Vec2::new(sk.w(64.0), 24.0),
        );
        let resp = sk
            .ui
            .interact(cr, egui::Id::new(("appearance-thm", i)), Sense::click());
        if on {
            sk.fill(cr, 6.0, p.sel);
        } else if resp.hovered() && !follow_dark {
            sk.fill(cr, 6.0, p.hover_strong);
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
    sk.text(sw_x + 42.0, row1, Align2::LEFT_CENTER, lb, f.clone(), p.text2);

    // ---- 主题色 ----
    let y2 = row1 + TAIL_DY + 16.0;
    let t2 = y2 + TITLE_DY;
    let sub2 = t2 + 22.0;
    let hx = sub2 + 40.0;
    let py = hx + 41.0;
    sk.card_auto(0.0, y2, DW, py);
    sk.text(PAD_X, t2, Align2::LEFT_CENTER, "主题色", theme::semibold(13.0), p.text);
    sk.text(
        PAD_X,
        sub2,
        Align2::LEFT_CENTER,
        "只存一个颜色；浅色与深色各自按对比度推导明度，选中底、悬停色一起派生。",
        theme::ui(11.5),
        p.text3,
    );

    let follow_accent = app.ui.prefs.follow_accent;
    let cur = [p.accent.r(), p.accent.g(), p.accent.b()];
    let cur_hex = theme::hex(cur);
    // 输入框的显示值：用户正在编辑就用他的原文，否则显示当前实际生效的颜色
    let mut buf = app
        .ui
        .accent_buf
        .clone()
        .unwrap_or_else(|| cur_hex.clone());

    let field_top = hx - 17.0;
    let fr = sk.rect(PAD_X, field_top, 132.0, 34.0);
    if follow_accent {
        // 跟随系统时只读：显示系统色，但框内不可编辑
        sk.fill(fr, 9.0, p.card_alt);
        sk.stroke(fr, 9.0, p.border, 1.0);
        sk.text(
            PAD_X + 12.0,
            hx,
            Align2::LEFT_CENTER,
            &cur_hex,
            theme::mono(12.0),
            p.text3,
        );
    } else {
        let before = buf.clone();
        sk.edit_field(PAD_X, field_top, 132.0, 34.0, &mut buf, "156DF5", true, &[]);
        let t = buf.trim();
        let bad = !t.is_empty() && theme::parse_hex(t).is_none();
        if bad {
            // 不合法的输入：框标红、不生效（右边给原因）
            sk.stroke(fr, 9.0, p.err, 1.2);
            sk.text(
                PAD_X + 184.0,
                hx,
                Align2::LEFT_CENTER,
                "十六进制颜色，例如 156DF5 或 15F",
                theme::ui(11.0),
                p.err,
            );
        }
        if buf != before {
            app.ui.accent_buf = Some(buf.clone());
            if t.is_empty() {
                // 清空 = 回到内置蓝
                app.ui.prefs.accent.clear();
                app.theme_now(sk.ui.ctx());
            } else if let Some(c) = theme::parse_hex(t) {
                app.ui.prefs.accent = theme::hex(c);
                app.ui.prefs.follow_accent = false;
                app.theme_now(sk.ui.ctx());
            }
        }
    }

    // 色盘按钮：底色就是当前色，图标用压在上面的前景色
    let br = sk.rect(PAD_X + 140.0, field_top, 34.0, 34.0);
    let bresp = sk.ui.interact(br, egui::Id::new("accent-open"), Sense::click());
    sk.fill(br, 9.0, p.accent);
    if bresp.hovered() {
        sk.fill(br, 9.0, p.accent_hover);
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    widgets::icon(&sk.painter(), br.center(), 17.0, Ic::Palette, p.on_accent, 1.7, p.accent);
    if bresp.clicked() {
        let (h, s, v) = theme::to_hsv(cur);
        app.ui.accent_dlg = Some(AccentDlg {
            h,
            s,
            v,
            hex: cur_hex.clone(),
            err: false,
            orig: app.ui.prefs.accent.clone(),
        });
        app.ui.dlg_t0 = Instant::now();
    }

    // 预选色：选中环比的是**种子**，不是解出来的颜色——
    // 归一化会按主题挪一两个色阶，拿 resolve 后的值比永远对不上
    let seed_now: Option<[u8; 3]> = if follow_accent {
        None
    } else if app.ui.prefs.accent.is_empty() {
        Some(PRESETS[0])
    } else {
        theme::parse_hex(&app.ui.prefs.accent)
    };
    for (i, c) in PRESETS.iter().enumerate() {
        let x = PAD_X + 6.0 + i as f32 * 34.0;
        let dot = Pos2::new(sk.x(x), sk.y(py));
        let resp = sk.ui.interact(
            Rect::from_center_size(dot, Vec2::splat(28.0)),
            egui::Id::new(("preset", i)),
            Sense::click(),
        );
        // 显示的是「这个种子在当前主题下解出来的颜色」，与主题色本身同一套算法
        let shown = theme::pal_seed(p.dark, Some(*c)).accent;
        let on = seed_now == Some(*c);
        sk.painter().circle_filled(dot, 11.0, shown);
        if on {
            sk.painter().circle_stroke(dot, 13.5, Stroke::new(1.6, p.text));
        }
        if resp.hovered() {
            sk.painter().circle_stroke(dot, 13.5, Stroke::new(1.6, p.border));
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.ui.prefs.accent = theme::hex(*c);
            app.ui.prefs.follow_accent = false;
            app.ui.accent_buf = None;
            app.retarget(sk.ui.ctx(), 0.2);
        }
    }

    // 右端：跟随系统 + 恢复默认
    let lw2 = sk.measure("跟随系统", &f);
    let sw2 = DW - PAD_X - lw2 - 10.0 - 34.0;
    if sk.switch(sw2, hx, follow_accent).clicked() {
        app.ui.prefs.follow_accent = !follow_accent;
        app.ui.accent_buf = None;
        app.retarget(sk.ui.ctx(), 0.2);
    }
    sk.text(sw2 + 42.0, hx, Align2::LEFT_CENTER, "跟随系统", f, p.text2);

    let rb = sk.rect(DW - PAD_X - 76.0, py - 14.0, 76.0, 28.0);
    if sk.button(rb, "恢复默认", None, Btn::Ghost).clicked() {
        app.ui.prefs.accent.clear();
        app.ui.prefs.follow_accent = false;
        app.ui.accent_buf = None;
        app.retarget(sk.ui.ctx(), 0.2);
    }

    py + TAIL_DY
}
