//! 密码库页

use super::*;

pub(super) fn vault(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("密码库", "解压成功后自动收集；也可以手动保存一次性密码。");

    let bw = sk.btn_w("添加密码", true, Btn::Primary);
    let br = sk.rect(DW - bw, 0.0, bw, 38.0);
    if sk.button(br, "添加密码", Some(Ic::Plus), Btn::Primary).clicked() {
        app.pw.pw_edit = Some(super::PwEdit {
            idx: None,
            pw: String::new(),
            note: String::new(),
            reveal: true,
            error: None,
        });
        app.ui.dlg_t0 = Instant::now();
    }

    let n = app.pw.vault.entries.len();
    let tail = format!("{} 条 · 最多 40 条", n);
    sk.sec(62.0, "常用密码", Some((&tail, p.text3)));
    let ch = list_h(n);
    sk.card(0.0, 86.0, DW, ch);

    let mut act: Option<(usize, u8)> = None;
    if n == 0 {
        // 空态就是一行，和「只有一条密码」时等高：图标 + 提示，整条可点
        let r = sk.rect(0.0, 86.0, DW, ch);
        let cy = 86.0 + ch / 2.0;
        let label = "还没有保存的密码";
        let lf = theme::ui(12.5);
        let lw = sk.measure(label, &lf);
        let tip = "· 解压一次并勾选「记住密码」就会出现在这里";
        let tf = theme::ui(11.5);
        let tw = sk.measure(tip, &tf);
        let total = 26.0 + 8.0 + lw + 8.0 + tw;
        let x0 = (DW - total) / 2.0;
        sk.icon(x0 + 11.0, cy, 18.0, Ic::Key, p.text3, 1.7, p.card);
        sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text2);
        sk.text(x0 + 30.0 + lw + 8.0, cy, Align2::LEFT_CENTER, tip, tf, p.text3);
        let hit = sk.ui.interact(r, egui::Id::new("vault-empty"), Sense::click());
        if hit.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hit.clicked() {
            app.pw.pw_edit = Some(super::PwEdit {
                idx: None,
                pw: String::new(),
                note: String::new(),
                reveal: true,
                error: None,
            });
            app.ui.dlg_t0 = Instant::now();
        }
    } else {
        let list = sk.rect(0.0, 86.0 + LIST_PAD, DW, ch - LIST_PAD * 2.0);
        for (i, r) in sk.scroll_rows(list, n, ROW_H, "v-rows") {
            let e = &app.pw.vault.entries[i];
            // scroll_rows 返回屏幕坐标；sk.text/sk.rect 还会加一次页原点 o.y，
            // 不换回设计坐标的话文字和图标会落到卡片外面。
            let ry = r.top() - sk.o.y;
            let resp = sk.ui.interact(r, egui::Id::new(("vrow", i)), Sense::click());
            let ir = Rect::from_center_size(
                Pos2::new(sk.x(18.0 + 14.0), sk.y(ry + ROW_H / 2.0)),
                Vec2::splat(28.0),
            );
            sk.fill(ir, 8.0, p.card_alt);
            widgets::icon(&sk.painter(), ir.center(), 15.0, Ic::Key, p.text3, 1.7, p.card_alt);

            let reveal = app.pw.vault_reveal.as_deref() == Some(e.password.as_str());
            let shown = if reveal {
                e.password.clone()
            } else {
                "•".repeat(e.password.chars().count().min(14))
            };
            sk.text(48.0, ry + ROW_H / 2.0, Align2::LEFT_CENTER, shown, theme::mono(12.5), if reveal { p.accent } else { p.text2 });

            let note = if e.note.trim().is_empty() {
                "未备注".to_string()
            } else {
                e.note.clone()
            };
            sk.text_clip(250.0, ry + ROW_H / 2.0, 380.0, &note, theme::ui(11.5), p.text3);
            let used = if e.uses == 0 {
                "从未".to_string()
            } else {
                format!("{} 次", e.uses)
            };
            sk.text(700.0, ry + ROW_H / 2.0, Align2::RIGHT_CENTER, used, theme::ui(11.5), p.text3);

            // 四个动作：填入 / 显示 / 编辑 / 删除
            let mut rx = 976.0;
            for (k, label) in [(3u8, "删除"), (2, "编辑"), (1, "显示"), (0, "填入")] {
                let (w, txt) = if k == 3 { (26.0, "") } else { (44.0, label) };
                let tr = sk.rect(rx - w, ry + 10.0, w, 24.0);
                let ar = sk.ui.interact(tr, egui::Id::new(("vact", i, k)), Sense::click());
                let ah = widgets::anim_bool(sk.ui.ctx(), ar.id.with("h"), ar.hovered(), 0.1);
                if ah > 0.001 {
                    sk.fill(tr, 6.0, theme::alpha(p.text2, (22.0 * ah) as u8));
                }
                if k == 3 {
                    widgets::icon(
                        &sk.painter(),
                        tr.center(),
                        12.0,
                        Ic::Trash,
                        theme::mix(p.text3, p.err, ah),
                        1.6,
                        p.card,
                    );
                } else {
                    sk.painter().text(
                        tr.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        theme::ui(11.5),
                        theme::mix(p.text2, p.text, ah),
                    );
                }
                if ar.clicked() {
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
    let mut y = 86.0 + ch + 24.0;
    sk.sec(y, "这些密码保存在哪里", Some(("清空密码库", p.err)));
    let wipe = {
        let f = theme::ui(11.5);
        let w = sk.measure("清空密码库", &f);
        let r = sk.rect(DW - w - 4.0, y - 10.0, w + 8.0, 20.0);
        let resp = sk.ui.interact(r, egui::Id::new("vault-wipe"), Sense::click());
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    };

    y += 12.0;
    let info_last = y + BODY_DY + 2.0 * 30.0;
    sk.card_auto(0.0, y, DW, info_last);
    let loc = {
        let mut s = crate::vault::Vault::path().display().to_string();
        if let Ok(ad) = std::env::var("APPDATA") {
            s = s.replace(&ad, "%APPDATA%");
        }
        s
    };
    let row0 = y + BODY_DY;
    for (i, (k, v)) in [
        ("保存位置", loc.as_str()),
        ("保护方式", "字节混淆，不是加密——能挡住随意一瞥，挡不住有意读取。"),
        ("适用场景", "只放解压密码这类一次性信息，不要保存网银与常用账号。"),
    ]
    .iter()
    .enumerate()
    {
        let yy = row0 + i as f32 * 30.0;
        sk.text(18.0, yy, Align2::LEFT_CENTER, *k, theme::ui(11.5), p.text3);
        if i == 0 {
            // 等宽字体的字面中心比 MiSans 低约 1px，手动补回来
            sk.text(106.0, yy - 1.0, Align2::LEFT_CENTER, *v, theme::mono(11.5), p.text2);
        } else {
            sk.text(106.0, yy, Align2::LEFT_CENTER, *v, theme::ui(11.5), p.text2);
        }
    }

    // 明文警告条
    y = info_last + TAIL_DY + 20.0;
    let wr = sk.rect(0.0, y, DW, 44.0);
    sk.fill(wr, 10.0, theme::alpha(p.warn, 20));
    sk.stroke(wr, 10.0, theme::alpha(p.warn, 56), 1.0);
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

    y += 44.0 + 24.0;
    sk.sec(y, "自动收集规则", None);
    y += 12.0;
    let rule0 = y + BODY_DY;
    let rule_last = rule0 + 24.0;
    sk.card_auto(0.0, y, DW, rule_last);
    let col_w = (DW - 36.0) / 3.0;
    for (i, (title, body)) in [
        ("什么时候写入", "解压成功后自动加入，失败的密码不会保存。"),
        ("去重", "同一密码只保留一条，重复使用会刷新最近使用时间。"),
        ("上限", "最多 40 条，超出后淘汰最久未使用的那条。"),
    ]
    .iter()
    .enumerate()
    {
        let x = 18.0 + i as f32 * col_w;
        sk.text(x, rule0, Align2::LEFT_CENTER, *title, theme::ui(12.0), p.text2);
        sk.text(x, rule0 + 24.0, Align2::LEFT_CENTER, *body, theme::ui(11.5), p.text3);
    }

    if wipe {
        app.pw.vault.clear();
        app.pw.vault_reveal = None;
        app.toast("密码库已清空", false);
    }
    if let Some((i, k)) = act {
        if let Some(e) = app.pw.vault.entries.get(i).cloned() {
            match k {
                0 => {
                    app.pw.password = e.password.clone();
                    app.pw.vault.touch(&e.password);
                    app.ui.page = Page::Extract;
                    app.toast("已填入解压页的密码框", false);
                }
                1 => {
                    app.pw.vault_reveal = if app.pw.vault_reveal.as_deref() == Some(e.password.as_str()) {
                        None
                    } else {
                        Some(e.password.clone())
                    };
                }
                2 => {
                    app.pw.pw_edit = Some(super::PwEdit {
                        idx: Some(i),
                        pw: e.password.clone(),
                        note: e.note.clone(),
                        reveal: true,
                        error: None,
                    });
                    app.ui.dlg_t0 = Instant::now();
                }
                _ => {
                    app.pw.vault.remove(&e.password);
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
