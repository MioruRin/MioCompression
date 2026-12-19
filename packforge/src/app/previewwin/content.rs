use super::*;

pub(super) fn draw_content(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect, target_width: f32) {
    // 头加密 7z：给一个原地解锁卡，输入密码后立即重试目录读取
    let locked = match &app.pv.data {
        preview::Preview::Locked { wrong } => Some(*wrong),
        _ => None,
    };
    if let Some(wrong) = locked {
        let card = Rect::from_center_size(r.center(), Vec2::new(r.width().min(460.0), 250.0));
        sk.fill(card, theme::RADIUS as f32, p.card);
        sk.stroke(card, theme::RADIUS as f32, p.border, 1.0);
        let cx = card.center().x;
        sk.text(
            cx,
            card.top() + 40.0,
            Align2::CENTER_CENTER,
            "目录已加密",
            theme::ui(15.0),
            p.text,
        );
        sk.text(
            cx,
            card.top() + 66.0,
            Align2::CENTER_CENTER,
            widgets::ellipsize(
                sk.ui,
                if wrong {
                    "密码不对，再试一次"
                } else {
                    "这个 7z 开启了头加密，输入密码后查看目录"
                },
                &theme::ui(12.0),
                card.width() - 44.0,
            ),
            theme::ui(12.0),
            if wrong { p.warn } else { p.text3 },
        );
        let acts: &[&str] = if app.pw.show_pw {
            &["隐藏"]
        } else {
            &["显示"]
        };
        // 输入框跟着卡片收：内容区在窄窗口下只有两百来像素，固定 300 会捅出卡片
        let fw = (card.width() - 48.0).clamp(120.0, 300.0);
        if let Some(0) = sk.edit_field(
            egui::Rect::from_min_size(
                egui::pos2(cx - fw / 2.0, card.top() + 88.0),
                egui::vec2(fw, 34.0),
            ),
            &mut app.pw.password,
            "解压密码",
            app.pw.show_pw,
            acts,
        ) {
            app.pw.show_pw = !app.pw.show_pw;
        }
        let btn = Rect::from_center_size(Pos2::new(cx, card.top() + 152.0), Vec2::new(110.0, 32.0));
        if sk.button(btn, "解锁", None, Btn::Primary).clicked() {
            // 交给正常目录流程：request_dir 会带上刚输入的密码
            app.pv.data = preview::Preview::List {
                items: Vec::new(),
                files: 0,
                bytes: 0,
                more: false,
            };
            enter_dir(app, app.pv.dir.clone());
        }
        return;
    }
    if !matches!(app.pv.data, preview::Preview::List { .. }) {
        let (lines, note) = match &app.pv.data {
            preview::Preview::Info { lines, note } => (lines.clone(), note.clone()),
            preview::Preview::Failed(e) => (Vec::new(), e.clone()),
            _ => (Vec::new(), String::new()),
        };
        let h = if lines.is_empty() {
            (wrap_lines(sk.ui, &note, &theme::ui(12.), 416.).len() as f32 * 20. + 48.)
                .clamp(76., 230.)
        } else {
            230.
        };
        let card = Rect::from_center_size(r.center(), Vec2::new(r.width().min(460.0), h));
        sk.fill(card, theme::RADIUS as f32, p.card);
        sk.stroke(card, theme::RADIUS as f32, p.border, 1.0);
        let mut y = card.top() + 30.0;
        for (k, v) in &lines {
            let kf = theme::ui(11.5);
            sk.text(
                card.left() + 22.0,
                y,
                Align2::LEFT_CENTER,
                k,
                kf.clone(),
                p.text3,
            );
            // 值右对齐；窄卡片下先把值收到标签右侧，否则两段会叠在一起
            let kw = sk.measure(k, &kf);
            let vw = (card.width() - 44.0 - kw - 12.0).max(48.0);
            sk.text(
                card.right() - 22.0,
                y,
                Align2::RIGHT_CENTER,
                widgets::ellipsize(sk.ui, v, &kf, vw),
                kf,
                p.text,
            );
            y += 24.0;
        }
        let mut gy = if lines.is_empty() {
            card.top() + 34.0
        } else {
            y + 12.0
        };
        for line in wrap_lines(sk.ui, &note, &theme::ui(12.0), card.width() - 44.0) {
            if gy > card.bottom() - 18.0 {
                break;
            }
            sk.text(
                card.left() + 22.0,
                gy,
                Align2::LEFT_CENTER,
                line,
                theme::ui(12.0),
                p.text2,
            );
            gy += 20.0;
        }
        return;
    }

    if app.pv.hits.is_some() {
        search_results(app, sk, p, r);
        return;
    }

    let (dirs, files) = rows_of(app, &app.pv.dir);

    // 面包屑
    let crumb = Rect::from_min_size(r.min, Vec2::new(r.width(), CRUMB_H));
    let cy = crumb.center().y;
    let up = Rect::from_center_size(Pos2::new(crumb.left() + 28., cy), Vec2::splat(28.));
    if !app.pv.dir.is_empty() {
        if sk
            .icon_action(up, egui::Id::new("up-dir"), Ic::ArrowUp, p.accent)
            .on_hover_text("上一级目录")
            .clicked()
        {
            let dir = app
                .pv
                .dir
                .rsplit_once('/')
                .map(|d| d.0.to_owned())
                .unwrap_or_default();
            enter_dir(app, dir);
            return;
        }
    } else {
        sk.icon(
            egui::pos2(up.center().x, cy),
            18.,
            Ic::Zip,
            p.accent,
            1.7,
            p.bg,
        );
    }
    let switch = Rect::from_center_size(Pos2::new(crumb.right() - 50., cy), Vec2::new(64., 30.));
    let first = Rect::from_min_size(switch.min, Vec2::new(32., 30.));
    let slide = widgets::motion(sk.ui.ctx(), sk.ui.id().with("view-mode"), app.pv.grid, 0.16);
    sk.fill(
        Rect::from_center_size(
            Pos2::new(first.center().x + 32. * slide, first.bottom() - 2.),
            Vec2::new(14., 2.),
        ),
        0.,
        p.accent,
    );
    if seg_cell(sk, first, Ic::List, !app.pv.grid, "列表视图") {
        app.pv.grid = false;
    }
    if seg_cell(
        sk,
        first.translate(Vec2::new(32., 0.)),
        Ic::Grid,
        app.pv.grid,
        "网格视图",
    ) {
        app.pv.grid = true;
    }
    breadcrumb(
        app,
        sk,
        p,
        Rect::from_min_max(
            crumb.min + Vec2::new(30., 0.),
            crumb.max - Vec2::new(84., 0.),
        ),
    );
    sk.fill(
        Rect::from_min_size(
            crumb.left_bottom() - Vec2::new(0., 1.),
            Vec2::new(crumb.width(), 1.),
        ),
        0.,
        p.divider,
    );

    let list = Rect::from_min_max(Pos2::new(r.left(), r.top() + CRUMB_H), r.max);
    if dirs.is_empty() && files.is_empty() {
        sk.text(
            list.center().x,
            list.center().y,
            Align2::CENTER_CENTER,
            if app.pv.dir_rx.is_some() {
                "正在读取目录…"
            } else {
                "这个文件夹是空的"
            },
            theme::ui(12.0),
            p.text3,
        );
        return;
    }
    let want_more = if app.pv.grid {
        let clip = sk.ui.clip_rect();
        sk.ui.set_clip_rect(clip.intersect(list));
        let more = grid(app, sk, p, list, &dirs, &files, target_width);
        sk.ui.set_clip_rect(clip);
        more
    } else {
        table(app, sk, p, list, &dirs, &files)
    };
    // 看到底部才取下一页：内存里只保留看过的页
    if want_more && app.pv.dir_more && app.pv.dir_rx.is_none() {
        let off = app.pv.rows.len();
        request_dir(app, off);
    }

    // 拖动文件悬停在窗口上：底部给一块虚线提示，说明拖进来是「加入暂存」
    let hovering = sk.ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    if hovering && app.pv.editable {
        let zone = Rect::from_min_size(
            Pos2::new(list.left() + 12.0, list.bottom() - 52.0),
            Vec2::new(list.width() - 24.0, 40.0),
        );
        sk.fill(zone, theme::RADIUS as f32, theme::alpha(p.accent, 22));
        sk.stroke(zone, theme::RADIUS as f32, p.accent, 1.0);
        sk.text(
            zone.center().x,
            zone.center().y,
            Align2::CENTER_CENTER,
            "把文件拖进这个窗口即可加入归档（先进暂存）",
            theme::ui(11.5),
            p.accent,
        );
    }
}

/// 虚线框：egui 只有实线描边，这里按 9 px 一段自己画。
/// 搜索结果：整个归档的扁平列表（只列文件，单击选中、双击打开）。
fn search_results(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let count = app.pv.hits.as_ref().map_or(0, Vec::len);
    let head = Rect::from_min_size(r.min, Vec2::new(r.width(), CRUMB_H));
    let q = app.pv.query.clone();
    // 关键词可能很长：给右侧「清除」留 84，文字按剩余宽度收口
    sk.text_clip(
        head.left() + 16.0,
        head.center().y,
        (head.width() - 16.0 - 84.0).max(60.0),
        &format!(
            "{} · {} 项{}",
            if q.is_empty() {
                "筛选结果".into()
            } else {
                format!("搜索「{q}」")
            },
            count,
            if count == SEARCH_CAP {
                "（已达显示上限）"
            } else {
                ""
            }
        ),
        theme::ui(11.5),
        p.text2,
    );
    let cr = Rect::from_min_size(
        Pos2::new(head.right() - 72.0, head.center().y - 14.0),
        Vec2::new(56.0, 28.0),
    );
    if sk.button(cr, "清除", None, Btn::Ghost).clicked() {
        app.pv.query.clear();
        app.pv.filters = Default::default();
        app.pv.search_token = Default::default();
        app.pv.search_rx = None;
        app.pv.sel.clear();
        app.pv.hits = None;
        return;
    }
    let list = Rect::from_min_max(Pos2::new(r.left(), r.top() + CRUMB_H), r.max);
    if count == 0 {
        sk.text(
            list.center().x,
            list.center().y,
            Align2::CENTER_CENTER,
            if app.pv.search_rx.is_some() {
                "正在搜索…"
            } else {
                "没有匹配的条目"
            },
            theme::ui(12.0),
            p.text3,
        );
        return;
    }

    let header = list.with_max_y(list.top() + widgets::FILE_HEAD_H);
    let list = list.with_min_y(header.bottom());
    let sp = crate::layout::scroll_begin(
        sk.ui,
        list,
        count as f32 * ROW_H,
        "pv-hits",
        crate::layout::scroll_bar_x(list),
    );
    let list = sp.content_rect();
    table::paint_header(sk, p, header, list);
    // 仅搜索结果允许按列排序，目录列表保持目录优先和分页顺序。
    let right = list.right();
    let tall = list.width() >= 550.;
    let end = right - if tall { 290. } else { 146. };
    for (column, left, stop, arrow) in [
        (0, list.left(), end, list.left() + 76.),
        (2, end, right - 146., end + 58.),
        (3, right - 146., right - 80., right - 110.),
        (1, right - 80., right, right - 13.),
    ] {
        if stop <= left {
            continue;
        }
        let cell = header.with_min_x(left).with_max_x(stop);
        let resp = sk
            .ui
            .interact(cell, egui::Id::new(("pv-sort", column)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("按此列排序，再次点击切换方向");
        let f = &mut app.pv.filters;
        if f.order == column || resp.hovered() {
            let descending = if f.order == column {
                f.reverse
            } else {
                matches!(column, 1 | 2)
            };
            sk.text(
                arrow,
                header.center().y,
                Align2::CENTER_CENTER,
                if descending { "↓" } else { "↑" },
                theme::ui(12.),
                p.accent,
            );
        }
        if resp.clicked() {
            f.sort_column(column);
            start_search(app, &resp.ctx);
            return;
        }
    }
    let s = sk.sub(list);
    let off = sp.off;
    let first = (off / ROW_H).floor() as usize;
    let last = (((off + list.height()) / ROW_H).ceil() as usize + 1).min(count);
    let row_at = |i: usize| {
        Rect::from_min_size(
            Pos2::new(list.left(), list.top() + i as f32 * ROW_H - off),
            Vec2::new(list.width(), ROW_H),
        )
    };
    table::paint_selection(app, &s, p, first..last, row_at, |i| {
        app.pv.hits.as_ref()?.get(i).map(|f| f.name.as_str())
    });
    for i in first..last {
        let row = row_at(i);
        let Some(file) = app.pv.hits.as_ref().and_then(|v| v.get(i)) else {
            break;
        };
        let name = file.name.clone();
        let resp =
            s.ui.interact(row, egui::Id::new(("pv-hit", i)), Sense::click_and_drag());
        table::paint_entry(app, &s, p, row, &name, Some((file.size, file.mtime)), &resp);
        resp.clone().on_hover_text(format!(
            "{name}\n{}   {}",
            widgets::human_bytes(file.size),
            preview::fmt_time(file.mtime)
        ));
        if resp.clicked() {
            app.pv.sel = vec![name.clone()];
            app.pv.menu = None;
        }
        if resp.secondary_clicked() {
            if !app.pv.sel.iter().any(|n| n == &name) {
                app.pv.sel = vec![name.clone()];
            }
            app.pv.menu = resp.ctx.pointer_latest_pos();
        }
        if resp.double_clicked() {
            app.pv_open_item(name, &resp.ctx);
        }
    }
    crate::layout::scroll_end(s.ui, sp, p);
}

fn breadcrumb(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let cy = r.center().y;
    let f = theme::semibold(13.);
    let left = r.left() + 16.0;
    let right = r.right() - 16.0;
    let avail = (right - left).max(60.0);
    let segs: Vec<String> = if app.pv.dir.is_empty() {
        Vec::new()
    } else {
        app.pv.dir.split('/').map(str::to_string).collect()
    };

    // 根名最多占 38%：归档名往往很长，先截断再谈路径，
    // 不截的话整条面包屑会直接画进右侧详情栏（这就是之前“地址栏重叠”的原因）
    let root = app.pv.name.clone();
    let cap = (avail * 0.38).clamp(70.0, 220.0);
    let root_label = widgets::ellipsize(sk.ui, &root, &f, cap);
    let root_w = sk.measure(&root_label, &f);
    let mut x = left;
    let root_r = Rect::from_min_size(Pos2::new(x, cy - 12.), Vec2::new(root_w + 2.0, 24.));
    let resp = sk
        .ui
        .interact(root_r, egui::Id::new("pv-crumb-root"), Sense::click());
    sk.text(
        x,
        cy,
        Align2::LEFT_CENTER,
        &root_label,
        f.clone(),
        if segs.is_empty() { p.text } else { p.text2 },
    );
    if resp.hovered() && !segs.is_empty() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() && !segs.is_empty() {
        enter_dir(app, String::new());
        return;
    }
    x += root_w;
    if segs.is_empty() {
        return;
    }

    // 分隔符：所有绘制都按 right 收口，放不下的段落直接不画，
    // 宁可少一段也不能越界压到别的面板上
    let sep = |sk: &mut Sk, x: &mut f32| -> bool {
        if *x + 12.0 > right {
            return false;
        }
        sk.ui.painter().text(
            Pos2::new(*x + 4.0, cy),
            Align2::LEFT_CENTER,
            "›",
            f.clone(),
            p.text3,
        );
        *x += 12.0;
        true
    };
    if !sep(sk, &mut x) {
        return;
    }

    // 层级太深：先试全部放下；放不下再折成「…」，并从末尾尽可能多保留几段
    let widths: Vec<f32> = segs.iter().map(|s| sk.measure(s, &f)).collect();
    let total: f32 = widths.iter().map(|w| w + 12.0).sum::<f32>();
    let mut tail_start = 0usize;
    let mut ellipsis = false;
    if root_w + 12.0 + total > avail {
        ellipsis = true;
        let mut budget = right - x - 13.0 - 12.0;
        let mut start = segs.len();
        for i in (0..segs.len()).rev() {
            let need = widths[i] + 12.0;
            if need > budget {
                break;
            }
            budget -= need;
            start = i;
        }
        // 最后一段无论如何都留一个位置（下面会按剩余宽度再截断）
        if start == segs.len() {
            start = segs.len() - 1;
        }
        tail_start = start;
    }
    if ellipsis {
        if x + 25.0 > right {
            return;
        }
        sk.ui.painter().text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            "…",
            f.clone(),
            p.text3,
        );
        x += 13.0;
        if !sep(sk, &mut x) {
            return;
        }
    }

    for i in tail_start..segs.len() {
        let last = i + 1 == segs.len();
        let mut label = segs[i].clone();
        let mut w = sk.measure(&label, &f);
        let room = right - x - if last { 0.0 } else { 12.0 };
        if w > room.max(0.0) {
            if room < 12.0 {
                return;
            }
            label = widgets::ellipsize(sk.ui, &segs[i], &f, room);
            w = sk.measure(&label, &f);
        }
        let acc = segs[..=i].join("/");
        let seg_r = Rect::from_min_size(Pos2::new(x, cy - 12.), Vec2::new(w + 2.0, 24.));
        let resp = sk
            .ui
            .interact(seg_r, egui::Id::new(("pv-crumb", i)), Sense::click());
        sk.text(
            x,
            cy,
            Align2::LEFT_CENTER,
            &label,
            f.clone(),
            if last { p.text } else { p.text2 },
        );
        if resp.hovered() && !last {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !last {
            enter_dir(app, acc);
            return;
        }
        x += w;
        if !last && !sep(sk, &mut x) {
            return;
        }
    }
}
