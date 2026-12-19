use super::*;

// ---------------------------------------------------------------------------
// 左：目录栏
// ---------------------------------------------------------------------------

pub(super) fn draw_side(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let rows = tree_rows(&app.pv.dirs_all, &app.pv.expanded);
    let drawn = sk.scroll_rows(r, rows.len(), 34., "pv-dirs");
    let mut toggle = None;
    let mut navigate = None;
    let guide = |level: usize| r.left() + 22. + level.min(7) as f32 * 16.;
    let origin = drawn
        .first()
        .map(|(i, row)| row.min - Vec2::new(0., *i as f32 * 34.))
        .unwrap_or(r.min);
    let mut marker = None;
    for (i, row) in drawn {
        let (path, depth, children) = rows[i];
        let selected = app.pv.dir == path;
        let expanded = app.pv.expanded.contains(path);
        let label = if depth == 0 {
            app.pv.name.as_str()
        } else {
            preview::base_of(path)
        };
        let cy = row.center().y;
        let x = guide(depth);
        let text_x = if children || depth == 0 {
            x + 11.
        } else {
            x - 4.
        };
        let text_rect = Rect::from_min_max(
            Pos2::new(text_x - 3., row.top() + 1.),
            Pos2::new(row.right() - 10., row.bottom() - 1.),
        );
        let resp = sk
            .ui
            .interact(
                text_rect,
                egui::Id::new(("tree-name", path)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = crate::widgets::action_motion(&resp);
        if hover > 0. {
            sk.fill(
                text_rect,
                theme::RADIUS as f32,
                p.hover.gamma_multiply(hover),
            );
        }
        if resp.clicked() {
            navigate = Some(path.to_owned());
        }
        resp.on_hover_text(if depth == 0 { label } else { path });
        for level in 0..depth.min(7) {
            let gx = guide(level);
            let end = if rows.get(i + 1).is_some_and(|n| n.1 > level) {
                row.bottom()
            } else {
                row.bottom() - 6.
            };
            let start = if i > 0 && rows[i - 1].1 == level {
                row.top() + 2.
            } else {
                row.top()
            };
            sk.painter().line_segment(
                [Pos2::new(gx, start), Pos2::new(gx, end)],
                Stroke::new(1., p.border),
            );
        }
        if selected && depth > 0 {
            let gx = guide((depth - 1).min(6));
            let bar = Rect::from_center_size(Pos2::new(gx, cy), Vec2::new(2., 18.));
            marker = Some(widgets::slide_rect(
                sk.ui.ctx(),
                sk.ui.id().with(("directory-marker", &app.pv.path)),
                path,
                origin,
                bar,
            ));
        }
        if children {
            let tri = Rect::from_center_size(Pos2::new(x, cy), Vec2::new(16., 28.));
            let hit = sk
                .ui
                .interact(tri, egui::Id::new(("tree-arrow", path)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.clicked() {
                toggle = Some((path.to_owned(), expanded));
            }
            let t = widgets::anim_bool(sk.ui.ctx(), hit.id.with("angle"), expanded, 0.13);
            let rot = egui::emath::Rot2::from_angle(t * std::f32::consts::FRAC_PI_2);
            let points = [
                Vec2::new(-2.5, -3.6),
                Vec2::new(3.2, 0.),
                Vec2::new(-2.5, 3.6),
            ]
            .into_iter()
            .map(|v| tri.center() + rot * v)
            .collect();
            sk.painter().add(egui::Shape::convex_polygon(
                points,
                if hit.hovered() || expanded {
                    p.text
                } else {
                    p.text3
                },
                Stroke::NONE,
            ));
        }
        let font = if selected || depth == 0 {
            theme::semibold(13.)
        } else {
            theme::ui(12.5)
        };
        sk.text_clip(
            text_x,
            cy,
            (text_rect.right() - text_x - 4.).max(18.),
            label,
            font,
            if selected {
                p.accent
            } else if expanded || depth == 0 {
                p.text
            } else {
                p.text2
            },
        );
    }
    if let Some(bar) = marker {
        sk.painter().with_clip_rect(r).rect_filled(bar, 0, p.mark);
    }
    if let Some((path, open)) = toggle {
        if open {
            app.pv.expanded.remove(&path);
        } else {
            app.pv.expanded.insert(path);
        }
    }
    if let Some(path) = navigate {
        enter_dir(app, path);
    }
}

// Paths are sorted by component when the directory page arrives. A collapsed
// branch hides its descendants while retaining their own expansion state.
pub(super) fn tree_rows<'a>(
    dirs: &'a [String],
    expanded: &std::collections::HashSet<String>,
) -> Vec<(&'a str, usize, bool)> {
    let mut rows = vec![("", 0, !dirs.is_empty())];
    if !expanded.contains("") {
        return rows;
    }
    let mut open_depth = 0;
    for (idx, path) in dirs.iter().enumerate() {
        let depth = path.matches('/').count() + 1;
        if depth > open_depth + 1 {
            continue;
        }
        let children = dirs.get(idx + 1).is_some_and(|next| {
            next.strip_prefix(path.as_str())
                .is_some_and(|tail| tail.starts_with('/'))
        });
        rows.push((path.as_str(), depth, children));
        open_depth = if expanded.contains(path) {
            depth
        } else {
            depth - 1
        };
    }
    rows
}

// ---------------------------------------------------------------------------
// 中：列表 / 网格
// ---------------------------------------------------------------------------

/// 某个目录下的直接子项：目录名 + 文件行
/// 当前目录的直接子项：子目录（扫描时已排好序）+ 已加载的文件页。
pub(super) fn rows_of(app: &App, _dir: &str) -> (Vec<String>, Vec<Row>) {
    let dirs = app.pv.subdirs.clone();
    let files = app
        .pv
        .visible_items()
        .iter()
        .map(|it| Row {
            name: it.name.clone(),
            size: it.size,
            mtime: it.mtime,
        })
        .collect();
    (dirs, files)
}
