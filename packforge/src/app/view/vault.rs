//! 密码库页

use super::*;

pub(super) fn vault(app: &mut App, sk: &mut Sk) -> f32 {
    let p = *sk.pal;
    if let Some(error) = app.pw.vault.error.take() {
        app.toast(error, true);
    }
    sk.head(
        "密码库",
        "仅在勾选记住密码后保存。密码库仅做混淆，共用电脑请勿保存敏感密码。",
    );

    let bw = sk.measure("添加密码", &theme::semibold(14.)) + 23.;
    let br = sk.rect(DW - bw, -4., bw, 34.);
    let hit = sk
        .ui
        .interact(br, egui::Id::new("vault-add"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    widgets::add_action(sk.ui, &p, &hit, "添加密码");
    if hit.clicked() {
        app.pw.pw_edit = Some(super::PwEdit {
            original: None,
            pw: String::new(),
            note: String::new(),
            reveal: true,
            error: None,
        });
        app.ui.dlg_t0 = Instant::now();
    }

    // 段标题中心线到卡片顶统一 24（与下方两段同一节奏）：段线落在 74，卡片从 98 起。
    const TOP: f32 = 98.0;
    let n = app.pw.vault.entries.len();
    let tail = format!("{} 条 · 最多 40 条", n);
    sk.sec(74.0, "常用密码", Some((&tail, p.text3)));
    let ch = list_h(n);
    sk.card(0.0, TOP, DW, ch);

    let mut act: Option<(usize, u8)> = None;
    if n == 0 {
        // 空态就是一行，和「只有一条密码」时等高：图标 + 提示，整条可点
        let r = sk.rect(0.0, TOP, DW, ch);
        let cy = TOP + ch / 2.0;
        let label = "还没有保存的密码";
        let lf = theme::ui(12.5);
        let lw = sk.measure(label, &lf);
        let tip = "· 解压一次并勾选「记住密码」就会出现在这里";
        let tf = theme::ui(11.5);
        let tw = sk.measure(tip, &tf);
        let total = 26.0 + 8.0 + lw + 8.0 + tw;
        let x0 = (DW - total) / 2.0;
        sk.icon(
            egui::pos2(x0 + 11.0, cy),
            18.0,
            Ic::Key,
            p.text3,
            1.7,
            p.card,
        );
        sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text2);
        sk.text(
            x0 + 30.0 + lw + 8.0,
            cy,
            Align2::LEFT_CENTER,
            tip,
            tf,
            p.text3,
        );
        let hit = sk
            .ui
            .interact(r, egui::Id::new("vault-empty"), Sense::click());
        if hit.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hit.clicked() {
            app.pw.pw_edit = Some(super::PwEdit {
                original: None,
                pw: String::new(),
                note: String::new(),
                reveal: true,
                error: None,
            });
            app.ui.dlg_t0 = Instant::now();
        }
    } else {
        let list = sk.rect(0.0, TOP + LIST_PAD, DW, ch - LIST_PAD * 2.0);
        for (i, r) in sk.scroll_rows(list, n, ROW_H, "v-rows") {
            let e = &app.pw.vault.entries[i];
            // scroll_rows 返回屏幕坐标；sk.text/sk.rect 还会加一次页原点 o.y，
            // 不换回设计坐标的话文字和图标会落到卡片外面。
            let ry = r.top() - sk.o.y;
            let resp = sk
                .ui
                .interact(r, egui::Id::new(("vrow", i)), Sense::click());
            let ir = Rect::from_center_size(
                Pos2::new(sk.x(18.0 + 14.0), sk.y(ry + ROW_H / 2.0)),
                Vec2::splat(28.0),
            );
            sk.fill(ir, theme::RADIUS as f32, p.card_alt);
            widgets::icon(
                &sk.painter(),
                ir.center(),
                15.0,
                Ic::Key,
                p.text3,
                1.7,
                p.card_alt,
            );

            let reveal = app.pw.vault_reveal.as_deref() == Some(e.password.as_str());
            let shown = if reveal {
                e.password.clone()
            } else {
                "•".repeat(e.password.chars().count().min(14))
            };
            sk.text_clip(
                64.0,
                ry + ROW_H / 2.0,
                174.0,
                &shown,
                theme::mono(12.5),
                if reveal { p.accent } else { p.text2 },
            );

            let note = if e.note.trim().is_empty() {
                "未备注".to_string()
            } else {
                e.note.clone()
            };
            sk.text_clip(
                250.0,
                ry + ROW_H / 2.0,
                350.0,
                &note,
                theme::ui(11.5),
                p.text3,
            );
            let used = if e.uses == 0 {
                "从未".to_string()
            } else {
                format!("{} 次", e.uses)
            };
            sk.text(
                700.0,
                ry + ROW_H / 2.0,
                Align2::RIGHT_CENTER,
                used,
                theme::ui(11.5),
                p.text3,
            );

            // 四个动作：填入 / 显示 / 编辑 / 删除。
            // 统一走设计规范里的行内动作，别再内联一套 hover 逻辑
            let mut rx = 976.0;
            for (k, label) in [(3u8, "删除"), (2, "编辑"), (1, "显示"), (0, "填入")] {
                let (w, txt) = if k == 3 { (26.0, "") } else { (44.0, label) };
                let tr = sk.rect(rx - w, ry + 10.0, w, 24.0);
                let resp = if k == 3 {
                    sk.icon_action(tr, egui::Id::new(("vact", i, k)), Ic::Trash, p.err)
                } else {
                    sk.text_action(tr, egui::Id::new(("vact", i, k)), txt, true)
                };
                if resp.clicked() {
                    act = Some((i, k));
                }
                rx -= w + 2.0;
            }
            if resp.clicked() && act.is_none() {
                act = Some((i, 1));
            }
            // 两条密码之间的分割线：与文件清单同一种发丝线，左右各缩 18
            if i + 1 < n {
                sk.sub(list).hair(18.0, ry + ROW_H, DW - 36.0);
            }
        }
    }

    // 保存位置说明
    let mut y = TOP + ch + 24.0;
    sk.sec(y, "这些密码保存在哪里", Some(("清空密码库", p.err)));
    let wipe = {
        let f = theme::ui(11.5);
        let w = sk.measure("清空密码库", &f);
        let r = sk.rect(DW - w - 4.0, y - 10.0, w + 8.0, 20.0);
        let resp = sk
            .ui
            .interact(r, egui::Id::new("vault-wipe"), Sense::click());
        widgets::underline(
            &sk.painter(),
            r.shrink2(egui::vec2(4., 3.)),
            p.err,
            widgets::action_motion(&resp),
        );
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    };

    y += theme::GAP_6;
    let info_last = y + TAIL_DY + 2.0 * 30.0;
    sk.card_auto(0.0, y, DW, info_last);
    let loc = {
        let mut s = crate::vault::Vault::path().display().to_string();
        if let Ok(ad) = std::env::var("APPDATA") {
            s = s.replace(&ad, "%APPDATA%");
        }
        s
    };
    let row0 = y + TAIL_DY;
    for (i, (k, v)) in [
        ("保存位置", loc.as_str()),
        (
            "保护方式",
            "字节混淆，不是加密——能挡住随意一瞥，挡不住有意读取。",
        ),
        (
            "适用场景",
            "只放解压密码这类一次性信息，不要保存网银与常用账号。",
        ),
    ]
    .iter()
    .enumerate()
    {
        let yy = row0 + i as f32 * 30.0;
        sk.text(18.0, yy, Align2::LEFT_CENTER, *k, theme::ui(11.5), p.text3);
        if i == 0 {
            // 等宽字体的字面中心比 MiSans 低约 1px，手动补回来
            sk.text_clip(118.0, yy - 1.0, 860., v, theme::mono(11.5), p.text2);
        } else {
            sk.text(118.0, yy, Align2::LEFT_CENTER, *v, theme::ui(11.5), p.text2);
        }
    }

    // 明文警告条
    y = info_last + TAIL_DY + 20.0;
    let wr = sk.rect(0.0, y, DW, 44.0);
    sk.fill(wr, theme::RADIUS as f32, theme::alpha(p.warn, 20));
    sk.stroke(wr, theme::RADIUS as f32, theme::alpha(p.warn, 56), 1.0);
    widgets::icon(
        &sk.painter(),
        Pos2::new(sk.x(24.0), sk.y(y + 22.0)),
        15.0,
        Ic::Warn,
        p.warn,
        1.8,
        p.card,
    );
    sk.text(
        40.0,
        y + 22.0,
        Align2::LEFT_CENTER,
        "密码以明文语义保存，只是做了混淆。共用电脑请勿使用此功能。",
        theme::ui(12.0),
        theme::mix(p.warn, p.text, 0.25),
    );

    y += 44.0 + theme::GAP_6;
    sk.sec(y, "自动收集规则", None);
    y += theme::GAP_6;
    let rule0 = y + TAIL_DY;
    let rule_last = rule0 + 60.0;
    sk.card_auto(0.0, y, DW, rule_last);

    for (i, (title, body)) in [
        ("保存条件", "勾选记住密码且解压成功后保存。"),
        ("去重", "同一密码只保留一条，重复使用会刷新最近使用时间。"),
        ("上限", "最多 40 条，超出后淘汰最久未使用的那条。"),
    ]
    .iter()
    .enumerate()
    {
        let line = rule0 + i as f32 * 30.0;
        sk.text(
            18.,
            line,
            Align2::LEFT_CENTER,
            *title,
            theme::ui(12.0),
            p.text2,
        );
        sk.text(
            172.,
            line,
            Align2::LEFT_CENTER,
            *body,
            theme::ui(11.5),
            p.text3,
        );
    }

    if wipe {
        match app.pw.vault.clear() {
            Ok(()) => {
                app.pw.vault_reveal = None;
                app.toast("密码库已清空", false);
            }
            Err(e) => app.toast(e, true),
        }
    }
    if let Some((i, k)) = act {
        if let Some(e) = app.pw.vault.entries.get(i).cloned() {
            match k {
                0 => {
                    if let Err(err) = app.pw.vault.touch(&e.password) {
                        app.toast(err, true);
                        return rule_last + TAIL_DY;
                    }
                    app.pw.password = e.password.clone();
                    app.ui.page = Page::Extract;
                    app.toast("已填入解压页的密码框", false);
                }
                1 => {
                    app.pw.vault_reveal =
                        if app.pw.vault_reveal.as_deref() == Some(e.password.as_str()) {
                            None
                        } else {
                            Some(e.password.clone())
                        };
                }
                2 => {
                    app.pw.pw_edit = Some(super::PwEdit {
                        original: Some(e.clone()),
                        pw: e.password.clone(),
                        note: e.note.clone(),
                        reveal: true,
                        error: None,
                    });
                    app.ui.dlg_t0 = Instant::now();
                }
                _ => {
                    if let Err(err) = app.pw.vault.remove(&e.password) {
                        app.toast(err, true);
                        return rule_last + TAIL_DY;
                    }
                    if app.pw.vault_reveal.as_deref() == Some(e.password.as_str()) {
                        app.pw.vault_reveal = None;
                    }
                    app.toast("已删除 1 条密码", false);
                }
            }
        }
    }
    rule_last + TAIL_DY
}
