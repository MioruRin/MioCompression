use super::*;

pub(super) fn handle_row(
    app: &mut App,
    name: &str,
    is_dir: bool,
    resp: &egui::Response,
    i: usize,
    dirs: &[String],
) {
    let ctx = resp.ctx.clone();
    resp.clone().on_hover_text(name);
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
    let (dirs_v, files) = rows_of(app, &app.pv.dir);
    if let Some(i) = dirs_v.iter().position(|d| d == name) {
        return Some(i);
    }
    files
        .iter()
        .position(|f| f.name == name)
        .map(|i| i + dirs_v.len())
}

fn name_at(app: &App, i: usize, dirs: &[String]) -> Option<String> {
    if i < dirs.len() {
        return Some(dirs[i].clone());
    }
    let (_, files) = rows_of(app, &app.pv.dir);
    files.get(i - dirs.len()).map(|f| f.name.clone())
}
