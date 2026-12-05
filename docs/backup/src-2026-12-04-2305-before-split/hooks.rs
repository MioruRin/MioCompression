//! 视觉回归钩子：只在 `shot` 特性下编译。
//!
//! 一堆 `MIO_*` 环境变量把界面摆成某个状态（伪运行、强制拖拽遮罩、
//! 直接弹出某个弹窗……），配合 `EFRAME_SCREENSHOT_TO` 截图比对。
//! 它们是测试代码，不该进正式发布版：正式版不带 `shot` 特性，
//! 这些分支就不存在。

use super::*;

/// 读一个环境变量；非 shot 版永返 None。
pub(crate) fn env(key: &str) -> Option<String> {
    #[cfg(feature = "shot")]
    {
        std::env::var(key).ok()
    }
    #[cfg(not(feature = "shot"))]
    {
        let _ = key;
        None
    }
}

/// 环境变量是否被设置（不看值）
pub(crate) fn env_os(key: &str) -> bool {
    #[cfg(feature = "shot")]
    {
        std::env::var_os(key).is_some()
    }
    #[cfg(not(feature = "shot"))]
    {
        let _ = key;
        false
    }
}

/// `MIO_PAGE` 指定启动页；命令行参数（`--open` / `--compress`）优先。
pub(crate) fn page() -> Option<Page> {
    match env("MIO_PAGE").unwrap_or_default().to_ascii_lowercase().as_str() {
        "extract" => Some(Page::Extract),
        "vault" => Some(Page::Vault),
        "engine" => Some(Page::Engine),
        "integrate" => Some(Page::Integrate),
        "about" => Some(Page::About),
        _ => None,
    }
}

/// 启动时把界面摆成环境变量指定的状态。
pub(crate) fn apply(app: &mut App, ctx: &egui::Context) {
    // MIO_THEME=light|dark：强制主题
    if let Some(v) = env("MIO_THEME") {
        app.ui.dark = v.to_ascii_lowercase() != "light";
    }
    // MIO_NAV=1 收起、MIO_NAV=0 强制展开
    match env("MIO_NAV").as_deref() {
        Some("1" | "collapsed" | "on") => app.ui.nav_collapsed = true,
        Some("0" | "expanded" | "off") => app.ui.nav_collapsed = false,
        _ => {}
    }
    if let Some(p) = env("MIO_PW") {
        app.pw.password = p;
    }
    if env_os("MIO_TASK") || env_os("MIO_TASKSHOT") {
        app.taskwin.open = true;
    }
    if env_os("MIO_BUSY") {
        app.ui.demo_busy = true;
    }
    if env_os("MIO_DROP") {
        app.ui.demo_drop = true;
    }
    if env_os("MIO_PICK_EMPTY") {
        app.ui.demo_vault_empty = true;
    }
    // 视觉检查用：直接打开密码编辑弹窗（正常使用只能点「添加密码」触发）
    // 视觉检查用：直接弹「选择常用密码」
    // 视觉检查用：直接显示一条轻提示（错峰到动画中段）
    if let Some(kind) = env("MIO_TOAST") {
        let err = kind == "err";
        app.toast(
            if err {
                "压缩失败：输出目录不可写"
            } else {
                "已复制解压出的 12 个文件"
            },
            err,
        );
        if let Some(t) = app.ui.toast.as_mut() {
            t.1 = Instant::now() - std::time::Duration::from_secs(1);
        }
    }
    // 视觉检查用：展开「更多」二级菜单
    if env_os("MIO_MENU") {
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("more-open"), true);
        });
    }
    if env_os("MIO_PICKER") {
        app.pw.picker = true;
        app.ui.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
    }
    // 视觉检查用：往队列里塞 n 个假条目，验证「一行 / 上限 6 行 / 滚动」
    if let Some(n) = env("MIO_QUEUE")
        .and_then(|v| v.parse::<usize>().ok())
    {
        for i in 0..n {
            let name = match i % 4 {
                0 => format!("Armoury Crate Uninstall Tool V2.4.{}.0", i),
                1 => format!("魔王的隐匿参课-{i}.rar"),
                2 => format!("VillageInTheShade_SaveBackup_2026112{i}.zip"),
                _ => format!("SplitFiction.part{i}.7z"),
            };
            app.files.comp_inputs
                .push(std::path::PathBuf::from(format!("C:\\Users\\mioru\\Downloads\\{name}")));
        }
    }
    if env("MIO_MODAL").is_some() {
        app.pw.pw_edit = Some(PwEdit {
            idx: None,
            pw: "demo-pass-2026".into(),
            reveal: true,
            error: None,
        });
        app.ui.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
    }
    // 视觉检查用：伪造一次任务，把独立任务窗口的各种状态摆出来看
    // MIO_TASK=run 进行中 / =fail 失败 / =done 完成
    match env("MIO_TASK").as_deref() {
        Some(state @ ("run" | "fail" | "done")) => {
            let pr = engine::Progress::new();
            pr.set_total(48_000_000_000);
            pr.add_done(31_400_000_000);
            pr.set_files(37, 62);
            pr.set_phase("并行编码 6180 块 · 16 线程");
            let sample = [
                ("textures/pbr/rock_01.png", 8_400_000u64, 0u8),
                ("textures/pbr/rock_02.png", 7_900_000, 0),
                ("audio/ambience/forest.ogg", 24_100_000, 0),
                ("models/characters/hero_rig.fbx", 61_200_000, 0),
                ("shaders/lib/common.hlsl", 128_000, 0),
                ("assets/ui/icon_atlas.png", 4_600_000, 0),
                ("broken/locked_dump.bin", 2_200_000, 2),
                ("legacy/old_map.unity3d", 940_000_000, 0),
            ];
            for (name, size, _) in sample {
                let id = pr.push_row(name, size);
                pr.set_row(id, engine::RowState::Done, "");
            }
            if state == "fail" {
                // 失败行：带原因，让红色横幅 + 行内说明都能看到
                let id = pr.push_row("save/player_profile.sav", 3_100_000);
                pr.set_row(id, engine::RowState::Failed, "拒绝访问：文件被游戏占用");
            }
            // 当前处理中的文件
            let cur = pr.push_row("audio/ambience/ocean_loop.wav", 96_000_000);
            pr.touch_row(cur);
            if state == "run" {
                app.ui.demo_busy = true;
                app.taskwin.err = None;
            } else {
                app.ui.demo_busy = false;
                app.task.last = Some(engine::Summary {
                    in_bytes: 48_000_000_000,
                    out_bytes: 21_600_000_000,
                    files: 62,
                    seconds: 78.4,
                    dest: app.resolve_out(),
                    tops: Vec::new(),
                });
                app.task.last_ok = state != "fail";
                if state == "fail" {
                    app.taskwin.err = Some((
                        "解出失败：save/player_profile.sav（拒绝访问：文件被游戏占用）".into(),
                        true,
                    ));
                }
            }
            app.task.prog = Some(pr);
            app.taskwin.open = true;
        }
        _ => {}
    }
    // 视觉检查用：直接展开一条同名冲突弹窗
    if env("MIO_CONFLICT").is_some() {
        app.task.conflict = Some(engine::ConflictReq {
            path: app.resolve_out().join("项目资料备份.zip"),
            compress: false,
        });
        app.ui.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
    }
    // 视觉检查用：密码追问弹窗。MIO_PWASK=pick 时连密码库列表一起展开。
    if let Some(kind) = env("MIO_PWASK") {
        app.pw.pw_ask = Some(PwAsk {
            pw: String::new(),
            reveal: false,
            save: true,
            error: None,
            focus: false,
            pick: kind == "pick",
        });
        app.taskwin.open = true;
        app.ui.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
    }
}
