//! Shared extraction destination description.
use super::*;
use engine::conflicts::Route;
pub(crate) fn destination(app: &App) -> String {
    let path = app.resolve_out();
    if app.ui.page == Page::Compress {
        return path.join(app.out_file_name()).display().to_string();
    }
    match app.desk.route(app.list().len() > 1) {
        Route::SourceFolders => "各压缩包所在目录下的同名文件夹".into(),
        Route::SourceSmart => "各归档所在目录（智能整理）".into(),
        Route::Sources => "各归档所在目录".into(),
        Route::Folders if app.list().len() == 1 => path
            .join(engine::archive::base_stem(&app.list()[0]))
            .display()
            .to_string(),
        Route::Folders => format!("{}  ·  各自同名文件夹", path.display()),
        Route::Direct | Route::Smart => path.display().to_string(),
    }
}

pub(super) struct OutputTarget {
    pub per_source: bool,
    pub smart: bool,
    pub label: String,
    pub path: String,
}
impl App {
    pub(super) fn output_target(&self) -> OutputTarget {
        let ext = self.ui.page == Page::Extract;
        let many = self.list().len() > 1;
        let route = self.desk.route(many);
        let label = destination(self);
        let path = if ext && ((route.creates_folder() && many) || route.smart()) {
            self.resolve_out().display().to_string()
        } else {
            label.clone()
        };
        OutputTarget {
            per_source: ext && route.per_source(),
            smart: route.smart(),
            label,
            path,
        }
    }
    pub(super) fn password_save_changed(&mut self) {
        if self.pw.save_pw && self.pw.save_note.is_empty() {
            self.pw.save_note = self
                .list()
                .first()
                .map(|v| engine::archive::base_stem(v))
                .unwrap_or_default();
        }
    }
}
