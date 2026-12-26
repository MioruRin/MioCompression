use super::*;

/// 目录栏自行处理方向键。编辑器、选择器和确认框打开时，文件区不抢按键。
pub(super) fn shortcuts(app: &mut App, ctx: &mioui::Context) {
    use mioui::{Key, Modifiers};
    if super::super::commands::editing(ctx)
        || ctx.memory(|m| m.any_popup_open())
        || app.pv.menu.is_some()
        || app.pv.rename.is_some()
        || app.desk.close_prompt
        || app.pv.applying.is_some()
        || app.ui.pick_job.is_some()
        || app.ui.pickq.is_some()
    {
        return;
    }
    let pressed = |m: Modifiers, k: Key| super::super::commands::take_key(ctx, m, k);
    if app.pv.staged.is_empty() && pressed(Modifiers::CTRL, Key::O) {
        app.pick(PendingPick::PreviewOpen);
    } else if app.pv.failed() {
        if app.pv.staged.is_empty() && pressed(Modifiers::NONE, Key::F5) {
            retry_read(app);
        }
    } else if pressed(Modifiers::NONE, Key::Escape) {
        app.pv.sel.clear();
        app.pv.anchor = None;
    } else if !app.pv.dir.is_empty()
        && app.pv.hits.is_none()
        && pressed(Modifiers::NONE, Key::Backspace)
    {
        enter_dir(
            app,
            app.pv
                .dir
                .rsplit_once('/')
                .map(|v| v.0)
                .unwrap_or("")
                .to_owned(),
        );
    } else if pressed(Modifiers::CTRL, Key::A) {
        app.pv.sel = app
            .pv
            .visible_items()
            .iter()
            .filter(|it| !it.is_dir)
            .map(|it| it.name.clone())
            .collect();
        app.pv.anchor = app.pv.sel.first().cloned();
        if !app.pv.sel.is_empty() {
            app.pv.toast.post(
                format!("已选当前列表中的 {} 个文件", app.pv.sel.len()),
                false,
            );
        }
    } else if app.pv.sel.len() == 1 {
        if pressed(Modifiers::NONE, Key::Enter) {
            Action::Open.run(app, ctx);
        } else if pressed(Modifiers::NONE, Key::F2) {
            Action::Rename.run(app, ctx);
        }
    }
}

pub(super) fn handle_row(
    app: &mut App,
    name: &str,
    is_dir: bool,
    resp: &mioui::Response,
    i: usize,
    dirs: &[String],
) {
    let ctx = resp.ctx.clone();
    if resp.clicked() {
        let (ctrl, shift) = ctx.input(|inp| (inp.modifiers.command, inp.modifiers.shift));
        if shift {
            if let Some(a) = app.pv.anchor.as_ref().and_then(|a| order_index(app, a)) {
                let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
                app.pv.sel.clear();
                for k in lo..=hi {
                    if let Some(n) = name_at(app, k, dirs) {
                        app.pv.sel.push(n);
                    }
                }
            } else {
                app.pv.sel = vec![name.to_string()];
                app.pv.anchor = Some(name.to_string());
            }
        } else if ctrl {
            if let Some(pos) = app.pv.sel.iter().position(|n| n == name) {
                app.pv.sel.remove(pos);
            } else {
                app.pv.sel.push(name.to_string());
            }
            app.pv.anchor = Some(name.to_string());
        } else {
            app.pv.sel = vec![name.to_string()];
            app.pv.anchor = Some(name.to_string());
        }
        app.pv.menu = None;
    }
    if resp.secondary_clicked() {
        if !app.pv.sel.iter().any(|n| n == name) {
            app.pv.sel = vec![name.to_string()];
            app.pv.anchor = Some(name.to_string());
        }
        app.pv.menu = ctx.pointer_latest_pos();
    }
    if resp.double_clicked() {
        if is_dir {
            enter_dir(app, name.trim_end_matches('/').to_string());
        } else {
            app.pv_open_item(name.to_string(), &ctx);
        }
    }
    // 拖出：拖到资源管理器 / 别的程序，等于「解压到目标位置」
    if resp.drag_started() {
        let names = if app.pv.sel.iter().any(|n| n == name) {
            app.pv.ordered_sel()
        } else {
            vec![name.to_string()]
        };
        drag_out(app, &ctx, names);
    }
}

fn order_index(app: &App, name: &str) -> Option<usize> {
    let dirs = if app.pv.hits.is_some() {
        &[][..]
    } else {
        app.pv.subdirs.as_slice()
    };
    dirs.iter().position(|d| d == name).or_else(|| {
        app.pv
            .visible_items()
            .iter()
            .position(|f| f.name == name)
            .map(|i| i + dirs.len())
    })
}

fn name_at(app: &App, i: usize, dirs: &[String]) -> Option<String> {
    if i < dirs.len() {
        return Some(dirs[i].clone());
    }
    app.pv
        .visible_items()
        .get(i - dirs.len())
        .map(|f| f.name.clone())
}

/// Archive identity survives sorting, scrolling and view switches.
pub(super) fn item_id(app: &App, name: &str) -> mioui::Id {
    mioui::Id::new(("archive-item", &app.pv.path, &app.pv.dir, name))
}
pub(super) fn paint_card(
    app: &App,
    s: &Sk,
    p: &Pal,
    resp: &mioui::Response,
    name: &str,
    bounds: Rect,
) -> bool {
    let selected = app.pv.sel.iter().any(|n| n == name);
    resp.widget_info(|| {
        mioui::WidgetInfo::selected(
            mioui::WidgetType::SelectableLabel,
            resp.enabled(),
            selected,
            name,
        )
    });
    widgets::Feedback::for_response(resp, selected).paint(
        &s.painter(),
        p,
        bounds,
        widgets::SurfaceRole::Item,
    );
    selected
}
