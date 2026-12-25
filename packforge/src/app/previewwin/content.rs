use super::*;

pub(super) fn draw_content(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect, target_width: f32) {
    // 头加密 7z：给一个原地解锁卡，输入密码后立即重试目录读取
    widgets::work_area(sk.ui.ctx(), r);
    let locked = match &app.pv.data {
        preview::Preview::Locked { wrong } => Some(*wrong),
        _ => None,
    };
    if let Some(wrong) = locked {
        let width = (r.width() - 48.).clamp(200., 348.);
        let area = Rect::from_center_size(r.center(), Vec2::new(width, 186.));
        let mut form = widgets::pane(sk.ui, "unlock-archive", area);
        let ui = &mut form;
        widgets::controls::form_spacing(ui);
        ui.horizontal(|ui| {
            let (slot, _) = ui.allocate_exact_size(Vec2::splat(22.), egui::Sense::hover());
            widgets::symbol(ui, p, slot.center(), Ic::Lock);
            ui.label(egui::RichText::new("目录已加密").font(theme::semibold(16.)));
        });
        let field = widgets::form_field(ui, p, "解压密码", "", |ui| {
            widgets::password_field(
                ui,
                p,
                &mut app.pw.password,
                &mut app.pw.show_pw,
                "输入密码以查看目录",
            )
        });
        if wrong {
            widgets::warning(ui, p, "密码不正确，请重新输入。");
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ready = !app.pw.password.is_empty();
        let clicked = ui
            .allocate_ui_with_layout(
                Vec2::new(width, 34.),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| widgets::button(ui, p, "解锁", Some(Ic::Unlock), true, ready, 34.).clicked(),
            )
            .inner;
        if ready && (clicked || enter) {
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
        widgets::object(&sk.painter(), p, up.center(), 20., Ic::Zip);
    }
    let switch = Rect::from_center_size(Pos2::new(crumb.right() - 50., cy), Vec2::new(64., 30.));
    let first = Rect::from_min_size(switch.min, Vec2::new(32., 30.));
    sk.fill(switch, theme::RADIUS as f32, p.panel());
    widgets::segment_indicator(
        sk.ui,
        p,
        "archive-view",
        switch,
        32.,
        2,
        usize::from(app.pv.grid),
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
    let path_area = Rect::from_min_max(
        crumb.min + Vec2::new(40., 0.),
        crumb.max - Vec2::new(84., 0.),
    );
    if app.pv.dir.is_empty() {
        let count = dirs.len() + files.len();
        let text = format!("归档根目录   ·   {count} 项");
        sk.painter().text(
            path_area.left_center() + Vec2::new(4., 0.),
            Align2::LEFT_CENTER,
            widgets::ellipsize(sk.ui, &text, &theme::ui(13.), path_area.width() - 6.),
            theme::ui(13.),
            p.text2,
        );
    } else if let Some(dir) = widgets::breadcrumbs(sk.ui, p, path_area, &app.pv.name, &app.pv.dir) {
        enter_dir(app, dir);
        return;
    }
    let list = Rect::from_min_max(Pos2::new(r.left(), r.top() + CRUMB_H), r.max);
    let mut box_ui = sk.ui.new_child(egui::UiBuilder::new().max_rect(list));
    let mut stage = widgets::stage(
        &mut box_ui,
        "archive-content",
        (&app.pv.path, &app.pv.dir, app.pv.grid),
        widgets::Route::Directory(app.pv.dir.split('/').filter(|s| !s.is_empty()).count()),
    );
    let list = stage.max_rect();
    let sk = &mut Sk::new(&mut stage, sk.pal, sk.o, sk.k);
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
    let mut box_ui = sk.ui.new_child(egui::UiBuilder::new().max_rect(list));
    let mut stage = widgets::stage(
        &mut box_ui,
        "archive-content",
        (&app.pv.path, &app.pv.dir, app.pv.grid),
        widgets::Route::Directory(app.pv.dir.split('/').filter(|s| !s.is_empty()).count()),
    );
    let list = stage.max_rect();
    let sk = &mut Sk::new(&mut stage, sk.pal, sk.o, sk.k);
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
        handle_row(app, &name, false, &resp, i, &[]);
    }
    crate::layout::scroll_end(s.ui, sp, p);
}
