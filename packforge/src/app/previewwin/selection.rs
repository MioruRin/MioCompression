use super::*;

/// 目录栏自行处理方向键。编辑器、选择器和确认框打开时，文件区不抢按键。
pub(super) fn shortcuts(app: &mut ArchiveScreen, ctx: &mioui::Context) {
    use mioui::{Key, Modifiers};
    if super::super::commands::editing(ctx)
        || ctx.memory(|m| m.any_popup_open())
        || app.menu_position().is_some()
        || app.renaming()
        || app.close_prompt()
        || app.applying().is_some()
        || app.picking()
        || app.pick_pending()
    {
        return;
    }
    let pressed = |m: Modifiers, k: Key| super::super::commands::take_key(ctx, m, k);
    if app.staged().is_empty() && pressed(Modifiers::CTRL, Key::O) {
        app.pick(PendingPick::PreviewOpen);
    } else if app.failed() {
        if app.staged().is_empty() && pressed(Modifiers::NONE, Key::F5) {
            app.retry_read();
        }
    } else if pressed(Modifiers::NONE, Key::Escape) {
        app.sel_mut().clear();
        *app.anchor_mut() = None;
    } else if !app.dir().is_empty()
        && app.hits().is_none()
        && pressed(Modifiers::NONE, Key::Backspace)
    {
        app.enter(
            app.dir()
                .rsplit_once('/')
                .map(|v| v.0)
                .unwrap_or("")
                .to_owned(),
        );
    } else if pressed(Modifiers::CTRL, Key::A) {
        *app.sel_mut() = app
            .visible_items()
            .iter()
            .filter(|it| !it.is_dir)
            .map(|it| it.name.clone())
            .collect();
        *app.anchor_mut() = app.sel().first().cloned();
        if !app.sel().is_empty() {
            let count = app.sel().len();
            app.toast_mut()
                .post(format!("已选当前列表中的 {} 个文件", count), false);
        }
    } else if app.sel().len() == 1 {
        if pressed(Modifiers::NONE, Key::Enter) {
            app.run(Action::Open, ctx);
        } else if pressed(Modifiers::NONE, Key::F2) {
            app.run(Action::Rename, ctx);
        }
    }
}

pub(super) fn handle_row(
    app: &mut ArchiveScreen,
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
            if let Some(a) = app.anchor().as_ref().and_then(|a| order_index(app, a)) {
                let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
                app.sel_mut().clear();
                for k in lo..=hi {
                    if let Some(n) = name_at(app, k, dirs) {
                        app.sel_mut().push(n);
                    }
                }
            } else {
                *app.sel_mut() = vec![name.to_string()];
                *app.anchor_mut() = Some(name.to_string());
            }
        } else if ctrl {
            if let Some(pos) = app.sel().iter().position(|n| n == name) {
                app.sel_mut().remove(pos);
            } else {
                app.sel_mut().push(name.to_string());
            }
            *app.anchor_mut() = Some(name.to_string());
        } else {
            *app.sel_mut() = vec![name.to_string()];
            *app.anchor_mut() = Some(name.to_string());
        }
        *app.menu_mut() = None;
    }
    if resp.secondary_clicked() {
        if !app.sel().iter().any(|n| n == name) {
            *app.sel_mut() = vec![name.to_string()];
            *app.anchor_mut() = Some(name.to_string());
        }
        *app.menu_mut() = ctx.pointer_latest_pos();
    }
    if resp.double_clicked() {
        if is_dir {
            app.enter(name.trim_end_matches('/').to_string());
        } else {
            app.pv_open_item(name.to_string(), &ctx);
        }
    }
    // 拖出：拖到资源管理器 / 别的程序，等于「解压到目标位置」
    if resp.drag_started() {
        let names = if app.sel().iter().any(|n| n == name) {
            app.ordered_sel()
        } else {
            vec![name.to_string()]
        };
        app.drag(&ctx, names);
    }
}

fn order_index(app: &ArchiveScreen, name: &str) -> Option<usize> {
    let dirs = if app.hits().is_some() {
        &[][..]
    } else {
        app.subdirs().as_slice()
    };
    dirs.iter().position(|d| d == name).or_else(|| {
        app.visible_items()
            .iter()
            .position(|f| f.name == name)
            .map(|i| i + dirs.len())
    })
}

fn name_at(app: &ArchiveScreen, i: usize, dirs: &[String]) -> Option<String> {
    if i < dirs.len() {
        return Some(dirs[i].clone());
    }
    app.visible_items()
        .get(i - dirs.len())
        .map(|f| f.name.clone())
}

/// Archive identity survives sorting, scrolling and view switches.
pub(super) fn item_id(app: &ArchiveScreen, name: &str) -> mioui::Id {
    mioui::Id::new(("archive-item", app.path(), app.dir(), name))
}
pub(super) fn paint_card(
    app: &ArchiveScreen,
    s: &Sk,
    p: &Pal,
    resp: &mioui::Response,
    name: &str,
    bounds: Rect,
) -> bool {
    let selected = app.sel().iter().any(|n| n == name);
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
