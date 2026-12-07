//! 解压页

use super::*;

pub(super) fn extract(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("解压", "自动识别格式，安全展开到目标目录。");

    let pw = sk.btn_w("开始解压", true, Btn::Primary);
    let pr = sk.rect(DW - pw, 0.0, pw, 38.0);
    let en = !app.files.ext_inputs.is_empty() && app.start_blocker().is_none() && !app.busy();
    let resp = sk.button(pr, "开始解压", Some(Ic::Play), Btn::Primary);
    if resp.clicked() && en {
        app.start(sk.ui.ctx());
    }
    if let Some(why) = app.start_blocker() {
        resp.on_hover_text(why);
    }
    let gw = sk.btn_w("解压到…", false, Btn::Ghost);
    let gr = sk.rect(DW - pw - 12.0 - gw, 0.0, gw, 38.0);
    if sk.button(gr, "解压到…", None, Btn::Ghost).clicked() {
        app.pick(PendingPick::BrowseOut);
    }

    // ---- 队列卡：高度按行数算（空态一行，最多 6 行后卡内滚动） ----
    let n = app.files.ext_inputs.len();
    let qb = if n == 0 {
        dropcard(app, sk, 66.0, true);
        list_h(0)
    } else {
        queue_card(app, sk, 66.0, true);
        queue_h(n)
    };
    let mut y = 66.0 + qb + 24.0;

    // 归档内容
    app.ensure_preview(sk.ui.ctx());
    let (files, bytes, more) = match &app.files.preview {
        Some((_, preview::Preview::List { files, bytes, more, .. })) => (*files, *bytes, *more),
        _ => (0, 0, false),
    };
    let tail = if files == 0 {
        "—".to_string()
    } else if more {
        format!(
            "共 {} 项 · 解压后 {} · 明细仅列前 {} 项",
            files,
            widgets::human_bytes(bytes),
            preview::CAP
        )
    } else {
        format!("共 {} 项 · 解压后 {}", files, widgets::human_bytes(bytes))
    };
    sk.sec(y, "归档内容", None);
    // 右侧常显「在窗口中打开」：归档内容不该只能在这里看，条目操作都在操作窗口里
    if let Some(path) = app.files.preview.as_ref().map(|(p, _)| p.clone()) {
        // 页面坐标是相对的，必须走 sk.rect 加上页面原点；直接用绝对 Rect 会画到别处
        let br = sk.rect(DW - 124.0, y - 13.0, 116.0, 26.0);
        if sk.button(br, "在窗口中打开", Some(Ic::Archive), Btn::Ghost).clicked() {
            super::super::previewwin::open(app, path);
        }
        sk.text(
            DW - 136.0,
            y,
            Align2::RIGHT_CENTER,
            &tail,
            theme::ui(11.5),
            p.text3,
        );
    } else {
        sk.text(DW, y, Align2::RIGHT_CENTER, &tail, theme::ui(11.5), p.text3);
    }
    y += 12.0;

    let ah = list_h(files);
    sk.card(0.0, y, DW, ah);
    if app.files.ext_inputs.is_empty() {
        empty_archive(app, sk, y);
    } else if app.files.preview_rx.is_some()
        && matches!(&app.files.preview, Some((_, preview::Preview::List { items, .. })) if items.is_empty())
    {
        loading_archive(sk, y);
    } else {
        preview_list(app, sk, y, ah);
    }
    y += ah + 24.0;

    sk.sec(y, "解压设置", None);
    let eh = extract_settings(app, sk, y + 12.0);
    y + 12.0 + eh
}

pub(super) fn extract_settings(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let h = if app.pw.save_pw { 214.0 } else { 194.0 };
    sk.card(0.0, y, DW, h);

    // 左：密码；右：解压到
    sk.text(18.0, y + 24.0, Align2::LEFT_CENTER, "解压密码", theme::ui(11.5), p.text3);
    let acts: &[&str] = if app.pw.show_pw { &["隐藏", "密码库"] } else { &["显示", "密码库"] };
    let reveal = app.pw.show_pw;
    // 真的能敲：底自己画，输入交给 TextEdit（光标、选区、粘贴、输入法都归它）
    if let Some(i) = sk.edit_field(
        18.0,
        y + 37.0,
        484.0,
        34.0,
        &mut app.pw.password,
        "没有密码就留空",
        reveal,
        acts,
    ) {
        match i {
            0 => app.pw.show_pw = !app.pw.show_pw,
            1 => app.pw.picker = true,
            _ => {}
        }
    }

    sk.text(518.0, y + 24.0, Align2::LEFT_CENTER, "解压到", theme::ui(11.5), p.text3);
    // 地址框：能输入、能粘贴。「存到源目录」开着时框里给实际生效的目录，
    // 一改就自动关掉那个开关——不让框显示一个不生效的路径
    let same = app.opt.same_dir;
    let mut buf = if same {
        app.resolve_out().display().to_string()
    } else {
        app.opt.out_dir.clone()
    };
    let before = buf.clone();
    if sk.addr_field(518.0, y + 37.0, 464.0, 34.0, &mut buf, "解压到的目录", same, &["更改"])
        == Some(0)
    {
        app.pick(PendingPick::BrowseOut);
    }
    if buf != before {
        app.opt.out_dir = buf;
        app.opt.same_dir = false;
    }

    sk.hair(18.0, y + 86.0, 964.0);

    let cy = y + 111.0;
    if sk.switch(18.0, cy, app.opt.same_dir).clicked() {
        app.opt.same_dir = !app.opt.same_dir;
    }
    sk.text(58.0, cy, Align2::LEFT_CENTER, "存到源目录", theme::ui(11.5), p.text2);
    if sk.switch(160.0, cy, app.opt.open_after).clicked() {
        app.opt.open_after = !app.opt.open_after;
        app.ui.prefs.open_after = app.opt.open_after;
    }
    sk.text(200.0, cy, Align2::LEFT_CENTER, "完成后打开", theme::ui(11.5), p.text2);
    if sk.switch(300.0, cy, app.pw.save_pw).clicked() {
        app.pw.save_pw = !app.pw.save_pw;
        // 默认拿第一个归档名当备注，省得每次从空白开始
        if app.pw.save_pw && app.pw.save_note.trim().is_empty() {
            app.pw.save_note = app
                .list()
                .first()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
    }
    sk.text(
        340.0,
        cy,
        Align2::LEFT_CENTER,
        "记住密码（存进密码库）",
        theme::ui(11.5),
        p.text2,
    );
    // 预览窗「应用改动」写归档前留一份 .bak：改坏了还能从同目录拿回原文件
    if sk.switch(580.0, cy, app.ui.prefs.apply_backup).clicked() {
        app.ui.prefs.apply_backup = !app.ui.prefs.apply_backup;
    }
    sk.text(
        620.0,
        cy,
        Align2::LEFT_CENTER,
        "改归档前先备份",
        theme::ui(11.5),
        p.text2,
    );

    if app.pw.save_pw {
        sk.text(18.0, y + 147.0, Align2::LEFT_CENTER, "备注", theme::ui(11.5), p.text3);
        sk.edit_field(
            58.0,
            y + 130.0,
            420.0,
            34.0,
            &mut app.pw.save_note,
            "必填，例如：工作备份",
            true,
            &[],
        );
        sk.text(
            490.0,
            y + 147.0,
            Align2::LEFT_CENTER,
            "存入密码库时一并保存",
            theme::ui(11.0),
            p.text3,
        );
        sk.text(
            18.0,
            y + 184.0,
            Align2::LEFT_CENTER,
            "同名文件会逐个询问；密码按备注区分，可在「密码库」页管理。",
            theme::ui(11.5),
            p.text3,
        );
    } else {
        sk.text(
            18.0,
            y + 137.0,
            Align2::LEFT_CENTER,
            "同名文件会逐个询问，可以选覆盖、跳过，或对剩余全部应用。",
            theme::ui(11.5),
            p.text3,
        );
        sk.text(
            18.0,
            y + 156.0,
            Align2::LEFT_CENTER,
            "记住的密码按来源归档去重，可在「密码库」页查看与删除。",
            theme::ui(11.5),
            p.text3,
        );
    }
    h
}
