//! 列表卡的统一度量与通用件：行高、卡高、滚动、输入行 / 归档内容行、内容不足一屏时的富余高度

use super::*;

/// 行高：三张列表卡一致。两行文字 24 + 上下各 10。
pub(super) const ROW_H: f32 = 44.0;

/// 列表卡上下内边距
pub(super) const LIST_PAD: f32 = 8.0;

/// 显示上限，超过后卡内滚动
pub(super) const LIST_MAX: usize = 6;

/// 无表头列表卡的高度。空态与 1 行同高——空态就是一行「带图标的提示行」。
pub(super) fn list_h(n: usize) -> f32 {
    LIST_PAD * 2.0 + ROW_H * n.clamp(1, LIST_MAX) as f32
}

/// 带表头（40：项数 + 操作）的列表卡高度。
pub(super) fn queue_h(n: usize) -> f32 {
    40.0 + ROW_H * n.clamp(1, LIST_MAX) as f32 + LIST_PAD
}

/// 队列里的一行：22 方块图标 + 两行文字 + 大小 + 常显「操作」+ 悬停删除。
/// `reserve` 是右侧「操作」按钮占掉的宽度；返回 (整行 response, 删除是否点了)。
///
/// 整行只登记这一个命中区。再叠一个同尺寸的命中区会把它的 hover/click
/// 抢走（egui 同一层里后登记的在上），行就点不亮了。
pub(super) fn prow(
    sk: &mut Sk,
    p: &Pal,
    r: Rect,
    name: &str,
    sub: &str,
    size: u64,
    is_dir: bool,
    i: usize,
    sel: bool,
    reserve: f32,
) -> (egui::Response, bool) {
    let resp = sk
        .ui
        .interact(r, egui::Id::new(("prow", i)), Sense::click());
    // 删除钮必须有自己的命中区。挂在整行的 resp 上，点行任意位置都会删，
    // 而且 hover 动画没到阈值时点了还不生效——之前「点了没反应」就是这个。
    let xr = Rect::from_center_size(
        Pos2::new(r.right() - 22.0, r.center().y),
        Vec2::splat(26.0),
    );
    let xresp = sk
        .ui
        .interact(xr, egui::Id::new(("prow-x", i)), Sense::click());
    let hv = widgets::anim_bool(
        sk.ui.ctx(),
        resp.id.with("h"),
        // 指针在整行范围内就算 hover。用 resp.hovered() 时，移到行尾「操作」上会掉，
        // 行底色跟着闪一下
        sk.ui.rect_contains_pointer(r),
        0.1,
    );
    let painter = sk.painter();
    // 选中与悬停互斥：选中行上再叠一层悬停色，切换选择时会看到底色先深后浅，像闪一下
    if !sel && hv > 0.001 {
        painter.rect_filled(
            r.shrink2(Vec2::new(6.0, 2.0)),
            CornerRadius::same(8),
            theme::alpha(p.accent, (22.0 * hv) as u8),
        );
    }
    if sel {
        painter.rect_filled(
            r.shrink2(Vec2::new(6.0, 2.0)),
            CornerRadius::same(8),
            p.accent_dim,
        );
    }
    let ic_r = Rect::from_center_size(Pos2::new(r.left() + 27.0, r.center().y), Vec2::splat(22.0));
    painter.rect_filled(ic_r, CornerRadius::same(6), p.card_alt);
    widgets::icon(
        &painter,
        ic_r.center(),
        13.0,
        if is_dir { Ic::Folder } else { Ic::File },
        if is_dir { p.accent } else { p.text3 },
        1.7,
        p.card_alt,
    );
    let tx = r.left() + 48.0;
    let sz = widgets::human_bytes(size);
    let szf = theme::ui(11.0);
    let szw = sk.measure(&sz, &szf);
    let maxw = (r.right() - 44.0 - reserve - tx) / sk.k - szw - 8.0;
    painter.text(
        Pos2::new(tx, r.center().y - 6.5),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, name, &theme::ui(11.5), maxw * sk.k),
        theme::ui(11.5),
        p.text,
    );
    painter.text(
        Pos2::new(tx, r.center().y + 6.5),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, sub, &theme::ui(10.0), maxw * sk.k),
        theme::ui(10.0),
        p.text3,
    );
    painter.text(
        Pos2::new(r.right() - 46.0 - reserve, r.center().y),
        Align2::RIGHT_CENTER,
        sz,
        szf,
        p.text3,
    );
    if hv > 0.001 {
        let hot = xresp.hovered();
        widgets::icon(
            &painter,
            xr.center(),
            11.0,
            Ic::Close,
            if hot { p.err } else { theme::mix(p.text3, p.err, hv * 0.85) },
            1.4,
            p.card,
        );
    }
    (resp, xresp.clicked())
}

pub(super) fn frow(sk: &mut Sk, p: &Pal, r: Rect, name: &str, extra: &str, size: u64, is_dir: bool) {
    let resp = sk.ui.interact(r, egui::Id::new(("frow", name)), Sense::hover());
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), sk.ui.rect_contains_pointer(r), 0.1);
    let painter = sk.painter();
    if hv > 0.001 {
        painter.rect_filled(
            r.shrink2(Vec2::new(6.0, 2.0)),
            CornerRadius::same(8),
            theme::alpha(p.text, (if p.dark { 10.0 } else { 14.0 } * hv) as u8),
        );
    }
    let ic_r = Rect::from_center_size(Pos2::new(r.left() + 32.0, r.center().y), Vec2::splat(28.0));
    painter.rect_filled(ic_r, CornerRadius::same(8), p.card_alt);
    widgets::icon(
        &painter,
        ic_r.center(),
        15.0,
        if is_dir { Ic::Folder } else { Ic::File },
        if is_dir { p.accent } else { p.text3 },
        1.7,
        p.card_alt,
    );
    let sz = if size == 0 {
        String::new()
    } else {
        widgets::human_bytes(size)
    };
    let meta = extra.to_string();
    let max = r.width() - 48.0 - 330.0;
    painter.text(
        Pos2::new(r.left() + 54.0, r.center().y),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, name, &theme::ui(12.5), max),
        theme::ui(12.5),
        p.text,
    );
    painter.text(
        Pos2::new(r.right() - 120.0, r.center().y),
        Align2::RIGHT_CENTER,
        sz,
        theme::mono(11.5),
        p.text3,
    );
    if !meta.is_empty() {
        painter.text(
            Pos2::new(r.right() - 12.0, r.center().y),
            Align2::RIGHT_CENTER,
            widgets::ellipsize(sk.ui, &meta, &theme::ui(11.5), 190.0),
            theme::ui(11.5),
            p.text3,
        );
    }
}

/// 归档内容空态：和「只有一个文件」时同样高的一行，带图标、整条可点。
pub(super) fn empty_archive(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    let h = list_h(0);
    let r = sk.rect(0.0, y, DW, h);
    let cy = y + h / 2.0;
    let label = "还没有选择归档";
    let lf = theme::ui(12.5);
    let lw = sk.measure(label, &lf);
    let tip = "· 超过 5000 项时按需加载";
    let tf = theme::ui(11.5);
    let tw = sk.measure(tip, &tf);
    let btn_w = 76.0;
    let total = 26.0 + 8.0 + lw + 8.0 + tw + 16.0 + btn_w;
    let x0 = (DW - total) / 2.0;
    sk.icon(x0 + 11.0, cy, 18.0, Ic::Archive, p.text3, 1.7, p.card);
    sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text2);
    sk.text(x0 + 30.0 + lw + 8.0, cy, Align2::LEFT_CENTER, tip, tf, p.text3);
    let br = sk.rect(
        x0 + 26.0 + 8.0 + lw + 8.0 + tw + 16.0,
        cy - 13.0,
        btn_w,
        26.0,
    );
    if sk.button(br, "选择归档", None, Btn::Ghost).clicked() {
        app.pick(PendingPick::AddInputs);
    }
    let hit = sk.ui.interact(r, egui::Id::new("empty-archive"), Sense::click());
    if hit.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if hit.clicked() {
        app.pick(PendingPick::AddInputs);
    }
}

/// 归档内容正在读取：骨架条 + 一行说明，别留一块纯空白让人以为坏了。
pub(super) fn loading_archive(sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    let h = list_h(0);
    sk.text(
        DW / 2.0,
        y + h / 2.0,
        Align2::CENTER_CENTER,
        "正在读取目录…",
        theme::ui(11.5),
        p.text3,
    );
}

pub(super) fn preview_list(app: &mut App, sk: &mut Sk, y: f32, h: f32) {
    let p = sk.pal.clone();
    let mut rows: Vec<(String, String, u64, bool)> = Vec::new();
    let mut note: Option<String> = None;
    match &app.files.preview {
        Some((_, preview::Preview::List { items, .. })) => {
            for it in items.iter().take(400) {
                rows.push((it.name.clone(), String::new(), it.size, it.is_dir));
            }
        }
        Some((_, preview::Preview::Info { lines, note: n })) => {
            for (k, v) in lines {
                rows.push((k.clone(), v.clone(), 0, false));
            }
            note = Some(n.clone());
        }
        Some((_, preview::Preview::Locked { wrong })) => {
            note = Some(if *wrong {
                "密码不对，无法读取目录".into()
            } else {
                "目录已加密，打开预览窗口输入密码后可查看".into()
            });
        }
        Some((_, preview::Preview::Failed(e))) => {
            note = Some(e.clone());
        }
        None => {}
    }

    if let Some(n) = note {
        sk.text(18.0, y + 24.0, Align2::LEFT_CENTER, n, theme::ui(12.0), p.text3);
    }

    let list = sk.rect(0.0, y + LIST_PAD, DW, h - LIST_PAD * 2.0);
    let rects = sk.scroll_rows(list, rows.len(), ROW_H, "pv-rows");
    for (i, r) in rects.iter() {
        let (name, extra, size, is_dir) = &rows[*i];
        let mut s2 = sk.sub(list);
        frow(&mut s2, &p, *r, name, extra, *size, *is_dir);
    }
}
