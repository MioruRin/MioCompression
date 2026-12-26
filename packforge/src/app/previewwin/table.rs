use super::*;
#[derive(Clone, Copy)]
struct Columns {
    name: f32,
    modified: Option<f32>,
    kind: f32,
    size: f32,
}
impl Columns {
    fn at(row: Rect) -> Self {
        let size = row.right() - 18.;
        let kind = size - 126.;
        Self {
            name: row.left() + 39.,
            modified: (row.width() >= 550.).then_some(kind - 146.),
            kind,
            size,
        }
    }
    fn name_width(self) -> f32 {
        (self.modified.unwrap_or(self.kind) - self.name - 16.).max(50.)
    }
}

pub(super) fn table(
    app: &mut ArchiveScreen,
    sk: &mut Sk,
    p: &Pal,
    r: Rect,
    dirs: &[String],
    files: &[preview::Item],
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
    if let Some(i) = app.reveal_row_mut().take() {
        sp.off = (i as f32 * ROW_H - r.height() * 0.3).clamp(0., sp.max);
    }
    let off = sp.off;
    let first = (off / ROW_H).floor() as usize;
    let last = (((off + r.height()) / ROW_H).ceil() as usize + 1).min(n);
    let places = widgets::flow(
        s.ui,
        ("entries", app.path(), app.dir()),
        n,
        (first..last).map(|i| {
            (
                i,
                if i < dirs.len() {
                    dirs[i].as_str()
                } else {
                    files[i - dirs.len()].name.as_str()
                },
            )
        }),
    );
    let target = |i: usize| {
        Rect::from_min_size(
            Pos2::new(r.left(), r.top() + i as f32 * ROW_H - off),
            Vec2::new(r.width(), ROW_H),
        )
    };
    for i in first..last {
        let is_dir = i < dirs.len();
        let file = (!is_dir).then(|| &files[i - dirs.len()]);
        let name = file.map_or_else(|| dirs[i].as_str(), |f| f.name.as_str());
        let mut child = s.ui.new_child(
            mioui::UiBuilder::new()
                .id_salt((name, i))
                .max_rect(target(i)),
        );
        child.shrink_clip_rect(r);
        let row = places[i - first].apply(&mut child, target(i));
        let s = Sk::new(&mut child, s.pal, s.o, s.k);
        let resp =
            s.ui.interact(row, selection::item_id(app, name), Sense::click_and_drag());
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
    let cols = Columns::at(r);
    let cy = header.center().y;
    widgets::table_header(sk.ui, p, header);
    sk.text(
        cols.name,
        cy,
        Align2::LEFT_CENTER,
        "名称",
        theme::ui(12.),
        p.text3,
    );
    if let Some(date) = cols.modified {
        sk.text(
            date,
            cy,
            Align2::LEFT_CENTER,
            "修改时间",
            theme::ui(12.),
            p.text3,
        );
    }
    sk.text(
        cols.kind,
        cy,
        Align2::LEFT_CENTER,
        "类型",
        theme::ui(12.),
        p.text3,
    );
    sk.text(
        cols.size,
        cy,
        Align2::RIGHT_CENTER,
        "大小",
        theme::ui(12.),
        p.text3,
    );
}

pub(super) fn paint_entry(
    app: &ArchiveScreen,
    s: &Sk,
    p: &Pal,
    row: Rect,
    name: &str,
    file: Option<(u64, Option<i64>)>,
    resp: &mioui::Response,
) {
    let is_dir = file.is_none();
    let display = if app.hits().is_some() {
        name
    } else {
        preview::base_of(name)
    };
    let cy = row.center().y;
    let cols = Columns::at(row);
    selection::paint_card(app, s, p, resp, name, row.shrink2(Vec2::new(0., 1.)));
    widgets::entry_glyph(
        &s.painter(),
        p,
        mioui::pos2(s.x(row.left() + 20.), s.y(cy)),
        widgets::file_icon(name, is_dir),
    );
    let name_w = cols.name_width();
    let font = theme::ui(13.);
    let shown = widgets::compact_filename(s.ui, display, &font, s.w(name_w));
    if shown != display {
        resp.clone().on_hover_text(name);
    }
    s.text(cols.name, cy, Align2::LEFT_CENTER, &shown, font, p.text);
    // 暂存标记压在最上面：待删除的名字划一道，一眼看得出哪些改动还没落地
    let mark = app.staged_mark(name);
    if mark.is_some() {
        let tw = s.measure(&shown, &theme::ui(13.0));
        s.ui.painter().line_segment(
            [
                Pos2::new(cols.name, cy + 0.5),
                Pos2::new(cols.name + tw, cy + 0.5),
            ],
            Stroke::new(1.0, p.warn),
        );
    }
    if let Some(date) = cols.modified.filter(|_| !is_dir) {
        s.text(
            date,
            cy,
            Align2::LEFT_CENTER,
            preview::fmt_time(file.and_then(|(_, time)| time)),
            theme::ui(12.),
            p.text3,
        );
    }
    let kind = widgets::file_kind(name, is_dir);
    s.text_clip(
        cols.kind,
        cy,
        48.,
        mark.unwrap_or(&kind),
        theme::ui(12.),
        if mark.is_some() { p.warn } else { p.text2 },
    );
    {
        s.text(
            cols.size,
            cy,
            Align2::RIGHT_CENTER,
            file.map_or_else(String::new, |(size, _)| widgets::human_bytes(size)),
            theme::mono(11.5),
            p.text2,
        );
    }
    s.fill(
        Rect::from_min_size(
            row.left_bottom() + Vec2::new(39., -1.),
            Vec2::new(row.width() - 50., 1.),
        ),
        0.,
        theme::mix(p.bg, p.divider, 0.25),
    );
    if resp.hovered() {
        s.ui.ctx().set_cursor_icon(mioui::CursorIcon::PointingHand);
    }
}

#[test]
fn table_columns_keep_file_names_readable() {
    for width in [380., 406., 549., 550., 900., 1440.] {
        let c = Columns::at(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, ROW_H)));
        assert!(c.name_width() >= 176.);
        assert!((c.size - c.kind - 126.).abs() < 0.01);
    }
}
