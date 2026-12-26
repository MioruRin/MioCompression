use super::*;
use mio_services::archives::{self, rename_target};

/// 归档菜单、工具栏和键盘共用同一套选择语义。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Apply,
    Discard,
    Verify,
    Add,
    Delete,
    Open,
    Extract,
    ExtractHere,
    Rename,
}
impl Action {
    pub(super) fn run(self, app: &mut App, ctx: &mioui::Context) {
        if app.pv.applying.is_some() {
            return;
        }
        match self {
            Self::Apply => apply_changes(app, ctx),
            Self::Discard => app.pv.unstage_all(),
            Self::Verify => {
                if let Some(src) = app.pv.path.clone() {
                    app.task_intent(ctx, crate::app::TaskIntent::VerifyPath(src))
                }
            }
            Self::Add if app.pv.editable => app.pick(PendingPick::PreviewAdd),
            Self::Open if app.pv.sel.len() == 1 => {
                let name = app.pv.sel[0].clone();
                if app.pv.has_selected_dir() {
                    enter_dir(app, name);
                } else {
                    app.pv_open_item(name, ctx);
                }
            }
            _ if app.pv.sel.is_empty() || app.pv.has_selected_dir() => (),
            Self::Extract => app.pick(PendingPick::PreviewExtract),
            Self::ExtractHere => app.pv_extract_here(),
            Self::Delete if app.pv.editable => stage_selected_delete(app),
            Self::Rename if app.pv.editable => begin_rename(app),
            _ => (),
        }
    }
}

/// 把选中项标成待删除。目录按前缀整棵删，和重写时的口径一致。
fn stage_selected_delete(app: &mut App) {
    if !app.pv.editable {
        return;
    }
    let names = app.pv.ordered_sel();
    if names.is_empty() {
        app.pv.toast.post("先选中要删除的文件".into(), true);
        app.pv.menu = None;
        return;
    }
    let n = names.len();
    for name in names {
        app.pv.stage(Change::Delete(name));
    }
    app.pv
        .toast
        .post(format!("已暂存 {n} 个删除 · 点「应用改动」才写入"), false);
    app.pv.menu = None;
}

/// 拖入 / 「添加」选中的文件进当前目录的暂存区。
pub(in crate::app) fn stage_adds(app: &mut App, files: Vec<PathBuf>) {
    if !app.pv.editable || !matches!(app.pv.data, preview::Preview::List { .. }) {
        app.pv.toast.post("当前归档无法添加文件".into(), true);
        return;
    }
    if files.is_empty() {
        return;
    }
    let n = app.pv.staged.add(&app.pv.dir, files);
    app.pv.toast.post(
        format!("已加入暂存 · {n} 个文件 · 点「应用改动」后写入归档"),
        false,
    );
}

/// 归档内某个条目的暂存状态标签。
pub(super) fn staged_mark(app: &App, name: &str) -> Option<&'static str> {
    app.pv.staged.mark(name)
}

fn begin_rename(app: &mut App) {
    if !app.pv.editable
        || app.pv.applying.is_some()
        || app.pv.sel.len() != 1
        || app.pv.has_selected_dir()
    {
        return;
    }
    let from = app.pv.sel[0].clone();
    app.pv.rename = Some(Rename {
        text: preview::base_of(&from).to_string(),
        from,
        bad: false,
    });
}

/// 与其余对话框共用模态遮罩，确认只暂存改名。
pub(super) fn finish_rename(app: &mut App, mut rn: Rename, accept: bool) {
    if accept {
        if let Some(to) = rename_target(&rn.from, &rn.text) {
            if rn.from != to {
                app.pv.stage(Change::Rename { from: rn.from, to });
                app.pv.toast.post("已暂存改名".into(), false);
            }
            return;
        }
        rn.bad = true;
    }
    app.pv.rename = Some(rn);
}

/// 「应用改动」：后台重写归档。成功才清空暂存，失败原文件不动。
pub(super) fn apply_changes(app: &mut App, ctx: &mioui::Context) {
    if app.pv.applying.is_some() {
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let changes: Vec<Change> = app.pv.staged().to_vec();
    if changes.is_empty() {
        return;
    }
    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    let backup = app.ui.prefs.apply_backup;
    app.pv.applying = Some("正在应用改动…".into());
    app.pv.apply_rx = Some(archives::apply(
        path,
        changes,
        pw,
        backup,
        crate::app::wake(ctx),
    ));
}

// ---------------------------------------------------------------------------
// 动作：解压选中项 / 默认程序打开
// ---------------------------------------------------------------------------

impl App {
    /// 「解压到此处」：归档所在目录。只解选中的文件，保留包内结构。
    pub(in crate::app) fn pv_extract_here(&mut self) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let dest = path
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| path.clone());
        self.pv_extract(dest);
    }

    /// 用当前选中项起一次解压任务；目标目录由调用方给。
    pub(in crate::app) fn pv_extract(&mut self, dest: PathBuf) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let names = self.pv.ordered_sel();
        self.extract_selection(path, names, dest);
    }
    pub(in crate::app) fn extract_selection(
        &mut self,
        path: PathBuf,
        names: Vec<String>,
        dest: PathBuf,
    ) {
        if self.busy() {
            self.toast("请等待当前任务完成", true);
            return;
        }
        if names.is_empty() {
            self.pv.toast.post("先选中要解出的文件".into(), true);
            return;
        }
        let opts = self.opt.selected(path, names, dest, &self.pw.password);
        self.begin_job(opts, crate::engine::Mode::Extract);
        self.pv.menu = None;
    }

    /// 双击文件：解到临时目录，再交给系统默认程序。
    pub(in crate::app) fn pv_open_item(&mut self, name: String, ctx: &mioui::Context) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let pw = self.pw.password.clone();
        if matches!(preview::kind_of(&name, false), Kind::Archive) {
            tabs::nested(self, path, name, ctx);
            return;
        }
        self.pv
            .toast
            .post(format!("正在解出 {}…", preview::base_of(&name)), false);
        self.pv.open_rx = Some(archives::open_file(
            path,
            name,
            pw,
            self.sys.services.files.clone(),
            crate::app::wake(ctx),
        ));
    }
}
