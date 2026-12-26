#![cfg_attr(
    all(not(debug_assertions), not(feature = "console")),
    windows_subsystem = "windows"
)]
// mioui 大量使用 `impl Into<f32>` 参数，浮点字面量回退到 f32 是预期行为
#![allow(float_literal_f32_fallback)]

mod app;
use mio_services::{engine, preview, shellicon, units, update, vault};
#[cfg(test)]
mod sfx_test;
use mio_services::{assoc, cli, icons};
mod layout;
mod material;
mod platform;
mod prefs;
mod theme;
mod widgets;
mod winfx;

#[cfg(feature = "shot")]
#[path = "../shared/capture.rs"]
mod capture;

fn install_extractor() {
    engine::sfx::install(include_bytes!("../sfx/target/release/mio-sfx.exe"));
}
fn main() -> mioui::desktop::Result<()> {
    install_extractor();
    // 上次异常退出可能留下分卷合并的临时文件，先清掉过期的
    crate::engine::archive::clean_volume_cache();
    // 本程序以 GUI 子系统链接（双击不弹黑框），但带参数运行时需要能打印到终端：
    // 主动附加到父进程的控制台，让 --selftest / --list / --extract 的输出可见。
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        crate::winfx::attach_parent_console();
    }

    // 命令行任务（图标 / 关联 / 菜单 / 自检 / 解压）：处理完就退出，不开窗口。
    // `--open` / `--compress` 不归这里管：它们走快捷模式，只开任务窗口（见下）
    if cli::handle() {
        crate::engine::archive::clear_volume_cache();
        return Ok(());
    }

    // 视觉回归测试用：允许通过环境变量指定窗口尺寸（仅在 shot 特性下编译）
    #[cfg(feature = "shot")]
    let (w, h) = (
        env_f32("MIO_W").unwrap_or(1180.0),
        env_f32("MIO_H").unwrap_or(820.0),
    );
    #[cfg(not(feature = "shot"))]
    let (w, h) = (1180.0, 820.0);

    // 快捷模式：右键菜单 / 双击关联文件 / 拖到 exe 上拉起时不出主界面，
    // 根窗口直接就是任务窗口（标题、尺寸、无边框都按任务窗口的来）。
    let quick = app::startup_args().0.is_some() || app::hooks::quick().is_some();
    let prefs = crate::prefs::Prefs::load();
    let viewport = if quick || app::hooks::task_root() {
        app::taskwin::root_viewport(&prefs)
    } else {
        #[allow(unused_mut)]
        let mut vp = mioui::ViewportBuilder::default()
            .with_inner_size([w, h])
            .with_min_inner_size([760.0, 580.0])
            .with_decorations(false)
            .with_transparent(false)
            .with_title("MioCompression · 压缩工坊")
            .with_icon(std::sync::Arc::new(app_icon()));
        // 恢复上次的位置与大小（夹到最小尺寸）。截图模式下用 MIO_W / MIO_H 指定尺寸时跳过，
        // 免得本机偏好把回归截图的窗口大小改掉
        #[cfg(feature = "shot")]
        let no_restore = std::env::var("MIO_W").is_ok() || std::env::var("MIO_H").is_ok();
        #[cfg(not(feature = "shot"))]
        let no_restore = false;
        if !no_restore {
            if let Some([x, y, sw, sh]) = prefs.main_geom {
                vp = vp
                    .with_position([x as f32, y as f32])
                    .with_inner_size([(sw as f32).max(760.0), (sh as f32).max(580.0)]);
            }
        }
        vp
    };

    // 不要系统标题栏：标题、拖拽、窗口按钮都由界面自己画，导航栏和内容区的底色
    // 才能一直通到窗口顶端。
    //
    // 系统材质由 DWM 提供，原生合成面使用预乘透明度。
    let start = |graphics| {
        mio_platform::run(
            "MioCompression",
            viewport.clone(),
            graphics,
            platform::extensions(),
            |cc| {
                let ports = cc
                    .extensions
                    .get::<platform::Ports>()
                    .ok_or("缺少桌面服务")?
                    .clone();
                Ok(Box::new(app::App::new(cc, ports)))
            },
        )
    };
    let mut r = start(prefs.graphics);
    // 严格模式只在创建设备失败、尚未创建事件循环时询问一次。
    // 运行中的任务和命令行参数绝不因重试重复执行。
    if prefs.graphics.mode == mioui::render::Acceleration::Hardware
        && r.as_ref()
            .is_err_and(|e| e.is::<mioui::desktop::GraphicsStartupError>())
        && platform::confirm_software()
    {
        r = start(mioui::render::Options {
            mode: mioui::render::Acceleration::Software,
            adapter: None,
        });
    }
    crate::engine::archive::clear_volume_cache();
    r
}

#[cfg(feature = "shot")]
fn env_f32(key: &str) -> Option<f32> {
    std::env::var(key).ok().and_then(|v| v.parse().ok())
}

/// 应用图标：角色图（128×128 裸 RGBA，圆角与描边已在生成时烘进 alpha 通道）。
///
/// 这是品牌本体：界面 logo、任务栏图标、窗口图标、右键菜单包图标全部取自同一份，
/// 任何一处另起炉灶都会让「同一个软件」看起来像两个。
pub use mio_services::{logo_data, LOGO_SIZE};

/// `mioui::IconData`（winit 要求未预乘的 RGBA）
fn app_icon() -> mioui::IconData {
    mioui::IconData {
        rgba: logo_data().to_vec(),
        width: LOGO_SIZE as u32,
        height: LOGO_SIZE as u32,
    }
}
