use super::*;

use egui::Key;
use widgets::{TreeAction, TreeNode};

/// 目录折起时保留正在浏览的位置，选中其最深的可见祖先。
fn visible_index(rows: &[(&str, usize, bool)], path: &str) -> usize {
    rows.iter()
        .rposition(|&(name, _, _)| {
            name == path || path.strip_prefix(name).is_some_and(|s| s.starts_with('/'))
        })
        .unwrap_or(0)
}

fn keyboard(
    rows: &[(&str, usize, bool)],
    active: usize,
    open: bool,
    key: Key,
) -> Option<(usize, TreeAction)> {
    let (_, depth, branch) = rows[active];
    let i = match key {
        Key::ArrowUp => active.checked_sub(1)?,
        Key::ArrowDown if active + 1 < rows.len() => active + 1,
        Key::Home => 0,
        Key::End => rows.len() - 1,
        Key::ArrowLeft if branch && open => return Some((active, TreeAction::Toggle)),
        Key::ArrowLeft => rows[..active].iter().rposition(|r| r.1 < depth)?,
        Key::ArrowRight if branch && !open => return Some((active, TreeAction::Toggle)),
        Key::ArrowRight if branch && active + 1 < rows.len() => active + 1,
        Key::Enter => active,
        _ => return None,
    };
    Some((i, TreeAction::Open))
}

pub(super) fn draw_side(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let rows = tree_rows(&app.pv.dirs_all, &app.pv.expanded);
    let active = visible_index(&rows, &app.pv.dir);
    let id = sk.ui.id().with(("tree-focus", &app.pv.path));
    let focus = sk.ui.interact(r, id, Sense::focusable_noninteractive());
    let state = id.with("position");
    let pos = (active, app.pv.dir.clone());
    let reveal = sk.ui.data_mut(|d| {
        let changed = d.get_temp::<(usize, String)>(state).as_ref() != Some(&pos);
        if changed {
            d.insert_temp(state, pos);
        }
        changed.then_some(active)
    });
    let mut chosen = None;
    if focus.has_focus() && app.pv.menu.is_none() && !sk.ui.memory(|m| m.any_popup_open()) {
        sk.ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        if let Some(key) = sk.ui.input_mut(|i| {
            [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::Home,
                Key::End,
                Key::Enter,
            ]
            .into_iter()
            .find(|&k| i.consume_key(egui::Modifiers::NONE, k))
        }) {
            chosen = keyboard(&rows, active, app.pv.expanded.contains(rows[active].0), key);
        }
    }
    // 根节点始终可达，滚动时只裁切子目录。
    let h = widgets::TREE_ROW_H;
    let root = r.with_max_y(r.top() + h);
    let body = r.with_min_y(root.bottom());
    let children = sk.scroll_rows(
        body,
        rows.len() - 1,
        h,
        "pv-dirs",
        reveal.map(|i| i.saturating_sub(1)),
    );
    let visible = std::iter::once((0, root))
        .chain(children.into_iter().map(|(i, r)| (i + 1, r)))
        .collect::<Vec<_>>();
    let places = widgets::flow(
        sk.ui,
        ("tree", &app.pv.path),
        rows.len(),
        visible.iter().map(|(i, _)| (*i, rows[*i].0)),
    );
    for ((i, row), place) in visible.into_iter().zip(places) {
        let mut child = sk
            .ui
            .new_child(egui::UiBuilder::new().id_salt(rows[i].0).max_rect(row));
        if i > 0 {
            child.shrink_clip_rect(body);
        }
        let row = place.apply(&mut child, row);
        let (path, depth, children) = rows[i];
        let node = TreeNode {
            path,
            depth,
            label: if depth == 0 {
                &app.pv.name
            } else {
                preview::base_of(path)
            },
            expanded: children.then(|| app.pv.expanded.contains(path)),
            current: i == active,
            focused: i == active && focus.has_focus(),
        };
        if let Some(action) = widgets::tree_item(&mut child, p, row, node) {
            focus.request_focus();
            chosen = Some((i, action));
        }
    }
    if let Some((i, action)) = chosen {
        let path = rows[i].0.to_owned();
        match action {
            TreeAction::Toggle => {
                if !app.pv.expanded.remove(&path) {
                    app.pv.expanded.insert(path);
                }
            }
            TreeAction::Open if app.pv.dir != path || app.pv.hits.is_some() => enter_dir(app, path),
            TreeAction::Open if rows[i].2 => {
                app.pv.expanded.insert(path);
                sk.ui.data_mut(|d| d.remove::<(usize, String)>(state));
            }
            TreeAction::Open => {}
        }
        sk.ui.ctx().request_repaint();
    }
}

#[test]
fn keyboard_traverses_visible_branches_only() {
    let rows = [
        ("", 0, true),
        ("a", 1, true),
        ("a/b", 2, false),
        ("ab", 1, false),
    ];
    assert_eq!(visible_index(&rows, "a/b/deep"), 2);
    assert_eq!(visible_index(&rows, "ab/c"), 3);
    assert_eq!(visible_index(&rows, "abc"), 0);
    assert_eq!(
        keyboard(&rows, 1, false, Key::ArrowRight),
        Some((1, TreeAction::Toggle))
    );
    assert_eq!(
        keyboard(&rows, 1, true, Key::ArrowRight),
        Some((2, TreeAction::Open))
    );
    assert_eq!(
        keyboard(&rows, 2, false, Key::ArrowLeft),
        Some((1, TreeAction::Open))
    );
    assert_eq!(keyboard(&rows, 3, false, Key::ArrowDown), None);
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
