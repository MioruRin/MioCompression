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
        let r = sk.rect(x, 68., 492., 80.);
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
            if selected { 1. } else { 0.5 },
        );
        sk.text(
            x + 20.,
            91.,
            Align2::LEFT_CENTER,
            *name,
            theme::semibold(18.),
            sw.text,
        );
        sk.text(
            x + 20.,
            122.,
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
            sk.fill(
                sk.rect(x + 245. + j as f32 * 40., 92., 39., 32.),
                theme::RADIUS as f32,
                *c,
            );
        }
        if selected {
            sk.icon(
                egui::pos2(x + 455., 108.),
                20.,
                Ic::Check,
                sw.accent,
                1.6,
                sw.surface,
            );
        }
        if hit.clicked() && !selected {
            app.ui.prefs.pink = pink;
            app.retarget(sk.ui.ctx(), 0.24);
        }
    }
    let top = 164.;
    let cy = top + 36.;
    sk.card_auto(0., top, DW, cy + 10.);
    sk.text(
        PAD_X,
        cy,
        Align2::LEFT_CENTER,
        "明暗模式",
        theme::semibold(13.),
        p.text,
    );
    let mode = if app.ui.prefs.follow_dark {
        2
    } else {
        usize::from(app.ui.dark)
    };
    let width = (sk.w(DW - PAD_X * 2.) - 88.).clamp(228., 306.);
    let group = Rect::from_min_size(
        Pos2::new(sk.x(DW - PAD_X) - width, sk.y(cy) - 17.),
        Vec2::new(width, 34.),
    );
    sk.fill(group, 0., p.card_alt);
    let unit = (width - 28.) / 3.;
    for (i, (icon, label)) in [
        (Ic::Sun, "浅色"),
        (Ic::Moon, "深色"),
        (Ic::Desktop, "跟随系统"),
    ]
    .into_iter()
    .enumerate()
    {
        let cell = Rect::from_min_size(
            group.min + Vec2::new(i as f32 * unit, 0.),
            Vec2::new(if i == 2 { unit + 28. } else { unit }, 34.),
        );
        let resp = sk
            .ui
            .interact(cell, egui::Id::new(("appearance-thm", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = mode == i;
        let hover = widgets::anim_bool(sk.ui.ctx(), resp.id.with("hot"), resp.hovered(), 0.12);
        widgets::segment_surface(sk.ui, &p, &resp, on, hover);
        let fg = if on { p.accent } else { p.text2 };
        let font = if on {
            theme::semibold(13.)
        } else {
            theme::ui(13.)
        };
        let center = cell.center();
        let x = center.x - (sk.measure(label, &font) + 21.) / 2.;
        widgets::icon(
            sk.ui.painter(),
            Pos2::new(x + 7., center.y),
            14.,
            icon,
            fg,
            1.5,
            p.card_alt,
        );
        sk.painter().text(
            Pos2::new(x + 21., center.y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
        if resp.clicked() && !on {
            app.ui.prefs.follow_dark = i == 2;
            if i == 2 {
                if let Some(dark) = app.ui.sys_dark {
                    app.fade_to(dark, sk.ui.ctx());
                }
            } else {
                app.ui.prefs.dark = i == 1;
                app.fade_to(i == 1, sk.ui.ctx());
            }
        }
    }
    if app.ui.prefs.follow_dark && group.left() - sk.x(PAD_X) > 202. {
        sk.painter().text(
            Pos2::new(sk.x(PAD_X) + 76., group.center().y),
            Align2::LEFT_CENTER,
            if app.ui.dark {
                "当前为深色"
            } else {
                "当前为浅色"
            },
            theme::ui(12.),
            p.text3,
        );
    }
    cy + 10. + TAIL_DY
}
