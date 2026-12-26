//! 视觉回归钩子：只在 `shot` 特性下编译。
//!
//! 一堆 `MIO_*` 环境变量把界面摆成某个状态（伪运行、强制拖拽遮罩、
//! 直接弹出某个弹窗……），配合 `MIO_SCREENSHOT_TO` 截图比对。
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
    match env("MIO_PAGE")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "extract" => Some(Page::Extract),
        "settings" => Some(Page::Settings),
        "queue" => Some(Page::Queue),
        "tools" => Some(Page::Tools),
        "vault" => Some(Page::Vault),
        "engine" => Some(Page::Engine),
        "appearance" => Some(Page::Appearance),
        "integrate" => Some(Page::Integrate),
        "about" => Some(Page::About),
        _ => None,
    }
}

/// `MIO_QUICK=compress|extract`：不开主界面，直接进入快捷模式的准备页。
/// `main` 在建窗口之前就要知道，所以单独成函数。
pub(crate) fn quick() -> Option<Page> {
    match env("MIO_QUICK")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "compress" => Some(Page::Compress),
        "extract" => Some(Page::Extract),
        _ => None,
    }
}

/// `MIO_TASKSHOT` 是否被设置：程序内的任务窗口改画在根窗口上（仅 shot 版）。
/// `main` 在建窗口之前就要知道，所以单独成函数。
pub(crate) fn task_root() -> bool {
    env_os("MIO_TASKSHOT")
}

/// `MIO_PVSHOT` 是否被设置：操作窗口改画在根窗口上（仅 shot 版）。
/// 和 `MIO_TASKSHOT` 同理，只为让 MioUI 的截图截得到独立 viewport 里的界面。
pub(crate) fn pv_root() -> bool {
    env_os("MIO_PVSHOT")
}

/// 启动时把界面摆成环境变量指定的状态。
pub(crate) fn apply(app: &mut App, ctx: &mioui::Context) {
    if let Some(value) = env("MIO_MATERIAL") {
        app.ui.prefs.window_material = crate::material::WindowMaterial::parse(&value);
    }
    if let Some(style) = env("MIO_FILE_ICONS") {
        app.ui.prefs.file_icons = crate::icons::Family::parse(&style);
    }
    if env_os("MIO_CUSTOM") {
        app.ui.prefs.colors.enabled = true;
    }
    if env_os("MIO_SYSTEM_ACCENT") {
        app.ui.prefs.colors.system_accent = true;
    }
    // MIO_THEME=light|dark：强制主题
    if let Some(v) = env("MIO_THEME") {
        app.ui.prefs.follow_dark = false;
        app.ui.dark = !v.eq_ignore_ascii_case("light");
    }
    if let Some(width) = env("MIO_OPTIONS_WIDTH").and_then(|v| v.parse().ok()) {
        app.ui.prefs.options_width = width;
    }
    // MIO_NAV=1 收起、MIO_NAV=0 强制展开
    match env("MIO_NAV").as_deref() {
        Some("1" | "collapsed" | "on") => app.ui.nav_collapsed = true,
        Some("0" | "expanded" | "off") => app.ui.nav_collapsed = false,
        _ => {}
    }
    // MIO_FORMAT=csa|zip|7z|exe|tar|raw：压缩页的输出格式
    if let Some(v) = env("MIO_FORMAT") {
        app.opt.format = match v.to_ascii_lowercase().as_str() {
            "exe" => engine::Format::Sfx,
            "zip" => engine::Format::Zip,
            "7z" => engine::Format::SevenZ,
            "tar" => engine::Format::Tar,
            "raw" => engine::Format::Raw,
            _ => engine::Format::Csa,
        };
    }
    if let Some(p) = env("MIO_PW") {
        app.pw.password = p;
    }
    // MIO_PW2：压缩密码的「再输一次」，和 MIO_PW 一起用来看「不一致」的样子
    if let Some(p) = env("MIO_PW2") {
        app.pw.comp_pw2 = p;
    }
    if let Some(p) = env("MIO_COMPW") {
        app.pw.comp_pw = p;
    }
    // MIO_QPV：直接在第一个归档上打开右键菜单，检查标题过长时是否省略
    if env_os("MIO_QPV") {
        if let Some(p) = app.files.ext_inputs.first() {
            app.ui.q_pv = Some((p.clone(), mioui::Pos2::new(420.0, 280.0)));
        }
    }
    // MIO_DEMO_VAULT：往内存里的密码库塞几条示例（只在这一帧的内存里，不落盘）
    if env_os("MIO_DEMO_VAULT") {
        app.vault.entries.clear();
        for (pw, note, uses) in [
            ("MiO-2026-archive", "季度备份", 12u32),
            ("yellow-river#77", "客户 A", 5),
            ("backup-passphrase", "家庭照片", 3),
            ("one-time-code-9f2a", "临时上传", 1),
            ("temp-upload-0831", "临时上传", 1),
        ] {
            app.vault.entries.push(crate::vault::Entry {
                id: crate::vault::EntryId::fresh(),
                password: pw.into(),
                note: note.into(),
                uses,
                last_used: 1_700_000_000 + u64::from(uses),
            });
        }
    }
    // MIO_INPUTS=<路径;路径;…>：往当前页的队列里放真实文件 / 文件夹。
    // 截图跑在第二帧，等不到后台体积统计，这里直接同步算好。
    if let Some(v) = env("MIO_INPUTS") {
        let paths: Vec<std::path::PathBuf> = v
            .split(';')
            .filter(|s| !s.trim().is_empty())
            .map(std::path::PathBuf::from)
            .collect();
        for p in &paths {
            let n = engine::fsutil::tree_size(p);
            app.files.sizes.insert(p.clone(), n);
        }
        app.add_inputs(paths);
        if app.ui.page == Page::Extract && app.list().len() == 1 && env_os("MIO_PREVIEW_WAIT") {
            let src = app.list()[0].clone();
            app.work.directory_cache = Default::default();
            app.files.preview = Some((src.clone(), crate::preview::load(&src)));
        }
        // 快捷模式的默认位置 = 来源所在目录；上面加输入发生在建 App 之后，这里补算
        if app.quick && app.taskwin.qout.trim().is_empty() {
            if let Some(d) = app.list().first().and_then(|p| p.parent()) {
                app.taskwin.qout = d.display().to_string();
            }
        }
    }
    #[cfg(feature = "shot")]
    if env_os("MIO_PENDING_DEMO") {
        app.work.queue.hold = true;
        for name in [
            "设计素材与项目备份_归档版本_完整文件夹_2026_12_15.zip",
            "照片备份.zip",
            "项目资料.zip",
        ] {
            let opts = engine::JobOptions {
                mode: engine::Mode::Compress,
                format: engine::Format::Zip,
                algo: engine::algo::Algo::Deflate,
                level: 5,
                threads: 4,
                block_mb: 4,
                sfx_icon: String::new(),
                sfx_title: String::new(),
                sfx_desktop: false,
                codec: 0,
                volume_mb: 0,
                solid: false,
                head_encrypt: false,
                dict_mb: 16,
                verify: true,
                inputs: vec![name.into()],
                out_dir: "D:/Documents/Archives".into(),
                out_name: Some(name.into()),
                password: None,
                entries: None,
            };
            app.work.queue.waiting.push_back(
                queue::PendingJob::new(opts, engine::conflicts::Route::Direct, None).ticket(),
            );
        }
    }
    #[cfg(feature = "shot")]
    if env_os("MIO_PENDING_DEMO") && env_os("MIO_ACTIVE_DEMO") {
        app.work.current = app.work.queue.waiting.pop_front();
        let progress = engine::Progress::new();
        progress.set_total(100);
        progress.add_done(42);
        progress.set_paused(env_os("MIO_PAUSED"));
        app.task.prog = Some(tasks::ProgressView::read(progress));
    }
    #[cfg(feature = "shot")]
    if env_os("MIO_MANUAL_PREVIEW") {
        app.pv.panel = true;
    }
    #[cfg(feature = "shot")]
    if env_os("MIO_TOOLS_OPEN") || env_os("MIO_TOOL_MODE") {
        app.ui.page = Page::Tools;
    }
    // MIO_OPEN=<下拉框的名字>：让它一启动就是展开的（quick-format / quick-algo）
    if let Some(v) = env("MIO_OPEN") {
        ctx.data_mut(|d| d.insert_temp(mioui::Id::new(("dd-open", v.as_str())), true));
    }
    // MIO_CONFIRM：任务进行中关窗口的确认框
    if env_os("MIO_CONFIRM") {
        app.ui.confirm_close = true;
        app.ui.demo_busy = true;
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
    #[cfg(feature = "shot")]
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
        app.ui.toast.settled();
    }
    // 视觉检查用：展开「更多」二级菜单
    if env_os("MIO_MENU") {
        ctx.data_mut(|d| {
            d.insert_temp(mioui::Id::new("more-open"), true);
        });
    }
    if env_os("MIO_PICKER") {
        app.pw.picker = true;
    }
    // 视觉检查用：往队列里塞 n 个假条目，验证「一行 / 上限 6 行 / 滚动」
    if let Some(n) = env("MIO_QUEUE").and_then(|v| v.parse::<usize>().ok()) {
        for i in 0..n {
            let name = match i % 4 {
                0 => format!("Armoury Crate Uninstall Tool V2.4.{}.0", i),
                1 => format!("魔王的隐匿参课-{i}.rar"),
                2 => format!("VillageInTheShade_SaveBackup_2026112{i}.zip"),
                _ => format!("SplitFiction.part{i}.7z"),
            };
            app.files.comp_inputs.push(std::path::PathBuf::from(format!(
                "C:\\Users\\Demo\\Downloads\\{name}"
            )));
        }
    }
    if app.list().len() >= 3 && (env_os("MIO_SELECT") || env_os("MIO_REMOVE")) {
        app.edit_mut().select(0, false, false);
        app.edit_mut().select(2, true, false);
        if env_os("MIO_REMOVE") {
            app.remove_inputs(inputs::Remove::Selected);
        }
    }
    if env("MIO_MODAL").is_some() {
        app.pw.pw_edit = Some(PwEdit {
            original: None,
            pw: "demo-pass-2026".into(),
            note: "季度备份".into(),
            reveal: true,
            error: None,
        });
    }
    // 视觉检查用：伪造一次任务，把独立任务窗口的各种状态摆出来看
    // MIO_TASK=run 进行中 / =fail 失败 / =done 完成
    if let Some(state @ ("run" | "fail" | "done" | "verify")) = env("MIO_TASK").as_deref() {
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
        // 当前处理中的文件：只有进行中才有，结束后这一行已是「完成」
        if state == "run" {
            let cur = pr.push_row("audio/ambience/ocean_loop.wav", 96_000_000);
            pr.touch_row(cur);
            pr.add_done(43_200_000);
        }
        if state == "run" {
            app.ui.demo_busy = true;
            app.task_error = None;
        } else {
            app.ui.demo_busy = false;
            // 造一个真实存在的输出文件，让「打开归档」按钮能出现在截图里。
            // 只写 _scratch（run.py 已把 LOCALAPPDATA 指过去），不碰真实桌面。
            let dir = std::env::var("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir())
                .join("mio-shot");
            let _ = std::fs::create_dir_all(&dir);
            app.opt.out_dir = dir.display().to_string();
            let sample = dir.join(app.out_file_name());
            if !sample.exists() {
                // 最小的空 ZIP（EOCD）
                let _ = std::fs::write(
                    &sample,
                    [
                        0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                        0,
                    ],
                );
            }
            if state == "done" {
                app.work.output = Some(sample);
            }
            app.task.last = Some(engine::Summary {
                in_bytes: 48_000_000_000,
                out_bytes: 21_600_000_000,
                files: 62,
                seconds: 78.4,
                dest: app.resolve_out(),
                tops: Vec::new(),
                hashes: if state == "verify" {
                    Some(vec![
                        (
                            "SHA-256".to_string(),
                            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                                .to_string(),
                        ),
                        (
                            "BLAKE3".to_string(),
                            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
                                .to_string(),
                        ),
                    ])
                } else {
                    None
                },
            });
            app.task.run_is_verify = state == "verify";
            app.task.last_ok = state != "fail";
            app.task.archive = if app.task.run_is_extract || app.task.run_is_verify {
                app.task.src.clone()
            } else {
                app.work.output.clone()
            }
            .filter(|p| p.is_file());
            app.task.archive_available = app.task_archive().is_some();
            if state == "fail" {
                app.task_error = Some((
                    "解出失败：save/player_profile.sav（拒绝访问：文件被游戏占用）".into(),
                    true,
                ));
            }
        }
        app.desk.details = state != "verify";
        app.taskwin.only_err = state == "fail";
        pr.set_paused(env_os("MIO_PAUSED"));
        app.task.run_is_extract = env_os("MIO_RUN_EXTRACT");
        app.task.prog = Some(tasks::ProgressView::read(pr));
        app.taskwin.open = true;
    }
    // 视觉检查用：直接展开一条同名冲突弹窗
    if env("MIO_CONFLICT").is_some() {
        app.task.conflict = Some(engine::ConflictReq {
            path: app.resolve_out().join("项目资料备份.zip"),
            compress: env_os("MIO_COMPRESS_CONFLICT"),
        });
    }
    // 视觉检查用：密码追问弹窗。MIO_PWASK=pick 时连密码库列表一起展开。
    if let Some(kind) = env("MIO_PWASK") {
        app.pw.pw_ask = Some(PwAsk {
            archive: None,
            pw: String::new(),
            note: if kind == "pick" {
                String::new()
            } else {
                "季度备份".into()
            },
            reveal: false,
            save: kind != "pick",
            error: None,
            focus: false,
            pick: kind == "pick",
        });
        app.taskwin.open = true;
    }
    // 端到端验证：构造完立刻点一次「开始」。用来复现「准备页是什么、
    // 点开始以后跑的是压缩还是解压」这类分流问题，不必用鼠标点。
    if env_os("MIO_AUTOSTART") {
        app.start(ctx);
    }
}

/// 原生弹层首帧只测量布局，等待定位及淡入结束后再保存。
#[cfg(feature = "shot")]
pub(super) fn capture_popup(ctx: &mioui::Context) -> bool {
    let saved = mioui::Id::new("shot-image-saved");
    if ctx.data(|d| d.get_temp::<bool>(saved).unwrap_or(false)) {
        return false;
    }
    if let Some(scale) = env("MIO_TEST_DPI")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|n| (1.0..=2.0).contains(n) && (ctx.pixels_per_point() - n).abs() > 0.001)
    {
        ctx.set_pixels_per_point(scale);
        ctx.request_repaint();
        return false;
    }
    let Some(path) = std::env::var_os("MIO_POPUP_SHOT") else {
        return false;
    };
    if let Some(image) = ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            mioui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    }) {
        let pixels: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
        image::save_buffer(
            std::path::PathBuf::from(path),
            &pixels,
            image.width() as u32,
            image.height() as u32,
            image::ColorType::Rgba8,
        )
        .unwrap();
        ctx.data_mut(|d| d.insert_temp(saved, true));
        ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
        true
    } else {
        if ctx.input(|i| i.time) > 0.45 && ctx.cumulative_pass_nr() >= 6 {
            ctx.send_viewport_cmd(mioui::ViewportCommand::Screenshot(()));
        }
        ctx.request_repaint();
        false
    }
}

// Separate the time spent building a window from the time between scheduled
// updates. Capture timestamps only in opt-in shot builds, without logging text.
#[cfg(feature = "shot")]
thread_local! {
    static UPDATE_TIMES: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(feature = "shot")]
pub(super) struct UpdateTimer(Instant);

#[cfg(feature = "shot")]
impl Drop for UpdateTimer {
    fn drop(&mut self) {
        let micros = self.0.elapsed().as_micros() as u64;
        UPDATE_TIMES.with_borrow_mut(|times| times.push(micros));
    }
}

#[cfg(feature = "shot")]
pub(super) fn measure_update(ctx: &mioui::Context) -> Option<UpdateTimer> {
    (env_os("MIO_RENDER_PROBE") && ctx.input(|i| (0.4..2.).contains(&i.time)))
        .then(|| UpdateTimer(Instant::now()))
}

/// Present and GPU execution times are not measured here.
#[cfg(feature = "shot")]
pub(super) fn render_probe(ctx: &mioui::Context, frame: &mioui::desktop::Frame) {
    use std::{cell::RefCell, time::Duration};
    #[derive(Default)]
    struct Sample {
        last: Option<f64>,
        intervals: Vec<u64>,
        idle: Option<(f64, mioui::render::Statistics)>,
        idle_updates: usize,
        internal_only: usize,
        sources: [usize; 13],
        suppressed: u64,
    }
    thread_local! { static SAMPLE: RefCell<Sample> = RefCell::default(); }
    let now = ctx.input(|i| i.time);
    #[cfg(feature = "profiling")]
    {
        use mioui::profile::{snapshot, Report};
        thread_local! {static PHASES:RefCell<Option<(Report,Report)>>=const{RefCell::new(None)};}
        PHASES.with_borrow_mut(|p| {
            if (0.4..2.).contains(&now) && p.is_none() {
                *p = Some((snapshot(), frame.statistics().profile));
            } else if now >= 2. {
                if let Some((ui, gpu)) = p.take() {
                    println!(
                        "phases ui{} worker{}",
                        snapshot().since(&ui),
                        frame.statistics().profile.since(&gpu)
                    );
                }
            }
        });
    }
    SAMPLE.with_borrow_mut(|s|{
        if now<2. {
            if now>=0.4 {
                if let Some(t)=s.last.replace(now){s.intervals.push(((now-t)*1e6) as u64);}
            }
            ctx.request_repaint();
        } else if now<2.8 {
            ctx.request_repaint_after(Duration::from_secs_f64(2.8-now));
        } else if let Some((start,before))=s.idle {
            s.suppressed += frame.suppressed_input;
            if now-start<1. {
                s.idle_updates+=1;
                let w = frame.wake_sources;
                s.internal_only += usize::from(!(w.pointer || w.keyboard || w.files || w.window || w.redraw));
                for (n, hit) in s.sources.iter_mut().zip([w.pointer,w.keyboard,w.files,w.window,w.redraw,w.scheduled,w.feedback,w.motion,w.leave,w.focus,w.geometry,w.visibility,w.system]){
                    *n += usize::from(hit);
                }
                ctx.request_repaint_after(Duration::from_secs_f64(1.-(now-start)));
                return;
            }
            let stats=frame.statistics();
            let intervals=&mut s.intervals;
            intervals.sort_unstable();
            let n=intervals.len();
            let q=|p|intervals.get(n.saturating_sub(1)*p/100).copied().unwrap_or_default();
            let (update_median,update_p95) = UPDATE_TIMES.with_borrow_mut(|times|{
                times.sort_unstable();
                let quantile=|p|times.get(times.len().saturating_sub(1)*p/100).copied().unwrap_or_default();
                (quantile(50usize),quantile(95usize))
            });
            let [pointer, keyboard, files, window, redraw, scheduled, feedback,motion,leave,focus,geometry,visibility,system] = s.sources;
            println!("idle_sources pointer={pointer} keyboard={keyboard} files={files} window={window} redraw={redraw} scheduled={scheduled} feedback={feedback} motion={motion} leave={leave} focus={focus} geometry={geometry} visibility={visibility} system={system} isolated_inputs={} internal_only={}",s.suppressed,s.internal_only);
            println!("device={:?} display_mHz={:?} cap={} samples={} median_us={} p95_us={} update_median_us={update_median} update_p95_us={update_p95} idle_updates={} idle_commits={} before_idle={:?}",
                frame.graphics(),ctx.input(|i|i.viewport().refresh_millihertz),ctx.frame_rate().hz(),n,q(50usize),q(95usize),
                s.idle_updates,stats.commits-before.commits,before);
            ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
        } else {
            s.idle=Some((now,frame.statistics()));
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    });
}
