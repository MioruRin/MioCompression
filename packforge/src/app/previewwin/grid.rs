use super::*;

pub(super) const GRID_PAD: f32 = 14.0;

// Share extra room between the cards and gutters without stretching the last row.
pub(super) fn grid_metrics(width: f32) -> (usize, f32, f32) {
    const MIN_WIDTH: f32 = 116.;
    const MIN_GAP: f32 = 8.;
    let available = (width - GRID_PAD * 2.).max(1.);
    let cols = ((available + MIN_GAP) / (MIN_WIDTH + MIN_GAP))
        .floor()
        .max(1.) as usize;
    let extra = (available + MIN_GAP) / cols as f32 - MIN_WIDTH - MIN_GAP;
    let gap = (MIN_GAP + extra * 0.35).clamp(MIN_GAP, 20.);
    let card = (available - gap * (cols - 1) as f32) / cols as f32;
    (cols, card, card + gap)
}

pub(super) fn grid(
    app: &mut App,
    sk: &mut Sk,
    p: &Pal,
    r: Rect,
    dirs: &[String],
    files: &[Row],
    target_width: f32,
) -> bool {
    let (cols, card_width, step) = grid_metrics(target_width);
    let thumb_h = (CELL_W - 12.0) * 0.75;
    let cell_h = 6.0 + thumb_h + 8.0 + 16.0 + 6.0;
    let n = dirs.len() + files.len();
    let rows_n = n.div_ceil(cols);
    let content = 14.0 + rows_n as f32 * (cell_h + CELL_GAP);

    let s = sk.sub(r);
    let sp =
        crate::layout::scroll_begin(s.ui, r, content, "pv-grid", crate::layout::scroll_bar_x(r));
    let mut sp = sp;
    if let Some(i) = app.pv.reveal_row.take() {
        sp.off = ((i / cols) as f32 * (cell_h + CELL_GAP) - r.height() * 0.3).clamp(0., sp.max);
    }
    let off = sp.off;
    let first = ((off - 14.0).max(0.0) / (cell_h + CELL_GAP)).floor() as usize;
    let last = (((off + r.height()) / (cell_h + CELL_GAP)).ceil() as usize + 1).min(rows_n);

    let cell_at = |i: usize| {
        Rect::from_min_size(
            Pos2::new(
                r.left() + GRID_PAD + (i % cols) as f32 * step,
                r.top() + 14. + (i / cols) as f32 * (cell_h + CELL_GAP) - off,
            ),
            Vec2::new(card_width, cell_h),
        )
    };
    let visible = first * cols..(last * cols).min(n);
    let marker = if let [selected] = app.pv.sel.as_slice() {
        visible
            .clone()
            .find(|&i| {
                if i < dirs.len() {
                    dirs[i] == *selected
                } else {
                    files[i - dirs.len()].name == *selected
                }
            })
            .map(|i| {
                let id =
                    s.ui.id()
                        .with(("grid-selection", &app.pv.path, &app.pv.dir, cols));
                widgets::slide_rect(s.ui.ctx(), id, selected, cell_at(0).min, cell_at(i))
            })
    } else {
        None
    };
    for i in visible {
        let cell = cell_at(i);
        if cell.bottom() < r.top() || cell.top() > r.bottom() {
            continue;
        }
        let (name, is_dir) = if i < dirs.len() {
            (dirs[i].clone(), true)
        } else {
            (files[i - dirs.len()].name.clone(), false)
        };
        let resp =
            s.ui.interact(cell, egui::Id::new(("pv-cell", i)), Sense::click_and_drag());
        s.fill(cell, theme::RADIUS as f32, p.card);
        let on = app.pv.sel.contains(&name);
        let hv = widgets::motion(
            s.ui.ctx(),
            resp.id.with("h"),
            s.ui.rect_contains_pointer(cell),
            0.1,
        );
        if on && marker.is_none() {
            s.fill(cell, theme::RADIUS as f32, p.accent_dim);
            s.stroke(cell, theme::RADIUS as f32, p.accent, 1.2);
        } else if hv > 0.001 {
            s.fill(
                cell,
                theme::RADIUS as f32,
                theme::alpha(p.text, (14.0 * hv) as u8),
            );
        }

        if let Some(tile) = marker.filter(|tile| tile.intersects(cell)) {
            let paint = s.painter().with_clip_rect(cell);
            paint.rect_filled(tile, crate::theme::RADIUS, p.accent_dim);
            paint.rect_stroke(
                tile,
                theme::RADIUS,
                Stroke::new(1.2, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        let thumb = Rect::from_min_size(
            Pos2::new(cell.left() + 6.0, cell.top() + 6.0),
            Vec2::new(card_width - 12.0, thumb_h),
        );
        // 不再铺一块灰底：缩略图 / 图标自己就是内容，大面积灰块只会让网格
        // 看起来像一排没画完的占位板。
        if is_dir {
            let center = thumb.center();
            let dark = theme::mix(p.border, p.accent, 0.44);
            let tray = Rect::from_center_size(center, Vec2::new(56., 38.));
            s.fill(
                Rect::from_min_size(tray.min - Vec2::new(0., 5.), Vec2::new(23., 9.)),
                theme::RADIUS as f32,
                dark,
            );
            s.fill(tray, theme::RADIUS as f32, dark);
            s.fill(tray.shrink(4.), theme::RADIUS as f32, p.card);
            s.fill(
                Rect::from_min_max(tray.min + Vec2::new(0., 9.), tray.max),
                theme::RADIUS as f32,
                theme::mix(p.border, p.accent, 0.16),
            );
        } else if let Some(t) = pv_tex(app, &name) {
            fit_image(&s, thumb, &t);
        } else {
            let kind = preview::kind_of(&name, false);
            if kind == Kind::Image {
                enqueue(app, &name);
            }
            let icon = thumb.center() - Vec2::new(0., 7.);
            s.icon(icon, 31., kind_icon(kind), p.text2, 1.6, p.card);
            let ext = preview::ext_of(&name).to_uppercase();
            let ext = widgets::ellipsize(s.ui, &ext, &theme::mono(10.), thumb.width() - 12.);
            s.text(
                icon.x,
                icon.y + 26.,
                Align2::CENTER_CENTER,
                ext,
                theme::mono(10.),
                p.text3,
            );
        }
        let mark = staged_mark(app, &name);
        s.text_clip(
            cell.left() + 7.0,
            cell.bottom() - 15.0,
            card_width - 14.0,
            preview::base_of(&name),
            theme::ui(12.),
            if mark.is_some() {
                p.warn
            } else if on {
                p.text
            } else {
                p.text2
            },
        );
        if let Some(m) = mark {
            let tag = Rect::from_min_size(
                Pos2::new(cell.left() + 6.0, cell.top() + 4.0),
                Vec2::new(44.0, 16.0),
            );
            s.fill(tag, theme::RADIUS as f32, theme::alpha(p.warn, 46));
            s.text(
                tag.center().x,
                tag.center().y,
                Align2::CENTER_CENTER,
                m,
                theme::ui(9.5),
                p.warn,
            );
        }

        if resp.hovered() {
            s.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        handle_row(app, &name, is_dir, &resp, i, dirs);
    }
    let near_bottom = sp.max > 0.0 && off >= sp.max - (cell_h + CELL_GAP) * 2.0;
    crate::layout::scroll_end(s.ui, sp, p);
    near_bottom
}
