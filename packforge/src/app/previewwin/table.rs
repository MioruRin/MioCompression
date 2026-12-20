use super::*;

pub(super) fn table(
    app: &mut App,
    sk: &mut Sk,
    p: &Pal,
    r: Rect,
    dirs: &[String],
    files: &[Row],
) -> bool {
    let n = dirs.len() + files.len();
    let header = Rect::from_min_size(r.min, Vec2::new(r.width(), widgets::FILE_HEAD_H));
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
    paint_header(sk, p, header, r);
    let s = sk.sub(r);
    let mut sp = sp;
    if let Some(i) = app.pv.reveal_row.take() {
        sp.off = (i as f32 * ROW_H - r.height() * 0.3).clamp(0., sp.max);
    }
    let off = sp.off;
    let first = (off / ROW_H).floor() as usize;
    let last = (((off + r.height()) / ROW_H).ceil() as usize + 1).min(n);
    let row_at = |i: usize| {
        Rect::from_min_size(
            Pos2::new(r.left(), r.top() + i as f32 * ROW_H - off),
            Vec2::new(r.width(), ROW_H),
        )
    };
    paint_selection(app, &s, p, first..last, row_at, |i| {
        if i < dirs.len() {
            Some(dirs[i].as_str())
        } else {
            Some(files[i - dirs.len()].name.as_str())
        }
    });
    for i in first..last {
        let row = row_at(i);
        let is_dir = i < dirs.len();
        let file = (!is_dir).then(|| &files[i - dirs.len()]);
        let name = file.map_or_else(|| dirs[i].as_str(), |f| f.name.as_str());
        let resp =
            s.ui.interact(row, egui::Id::new(("pv-row", i)), Sense::click_and_drag());
        paint_entry(
            app,
            &s,
            p,
            row,
            name,
            file.map(|f| (f.size, f.mtime)),
            &resp,
        );
        handle_row(app, name, is_dir, &resp, i, dirs);
    }
    let near_bottom = sp.max > 0.0 && off >= sp.max - ROW_H * 6.0;
    crate::layout::scroll_end(s.ui, sp, p);
    near_bottom
}

pub(super) fn paint_header(sk: &Sk, p: &Pal, header: Rect, r: Rect) {
    let tall = r.width() >= 550.;
    let cy = header.center().y;
    sk.fill(header, 0., theme::mix(p.surface, p.bg, 0.3));
    sk.text(
        r.left() + 40.,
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
}

fn selected_row(sk: &Sk, p: &Pal, r: Rect) {
    sk.fill(r, 0., p.sel);
    sk.fill(
        Rect::from_min_size(r.min + egui::vec2(0., 5.), egui::vec2(3., r.height() - 10.)),
        0.,
        p.mark,
    );
}

pub(super) fn paint_selection<'a>(
    app: &App,
    s: &Sk,
    p: &Pal,
    mut range: std::ops::Range<usize>,
    row: impl Fn(usize) -> Rect,
    name: impl Fn(usize) -> Option<&'a str>,
) {
    let [selected] = app.pv.sel.as_slice() else {
        return;
    };
    if let Some(i) = range.find(|&i| name(i) == Some(selected.as_str())) {
        let id = s.ui.id().with((
            "file-selection",
            &app.pv.path,
            &app.pv.dir,
            app.pv.hits.is_some(),
        ));
        let marker = widgets::slide_rect(s.ui.ctx(), id, selected, row(0).min, row(i));
        let t = 1. - ((marker.top() - row(i).top()).abs() / row(i).height().max(1.)).min(1.);
        let mut palette = *p;
        palette.sel = p.sel.gamma_multiply(0.7 + 0.3 * t);
        selected_row(s, &palette, marker);
    }
}

pub(super) fn paint_entry(
    app: &App,
    s: &Sk,
    p: &Pal,
    row: Rect,
    name: &str,
    file: Option<(u64, Option<i64>)>,
    resp: &egui::Response,
) {
    let is_dir = file.is_none();
    let display = if app.pv.hits.is_some() {
        name
    } else {
        preview::base_of(name)
    };
    let cy = row.center().y;
    let tall = row.width() >= 550.;
    let on = app.pv.sel.iter().any(|n| n == name);
    let hv = widgets::anim_bool(
        s.ui.ctx(),
        resp.id.with("h"),
        s.ui.rect_contains_pointer(row),
        0.1,
    );
    if on {
        if app.pv.sel.len() > 1 {
            selected_row(s, p, row);
        }
    } else if hv > 0.001 {
        s.fill(
            row,
            theme::RADIUS as f32,
            theme::alpha(p.text, (14.0 * hv) as u8),
        );
    }

    s.icon(
        egui::pos2(row.left() + 20.0, cy),
        15.0,
        widgets::file_icon(name, is_dir),
        if on { p.accent } else { p.text3 },
        1.7,
        p.bg,
    );
    let name_w = (row.width() - if tall { 346. } else { 202. }).max(50.);
    s.text_clip(
        row.left() + 40.0,
        cy,
        name_w,
        display,
        theme::ui(13.0),
        p.text,
    );
    // 暂存标记压在最上面：待删除的名字划一道，一眼看得出哪些改动还没落地
    let mark = staged_mark(app, name);
    if mark.is_some() {
        let tw = s.measure(display, &theme::ui(12.0)).min(name_w);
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
            preview::fmt_time(file.and_then(|(_, time)| time)),
            theme::mono(11.),
            p.text3,
        );
    }
    let kind = widgets::file_kind(name, is_dir);
    s.text_clip(
        row.right() - 146.,
        cy,
        48.,
        mark.unwrap_or(&kind),
        theme::ui(11.5),
        if mark.is_some() { p.warn } else { p.text2 },
    );
    {
        s.text(
            row.right() - 24.,
            cy,
            Align2::RIGHT_CENTER,
            file.map_or_else(|| "—".into(), |(size, _)| widgets::human_bytes(size)),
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
}
