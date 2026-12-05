//! 主界面：WinUI 3 风格布局
//! 左导航栏 · 顶部命令栏 · 卡片内容区 · 底部状态栏

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Vec2};

use crate::assoc;
use crate::sysdlg;
use crate::prefs::Prefs;
use crate::preview;
use crate::winfx;
use crate::engine::{
    self,
    algo::Algo,
    sys::{self, HwInfo},
    ConflictAct, Conflicts, Event, Format, Job, JobOptions, Mode, Progress, Summary,
};
use crate::theme::{self, Pal};
use crate::vault::Vault;
use crate::widgets::{self, Ic};

#[path = "view.rs"]
mod view;
#[path = "taskwin.rs"]
mod taskwin;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Compress,
    Extract,
    Vault,
    Engine,
    Integrate,
    About,
}

/// 密码库「新增/编辑」弹窗的状态
struct PwEdit {
    /// None = 新增，Some(i) = 编辑第 i 条
    idx: Option<usize>,
    pw: String,
    reveal: bool,
    error: Option<String>,
}

/// 解压时被加密拦下：在弹窗里补输密码。
/// 密码本身不写回 `App::password` 以外的任何地方，直到用户确认。
struct PwAsk {
    pw: String,
    reveal: bool,
    /// 确认后存入常用密码库
    save: bool,
    error: Option<String>,
    /// 刚弹出来时把焦点放进输入框，省一次点击
    focus: bool,
    /// 卡片下方展开了「常用密码库」列表：一次点击就能填进去
    pick: bool,
}

/// 应用内选择器这次是为什么打开的：结果回来后按这个分发。
#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingPick {
    /// 只改输出目录（「压缩到…」/「解压到…」/「更改」）
    BrowseOut,
    /// 往输入列表里加文件
    AddInputs,
    /// 往输入列表里加文件夹
    AddFolders,
}


pub struct App {
    dark: bool,
    applied_dark: Option<bool>,
    page: Page,

    format: Format,
    algo: Algo,
    level: i32,
    block_mb: u32,
    threads: usize,
    verify: bool,
    same_dir: bool,

    /// 压缩页的文件队列；与解压页互相独立，互不联动
    comp_inputs: Vec<PathBuf>,
    /// 解压页的归档队列
    ext_inputs: Vec<PathBuf>,
    /// 每个输入的大小缓存：递归统计目录很贵，绝不能每帧重算
    sizes: std::collections::HashMap<PathBuf, u64>,
    out_dir: String,
    /// 归档解压密码（仅解压页使用）
    password: String,
    show_pw: bool,
    /// 压缩页的密码（仅 ZIP 生效）与确认框；与解压页的密码互不相干
    comp_pw: String,
    comp_pw2: String,
    comp_show_pw: bool,
    /// 解压成功后把本次密码存入常用密码库
    save_pw: bool,
    /// 常用密码库
    vault: Vault,

    job: Option<Job>,
    /// 当前任务是否为解压（决定成功后是否把密码入库）
    run_is_extract: bool,
    prog: Option<Arc<Progress>>,
    /// 同名冲突闸门（任务运行期间有效）
    gate: Option<Arc<Conflicts>>,
    /// 正在等待用户决定的那一条冲突
    conflict: Option<engine::ConflictReq>,
    /// 「剩余同名文件按同样方式处理」
    conflict_apply: bool,
    log: Vec<String>,
    last: Option<Summary>,
    /// `last` 是否就是刚结束的这次任务的结果。
    ///
    /// 任务失败或取消时 `last` 仍是上一次成功的数据（界面照常显示），但「打开文件夹」
    /// 不能再指向上一个任务的目录。
    last_ok: bool,
    hw: HwInfo,
    toast: Option<(String, Instant, bool)>,
    /// 这条轻提示该画在任务窗口而不是主窗口
    toast_task: bool,
    /// 运行横幅的入场动画起点
    banner_t0: Option<Instant>,
    /// UAC 提权成功后当前实例可以退出
    quit_after_elevate: bool,
    /// 提权请求进行中，避免重复弹 UAC
    elevating: bool,
    /// 视觉检查用：伪造「正在运行」，看横幅 / 状态栏的完成度
    demo_busy: bool,
    /// 视觉检查用：强制显示拖拽落点遮罩
    demo_drop: bool,
    /// 视觉检查用：把密码选择弹窗当成空库来画（不动真实数据）
    demo_vault_empty: bool,

    /// 密码库页面：当前展开的那一条（同一时刻只展开一条，避免一屏全是明文）
    vault_reveal: Option<String>,
    /// 新增/编辑弹窗
    pw_edit: Option<PwEdit>,
    /// 解压到一半才发现要密码：弹窗补输，确认后原样重跑（不用回卡片改再点一次）
    pw_ask: Option<PwAsk>,
    /// 文件关联状态缓存，避免每帧都去读注册表
    assoc_cache: Option<(assoc::State, usize)>,
    /// 注册时是否顺带接管各格式的图标（品牌化）
    paint_icons: bool,

    /// 主题切换过渡：记录起止色板与起始时间，约 0.35s 内线性插值，避免瞬间跳变。
    /// None 表示当前没有过渡，直接用 `pal(dark)`。
    theme_fade: Option<(Pal, Pal, Instant)>,
    /// 上次下发给窗口的深色标记，主题变化时重新下发
    chrome_applied: Option<bool>,
    /// 窗口句柄（无边框窗口需要自己补边框）
    hwnd: Option<isize>,
    /// 界面偏好（主题、侧栏收起），退出/切换时落盘
    prefs: Prefs,
    /// 上次已落盘的快照：和当前状态不同才写文件，避免每帧都写磁盘
    saved: Prefs,
    last_write: Instant,
    /// 有改动还没写盘（拖动滑块时用来节流）
    save_pending: bool,
    /// 「选择常用密码」弹窗
    picker: bool,
    /// 排队中的系统对话框请求：下一帧开头执行，避免绘制中途弹窗
    pickq: Option<PendingPick>,
    /// 正在等结果的系统对话框（对话框跑在工作线程，主线程继续出帧）
    pick_job: Option<(PendingPick, std::sync::mpsc::Receiver<sysdlg::Picked>)>,
    /// 右键菜单安装/卸载在后台跑（`Add-AppxPackage -Register` 要几秒，
    /// 同步执行会让主窗口被系统判为「未响应」）。值：(是否安装, 结果通道)
    menu_job: Option<(bool, std::sync::mpsc::Receiver<Result<String, String>>)>,
    /// 二级弹窗入场动画起点（密码编辑 / 密码选择共用）
    dlg_t0: Instant,
    /// 页面切换淡入起点
    page_t0: Instant,
    /// 上一帧测得的页面内容高度。超出窗口高度时，外层 ScrollArea 靠它决定能滚多远。
    page_h: f32,
    /// 上一帧的页面号：变了就重启动画
    shown_page: Page,
    /// 任务完成后自动打开输出目录
    open_after: bool,
    /// 归档内容预览（解压页）：按来源路径缓存，避免每帧读盘
    preview: Option<(PathBuf, preview::Preview)>,
    /// 左侧导航是否收起成窄图标栏
    nav_collapsed: bool,
    /// 物理内存与系统版本：进页面只读一次，别每帧都问系统
    ram_gb: Option<f64>,
    os_label: String,
    /// 角色图纹理（标题栏小标志 + 关于页大标志）
    logo: egui::TextureHandle,

    // ── 独立任务窗口 ──
    /// 任务窗口是否在显示
    task_open: bool,
    /// 任务窗口的文件行快照与它对应的版本号（版本没变就不重拷）
    task_rows: Option<(u64, Vec<engine::Row>)>,
    /// 只看失败行
    task_only_err: bool,
    /// 任务窗口的本机句柄：找到后补一次无边框/圆角/深色标题
    task_hwnd: Option<isize>,
    /// 最近一次任务的异常结语：(说明, 是否为真错误)。
    /// 主动取消不算错误，用同一个字段但按中性色显示。
    task_err: Option<(String, bool)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let hw = sys::detect();
        // 偏好里存了上次用的参数：先读出来，再决定各项初值
        let prefs = Prefs::load();
        let algo = engine::algo::algo_from_name(&prefs.algo).unwrap_or(Algo::Zstd);
        let level = if prefs.level >= 0 {
            prefs.level
        } else {
            algo.default_level()
        };
        let threads = if prefs.threads > 0 {
            prefs.threads.min(hw.logical.max(1))
        } else {
            sys::recommended_threads().min(hw.logical.max(1))
        };
        let out_dir = if prefs.out_dir.trim().is_empty() {
            default_out_dir()
        } else {
            prefs.out_dir.clone()
        };
        // 已经在用密码库的用户，勾选默认打开（首次使用则默认不保存）
        let vault = Vault::load();
        let save_pw = prefs.save_pw || !vault.entries.is_empty();
        // 外观偏好：上次的设置在先，环境变量可覆盖（自动化截图要能强制指定）
        // MIO_THEME=light|dark
        let dark = match std::env::var("MIO_THEME") {
            Ok(v) => v.to_ascii_lowercase() != "light",
            Err(_) => prefs.dark,
        };
        let hwnd = {
            use raw_window_handle::HasWindowHandle;
            cc.window_handle()
                .ok()
                .and_then(|h| winfx::hwnd_from_raw(h.as_raw()))
        };
        let mut page = match std::env::var("MIO_PAGE")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "extract" => Page::Extract,
            "vault" => Page::Vault,
            "engine" => Page::Engine,
            "integrate" => Page::Integrate,
            "about" => Page::About,
            _ => Page::Compress,
        };

        // 命令行/右键菜单进来的预填：--open <归档> 或 --compress <路径>
        // 资源管理器右键、双击关联文件都是这条路径。
        let (arg_page, arg_paths) = startup_args();
        if let Some(p) = arg_page {
            page = p;
        }

        // 视觉检查用：MIO_NAV=1 收起、MIO_NAV=0 强制展开
        let nav_collapsed = match std::env::var("MIO_NAV").as_deref() {
            Ok("1" | "collapsed" | "on") => true,
            Ok("0" | "expanded" | "off") => false,
            _ => prefs.nav_collapsed,
        };

        let mut app = Self {
            dark,
            applied_dark: None,
            page,
            format: format_from_code(&prefs.format),
            algo,
            level,
            block_mb: if matches!(prefs.block_mb, 1 | 2 | 4 | 8 | 16) {
                prefs.block_mb
            } else {
                4
            },
            threads,
            verify: prefs.verify,
            same_dir: prefs.same_dir,
            comp_inputs: Vec::new(),
            ext_inputs: Vec::new(),
            sizes: std::collections::HashMap::new(),
            out_dir,
            password: std::env::var("MIO_PW").unwrap_or_default(),
            show_pw: false,
            comp_pw: String::new(),
            comp_pw2: String::new(),
            comp_show_pw: false,
            save_pw,
            vault,
            job: None,
            run_is_extract: false,
            prog: None,
            gate: None,
            conflict: None,
            conflict_apply: false,
            log: Vec::new(),
            last: None,
            last_ok: false,
            hw,
            toast: None,
            toast_task: false,
            banner_t0: None,
            quit_after_elevate: false,
            elevating: false,
            demo_busy: std::env::var_os("MIO_BUSY").is_some(),
            demo_drop: std::env::var_os("MIO_DROP").is_some(),
            demo_vault_empty: std::env::var_os("MIO_PICK_EMPTY").is_some(),
            vault_reveal: None,
            pw_edit: None,
            pw_ask: None,
            assoc_cache: None,
            paint_icons: true,
            theme_fade: None,
            chrome_applied: None,
            hwnd,
            saved: prefs.clone(),
            last_write: Instant::now(),
            save_pending: false,
            open_after: prefs.open_after,
            prefs,
            picker: false,
            pickq: None,
            pick_job: None,
            menu_job: None,
            // 首帧直接是最终状态，避免启动就淡入（截图与冷启动都更稳）
            dlg_t0: Instant::now() - std::time::Duration::from_secs(9),
            page_t0: Instant::now() - std::time::Duration::from_secs(9),
            page_h: 700.0,
            shown_page: page,
            preview: None,
            nav_collapsed,
            ram_gb: winfx::total_ram_gb(),
            os_label: winfx::os_label(),
            logo: load_logo(&cc.egui_ctx),
            task_open: std::env::var_os("MIO_TASK").is_some()
                || std::env::var_os("MIO_TASKSHOT").is_some(),
            task_rows: None,
            task_only_err: false,
            task_hwnd: None,
            task_err: None,
        };
        if !arg_paths.is_empty() {
            app.add_inputs(arg_paths);
        }
        // 视觉检查用：直接打开密码编辑弹窗（正常使用只能点「添加密码」触发）
        // 视觉检查用：直接弹「选择常用密码」
        // 视觉检查用：直接显示一条轻提示（错峰到动画中段）
        if let Ok(kind) = std::env::var("MIO_TOAST") {
            let err = kind == "err";
            app.toast(
                if err {
                    "压缩失败：输出目录不可写"
                } else {
                    "已复制解压出的 12 个文件"
                },
                err,
            );
            if let Some(t) = app.toast.as_mut() {
                t.1 = Instant::now() - std::time::Duration::from_secs(1);
            }
        }
        // 视觉检查用：展开「更多」二级菜单
        if std::env::var_os("MIO_MENU").is_some() {
            cc.egui_ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new("more-open"), true);
            });
        }
        if std::env::var_os("MIO_PICKER").is_some() {
            app.picker = true;
            app.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
        }
        // 视觉检查用：往队列里塞 n 个假条目，验证「一行 / 上限 6 行 / 滚动」
        if let Some(n) = std::env::var("MIO_QUEUE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            for i in 0..n {
                let name = match i % 4 {
                    0 => format!("Armoury Crate Uninstall Tool V2.4.{}.0", i),
                    1 => format!("魔王的隐匿参课-{i}.rar"),
                    2 => format!("VillageInTheShade_SaveBackup_2026112{i}.zip"),
                    _ => format!("SplitFiction.part{i}.7z"),
                };
                app.comp_inputs
                    .push(std::path::PathBuf::from(format!("C:\\Users\\mioru\\Downloads\\{name}")));
            }
        }
        if std::env::var("MIO_MODAL").is_ok() {
            app.pw_edit = Some(PwEdit {
                idx: None,
                pw: "demo-pass-2026".into(),
                reveal: true,
                error: None,
            });
            app.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
        }
        // 视觉检查用：伪造一次任务，把独立任务窗口的各种状态摆出来看
        // MIO_TASK=run 进行中 / =fail 失败 / =done 完成
        match std::env::var("MIO_TASK").as_deref() {
            Ok(state @ ("run" | "fail" | "done")) => {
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
                    app.demo_busy = true;
                    app.task_err = None;
                } else {
                    app.demo_busy = false;
                    app.last = Some(engine::Summary {
                        in_bytes: 48_000_000_000,
                        out_bytes: 21_600_000_000,
                        files: 62,
                        seconds: 78.4,
                        dest: app.resolve_out(),
                        tops: Vec::new(),
                    });
                    app.last_ok = state != "fail";
                    if state == "fail" {
                        app.task_err = Some((
                            "解出失败：save/player_profile.sav（拒绝访问：文件被游戏占用）".into(),
                            true,
                        ));
                    }
                }
                app.prog = Some(pr);
                app.task_open = true;
            }
            _ => {}
        }
        // 视觉检查用：直接展开一条同名冲突弹窗
        if std::env::var("MIO_CONFLICT").is_ok() {
            app.conflict = Some(engine::ConflictReq {
                path: app.resolve_out().join("项目资料备份.zip"),
                compress: false,
            });
            app.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
        }
        // 视觉检查用：密码追问弹窗。MIO_PWASK=pick 时连密码库列表一起展开。
        if let Ok(kind) = std::env::var("MIO_PWASK") {
            app.pw_ask = Some(PwAsk {
                pw: String::new(),
                reveal: false,
                save: true,
                error: None,
                focus: false,
                pick: kind == "pick",
            });
            app.task_open = true;
            app.dlg_t0 = Instant::now() - std::time::Duration::from_secs(9);
        }
        // 首帧之前就把窗口边框样式定下来：圆角、无系统按钮
        app.sync_chrome();
        app
    }

    /// 滚动区 id 用：换页时每页保留各自的滚动位置
    fn page_key(&self) -> u8 {
        match self.page {
            Page::Compress => 0,
            Page::Extract => 1,
            Page::Vault => 2,
            Page::Engine => 3,
            Page::Integrate => 4,
            Page::About => 5,
        }
    }

    fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// 界面上的「运行中」= 真的有任务，或截图用的伪运行。
    fn running(&self) -> bool {
        self.busy() || self.demo_busy
    }

    /// 主按钮不可用的原因；返回 None 才允许开始。
    /// 把「为什么不能点」直接写在悬停提示里，比点了再报错省一次往返。
    fn start_blocker(&self) -> Option<&'static str> {
        if self.busy() {
            return Some("任务进行中，请等待完成或先取消");
        }
        if self.list().is_empty() {
            return Some(if self.page == Page::Extract {
                "先添加要解压的归档文件"
            } else {
                "先添加要压缩的文件或文件夹"
            });
        }
        if self.page == Page::Compress && self.format == Format::Raw {
            let multi = self.list().len() > 1
                || self.list().first().map(|p| p.is_dir()).unwrap_or(false);
            if multi {
                return Some("单文件流只支持单个文件；文件夹请选 TAR 归档或 .csa");
            }
            if self.algo == Algo::Store {
                return Some("「仅存储」没有压缩流；请换一种算法");
            }
        }
        if self.page == Page::Compress {
            let pw = self.comp_pw.trim();
            let pw2 = self.comp_pw2.trim();
            // 压缩侧只有 ZIP 带标准加密：别的格式收了密码却做不出加密包，等于骗人
            if (!pw.is_empty() || !pw2.is_empty()) && self.format != Format::Zip {
                return Some("密码只对 ZIP 生效：把输出格式换回 ZIP，或清空密码");
            }
            if !pw.is_empty() && pw != pw2 {
                return Some("两次输入的密码不一致");
            }
        }
        None
    }

    /// 当前生效的色板。切换主题后的一段时间内返回插值色板，做柔和过渡。
    fn pal(&self) -> Pal {
        if let Some((from, to, start)) = &self.theme_fade {
            let t = start.elapsed().as_secs_f32() / 0.35;
            if t < 1.0 {
                // ease-in-out：起止更缓，中段更快，观感顺滑
                let e = if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                };
                return theme::blend(from, to, e);
            }
        }
        theme::pal(self.dark)
    }

    /// 触发一次主题切换过渡：从当前（可能是插值中的）色板过渡到目标主题。
    fn fade_to(&mut self, dark: bool, ctx: &egui::Context) {
        if self.dark == dark {
            return;
        }
        let from = self.pal();
        self.dark = dark;
        self.theme_fade = Some((from, theme::pal(dark), Instant::now()));
        // 窗口边框（深色标题栏 / 浅色）立即切换，不跟着渐变，避免系统材质抖动
        self.chrome_applied = None;
        self.applied_dark = None;
        ctx.request_repaint();
    }

    /// 把窗口边框样式下发给系统。主题变化时重新下发（圆角、无系统按钮、深色边框）。
    fn sync_chrome(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        if self.chrome_applied == Some(self.dark) {
            return;
        }
        self.chrome_applied = Some(self.dark);
        let _ = winfx::prepare(hwnd, self.dark);
        // 面板填充色变了，样式得重刷一遍
        self.applied_dark = None;
    }

    /// 当前页面正在编辑的文件队列。UI 侧一律按页面分流，
    /// 压缩页和解压页各有各的列表，互不影响。
    fn list(&self) -> &Vec<PathBuf> {
        if self.page == Page::Extract {
            &self.ext_inputs
        } else {
            &self.comp_inputs
        }
    }

    fn total_input(&self) -> u64 {
        self.list()
            .iter()
            .map(|p| self.sizes.get(p).copied().unwrap_or(0))
            .sum()
    }

    fn size_of(&self, p: &std::path::Path) -> u64 {
        self.sizes.get(p).copied().unwrap_or(0)
    }

    fn toast(&mut self, msg: impl Into<String>, err: bool) {
        self.toast = Some((msg.into(), Instant::now(), err));
        self.toast_task = false;
    }

    /// 右键菜单安装/卸载：扔到工作线程。
    ///
    /// `Add-AppxPackage -Register` 和 `Remove-AppxPackage` 都要起 PowerShell，
    /// 一两秒到十几秒不等；同步跑会把消息循环停住，Windows 判定「未响应」，
    /// 弹「关闭程序 / 等待程序响应」——2026-12-04 的截图就是这么来的。
    pub(crate) fn start_menu_job(&mut self, ctx: &egui::Context, install: bool) {
        if self.menu_job.is_some() {
            self.toast("右键菜单操作还没结束，请稍候", true);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let r = if install {
                crate::menu::install()
            } else {
                crate::menu::uninstall()
            };
            let _ = tx.send(r.map_err(|e| format!("{e:#}")));
            ctx2.request_repaint();
        });
        self.menu_job = Some((install, rx));
        self.toast(
            if install {
                "正在安装右键菜单…"
            } else {
                "正在卸载右键菜单…"
            },
            false,
        );
    }

    /// 轮询后台菜单任务：完成即报告结果。
    fn poll_menu(&mut self, ctx: &egui::Context) {
        let Some((install, rx)) = self.menu_job.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.toast(msg, false);
                ctx.request_repaint();
            }
            Ok(Err(e)) => {
                self.toast(
                    format!("{}失败：{e}", if install { "安装" } else { "卸载" }),
                    true,
                );
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.menu_job = Some((install, rx));
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            // 线程没了：当失败处理，别让按钮一直处于「进行中」
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast("右键菜单操作已中断", true);
            }
        }
    }

    /// 目标目录写不进去时，用一模一样的参数提权重跑。
    fn elevate_args(&self) -> Vec<String> {
        let out = self.resolve_out().display().to_string();
        let mut args = Vec::new();
        for input in self.list() {
            args.push("--extract".into());
            args.push(input.display().to_string());
            args.push("-o".into());
            args.push(out.clone());
            if !self.password.trim().is_empty() {
                args.push("-p".into());
                args.push(self.password.clone());
            }
        }
        args
    }

    /// 探测输出目录是否可写。失败返回 true 表示需要管理员权限。
    fn out_needs_admin(&self) -> bool {
        let out = self.resolve_out();
        if std::fs::create_dir_all(&out).is_err() {
            return true;
        }
        let probe = out.join(format!(".mio-uac-{}.tmp", std::process::id()));
        let need = match std::fs::write(&probe, b"") {
            Ok(()) => false,
            Err(e) => e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(5),
        };
        let _ = std::fs::remove_file(&probe);
        need
    }

    fn request_elevation(&mut self) {
        if self.elevating || self.quit_after_elevate {
            return;
        }
        self.elevating = true;
        match winfx::elevate(&self.elevate_args()) {
            Ok(()) => {
                self.quit_after_elevate = true;
            }
            Err(1223) => {
                // ERROR_CANCELLED：用户在 UAC 上点了「否」
                self.toast("权限不足：已取消 UAC 提权，无法写入目标目录", true);
                self.elevating = false;
            }
            Err(code) => {
                self.toast(
                    format!("权限不足：提权失败（错误 {code}），无法写入目标目录"),
                    true,
                );
                self.elevating = false;
            }
        }
    }

    /// 属于任务窗口的轻提示。任务跑起来以后用户盯着的是任务窗口，
    /// 这时把「已取消 / 失败原因 / 密码已入库」弹在主窗口等于没弹。
    fn toast_job(&mut self, msg: impl Into<String>, err: bool) {
        self.toast(msg, err);
        self.toast_task = true;
    }

    fn add_inputs(&mut self, list: Vec<PathBuf>) {
        let extract = self.page == Page::Extract;
        for p in list {
            let dst = if extract { &mut self.ext_inputs } else { &mut self.comp_inputs };
            if !dst.iter().any(|x| x == &p) {
                // 只在这里走一次盘；之后每帧都读缓存
                self.sizes.insert(p.clone(), walk_size(&p));
                dst.push(p);
            }
        }
        if self.same_dir {
            let first = if extract { self.ext_inputs.first() } else { self.comp_inputs.first() };
            if let Some(parent) = first.and_then(|p| p.parent()) {
                self.out_dir = parent.display().to_string();
            }
        }
        // 输入变了，归档预览跟着失效
        self.preview = None;
    }

    fn remove_input(&mut self, i: usize) {
        let dst = if self.page == Page::Extract { &mut self.ext_inputs } else { &mut self.comp_inputs };
        if i < dst.len() {
            let p = dst.remove(i);
            self.sizes.remove(&p);
            self.preview = None;
        }
    }

    fn clear_inputs(&mut self) {
        if self.page == Page::Extract {
            self.ext_inputs.clear();
        } else {
            self.comp_inputs.clear();
        }
        self.sizes.clear();
        self.preview = None;
    }

    /// 把当前界面状态打包成偏好快照。
    fn snapshot(&self) -> Prefs {
        Prefs {
            dark: self.dark,
            nav_collapsed: self.nav_collapsed,
            open_after: self.open_after,
            format: format_code(self.format).to_string(),
            algo: algo_code(self.algo).to_string(),
            level: self.level,
            block_mb: self.block_mb,
            threads: self.threads,
            verify: self.verify,
            same_dir: self.same_dir,
            out_dir: self.out_dir.clone(),
            save_pw: self.save_pw,
        }
    }

    /// 状态有变化就落盘（节流 0.6s，拖动滑块不会狂写磁盘）。
    fn persist(&mut self) {
        let snap = self.snapshot();
        if snap != self.saved {
            self.saved = snap;
            self.save_pending = true;
        }
        if self.save_pending && self.last_write.elapsed().as_millis() >= 600 {
            self.saved.save();
            self.last_write = Instant::now();
            self.save_pending = false;
        }
    }

    /// 请求打开系统对话框。真正的调用放在下一帧开头，避免在绘制中途弹模态窗口。
    fn pick(&mut self, what: PendingPick) {
        self.pickq = Some(what);
    }

    /// 打开系统对话框并收结果。
    ///
    /// 对话框本身在**工作线程**里跑：`IFileDialog::Show` 是阻塞的，放在 UI 线程上会
    /// 把消息循环停住，Windows 判定「无响应」，DWM 就给窗口画一条带标题栏的幽灵框——
    /// 自绘的无边框窗口会凭空长出一条系统标题栏和一圈白边。
    fn run_pick(&mut self, ctx: &egui::Context) {
        // 1) 先看上一轮的结果到了没
        if let Some((what, rx)) = self.pick_job.take() {
            match rx.try_recv() {
                Ok(picked) => {
                    self.apply_pick(what, picked);
                    // 对话框关掉、激活权还回来，同样再刷一次 NC，别留旧帧
                    if let Some(h) = self.hwnd {
                        winfx::refresh(h, self.dark);
                    }
                    ctx.request_repaint();
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.pick_job = Some((what, rx));
                    // 对话框开着时要继续出帧：出帧间距就是「万一标题栏被画回来」的
                    // 可见时长，120ms 肉眼能看见闪，压到 40ms 才补得及时。
                    ctx.request_repaint_after(std::time::Duration::from_millis(40));
                    return;
                }
                // 线程没了（对话框被强杀之类），当取消处理
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        // 2) 再处理排队中的请求
        let Some(what) = self.pickq.take() else {
            return;
        };
        let owner = self.hwnd.unwrap_or(0);
        let start = if what == PendingPick::BrowseOut {
            self.resolve_out()
        } else {
            self.list()
                .first()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| self.resolve_out())
        };
        // 弹窗前先刷一遍 NC：对话框接管激活权的那一刻，DWM 可能拿旧帧重画一次，
        // 窗口就会闪出系统标题栏。旧帧在这里丢掉，弹窗期间再怎么合成也不会冒出来。
        if owner != 0 {
            winfx::refresh(owner, self.dark);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let picked = match what {
                PendingPick::AddInputs => sysdlg::Picked::Files(sysdlg::pick_files(owner, &start)),
                _ => sysdlg::Picked::Folder(sysdlg::pick_folder(owner, &start)),
            };
            let _ = tx.send(picked);
            ctx2.request_repaint();
        });
        self.pick_job = Some((what, rx));
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
    }

    /// 对话框的结果落回状态。
    fn apply_pick(&mut self, what: PendingPick, picked: sysdlg::Picked) {
        match (what, picked) {
            (PendingPick::AddInputs, sysdlg::Picked::Files(files)) => {
                if !files.is_empty() {
                    self.add_inputs(files);
                    if self.page != Page::Extract {
                        self.page = Page::Compress;
                    }
                }
            }
            (PendingPick::AddFolders, sysdlg::Picked::Folder(Some(d))) => {
                self.add_inputs(vec![d]);
                if self.page != Page::Extract {
                    self.page = Page::Compress;
                }
            }
            (PendingPick::BrowseOut, sysdlg::Picked::Folder(Some(d))) => {
                self.out_dir = d.display().to_string();
                self.same_dir = false;
            }
            _ => {}
        }
    }

    /// 换页淡入：0.18s 内从 0 到 1，内容同时上浮 6px。
    fn page_anim(&self) -> f32 {
        (self.page_t0.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)
    }

    /// 解压页的归档内容预览：输入只有单个归档时读一次目录结构并缓存。
    fn ensure_preview(&mut self) {
        let one = match (self.list().len(), self.list().first()) {
            (1, Some(p)) => p.clone(),
            _ => {
                self.preview = None;
                return;
            }
        };
        if matches!(&self.preview, Some((p, _)) if p == &one) {
            return;
        }
        let data = preview::load(&one);
        self.preview = Some((one, data));
    }

    fn resolve_out(&self) -> PathBuf {
        if self.same_dir {
            self.list()
                .first()
                .and_then(|p| p.parent())
                .map(|x| x.to_path_buf())
                .unwrap_or_else(|| PathBuf::from(&self.out_dir))
        } else {
            PathBuf::from(&self.out_dir)
        }
    }

    /// 「打开文件夹 / 完成后打开」应该落在哪个目录。
    ///
    /// 解压单个包：进它的顶级目录（`Summary::tops`，引擎在决定落盘位置时一并算出，
    /// 不是事后去猜）。多个包、压缩任务、或刚结束的任务失败/取消时：输出目录。
    fn open_target(&self) -> PathBuf {
        if self.last_ok {
            if let Some(s) = &self.last {
                if let [top] = s.tops.as_slice() {
                    // 整包被跳过时引擎回传空路径，目录不存在就退回输出目录
                    if !top.as_os_str().is_empty() && top.is_dir() {
                        return top.clone();
                    }
                }
                if !s.dest.as_os_str().is_empty() {
                    return s.dest.clone();
                }
            }
        }
        self.resolve_out()
    }

    fn start(&mut self) {
        if self.busy() {
            return;
        }
        if self.list().is_empty() {
            self.toast("请先添加输入文件", true);
            return;
        }
        if let Some(why) = self.start_blocker() {
            self.toast(why, true);
            return;
        }
        let mode = if self.page == Page::Extract {
            Mode::Extract
        } else {
            Mode::Compress
        };
        // 写不进目标目录（Program Files / 系统盘根等）时先走 UAC，
        // 用同一批输入提权重启，而不是让任务在后台报一串失败。
        if mode == Mode::Extract && !winfx::is_admin() && self.out_needs_admin() {
            self.request_elevation();
            return;
        }
        let opts = JobOptions {
            mode,
            format: self.format,
            algo: self.algo,
            level: self.level,
            block_mb: self.block_mb,
            threads: self.threads.max(1),
            verify: self.verify,
            inputs: self.list().clone(),
            out_dir: self.resolve_out(),
            // 压缩读压缩页自己的密码框；解压才用解压页那个，两页不串
            password: {
                let src = if mode == Mode::Compress { &self.comp_pw } else { &self.password };
                if src.trim().is_empty() {
                    None
                } else {
                    Some(src.clone())
                }
            },
        };
        let job = engine::start(opts);
        self.run_is_extract = mode == Mode::Extract;
        self.prog = Some(job.prog.clone());
        self.gate = Some(job.conflicts.clone());
        self.conflict = None;
        self.conflict_apply = false;
        self.job = Some(job);
        // 新任务开始：上一次的结果只留着显示，不能再当成本次结果去「打开文件夹」
        self.last_ok = false;
        self.banner_t0 = Some(Instant::now());
        // 任务一开就弹自己的窗口：主界面可以继续用来加下一批文件
        self.task_open = true;
        self.task_err = None;
        self.task_rows = None;
        self.task_hwnd = None;
        self.task_only_err = false;
        self.log.clear();
        self.log.push(format!(
            "开始{} · {} 线程 · {}",
            if mode == Mode::Compress { "压缩" } else { "解压" },
            self.threads,
            self.algo.label()
        ));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(job) = &self.job {
            while let Ok(e) = job.rx.try_recv() {
                events.push(e);
            }
        }
        let mut done = false;
        for e in events {
            match e {
                Event::Log(s) => self.log.push(s),
                Event::Finished(res) => {
                    done = true;
                    match res {
                        Ok(s) => {
                            self.task_err = None;
                            self.log.push(format!(
                                "完成 · 输出 {} · 耗时 {:.2}s · 平均 {}/s",
                                widgets::human_bytes(s.out_bytes),
                                s.seconds,
                                widgets::human_bytes((s.in_bytes as f64 / s.seconds.max(0.001)) as u64)
                            ));
                            self.last = Some(s);
                            self.last_ok = true;
                            // 密码只有在解压真正成功后才证明是对的，此时才入库
                            let pw = self.password.trim().to_string();
                            if self.save_pw && !pw.is_empty() && self.run_is_extract {
                                if self.vault.remember(&pw) {
                                    self.log.push(format!(
                                        "已存入常用密码库（{} 个）",
                                        self.vault.entries.len()
                                    ));
                                    self.toast_job("操作完成 · 密码已存入常用库", false);
                                } else {
                                    self.log.push("该密码已在常用密码库中，已刷新使用记录".into());
                                    self.toast_job("操作完成", false);
                                }
                            } else {
                                self.toast_job("操作完成", false);
                            }
                            // 勾了「完成后打开所在目录」就自动定位过去。
                            // 解压进的是新建的那个文件夹，不是输出根目录。
                            if self.open_after {
                                sysdlg::reveal_dir(&self.open_target());
                            }
                        }
                        Err(fail) => {
                            let msg = fail.to_string();
                            let cancelled = fail.is_cancel();
                            // 任务窗口把它顶在列表上方：用户先看到原因，再看清单
                            self.task_err = Some(if cancelled {
                                ("任务已取消，未完成的文件没有写入。".into(), false)
                            } else {
                                (msg.clone(), true)
                            });
                            if cancelled {
                                // 主动取消不是错误，别用红色失败提示吓人
                                self.log.push("已取消".into());
                                self.toast_job("已取消", false);
                            } else {
                                self.log.push(format!("失败：{msg}"));
                                // 按失败原因的类型处理，不再靠错误文本猜：
                                // 密码问题是最常见的失败原因——与其让用户回卡片再点一次，
                                // 不如就地弹窗补输，确认后直接重跑
                                match &fail {
                                    engine::Fail::NeedPassword | engine::Fail::WrongPassword
                                        if self.run_is_extract =>
                                    {
                                        let empty = matches!(fail, engine::Fail::NeedPassword);
                                        self.log.push(
                                            if empty {
                                                "提示：该归档已加密，已在弹窗里等你输入密码。"
                                            } else {
                                                "提示：密码不对，已在弹窗里等你重试。"
                                            }
                                            .into(),
                                        );
                                        self.page = Page::Extract;
                                        self.pw_ask = Some(PwAsk {
                                            pw: self.password.clone(),
                                            reveal: false,
                                            save: self.save_pw,
                                            error: if empty {
                                                None
                                            } else {
                                                Some("这个密码不对，再试一次".into())
                                            },
                                            focus: true,
                                            pick: false,
                                        });
                                        self.dlg_t0 = Instant::now();
                                    }
                                    engine::Fail::AccessDenied(_)
                                        if self.run_is_extract && !winfx::is_admin() =>
                                    {
                                        self.request_elevation();
                                    }
                                    _ => {}
                                }
                                self.toast_job(format!("失败：{msg}"), true);
                            }
                        }
                    }
                }
            }
        }
        if done {
            self.job = None;
            self.gate = None;
            self.conflict = None;
            self.banner_t0 = None;
        }
        // 后台撞到同名文件：取一条请求出来弹窗；弹窗没答完之前不再取新的
        if self.conflict.is_none() {
            if let Some(req) = self.gate.as_ref().and_then(|g| g.take()) {
                self.conflict = Some(req);
                self.conflict_apply = false;
                self.dlg_t0 = Instant::now();
            }
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        let expired = self
            .toast
            .as_ref()
            .map(|(_, t, _)| t.elapsed().as_secs_f32() > 4.0)
            .unwrap_or(false);
        if expired {
            self.toast = None;
        } else if self.toast.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    fn take_dropped(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_inputs(dropped);
            // 在解压页拖入文件时保持当前页，否则切到压缩页
            if self.page != Page::Extract {
                self.page = Page::Compress;
            }
        }
    }

    // -----------------------------------------------------------------------
    // 侧边导航
    // -----------------------------------------------------------------------


    // -----------------------------------------------------------------------
    // 标题栏
    // -----------------------------------------------------------------------


    // -----------------------------------------------------------------------
    // 顶部命令栏
    // -----------------------------------------------------------------------


    // -----------------------------------------------------------------------
    // 状态栏
    // -----------------------------------------------------------------------


    // -----------------------------------------------------------------------
    // 同名文件冲突弹窗
    // -----------------------------------------------------------------------

    /// 把用户决定回传给后台线程；选「取消」同时中止整个任务。
    fn answer_conflict(&mut self, act: ConflictAct) {
        if let Some(g) = &self.gate {
            g.answer(act, self.conflict_apply);
        }
        self.conflict = None;
        self.conflict_apply = false;
        if act == ConflictAct::Cancel {
            if let Some(j) = &self.job {
                j.cancel();
            }
            self.log.push("已取消：用户选择不覆盖同名文件".into());
            self.toast_job("已取消任务", false);
        }
    }


    /// 全局快捷键：只在没有输入焦点、没有弹层时生效，避免抢走密码框的按键。
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let modal = self.picker
            || self.conflict.is_some()
            || self.pw_edit.is_some()
            || self.pw_ask.is_some()
            || self.pickq.is_some()
            || self.pick_job.is_some();
        let (esc, ctrl_o, ctrl_shift_o) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::O),
                i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::O),
            )
        });

        if esc && !modal && self.busy() {
            if let Some(j) = &self.job {
                j.cancel();
            }
            self.toast_job("正在取消…", false);
        }
        if ctrl_o && !modal && !self.running() {
            self.pick(PendingPick::AddInputs);
        }
        if ctrl_shift_o && !modal && !self.running() {
            if self.page != Page::Compress {
                self.page = Page::Compress;
            }
            self.pick(PendingPick::AddFolders);
        }
    }
}

fn walk_size(p: &std::path::Path) -> u64 {    if p.is_file() {
        return std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    }
    let mut s = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            s += walk_size(&e.path());
        }
    }
    s
}

fn format_code(f: Format) -> &'static str {
    match f {
        Format::Csa => "csa",
        Format::Zip => "zip",
        Format::Tar => "tar",
        Format::Raw => "raw",
    }
}

fn format_from_code(s: &str) -> Format {
    match s {
        "zip" => Format::Zip,
        "tar" => Format::Tar,
        "raw" => Format::Raw,
        _ => Format::Csa,
    }
}

/// 算法 → 配置文件里的短名（与 `algo_from_name` 对称）
fn algo_code(a: Algo) -> &'static str {
    match a {
        Algo::Store => "store",
        Algo::Lz4 => "lz4",
        Algo::Snappy => "snappy",
        Algo::Zstd => "zstd",
        Algo::Brotli => "brotli",
        Algo::Deflate => "deflate",
        Algo::Bzip2 => "bzip2",
        Algo::Xz => "xz",
    }
}

fn default_out_dir() -> String {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let d = PathBuf::from(&profile).join("Desktop");
        if d.exists() {
            return d.display().to_string();
        }
        return profile;
    }
    ".".into()
}

/// 解析启动参数：`--open <归档>` 进解压页、`--compress <路径>` 进压缩页并预填。
/// 资源管理器双击关联文件、右键「用 MioCompression 压缩」都是走这条路径。
fn startup_args() -> (Option<Page>, Vec<PathBuf>) {
    let mut page: Option<Page> = None;
    let mut paths: Vec<PathBuf> = Vec::new();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let take = |k: usize| args.get(k + 1).map(PathBuf::from);
        match args[i].as_str() {
            "--open" => {
                if let Some(p) = take(i) {
                    page = Some(Page::Extract);
                    paths.push(p);
                    i += 2;
                    continue;
                }
            }
            "--compress" => {
                if let Some(p) = take(i) {
                    page = Some(Page::Compress);
                    paths.push(p);
                    i += 2;
                    continue;
                }
            }
            // 直接拖到 exe 上的裸路径：归档的本意是展开，所以默认进解压页
            a if !a.starts_with('-') => {
                page.get_or_insert(Page::Extract);
                paths.push(PathBuf::from(a));
            }
            _ => {}
        }
        i += 1;
    }
    (page, paths)
}

// ---------------------------------------------------------------------------
// 杂项绘制
// ---------------------------------------------------------------------------

/// 把嵌入的裸 RGBA 交给 egui 变成纹理。
///
/// 用 `from_rgba_unmultiplied` 是因为生成脚本写的就是直通 alpha（未预乘）；
/// 圆角是烘在 alpha 通道里的，所以绘制时不用再裁剪。
fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let s = crate::LOGO_SIZE;
    let img = egui::ColorImage::from_rgba_unmultiplied([s, s], crate::logo_data());
    ctx.load_texture("mio-logo", img, egui::TextureOptions::LINEAR)
}

/// 在 rect 内居中画 logo，保持正方形
fn paint_logo(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect) {
    let side = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), Vec2::splat(side));
    painter.image(
        tex.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// 标题栏上的一个窗口按钮（最小化 / 最大化 / 关闭）。
/// 关闭按钮悬停变红，是 Windows 11 的固定约定，照抄能省掉一次试错。
fn window_button(
    ui: &mut egui::Ui,
    p: &Pal,
    rect: Rect,
    ic: Ic,
    is_close: bool,
    id: &str,
) -> bool {
    let resp = ui.interact(rect, egui::Id::new(("wbtn", id)), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.08);
    if t > 0.0 {
        let fill = if is_close {
            theme::kind::VIDEO.gamma_multiply(t)
        } else {
            p.hover.gamma_multiply(t)
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let fg = if is_close && t > 0.6 {
        Color32::WHITE
    } else {
        // 用正文色而不是次级灰：浅色主题下 10px 的细线灰字几乎看不见
        p.text
    };
    widgets::icon(ui.painter(), rect.center(), 11.0, ic, fg, 1.4, p.surface);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 窗口贴边：给缩放光标，按下时直接发起系统缩放。
///
/// 无边框窗口的非客户区被 winit 压成了 0，系统级的边框命中区也就跟着没了，
/// 所以左右下三条边由我们自己接管：光标提示 + `BeginResize`（winit 会转成
/// `WM_SYSCOMMAND / SC_SIZE`）。顶部不接管，那里是标题栏。
fn edge_resize(ctx: &egui::Context) {
    let rect = ctx.screen_rect();
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    if !rect.contains(pos) {
        return;
    }
    use egui::viewport::ResizeDirection as Dir;
    let m = 6.0;
    let left = pos.x - rect.left() < m;
    let right = rect.right() - pos.x < m;
    let bottom = rect.bottom() - pos.y < m;
    let dir = match (left, right, bottom) {
        (true, _, true) => Some((egui::CursorIcon::ResizeSouthWest, Dir::SouthWest)),
        (_, true, true) => Some((egui::CursorIcon::ResizeSouthEast, Dir::SouthEast)),
        (true, _, _) => Some((egui::CursorIcon::ResizeWest, Dir::West)),
        (_, true, _) => Some((egui::CursorIcon::ResizeEast, Dir::East)),
        (_, _, true) => Some((egui::CursorIcon::ResizeSouth, Dir::South)),
        _ => None,
    };
    let Some((cursor, dir)) = dir else {
        return;
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

// ---------------------------------------------------------------------------
// eframe::App
// ---------------------------------------------------------------------------

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // 中性底色。毛玻璃由 DwmEnableBlurBehindWindow 在窗口底下提供，
        // 各面板的半透明填充决定模糊透出多少；底色本身保持稳定灰阶，
        // 面板间再小的缝隙也不会露出刺眼的原色壁纸。
        theme::pal(self.dark).bg.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.quit_after_elevate {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // winit 偶尔会把 WS_CAPTION 写回来（系统按钮「套娃」），每帧检查一次，
        // 绝大多数帧只是读一次 GWL_STYLE，开销可以忽略。
        if let Some(hwnd) = self.hwnd {
            let _ = winfx::ensure_no_caption(hwnd);
        }
        self.sync_chrome();
        // 主题过渡：过渡中每帧用插值色板刷样式并请求重绘，直到完成。
        let fading = self
            .theme_fade
            .as_ref()
            .map(|(_, _, start)| start.elapsed().as_secs_f32() < 0.36)
            .unwrap_or(false);
        let p = self.pal();
        if fading || self.applied_dark != Some(self.dark) {
            theme::apply_style(ctx, &p);
            self.applied_dark = Some(self.dark);
        }
        if fading {
            ctx.request_repaint();
        } else if self.theme_fade.is_some() {
            // 过渡刚结束：用最终色板再刷一次，清掉插值状态
            theme::apply_style(ctx, &p);
            self.theme_fade = None;
        }

        self.poll(ctx);
        self.poll_menu(ctx);
        self.take_dropped(ctx);
        self.shortcuts(ctx);
        // 系统对话框：排在绘制之前，避免在画到一半时开模态窗口
        self.run_pick(ctx);

        // 页面切换：识别到换页就重启动画，新内容淡入并轻微上浮
        if self.shown_page != self.page {
            self.shown_page = self.page;
            self.page_t0 = Instant::now();
            self.page_h = 700.0;
        }
        // 标题栏 → 标签导航 → 单列内容 → 弹窗 / 轻提示 / 拖拽
        view::shell(self, ctx);

        // 独立任务窗口：压缩/解压时自己开一个系统窗口，跑完停成结果页
        taskwin::show(self, ctx, &p);

        edge_resize(ctx);

        // 状态持久化：主题、参数、输出目录等，下次启动原样恢复
        self.persist();
    }

    /// 退出前最后落盘一次，保证「拖完滑块立刻关窗」也不丢设置
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.snapshot().save();
    }
}
