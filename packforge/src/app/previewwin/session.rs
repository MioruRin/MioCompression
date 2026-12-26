//! 归档会话控制器。统一处理打开、重读、定位和目录分页。
use super::*;
/// 打开某个归档的预览。已开着时只换内容，不重置窗口位置。
pub fn open(app: &mut App, path: PathBuf) {
    open_at(app, path, None)
}
pub(super) fn retry_read(app: &mut App) {
    if let Some(path) = app.pv.path.clone() {
        open(app, path);
    }
}
pub fn open_entry(app: &mut App, path: PathBuf, name: String) {
    open_at(app, path, Some(name))
}
fn open_at(app: &mut App, path: PathBuf, target: Option<String>) {
    if !path.is_file() {
        if app.pv.open && app.pv.path.as_ref() == Some(&path) {
            app.pv
                .toast
                .post("原文件已移动或无法访问，请打开其他文件".into(), true);
        } else {
            app.toast("请选择可访问的归档文件", true);
        }
        return;
    }
    if app.pv.open && (!app.pv.staged.is_empty() || app.pv.applying.is_some()) {
        app.toast("请先在预览窗口应用或放弃现有改动", true);
        return;
    }
    app.pv.drag = None;
    let was = app.pv.open;
    if tabs::prepare(app, &path) && target.is_none() {
        return;
    }
    app.pv.entry_labels.clear();
    app.pv.settled_style = None;
    app.pv.focus_requested = was;
    app.pv.editable = app.pv.temp.is_none() && mio_services::archives::writable(&path).is_ok();
    app.pv.enter_wrapper = target.is_none();
    app.pv.target = target;
    app.pv.reveal_row = Some(0);
    app.pv.name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    // 目录按页读：打开只取根目录第一页，滚动到底再取下一页
    app.pv.data = preview::Preview::List {
        items: Vec::new(),
        files: 0,
        bytes: 0,
        more: false,
    };
    app.pv.path = Some(path);
    app.pv.dir.clear();
    app.pv.subdirs = Default::default();
    // 新归档：树只展开根，别把上一个包留下的展开状态带过来
    app.pv.expanded.clear();
    app.pv.expanded.insert(String::new());
    app.pv.rows = Default::default();
    app.pv.dirs_all.clear();
    app.pv.dir_files = 0;
    app.pv.dir_bytes = 0;
    app.pv.dir_more = false;
    app.pv.dir_rx = None;
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.peek = None;
    app.pv.peek_name = None;
    app.pv.tex.clear();
    app.pv.sys.clear();
    app.pv.queue.clear();
    app.pv.queued.clear();
    app.pv.tried.clear();
    app.pv.texts.clear();
    app.pv.loading = None;
    app.pv.open_rx = None;
    app.pv.menu = None;
    app.pv.toast = Default::default();
    // 新开一个归档：旧归档的暂存改动不能带过来
    app.pv.staged.clear();
    app.pv.apply_rx = None;
    app.pv.applying = None;
    app.pv.rename = None;
    app.pv.query.clear();
    app.pv.filters = Default::default();
    app.pv.extensions = Default::default();
    app.pv.search_token = Default::default();
    app.pv.search_rx = None;
    app.pv.hits = None;
    app.pv.open = true;
    if let Some(name) = app.pv.target.as_ref() {
        let parent = name.rsplit_once('/').map(|x| x.0).unwrap_or("").to_owned();
        enter_dir(app, parent);
    } else {
        request_dir(app, 0);
    }
    if !was {
        app.pv.placed = false;
        app.pv.hwnd = None;
    }
}

/// 取当前目录的一页。`offset == 0` 就是重进目录 / 首次打开。
pub(super) fn request_dir(app: &mut App, offset: usize) {
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let dir = app.pv.dir.clone();
    // 头加密 7z 必须带密码才能读到文件表；空密码就让后台回 Locked
    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    app.pv.dir_rx = Some(mio_services::archives::page(
        path,
        dir,
        offset,
        pw,
        crate::app::wake(&app.sys.wake),
    ));
}

/// 进入某个目录：清掉上一目录的选择与已加载页，再取第一页。
pub(super) fn enter_dir(app: &mut App, dir: String) {
    app.pv.dir = dir;
    app.pv.reveal_row = Some(0);
    app.pv.expand_current();
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.menu = None;
    // 换目录就退出搜索：结果列表是整棵树的扁平视图，留在上面会和目录内容打架
    app.pv.query.clear();
    app.pv.filters = Default::default();
    app.pv.hits = None;
    app.pv.search_token = Default::default();
    app.pv.search_rx = None;
    app.pv.subdirs = Default::default();
    app.pv.rows = Default::default();
    app.pv.dir_files = 0;
    app.pv.dir_bytes = 0;
    app.pv.dir_more = false;
    app.pv.dir_rx = None;
    app.pv.queue.clear();
    app.pv.queued.clear();
    app.pv.peek = None;
    app.pv.peek_name = None;
    request_dir(app, 0);
}

pub(in crate::app) fn protect(app: &mut App, quit: bool) -> bool {
    if !app.pv.open {
        return false;
    }
    if app.pv.applying.is_some() {
        app.pv.toast.post("写入中，请稍候".into(), false);
        return true;
    }
    if app.pv.staged.is_empty() {
        return false;
    }
    app.work.close_prompt = true;
    app.work.quit |= quit;
    true
}
pub(super) fn close(app: &mut App) {
    if protect(app, false) {
        return;
    }
    app.work.close_prompt = false;
    app.work.after_apply = false;
    app.tabs = Default::default();
    app.pv.release_archive(&app.ui.prefs);
}

pub(super) enum CloseIntent {
    Save,
    Discard,
    Resume,
}
impl CloseIntent {
    pub(super) fn submit(self, app: &mut App, ctx: &mioui::Context) {
        if !app.work.close_prompt || app.pv.applying.is_some() {
            return;
        }
        app.work.close_prompt = false;
        match self {
            Self::Save => {
                apply_changes(app, ctx);
                app.work.after_apply = app.pv.applying.is_some();
                if !app.work.after_apply {
                    app.work.quit = false;
                }
            }
            Self::Discard => {
                app.pv.unstage_all();
                close(app);
            }
            Self::Resume => app.work.quit = false,
        }
    }
}
