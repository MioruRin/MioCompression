#![cfg_attr(
    all(not(debug_assertions), not(feature = "console")),
    windows_subsystem = "windows"
)]
// egui 大量使用 `impl Into<f32>` 参数，浮点字面量回退到 f32 是预期行为
#![allow(float_literal_f32_fallback)]

mod app;
mod assoc;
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
        unsafe {
            // ATTACH_PARENT_PROCESS = -1
            extern "system" {
                fn AttachConsole(dw_process_id: u32) -> i32;
            }
            AttachConsole(0xFFFF_FFFF);
        }
    }

    // 生成归档格式图标：miocompression.exe --make-icons <输出目录>
    if let Some(i) = std::env::args().position(|a| a == "--make-icons") {
        let out = std::env::args().nth(i + 1).unwrap_or_else(|| ".".into());
        if let Err(e) = icons::run(std::path::Path::new(&out)) {
            eprintln!("生成图标失败：{e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    // 文件关联：--register [--no-icons] / --unregister
    if std::env::args().any(|a| a == "--register") {
        let paint = !std::env::args().any(|a| a == "--no-icons");
        match assoc::register(paint) {
            Ok(n) => {
                println!("已注册 {n} 种格式的文件关联");
                println!("  图标目录：{}", assoc::icon_dir().display());
                println!("  提示：Windows 不允许程序静默修改默认打开方式；");
                println!("        如需把某类文件真正交给我们，请在「设置 → 默认应用」里指定。");
            }
            Err(e) => {
                eprintln!("注册失败：{e:#}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--unregister") {
        match assoc::unregister() {
            Ok(()) => println!("已移除全部 MioCompression 关联与右键菜单项"),
            Err(e) => {
                eprintln!("移除失败：{e:#}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    // 右键菜单稀疏包的安装/卸载（界面里也有同样的按钮，这里是给脚本和排查用的）
    if std::env::args().any(|a| a == "--menu-install") {
        match menu::install() {
            Ok(m) => println!("{m}"),
            Err(e) => {
                eprintln!("安装失败：{e:#}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--menu-uninstall") {
        match menu::uninstall() {
            Ok(m) => println!("{m}"),
            Err(e) => {
                eprintln!("卸载失败：{e:#}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    // 控制台模式：miocompression.exe --selftest 验证引擎正确性与吞吐
    if std::env::args().any(|a| a == "--selftest") {
        engine::selftest::run();
        return Ok(());
    }
    // 任务编排路径自检（与界面共用 engine::start）
    if std::env::args().any(|a| a == "--jobtest") {
        engine::selftest::run_job_test();
        return Ok(());
    }
    // 列出归档内容：miocompression.exe --list <归档> [-p 密码]
    let argv: Vec<String> = std::env::args().collect();
    if let Some(i) = argv.iter().position(|a| a == "--list") {
        if let Some(src) = argv.get(i + 1) {
            let pw = argv
                .iter()
                .position(|a| a == "-p")
                .and_then(|j| argv.get(j + 1).cloned());
            if let Err(e) = engine::rar::list(std::path::Path::new(src), pw.as_deref()) {
                eprintln!("✖ {e:#}");
                std::process::exit(1);
            }
            return Ok(());
        }
    }
    // 命令行解压（UAC 提权重跑也走这里）：
    //   MioCompression.exe --extract <归档> [-o 目录] [-p 密码] [--extract <归档2> ...]
    let extract_at: Vec<usize> = argv
        .iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == "--extract")
        .map(|(i, _)| i)
        .collect();
    if !extract_at.is_empty() {
        for (n, &i) in extract_at.iter().enumerate() {
            let end = extract_at.get(n + 1).copied().unwrap_or(argv.len());
            let slice = &argv[i + 1..end];
            let Some(src) = slice.first() else {
                eprintln!("用法: MioCompression.exe --extract <归档路径> [-o 目标目录] [-p 密码]");
                std::process::exit(2);
            };
            let pick = |flag: &str| {
                slice
                    .iter()
                    .position(|a| a == flag)
                    .and_then(|j| slice.get(j + 1).cloned())
            };
            let ok = engine::selftest::cli_extract(
                std::path::Path::new(src),
                pick("-o").as_deref(),
                pick("-p").as_deref(),
            );
            if winfx::is_admin() {
                winfx::message_box(
                    if ok {
                        "解压完成（已使用管理员权限）"
                    } else {
                        "权限不足或解压失败，请查看详情日志"
                    },
                    "MioCompression",
                    !ok,
                );
            }
        }
        return Ok(());
    }

    // 视觉回归测试用：允许通过环境变量指定窗口尺寸
    let w = env_f32("MIO_W").unwrap_or(1180.0);
    let h = env_f32("MIO_H").unwrap_or(820.0);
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
