use super::*;
/// 视觉检查专用（仅 shot 版）：直接进到某个子目录，便于比对面包屑与树。
#[cfg(feature = "shot")]
pub(in crate::app) fn shot_enter(app: &mut App, dir: String) {
    enter_dir(app, dir);
}

/// 视觉检查专用（仅 shot 版）：同步读完根目录再截图，避免截到“正在读取”。
#[cfg(feature = "shot")]
pub(in crate::app) fn shot_load(app: &mut App) {
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let data = preview::load_pw(&path, None);
    if let preview::Preview::List {
        items,
        files,
        bytes,
        more,
    } = &data
    {
        app.pv.dir_files = *files;
        app.pv.dir_bytes = *bytes;
        app.pv.dir_more = *more;
        app.pv.subdirs = items
            .iter()
            .filter(|i| i.is_dir)
            .map(|i| i.name.clone())
            .collect::<Vec<_>>()
            .into();
        app.pv.dirs_all = items
            .iter()
            .filter(|i| i.is_dir)
            .map(|i| i.name.clone())
            .collect();
    }
    app.pv.data = data;
    app.pv.expanded.insert(String::new());
}

/// 视觉检查专用（仅 shot 版）：铺几条暂存改动，让底部暂存条与划线状态能截图。
#[cfg(feature = "shot")]
pub(in crate::app) fn stage_demo(app: &mut App, n: usize) {
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let preview::Preview::List { items, .. } = preview::load_pw(&path, None) else {
        return;
    };
    let names: Vec<String> = items
        .into_iter()
        .filter(|i| !i.is_dir)
        .map(|i| i.name)
        .collect();
    for name in names.iter().skip(1).take(n) {
        app.pv.stage(Change::Delete(name.clone()));
    }
    if let Some(first) = names.first() {
        app.pv.stage(Change::Rename {
            from: first.clone(),
            to: format!("renamed-{}", preview::base_of(first)),
        });
    }
}

pub(super) fn prepare(app: &mut App, ctx: &mioui::Context) {
    if !app.pv.placed && std::env::var_os("MIO_WAIT_CONTENT").is_some() {
        if std::env::var_os("MIO_GRID").is_some() {
            app.pv.grid = true;
        }
        if std::env::var_os("MIO_LIST").is_some() {
            app.pv.grid = false;
        }
        if let Ok(query) = std::env::var("MIO_SEARCH") {
            app.pv.query = query;
            app.pv.filters.expanded = true;
            start_search(app, ctx);
        }
        for _ in 0..300 {
            pump(app, ctx);
            if app.pv.hits.is_some() && app.pv.sel.is_empty() {
                if let Some(first) = app.pv.visible_items().first() {
                    app.pv.sel = vec![first.name.clone()];
                }
            }
            if app.pv.dir_rx.is_none() && app.pv.search_rx.is_none() && app.pv.sel.is_empty()
                || app.pv.peek.is_some()
                || !app.pv.tex.is_empty()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Ok(names) = std::env::var("MIO_PV_SELECTION") {
            app.pv.sel = names
                .split(';')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }
}
