//! Archive-specific wording and actions. Artwork and layout live in MioUI.
use super::*;

pub fn archive_failure(
    ui: &Ui,
    p: &Pal,
    bounds: Rect,
    reason: &str,
    is_executable: bool,
) -> [Response; 2] {
    let (title, description) = match reason {
        crate::preview::UNKNOWN_FORMAT => (
            "无法识别归档格式",
            if is_executable {
                "请选择压缩包或自解压文件，普通程序无法在这里浏览。"
            } else {
                "这个文件可能不是压缩包，或使用了暂不支持的格式。"
            },
        ),
        "" => ("无法读取归档", "请检查文件是否可用，然后重新读取。"),
        message => ("无法读取归档", message),
    };
    let [open, retry] = controls::Recovery {
        art: Paper::Unknown,
        title,
        description,
        primary: ("打开其他文件", Ic::Folder),
        secondary: ("重新读取", Ic::Refresh),
    }
    .show(ui, p, bounds);
    [
        open.on_hover_text("打开其他文件   Ctrl+O"),
        retry.on_hover_text("重新读取   F5"),
    ]
}
