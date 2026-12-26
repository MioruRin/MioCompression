use super::*;
pub(super) use mio_services::archives::Pending;
/// 拖出：先把选中的文件解到临时目录（拖放只能指向真实存在的文件），
/// 再交给系统拖放；拖到资源管理器 / 别的程序就相当于「解压到目标位置」。
pub(super) fn drag_out(app: &mut App, ctx: &mioui::Context, names: Vec<String>) {
    if app.pv.applying.is_some() || app.pv.drag.is_some() {
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let files: Vec<String> = names
        .into_iter()
        .filter(|n| {
            !n.is_empty()
                && !app.pv.subdirs.iter().any(|d| d == n)
                && !app.pv.rows.iter().any(|it| it.is_dir && &it.name == n)
        })
        .collect();
    if files.is_empty() {
        app.pv
            .toast
            .post("请进入文件夹，选择要拖出的文件".into(), true);
        return;
    }

    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    app.pv.drag = Some(Pending::start(path, files, pw, crate::app::wake(ctx)));
}
pub(super) fn poll(app: &mut App, ctx: &mioui::Context) {
    let Some(job) = &app.pv.drag else { return };
    if ctx.input(|i| {
        !i.pointer.primary_down() || i.pointer.any_released() || i.key_pressed(mioui::Key::Escape)
    }) {
        app.pv.drag = None;
        return;
    }
    let Some(result) = job.poll() else { return };
    app.pv.drag = None;
    match result {
        Ok(data) => {
            use mioui::extensions::DragResult;
            let result = app
                .sys
                .file_drag
                .as_ref()
                .map_or(DragResult::Unsupported, |service| {
                    service.copy(&app.pv.hwnd.unwrap_or(0), &data.files)
                });
            match result {
                DragResult::Copied => app.pv.transferred = Some(data.directory),
                DragResult::Cancelled => (),
                DragResult::Unsupported => app.pv.toast.post("当前环境不支持拖出文件".into(), true),
                DragResult::Rejected => {
                    app.pv.toast.post("拖出失败：系统没有接受拖放".into(), true)
                }
            }
        }
        Err(e) => app.pv.toast.post(e, true),
    }
    ctx.request_repaint();
}
