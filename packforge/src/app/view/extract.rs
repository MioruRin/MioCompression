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
