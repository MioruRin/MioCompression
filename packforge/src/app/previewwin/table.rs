use super::*;

pub(super) fn table(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect, dirs: &[String], files: &[Row]) -> bool {
    let n = dirs.len() + files.len();
    let header = Rect::from_min_size(r.min, Vec2::new(r.width(), 32.));
    let r = Rect::from_min_max(header.left_bottom(), r.max);
    // 自己管滚动：要知道当前偏移，滚到底附近才去取下一页
    let sp = crate::layout::scroll_begin(
        sk.ui,
        r,
        n as f32 * ROW_H,
        "pv-table",
        crate::layout::scroll_bar_x(r),
    );
    let r = sp.content_rect();
    let tall = r.width() >= 550.;
    let cy = header.center().y;
    sk.fill(header, 0., theme::mix(p.surface, p.bg, 0.3));
    sk.text(
        r.left() + 22.,
        cy,
        Align2::LEFT_CENTER,
        "名称",
        theme::ui(11.5),
        p.text3,
    );
    if tall {
        sk.text(
            r.right() - 290.,
            cy,
            Align2::LEFT_CENTER,
            "修改时间",
            theme::ui(11.5),
            p.text3,
        );
    }
    sk.text(
        r.right() - 146.,
        cy,
        Align2::LEFT_CENTER,
        "类型",
        theme::ui(11.5),
        p.text3,
    );
    sk.text(
        r.right() - 24.,
        cy,
        Align2::RIGHT_CENTER,
        "大小",
        theme::ui(11.5),
        p.text3,
    );
    let s = sk.sub(r);
    let mut sp = sp;
    if let Some(i) = app.pv.reveal_row.take() {
        sp.off = (i as f32 * ROW_H - r.height() * 0.3).clamp(0., sp.max);
    }
    let off = sp.off;
    let first = (off / ROW_H).floor() as usize;
    let last = (((off + r.height()) / ROW_H).ceil() as usize + 1).min(n);
    for i in first..last {
        let row = Rect::from_min_size(
            Pos2::new(r.left(), r.top() + i as f32 * ROW_H - off),
            Vec2::new(r.width(), ROW_H),
        );
        let cy = row.center().y;
        let (name, is_dir, size, mtime) = if i < dirs.len() {
            (dirs[i].clone(), true, 0u64, None)
        } else {
            let f = &files[i - dirs.len()];
            (f.name.clone(), false, f.size, f.mtime)
        };
        let resp =
            s.ui.interact(row, egui::Id::new(("pv-row", i)), Sense::click_and_drag());
        let on = app.pv.sel.contains(&name);
        let hv = widgets::anim_bool(
            s.ui.ctx(),
            resp.id.with("h"),
            s.ui.rect_contains_pointer(row),
            0.1,
        );
        if on {
            s.fill(row, theme::RADIUS as f32, p.accent_dim);
        } else if hv > 0.001 {
            s.fill(
                row,
                theme::RADIUS as f32,
                theme::alpha(p.text, (14.0 * hv) as u8),
            );
        }

        let kind = if is_dir {
            Kind::Folder
        } else {
            preview::kind_of(&name, false)
        };
        s.icon(
            row.left() + 20.0,
            cy,
            15.0,
            kind_icon(kind),
            if on { p.accent } else { p.text3 },
            1.7,
            p.bg,
        );
        let name_w = (row.width() - if tall { 346. } else { 202. }).max(50.);
        s.text_clip(
            row.left() + 40.0,
            cy,
            name_w,
            preview::base_of(&name),
            theme::ui(13.0),
            if on { p.text } else { p.text2 },
        );
        // 暂存标记压在最上面：待删除的名字划一道，一眼看得出哪些改动还没落地
        let mark = staged_mark(app, &name);
        if mark.is_some() {
            let tw = s
                .measure(preview::base_of(&name), &theme::ui(12.0))
                .min(name_w);
            s.ui.painter().line_segment(
                [
                    Pos2::new(row.left() + 40.0, cy + 0.5),
                    Pos2::new(row.left() + 40.0 + tw, cy + 0.5),
                ],
                Stroke::new(1.0, p.warn),
            );
        }
        if tall && !is_dir {
            s.text(
                row.right() - 290.,
                cy,
                Align2::LEFT_CENTER,
                preview::fmt_time(mtime),
                theme::mono(11.),
                p.text3,
            );
        }
        let ext = preview::ext_of(&name).to_uppercase();
        let kind = if let Some(m) = mark {
            m
        } else if is_dir {
            "文件夹"
        } else if ext.is_empty() {
            "文件"
        } else {
            &ext
        };
        s.text_clip(
            row.right() - 146.,
            cy,
            48.,
            kind,
            theme::ui(11.5),
            if mark.is_some() { p.warn } else { p.text2 },
        );
        if !is_dir {
            s.text(
                row.right() - 24.,
                cy,
                Align2::RIGHT_CENTER,
                widgets::human_bytes(size),
                theme::mono(11.5),
                p.text2,
            );
        }
        s.fill(
            Rect::from_min_size(
                row.left_bottom() + Vec2::new(16., -1.),
                Vec2::new(row.width() - 32., 1.),
            ),
            0.,
            theme::mix(p.bg, p.divider, 0.56),
        );
        if resp.hovered() {
            s.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        handle_row(app, &name, is_dir, &resp, i, dirs);
    }
    let near_bottom = sp.max > 0.0 && off >= sp.max - ROW_H * 6.0;
    crate::layout::scroll_end(s.ui, sp, p);
    near_bottom
}
