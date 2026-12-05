#![cfg_attr(
    all(not(debug_assertions), not(feature = "console")),
    windows_subsystem = "windows"
)]
// egui 大量使用 `impl Into<f32>` 参数，浮点字面量回退到 f32 是预期行为
#![allow(float_literal_f32_fallback)]

mod app;
mod assoc;
mod cli;
mod engine;
mod icons;
mod menu;
mod prefs;
mod preview;
mod theme;
mod vault;
mod layout;
mod sysdlg;
mod widgets;
mod winfx;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // 本程序以 GUI 子系统链接（双击不弹黑框），但带参数运行时需要能打印到终端：
    // 主动附加到父进程的控制台，让 --selftest / --list / --extract 的输出可见。
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        crate::winfx::attach_parent_console();
    }

    // 命令行任务（图标 / 关联 / 菜单 / 自检 / 解压）：处理完就退出，不开窗口
    if cli::handle() {
        return Ok(());
    }

    // 视觉回归测试用：允许通过环境变量指定窗口尺寸（仅在 shot 特性下编译）
    #[cfg(feature = "shot")]
    let (w, h) = (env_f32("MIO_W").unwrap_or(1180.0), env_f32("MIO_H").unwrap_or(820.0));
    #[cfg(not(feature = "shot"))]
    let (w, h) = (1180.0, 820.0);

    // 不要系统标题栏：标题、拖拽、窗口按钮都由界面自己画，导航栏和内容区的底色
    // 才能一直通到窗口顶端。
    //
    // **不要开 with_transparent**：窗口带 per-pixel alpha 之后，GL 画面没覆盖到的
    // 边缘会露出窗口类的默认背景刷——失焦（比如弹出系统文件对话框）时 DWM 重画，
    // 四周就出现一圈 8px 的纯白。圆角由 `winfx::prepare` 的
    // DWMWA_WINDOW_CORNER_PREFERENCE 负责，不依赖透明。
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([w, h])
            .with_min_inner_size([980.0, 660.0])
            .with_decorations(false)
            .with_transparent(false)
            .with_title("MioCompression · 压缩工坊")
            .with_icon(std::sync::Arc::new(app_icon())),
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "MioCompression",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

#[cfg(feature = "shot")]
fn env_f32(key: &str) -> Option<f32> {
    std::env::var(key).ok().and_then(|v| v.parse().ok())
}

/// 应用图标：角色图（128×128 裸 RGBA，圆角与描边已在生成时烘进 alpha 通道）。
///
/// 这是品牌本体：界面 logo、任务栏图标、窗口图标、右键菜单包图标全部取自同一份，
/// 任何一处另起炉灶都会让「同一个软件」看起来像两个。
pub fn logo_data() -> &'static [u8] {
    include_bytes!("../res/logo.rgba")
}

pub const LOGO_SIZE: usize = 128;

/// `egui::IconData`（winit 要求未预乘的 RGBA）
fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: logo_data().to_vec(),
        width: LOGO_SIZE as u32,
        height: LOGO_SIZE as u32,
    }
}
