//! Shared extraction destination description.
use super::*;
use engine::conflicts::Route;
pub(super) fn destination(app: &App) -> String {
    let path = app.resolve_out();
    if app.ui.page == Page::Compress {
        return path.join(app.out_file_name()).display().to_string();
    }
    match app.desk.route {
        Route::Sources => "各归档所在目录".into(),
        Route::Folders if app.list().len() == 1 => path
            .join(engine::archive::base_stem(&app.list()[0]))
            .display()
            .to_string(),
        Route::Folders => format!("{}  /  各自同名文件夹", path.display()),
        Route::Smart => format!("{}  /  自动整理", path.display()),
        Route::Direct => path.display().to_string(),
    }
}
