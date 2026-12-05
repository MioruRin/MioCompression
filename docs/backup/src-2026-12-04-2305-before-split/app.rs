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
#[path = "hooks.rs"]
mod hooks;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Compress,
    Extract,
    Vault,
    Engine,
    Integrate,
    About,
}

/// 密码库「新增/编辑」弹窗的状态
pub(crate) struct PwEdit {
    /// None = 新增，Some(i) = 编辑第 i 条
    idx: Option<usize>,
    pw: String,
    reveal: bool,
    error: Option<String>,
}

/// 解压时被加密拦下：在弹窗里补输密码。
/// 密码本身不写回 `App::password` 以外的任何地方，直到用户确认。
pub(crate) struct PwAsk {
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
pub(crate) enum PendingPick {
    /// 只改输出目录（「压缩到…」/「解压到…」/「更改」）
    BrowseOut,
    /// 往输入列表里加文件
    AddInputs,
    /// 往输入列表里加文件夹
    AddFolders,
}


/// 压缩 / 解压参数（会随偏好落盘）
pub(crate) struct Opt {
    pub format: Format,
    pub algo: Algo,
    pub level: i32,
    pub block_mb: u32,
    pub threads: usize,
    pub verify: bool,
    pub same_dir: bool,
    pub out_dir: String,
    /// 任务完成后自动打开输出目录
    pub open_after: bool,
}

/// 输入队列与它们的体积缓存
pub(crate) struct Files {
    /// 压缩页的文件队列；与解压页互相独立，互不联动
    pub comp_inputs: Vec<PathBuf>,
    /// 解压页的归档队列
    pub ext_inputs: Vec<PathBuf>,
    /// 每个输入的大小缓存：递归统计目录很贵，绝不能每帧重算
    pub sizes: std::collections::HashMap<PathBuf, u64>,
    /// 后台统计线程的结果通道：目录大时统计要几秒，不能卡住界面
    pub size_rx: std::sync::mpsc::Receiver<(PathBuf, u64)>,
    /// 与 `size_rx` 配对的发送端：每批输入起一个线程，各拿一份克隆
    pub size_tx: std::sync::mpsc::Sender<(PathBuf, u64)>,
    /// 归档内容预览（解压页）：按来源路径缓存，避免每帧读盘
    pub preview: Option<(PathBuf, preview::Preview)>,
}

/// 密码与常用密码库
pub(crate) struct Pw {
    /// 归档解压密码（仅解压页使用）
    pub password: String,
    pub show_pw: bool,
    /// 压缩页的密码（仅 ZIP 生效）与确认框；与解压页的密码互不相干
    pub comp_pw: String,
    pub comp_pw2: String,
    pub comp_show_pw: bool,
    /// 解压成功后把本次密码存入常用密码库
    pub save_pw: bool,
    /// 常用密码库
    pub vault: Vault,
    /// 密码库页面：当前展开的那一条（同一时刻只展开一条，避免一屏全是明文）
    pub vault_reveal: Option<String>,
    /// 新增/编辑弹窗
    pub pw_edit: Option<PwEdit>,
    /// 解压到一半才发现要密码：弹窗补输，确认后原样重跑（不用回卡片改再点一次）
    pub pw_ask: Option<PwAsk>,
    /// 「选择常用密码」弹窗
    pub picker: bool,
}

/// 一次正在运行 / 刚结束的任务
pub(crate) struct Task {
    pub job: Option<Job>,
    /// 当前任务是否为解压（决定成功后是否把密码入库）
    pub run_is_extract: bool,
    pub prog: Option<Arc<Progress>>,
    /// 同名冲突闸门（任务运行期间有效）
    pub gate: Option<Arc<Conflicts>>,
    /// 正在等待用户决定的那一条冲突
    pub conflict: Option<engine::ConflictReq>,
    /// 「剩余同名文件按同样方式处理」
    pub conflict_apply: bool,
    pub log: Vec<String>,
    pub last: Option<Summary>,
    /// `last` 是否就是刚结束的这次任务的结果。
    ///
    /// 任务失败或取消时 `last` 仍是上一次成功的数据（界面照常显示），但「打开文件夹」
    /// 不能再指向上一个任务的目录。
    pub last_ok: bool,
    /// 运行横幅的入场动画起点
    pub banner_t0: Option<Instant>,
    /// 提权子进程（目标目录不可写时，解压由它代做，本进程只显示进度）
    pub elev: Option<Elev>,
    /// `ShellExecuteEx(runas)` 在工作线程里等用户点 UAC，结果从这里回来
    pub elev_rx: Option<std::sync::mpsc::Receiver<std::result::Result<isize, u32>>>,
    /// 等待 UAC 回答期间，事先约好的状态文件路径
    pub pending_report: Option<PathBuf>,
    /// 任务因权限失败：等这次任务收尾后发起提权
    pub elev_pending: bool,
    /// 用户在关闭确认框里选了「取消任务并退出」：下一帧开头直接关窗，不再被拦
    pub quit_confirmed: bool,
}

/// 提权解压的子进程句柄与通信文件
pub(crate) struct Elev {
    /// 子进程句柄，用来判断它是否退出
    pub proc_: isize,
    /// 状态文件（进度 / 冲突 / 取消都经它）
    pub report: engine::elevate::Report,
    /// 正在等用户决定的冲突编号
    pub ask_id: u64,
    /// 父进程记的开始时间：子进程的耗时只算它自己的
    pub t0: Instant,
}

/// 任务窗口
pub(crate) struct TaskWin {
    /// 任务窗口是否在显示
    pub open: bool,
    /// 任务窗口的文件行快照与它对应的版本号（版本没变就不重拷）
    pub rows: Option<(u64, Vec<engine::Row>)>,
    /// 只看失败行
    pub only_err: bool,
    /// 任务窗口的本机句柄：找到后补一次无边框/圆角/深色标题
    pub hwnd: Option<isize>,
    /// 最近一次任务的异常结语：(说明, 是否为真错误)。
    /// 主动取消不算错误，用同一个字段但按中性色显示。
    pub err: Option<(String, bool)>,
    /// 上次任务窗口关闭时的位置与大小：下次在同一个地方弹出来
    pub geom: Option<[f32; 4]>,
    /// 本轮窗口是否已经下发过位置/大小：只在建窗那一帧下发，
    /// 之后每帧再下发会和用户的拖拽/缩放打架
    pub placed: bool,
}

/// 界面状态：主题、页面、动画、偏好、轻提示、系统对话框排队
pub(crate) struct Ui {
    pub dark: bool,
    pub applied_dark: Option<bool>,
    pub page: Page,

    /// 这条轻提示该画在任务窗口而不是主窗口
    pub toast_task: bool,
    pub toast: Option<(String, Instant, bool)>,
    /// 文件关联状态缓存，避免每帧都去读注册表
    pub assoc_cache: Option<(assoc::State, usize, Instant)>,
    /// 注册时是否顺带接管各格式的图标（品牌化）
    pub paint_icons: bool,

    /// 主题切换过渡：记录起止色板与起始时间，约 0.35s 内线性插值，避免瞬间跳变。
    /// None 表示当前没有过渡，直接用 `pal(dark)`。
    pub theme_fade: Option<(Pal, Pal, Instant)>,
    /// 上次下发给窗口的深色标记，主题变化时重新下发
    pub chrome_applied: Option<bool>,

    /// 界面偏好（主题、侧栏收起），退出/切换时落盘
    pub prefs: Prefs,
    /// 上次已落盘的快照：和当前状态不同才写文件，避免每帧都写磁盘
    pub saved: Prefs,
    pub last_write: Instant,
    /// 有改动还没写盘（拖动滑块时用来节流）
    pub save_pending: bool,

    /// 排队中的系统对话框请求：下一帧开头执行，避免绘制中途弹窗
    pub pickq: Option<PendingPick>,
    /// 正在等结果的系统对话框（对话框跑在工作线程，主线程继续出帧）
    pub pick_job: Option<(PendingPick, std::sync::mpsc::Receiver<sysdlg::Picked>)>,
    /// 右键菜单安装/卸载在后台跑（`Add-AppxPackage -Register` 要几秒，
    /// 同步执行会让主窗口被系统判为「未响应」）。值：(是否安装, 结果通道)
    pub menu_job: Option<(bool, std::sync::mpsc::Receiver<Result<String, String>>)>,
    /// 文件关联的启用 / 移除同样在后台跑（写注册表 + 现画 12 种格式的图标）。
    /// 值：(是否启用, 结果通道)，Ok 为成功后的提示，Err 为失败原因
    pub assoc_job: Option<(bool, std::sync::mpsc::Receiver<Result<String, String>>)>,

    /// 二级弹窗入场动画起点（密码编辑 / 密码选择共用）
    pub dlg_t0: Instant,
    /// 页面切换淡入起点
    pub page_t0: Instant,
    /// 上一帧测得的页面内容高度。超出窗口高度时，外层 ScrollArea 靠它决定能滚多远。
    pub page_h: f32,
    /// 上一帧的页面号：变了就重启动画
    pub shown_page: Page,
    /// 左侧导航是否收起成窄图标栏
    pub nav_collapsed: bool,
    /// 关闭主窗口时的确认框（任务进行中才弹）
    pub confirm_close: bool,

    /// 视觉检查用：伪造「正在运行」，看横幅 / 状态栏的完成度
    pub demo_busy: bool,
    /// 视觉检查用：强制显示拖拽落点遮罩
    pub demo_drop: bool,
    /// 视觉检查用：把密码选择弹窗当成空库来画（不动真实数据）
    pub demo_vault_empty: bool,
}

/// 硬件、系统与本窗口句柄：进页面只读一次
pub(crate) struct Sys {
    pub hw: HwInfo,
    /// 物理内存与系统版本
    pub ram_gb: Option<f64>,
    pub os_label: String,
    /// 角色图纹理（标题栏小标志 + 关于页大标志）
    pub logo: egui::TextureHandle,
    /// 主窗口句柄（无边框窗口需要自己补边框）
    pub hwnd: Option<isize>,
}

pub struct App {
    pub(crate) opt: Opt,
    pub(crate) files: Files,
    pub(crate) pw: Pw,
    pub(crate) task: Task,
    pub(crate) taskwin: TaskWin,
    pub(crate) ui: Ui,
    pub(crate) sys: Sys,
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
        let dark = prefs.dark;
        let hwnd = {
            use raw_window_handle::HasWindowHandle;
            cc.window_handle()
                .ok()
                .and_then(|h| winfx::hwnd_from_raw(h.as_raw()))
        };
        let mut page = hooks::page().unwrap_or(Page::Compress);

        // 命令行/右键菜单进来的预填：--open <归档> 或 --compress <路径>
        // 资源管理器右键、双击关联文件都是这条路径。
        let (arg_page, arg_paths) = startup_args();
        if let Some(p) = arg_page {
            page = p;
        }

        let nav_collapsed = prefs.nav_collapsed;
        let (size_tx, size_rx) = std::sync::mpsc::channel();

        let mut app = Self {
            opt: Opt {
                format: format_from_code(&prefs.format),                algo,
                level,
                block_mb: if matches!(prefs.block_mb, 1 | 2 | 4 | 8 | 16) {
                    prefs.block_mb
                } else {
                    4
                },
                threads,
                verify: prefs.verify,
                same_dir: prefs.same_dir,
                out_dir,
                open_after: prefs.open_after,
            },
            files: Files {
                comp_inputs: Vec::new(),
                ext_inputs: Vec::new(),
                sizes: std::collections::HashMap::new(),
                size_rx,
                size_tx,
                preview: None,
            },
            pw: Pw {
                password: String::new(),
                show_pw: false,
                comp_pw: String::new(),
                comp_pw2: String::new(),
                comp_show_pw: false,
                save_pw,
                vault,
                vault_reveal: None,
                pw_edit: None,
                pw_ask: None,
                picker: false,
            },
            task: Task {
                job: None,
                run_is_extract: false,
                prog: None,
                gate: None,
                conflict: None,
                conflict_apply: false,
                log: Vec::new(),
                last: None,
                last_ok: false,
                banner_t0: None,
                quit_confirmed: false,
                elev: None,
                elev_rx: None,
                pending_report: None,
                elev_pending: false,
            },
            taskwin: TaskWin {
                open: false,
                rows: None,
                only_err: false,
                hwnd: None,
                err: None,
                geom: prefs.task_geom.map(|g| g.map(|v| v as f32)),
                placed: false,
            },
            ui: Ui {
                dark,
                applied_dark: None,
                page,
                toast: None,
                toast_task: false,
                demo_busy: false,
                demo_drop: false,
                demo_vault_empty: false,
                assoc_cache: None,
                paint_icons: true,
                theme_fade: None,
                chrome_applied: None,
                saved: prefs.clone(),
                last_write: Instant::now(),
                save_pending: false,
                confirm_close: false,
                prefs,
                pickq: None,
                pick_job: None,
                menu_job: None,
                assoc_job: None,
                // 首帧直接是最终状态，避免启动就淡入（截图与冷启动都更稳）
                dlg_t0: Instant::now() - std::time::Duration::from_secs(9),
                page_t0: Instant::now() - std::time::Duration::from_secs(9),
                page_h: 700.0,
                shown_page: page,
                nav_collapsed,
            },
            sys: Sys {
                hw,
                hwnd,
                ram_gb: winfx::total_ram_gb(),
                os_label: winfx::os_label(),
                logo: load_logo(&cc.egui_ctx),
            },
        };
        if !arg_paths.is_empty() {
            app.add_inputs(arg_paths);
        }
        hooks::apply(&mut app, &cc.egui_ctx);
        // 首帧之前就把窗口边框样式定下来：圆角、无系统按钮
        app.sync_chrome();
        app
    }

    /// 滚动区 id 用：换页时每页保留各自的滚动位置
    fn page_key(&self) -> u8 {
        match self.ui.page {
            Page::Compress => 0,
            Page::Extract => 1,
            Page::Vault => 2,
            Page::Engine => 3,
            Page::Integrate => 4,
            Page::About => 5,
        }
    }

    fn busy(&self) -> bool {
        self.task.job.is_some() || self.task.elev.is_some() || self.task.elev_rx.is_some()
    }

    /// 界面上的「运行中」= 真的有任务，或截图用的伪运行。
    fn running(&self) -> bool {
        self.busy() || self.ui.demo_busy
    }

    /// 主按钮不可用的原因；返回 None 才允许开始。
    /// 把「为什么不能点」直接写在悬停提示里，比点了再报错省一次往返。
    fn start_blocker(&self) -> Option<&'static str> {
        if self.busy() {
            return Some("任务进行中，请等待完成或先取消");
        }
        if self.list().is_empty() {
            return Some(if self.ui.page == Page::Extract {
                "先添加要解压的归档文件"
            } else {
                "先添加要压缩的文件或文件夹"
            });
        }
        if self.ui.page == Page::Compress && self.opt.format == Format::Raw {
            let multi = self.list().len() > 1
                || self.list().first().map(|p| p.is_dir()).unwrap_or(false);
            if multi {
                return Some("单文件流只支持单个文件；文件夹请选 TAR 归档或 .csa");
            }
            if self.opt.algo == Algo::Store {
                return Some("「仅存储」没有压缩流；请换一种算法");
            }
        }
        if self.ui.page == Page::Compress {
            let pw = self.pw.comp_pw.trim();
            let pw2 = self.pw.comp_pw2.trim();
            // 压缩侧只有 ZIP 带标准加密：别的格式收了密码却做不出加密包，等于骗人
            if (!pw.is_empty() || !pw2.is_empty()) && self.opt.format != Format::Zip {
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
        if let Some((from, to, start)) = &self.ui.theme_fade {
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
        theme::pal(self.ui.dark)
    }

    /// 触发一次主题切换过渡：从当前（可能是插值中的）色板过渡到目标主题。
    fn fade_to(&mut self, dark: bool, ctx: &egui::Context) {
        if self.ui.dark == dark {
            return;
        }
        let from = self.pal();
        self.ui.dark = dark;
        self.ui.theme_fade = Some((from, theme::pal(dark), Instant::now()));
        // 窗口边框（深色标题栏 / 浅色）立即切换，不跟着渐变，避免系统材质抖动
        self.ui.chrome_applied = None;
        self.ui.applied_dark = None;
        ctx.request_repaint();
    }

    /// 把窗口边框样式下发给系统。主题变化时重新下发（圆角、无系统按钮、深色边框）。
    fn sync_chrome(&mut self) {
        let Some(hwnd) = self.sys.hwnd else {
            return;
        };
        if self.ui.chrome_applied == Some(self.ui.dark) {
            return;
        }
        self.ui.chrome_applied = Some(self.ui.dark);
        let _ = winfx::prepare(hwnd, self.ui.dark);
        // 面板填充色变了，样式得重刷一遍
        self.ui.applied_dark = None;
    }

    /// 当前页面正在编辑的文件队列。UI 侧一律按页面分流，
    /// 压缩页和解压页各有各的列表，互不影响。
    fn list(&self) -> &Vec<PathBuf> {
        if self.ui.page == Page::Extract {
            &self.files.ext_inputs
        } else {
            &self.files.comp_inputs
        }
    }

    fn total_input(&self) -> u64 {
        self.list()
            .iter()
            .map(|p| self.files.sizes.get(p).copied().unwrap_or(0))
            .sum()
    }

    fn size_of(&self, p: &std::path::Path) -> u64 {
        self.files.sizes.get(p).copied().unwrap_or(0)
    }

    fn toast(&mut self, msg: impl Into<String>, err: bool) {
        self.ui.toast = Some((msg.into(), Instant::now(), err));
        self.ui.toast_task = false;
    }

    /// 右键菜单安装/卸载：扔到工作线程。
    ///
    /// `Add-AppxPackage -Register` 和 `Remove-AppxPackage` 都要起 PowerShell，
    /// 一两秒到十几秒不等；同步跑会把消息循环停住，Windows 判定「未响应」，
    /// 弹「关闭程序 / 等待程序响应」——2026-12-04 的截图就是这么来的。
    pub(crate) fn start_menu_job(&mut self, ctx: &egui::Context, install: bool) {
        if self.ui.menu_job.is_some() {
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
        self.ui.menu_job = Some((install, rx));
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
        let Some((install, rx)) = self.ui.menu_job.take() else {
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
                self.ui.menu_job = Some((install, rx));
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            // 线程没了：当失败处理，别让按钮一直处于「进行中」
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast("右键菜单操作已中断", true);
            }
        }
    }

    /// 文件关联的启用 / 移除放到后台线程：写十几个注册表键、再现画 12 种格式的图标，
    /// 同步跑会让窗口被系统判「未响应」。结果由 [`poll_assoc_job`](Self::poll_assoc_job) 回收。
    pub(crate) fn start_assoc_job(&mut self, ctx: &egui::Context, register: bool) {
        if self.ui.assoc_job.is_some() {
            self.toast("文件关联操作还没结束，请稍候", true);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let paint = self.ui.paint_icons;
        std::thread::spawn(move || {
            let r = if register {
                crate::assoc::register(paint)
                    .map(|n| format!("已注册 {n} 种格式的关联"))
                    .map_err(|e| format!("注册失败：{e}"))
            } else {
                crate::assoc::unregister()
                    .map(|()| "已移除关联与图标".to_string())
                    .map_err(|e| format!("移除失败：{e}"))
            };
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
        self.ui.assoc_job = Some((register, rx));
        self.toast(
            if register { "正在注册文件关联…" } else { "正在移除文件关联…" },
            false,
        );
    }

    /// 轮询后台文件关联任务：完成后清掉状态缓存，让集成页重新去读注册表。
    fn poll_assoc_job(&mut self, ctx: &egui::Context) {
        let Some((register, rx)) = self.ui.assoc_job.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.ui.assoc_cache = None;
                self.toast(msg, false);
                ctx.request_repaint();
            }
            Ok(Err(e)) => {
                self.toast(e, true);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // 还没跑完：通道放回去，下一帧再看
                self.ui.assoc_job = Some((register, rx));
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            // 线程没了：当失败处理，别让按钮一直灰着
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast("文件关联操作已中断", true);
            }
        }
    }

    /// 任务卡住等用户拍板：提醒用户回到画着决策弹窗的那扇窗
    /// （任务窗口开着就是它，否则是兜底承接弹窗的主窗口）。
    fn ask_attention(&self) {
        winfx::attention(self.taskwin.hwnd.or(self.sys.hwnd).unwrap_or(0));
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

    /// 目标目录写不进去：用同样的输入提权，让**子进程**去解压，本进程保留窗口显示进度。
    ///
    /// 输入、输出目录与密码写进一个临时作业文件（`runas` 起的进程不继承环境变量，
    /// 密码又不能进命令行），子进程按状态文件回传进度。详见 `engine::elevate`。
    /// `ShellExecuteEx` 放在工作线程：它要等用户在 UAC 对话框上点确认，同步跑会卡住界面。
    fn request_elevation(&mut self, ctx: &egui::Context) {
        if self.task.elev_rx.is_some() || self.task.elev.is_some() {
            return;
        }
        let tag = format!(
            "mio-uac-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir();
        let job_path = dir.join(format!("{tag}.job"));
        let report_path = dir.join(format!("{tag}.state"));
        let spec = engine::elevate::JobSpec {
            inputs: self.list().clone(),
            out_dir: self.resolve_out(),
            password: (!self.pw.password.trim().is_empty()).then(|| self.pw.password.clone()),
            skip: false,
        };
        if let Err(e) = spec.write(&job_path) {
            self.toast(format!("无法创建提权作业文件：{e}"), true);
            return;
        }
        let args = vec![
            "--extract-job".into(),
            job_path.display().to_string(),
            "--report".into(),
            report_path.display().to_string(),
        ];
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let r = winfx::elevate_process(&args);
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
        self.task.elev_rx = Some(rx);
        self.task.pending_report = Some(report_path);
        self.toast_job("正在请求管理员权限…", false);
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }

    /// UAC 对话框有结果了：拿到进程句柄就把任务窗口摆出来开始显示进度。
    fn poll_elev_start(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.task.elev_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(proc_)) => {
                let report = engine::elevate::Report::new(
                    self.task.pending_report.take().unwrap_or_else(std::env::temp_dir),
                );
                self.begin_elevated(proc_, report);
                ctx.request_repaint();
            }
            Ok(Err(1223)) => {
                // ERROR_CANCELLED：用户在 UAC 上点了「否」
                if let Some(p) = self.task.pending_report.take() {
                    let _ = std::fs::remove_file(p.with_extension("job"));
                }
                self.toast_job("权限不足：已取消 UAC 提权，无法写入目标目录", true);
                ctx.request_repaint();
            }
            Ok(Err(code)) => {
                if let Some(p) = self.task.pending_report.take() {
                    let _ = std::fs::remove_file(p.with_extension("job"));
                }
                self.toast_job(
                    format!("权限不足：提权失败（错误 {code}），无法写入目标目录"),
                    true,
                );
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.task.elev_rx = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast_job("提权请求已中断", true);
            }
        }
    }

    /// 提权子进程开始跑了：一切按普通任务的样子摆好，只是进度来自状态文件。
    fn begin_elevated(&mut self, proc_: isize, report: engine::elevate::Report) {
        self.task.run_is_extract = true;
        self.task.prog = Some(Progress::new());
        self.task.conflict = None;
        self.task.conflict_apply = false;
        self.task.elev = Some(Elev {
            proc_,
            report,
            ask_id: 0,
            t0: Instant::now(),
        });
        self.task.last_ok = false;
        self.task.banner_t0 = Some(Instant::now());
        self.taskwin.open = true;
        self.taskwin.err = None;
        self.taskwin.rows = None;
        self.taskwin.hwnd = None;
        self.taskwin.placed = false;
        self.taskwin.only_err = false;
        self.task.log.clear();
        self.task.log.push("已获得管理员权限 · 提权解压开始".into());
        self.toast_job("已获得管理员权限，正在解压", false);
    }

    /// 提权解压进行中：读状态文件还原进度，转交同名冲突，子进程退出后收尾。
    fn poll_elev(&mut self, ctx: &egui::Context) {
        let Some(elev) = &self.task.elev else {
            return;
        };
        let report = elev.report.clone();
        let proc_ = elev.proc_;
        let t0 = elev.t0;
        match report.read() {
            Err(fin) => {
                self.finish_elevated(fin, t0);
                return;
            }
            Ok(Some(snap)) => {
                if let Some(pr) = &self.task.prog {
                    pr.restore(&snap);
                }
            }
            Ok(None) => {}
        }
        // 子进程挂起的冲突：交给现有的冲突弹窗
        if self.task.conflict.is_none() {
            if let Some((id, path, compress)) = report.take_ask() {
                self.task.conflict = Some(engine::ConflictReq { path, compress });
                self.task.conflict_apply = false;
                if let Some(e) = self.task.elev.as_mut() {
                    e.ask_id = id;
                }
                self.ui.dlg_t0 = Instant::now();
                self.ask_attention();
            }
        }
        // 进程先于结语退出（被杀 / 崩溃）
        if winfx::process_exited(proc_) && report.read().is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let fin = report.read().err().unwrap_or(engine::elevate::Final {
                fail: Some(engine::Fail::Other("提权进程意外退出，未完成".into())),
                dest: self.resolve_out(),
                tops: Vec::new(),
            });
            self.finish_elevated(fin, t0);
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// 提权子进程结束：按普通任务的口径收尾
    fn finish_elevated(&mut self, fin: engine::elevate::Final, t0: Instant) {
        if let Some(e) = self.task.elev.take() {
            winfx::close_process(e.proc_);
            e.report.cleanup();
        }
        self.task.gate = None;
        self.task.banner_t0 = None;
        self.task.conflict = None;
        let seconds = t0.elapsed().as_secs_f64();
        match fin.fail {
            Some(fail) => self.finish_fail(fail, true),
            None => {
                let s = self.task.prog.as_ref().map(|p| p.snapshot()).unwrap_or_default();
                self.finish_ok(Summary {
                    in_bytes: s.total,
                    out_bytes: s.done,
                    files: s.files_done,
                    seconds,
                    dest: fin.dest,
                    tops: fin.tops,
                });
            }
        }
    }

    /// 取消当前任务：普通任务置取消标志，提权子进程写 `.cancel` 文件
    fn cancel_job(&self) {
        if let Some(j) = &self.task.job {
            j.cancel();
        }
        if let Some(e) = &self.task.elev {
            e.report.cancel();
        }
    }

    /// 属于任务窗口的轻提示。任务跑起来以后用户盯着的是任务窗口，
    /// 这时把「已取消 / 失败原因 / 密码已入库」弹在主窗口等于没弹。
    fn toast_job(&mut self, msg: impl Into<String>, err: bool) {
        self.toast(msg, err);
        self.ui.toast_task = true;
    }

    fn add_inputs(&mut self, list: Vec<PathBuf>) {
        let extract = self.ui.page == Page::Extract;
        let mut fresh: Vec<PathBuf> = Vec::new();
        for p in list {
            let dst = if extract { &mut self.files.ext_inputs } else { &mut self.files.comp_inputs };
            if !dst.iter().any(|x| x == &p) {
                dst.push(p.clone());
                fresh.push(p);
            }
        }
        if !fresh.is_empty() {
            self.size_pending(fresh);
        }
        if self.opt.same_dir {
            let first = if extract { self.files.ext_inputs.first() } else { self.files.comp_inputs.first() };
            if let Some(parent) = first.and_then(|p| p.parent()) {
                self.opt.out_dir = parent.display().to_string();
            }
        }
        // 输入变了，归档预览跟着失效
        self.files.preview = None;
    }

    /// 把一批输入交给后台线程统计体积。
    ///
    /// 以前在 UI 线程同步递归：拖进一个几万文件的大目录，窗口要僵住好几秒，
    /// Windows 还会把它判成「未响应」。现在先入队显示（体积暂为 0），统计完再回填。
    fn size_pending(&mut self, paths: Vec<PathBuf>) {
        let tx = self.files.size_tx.clone();
        std::thread::spawn(move || {
            for p in paths {
                let n = crate::engine::fsutil::tree_size(&p);
                let _ = tx.send((p, n));
            }
        });
    }

    /// 收后台统计结果。有新结果就让界面重画一次。
    fn poll_sizes(&mut self, ctx: &egui::Context) {
        let mut got = false;
        while let Ok((p, n)) = self.files.size_rx.try_recv() {
            self.files.sizes.insert(p, n);
            got = true;
        }
        if got {
            ctx.request_repaint();
        }
    }

    fn remove_input(&mut self, i: usize) {
        let dst = if self.ui.page == Page::Extract { &mut self.files.ext_inputs } else { &mut self.files.comp_inputs };
        if i < dst.len() {
            let p = dst.remove(i);
            self.files.sizes.remove(&p);
            self.files.preview = None;
        }
    }

    /// 清空**当前页**的队列。体积缓存只删这一页的条目：
    /// 以前连另一页的缓存一起清掉，切回去时所有文件的大小都显示成 0。
    fn clear_inputs(&mut self) {
        let (dst, keep) = if self.ui.page == Page::Extract {
            (&mut self.files.ext_inputs, &self.files.comp_inputs)
        } else {
            (&mut self.files.comp_inputs, &self.files.ext_inputs)
        };
        let removed = std::mem::take(dst);
        for p in &removed {
            // 另一页还引用着同一个路径时保留它的大小
            if !keep.iter().any(|x| x == p) {
                self.files.sizes.remove(p);
            }
        }
        self.files.preview = None;
    }

    /// 把当前界面状态打包成偏好快照。
    fn snapshot(&self) -> Prefs {
        Prefs {
            dark: self.ui.dark,
            nav_collapsed: self.ui.nav_collapsed,
            open_after: self.opt.open_after,
            format: format_code(self.opt.format).to_string(),
            algo: algo_code(self.opt.algo).to_string(),
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            threads: self.opt.threads,
            verify: self.opt.verify,
            same_dir: self.opt.same_dir,
            out_dir: self.opt.out_dir.clone(),
            save_pw: self.pw.save_pw,
            task_geom: self.taskwin.geom.map(|g| g.map(|v| v.round() as i32)),
        }
    }

    /// 状态有变化就落盘（节流 0.6s，拖动滑块不会狂写磁盘）。
    fn persist(&mut self) {
        let snap = self.snapshot();
        if snap != self.ui.saved {
            self.ui.saved = snap;
            self.ui.save_pending = true;
        }
        if self.ui.save_pending && self.ui.last_write.elapsed().as_millis() >= 600 {
            self.ui.saved.save();
            self.ui.last_write = Instant::now();
            self.ui.save_pending = false;
        }
    }

    /// 请求打开系统对话框。真正的调用放在下一帧开头，避免在绘制中途弹模态窗口。
    fn pick(&mut self, what: PendingPick) {
        self.ui.pickq = Some(what);
    }

    /// 打开系统对话框并收结果。
    ///
    /// 对话框本身在**工作线程**里跑：`IFileDialog::Show` 是阻塞的，放在 UI 线程上会
    /// 把消息循环停住，Windows 判定「无响应」，DWM 就给窗口画一条带标题栏的幽灵框——
    /// 自绘的无边框窗口会凭空长出一条系统标题栏和一圈白边。
    fn run_pick(&mut self, ctx: &egui::Context) {
        // 1) 先看上一轮的结果到了没
        if let Some((what, rx)) = self.ui.pick_job.take() {
            match rx.try_recv() {
                Ok(picked) => {
                    self.apply_pick(what, picked);
                    // 对话框关掉、激活权还回来，同样再刷一次 NC，别留旧帧
                    if let Some(h) = self.sys.hwnd {
                        winfx::refresh(h, self.ui.dark);
                    }
                    ctx.request_repaint();
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.ui.pick_job = Some((what, rx));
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
        let Some(what) = self.ui.pickq.take() else {
            return;
        };
        let owner = self.sys.hwnd.unwrap_or(0);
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
            winfx::refresh(owner, self.ui.dark);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let title = if self.ui.page == Page::Extract {
            "选择要解压的归档"
        } else {
            "选择要压缩的文件"
        }
        .to_string();
        std::thread::spawn(move || {
            let picked = match what {
                PendingPick::AddInputs => sysdlg::Picked::Files(sysdlg::pick_files(owner, &start, &title)),
                _ => sysdlg::Picked::Folder(sysdlg::pick_folder(owner, &start)),
            };
            let _ = tx.send(picked);
            ctx2.request_repaint();
        });
        self.ui.pick_job = Some((what, rx));
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
    }

    /// 对话框的结果落回状态。
    fn apply_pick(&mut self, what: PendingPick, picked: sysdlg::Picked) {
        match (what, picked) {
            (PendingPick::AddInputs, sysdlg::Picked::Files(files)) => {
                if !files.is_empty() {
                    self.add_inputs(files);
                    if self.ui.page != Page::Extract {
                        self.ui.page = Page::Compress;
                    }
                }
            }
            (PendingPick::AddFolders, sysdlg::Picked::Folder(Some(d))) => {
                self.add_inputs(vec![d]);
                if self.ui.page != Page::Extract {
                    self.ui.page = Page::Compress;
                }
            }
            (PendingPick::BrowseOut, sysdlg::Picked::Folder(Some(d))) => {
                self.opt.out_dir = d.display().to_string();
                self.opt.same_dir = false;
            }
            _ => {}
        }
    }

    /// 换页淡入：0.18s 内从 0 到 1，内容同时上浮 6px。
    fn page_anim(&self) -> f32 {
        (self.ui.page_t0.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)
    }

    /// 解压页的归档内容预览：输入只有单个归档时读一次目录结构并缓存。
    fn ensure_preview(&mut self) {
        let one = match (self.list().len(), self.list().first()) {
            (1, Some(p)) => p.clone(),
            _ => {
                self.files.preview = None;
                return;
            }
        };
        if matches!(&self.files.preview, Some((p, _)) if p == &one) {
            return;
        }
        let data = preview::load(&one);
        self.files.preview = Some((one, data));
    }

    fn resolve_out(&self) -> PathBuf {
        if self.opt.same_dir {
            self.list()
                .first()
                .and_then(|p| p.parent())
                .map(|x| x.to_path_buf())
                .unwrap_or_else(|| PathBuf::from(&self.opt.out_dir))
        } else {
            PathBuf::from(&self.opt.out_dir)
        }
    }

    /// 「打开文件夹 / 完成后打开」应该落在哪个目录。
    ///
    /// 解压单个包：进它的顶级目录（`Summary::tops`，引擎在决定落盘位置时一并算出，
    /// 不是事后去猜）。多个包、压缩任务、或刚结束的任务失败/取消时：输出目录。
    fn open_target(&self) -> PathBuf {
        if self.task.last_ok {
            if let Some(s) = &self.task.last {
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

    fn start(&mut self, ctx: &egui::Context) {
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
        let mode = if self.ui.page == Page::Extract {
            Mode::Extract
        } else {
            Mode::Compress
        };
        // 写不进目标目录（Program Files / 系统盘根等）时先走 UAC，
        // 用同一批输入提权重启，而不是让任务在后台报一串失败。
        if mode == Mode::Extract && !winfx::is_admin() && self.out_needs_admin() {
            self.request_elevation(ctx);
            return;
        }
        let opts = JobOptions {
            mode,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            threads: self.opt.threads.max(1),
            verify: self.opt.verify,
            inputs: self.list().clone(),
            out_dir: self.resolve_out(),
            // 压缩读压缩页自己的密码框；解压才用解压页那个，两页不串
            password: {
                let src = if mode == Mode::Compress { &self.pw.comp_pw } else { &self.pw.password };
                if src.trim().is_empty() {
                    None
                } else {
                    Some(src.clone())
                }
            },
        };
        let job = engine::start(opts);
        self.task.run_is_extract = mode == Mode::Extract;
        self.task.prog = Some(job.prog.clone());
        self.task.gate = Some(job.conflicts.clone());
        self.task.conflict = None;
        self.task.conflict_apply = false;
        self.task.job = Some(job);
        // 新任务开始：上一次的结果只留着显示，不能再当成本次结果去「打开文件夹」
        self.task.last_ok = false;
        self.task.banner_t0 = Some(Instant::now());
        // 任务一开就弹自己的窗口：主界面可以继续用来加下一批文件
        self.taskwin.open = true;
        self.taskwin.err = None;
        self.taskwin.rows = None;
        self.taskwin.hwnd = None;
        self.taskwin.placed = false;
        self.taskwin.only_err = false;
        self.task.log.clear();
        self.task.log.push(format!(
            "开始{} · {} 线程 · {}",
            if mode == Mode::Compress { "压缩" } else { "解压" },
            self.opt.threads,
            self.opt.algo.label()
        ));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(job) = &self.task.job {
            while let Ok(e) = job.rx.try_recv() {
                events.push(e);
            }
        }
        let mut done = false;
        for e in events {
            match e {
                Event::Log(s) => self.task.log.push(s),
                Event::Finished(res) => {
                    done = true;
                    match res {
                        Ok(s) => self.finish_ok(s),
                        Err(fail) => self.finish_fail(fail, false),
                    }
                }
            }
        }
        if done {
            self.task.job = None;
            self.task.gate = None;
            self.task.conflict = None;
            self.task.banner_t0 = None;
        }
        // 任务中途才发现目标目录不可写：收尾后再发起提权
        if self.task.elev_pending && self.task.job.is_none() {
            self.task.elev_pending = false;
            self.request_elevation(ctx);
        }
        // 后台撞到同名文件：取一条请求出来弹窗；弹窗没答完之前不再取新的
        if self.task.conflict.is_none() {
            if let Some(req) = self.task.gate.as_ref().and_then(|g| g.take()) {
                self.task.conflict = Some(req);
                self.task.conflict_apply = false;
                self.ui.dlg_t0 = Instant::now();
                self.ask_attention();
            }
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        let expired = self.ui.toast
            .as_ref()
            .map(|(_, t, _)| t.elapsed().as_secs_f32() > 4.0)
            .unwrap_or(false);
        if expired {
            self.ui.toast = None;
        } else if self.ui.toast.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    /// 任务成功：写日志、密码入库、按需打开目录。普通任务与提权子进程共用。
    fn finish_ok(&mut self, s: Summary) {
        self.taskwin.err = None;
        self.task.log.push(format!(
            "完成 · 输出 {} · 耗时 {:.2}s · 平均 {}/s",
            widgets::human_bytes(s.out_bytes),
            s.seconds,
            widgets::human_bytes((s.in_bytes as f64 / s.seconds.max(0.001)) as u64)
        ));
        self.task.last = Some(s);
        self.task.last_ok = true;
        // 密码只有在解压真正成功后才证明是对的，此时才入库
        let pw = self.pw.password.trim().to_string();
        if self.pw.save_pw && !pw.is_empty() && self.task.run_is_extract {
            if self.pw.vault.remember(&pw) {
                self.task.log.push(format!(
                    "已存入常用密码库（{} 个）",
                    self.pw.vault.entries.len()
                ));
                self.toast_job("操作完成 · 密码已存入常用库", false);
            } else {
                self.task.log.push("该密码已在常用密码库中，已刷新使用记录".into());
                self.toast_job("操作完成", false);
            }
        } else {
            self.toast_job("操作完成", false);
        }
        // 勾了「完成后打开所在目录」就自动定位过去。
        // 解压进的是新建的那个文件夹，不是输出根目录。
        if self.opt.open_after {
            sysdlg::reveal_dir(&self.open_target());
        }
    }

    /// 任务失败 / 取消。普通任务与提权子进程共用；
    /// `elevated` 为真表示这次本来就是提权跑的，不能再触发提权（否则会无限重试）。
    fn finish_fail(&mut self, fail: engine::Fail, elevated: bool) {
        let msg = fail.to_string();
        let cancelled = fail.is_cancel();
        // 任务窗口把它顶在列表上方：用户先看到原因，再看清单
        self.taskwin.err = Some(if cancelled {
            ("任务已取消，未完成的文件没有写入。".into(), false)
        } else {
            (msg.clone(), true)
        });
        if cancelled {
            // 主动取消不是错误，别用红色失败提示吓人
            self.task.log.push("已取消".into());
            self.toast_job("已取消", false);
            return;
        }
        self.task.log.push(format!("失败：{msg}"));
        // 按失败原因的类型处理，不再靠错误文本猜：
        // 密码问题是最常见的失败原因——与其让用户回卡片再点一次，
        // 不如就地弹窗补输，确认后直接重跑
        match &fail {
            engine::Fail::NeedPassword | engine::Fail::WrongPassword if self.task.run_is_extract => {
                let empty = matches!(fail, engine::Fail::NeedPassword);
                self.task.log.push(
                    if empty {
                        "提示：该归档已加密，已在弹窗里等你输入密码。"
                    } else {
                        "提示：密码不对，已在弹窗里等你重试。"
                    }
                    .into(),
                );
                self.ui.page = Page::Extract;
                self.pw.pw_ask = Some(PwAsk {
                    pw: self.pw.password.clone(),
                    reveal: false,
                    save: self.pw.save_pw,
                    error: if empty {
                        None
                    } else {
                        Some("这个密码不对，再试一次".into())
                    },
                    focus: true,
                    pick: false,
                });
                self.ui.dlg_t0 = Instant::now();
                self.ask_attention();
            }
            engine::Fail::AccessDenied(_) if !elevated && !winfx::is_admin() => {
                self.task.elev_pending = true;
            }
            _ => {}
        }
        self.toast_job(format!("失败：{msg}"), true);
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
            if self.ui.page != Page::Extract {
                self.ui.page = Page::Compress;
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
        let all = self.task.conflict_apply;
        if let Some(g) = &self.task.gate {
            g.answer(act, all);
        }
        // 提权子进程的冲突：答案写进 .ans 文件
        if let Some(e) = &self.task.elev {
            e.report.answer(e.ask_id, act, all);
        }
        self.task.conflict = None;
        self.task.conflict_apply = false;
        if act == ConflictAct::Cancel {
            self.cancel_job();
            self.task.log.push("已取消：用户选择不覆盖同名文件".into());
            self.toast_job("已取消任务", false);
        }
    }

    /// 全局快捷键：只在没有输入焦点、没有弹层时生效，避免抢走密码框的按键。
    /// 例外是 Esc：有弹窗时优先关弹窗。
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if esc {
            // Esc 关弹窗（由外到内只关最上面一层）。
            // 同名冲突弹窗不响应 Esc：它和点遮罩一样按「忽略」处理，必须明确选择。
            if self.ui.confirm_close {
                self.ui.confirm_close = false;
                return;
            }
            if self.pw.pw_ask.is_some() {
                self.pw.pw_ask = None;
                return;
            }
            if self.pw.pw_edit.is_some() {
                self.pw.pw_edit = None;
                return;
            }
            if self.pw.picker {
                self.pw.picker = false;
                return;
            }
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let modal = self.pw.picker
            || self.task.conflict.is_some()
            || self.pw.pw_edit.is_some()
            || self.pw.pw_ask.is_some()
            || self.ui.pickq.is_some()
            || self.ui.pick_job.is_some()
            || self.ui.confirm_close;
        let (esc, ctrl_o, ctrl_shift_o) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::O),
                i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::O),
            )
        });

        if esc && !modal && self.busy() {
            self.cancel_job();
            self.toast_job("正在取消…", false);
        }
        if ctrl_o && !modal && !self.running() {
            self.pick(PendingPick::AddInputs);
        }
        if ctrl_shift_o && !modal && !self.running() {
            if self.ui.page != Page::Compress {
                self.ui.page = Page::Compress;
            }
            self.pick(PendingPick::AddFolders);
        }
    }

    /// 任务进行中点主窗口的关闭：拦下来弹确认框，避免一关了之丢掉正在跑的任务。
    /// 没有任务在跑时不打扰，照常关闭。
    fn guard_close(&mut self, ctx: &egui::Context) {
        if self.ui.confirm_close && !self.running() {
            // 任务在确认框开着的时候自己结束了：没必要再问
            self.ui.confirm_close = false;
        }
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if !self.running() && self.task.elev.is_none() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if !self.ui.confirm_close {
            self.ui.confirm_close = true;
            self.ui.dlg_t0 = Instant::now();
        }
    }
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
        theme::pal(self.ui.dark).bg.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.task.quit_confirmed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // winit 偶尔会把 WS_CAPTION 写回来（系统按钮「套娃」），每帧检查一次，
        // 绝大多数帧只是读一次 GWL_STYLE，开销可以忽略。
        if let Some(hwnd) = self.sys.hwnd {
            let _ = winfx::ensure_no_caption(hwnd);
        }
        self.sync_chrome();
        // 主题过渡：过渡中每帧用插值色板刷样式并请求重绘，直到完成。
        let fading = self.ui.theme_fade
            .as_ref()
            .map(|(_, _, start)| start.elapsed().as_secs_f32() < 0.36)
            .unwrap_or(false);
        let p = self.pal();
        if fading || self.ui.applied_dark != Some(self.ui.dark) {
            theme::apply_style(ctx, &p);
            self.ui.applied_dark = Some(self.ui.dark);
        }
        if fading {
            ctx.request_repaint();
        } else if self.ui.theme_fade.is_some() {
            // 过渡刚结束：用最终色板再刷一次，清掉插值状态
            theme::apply_style(ctx, &p);
            self.ui.theme_fade = None;
        }

        self.poll(ctx);
        self.poll_elev_start(ctx);
        self.poll_elev(ctx);
        self.poll_sizes(ctx);
        self.poll_menu(ctx);
        self.poll_assoc_job(ctx);
        self.take_dropped(ctx);
        self.shortcuts(ctx);
        self.guard_close(ctx);
        // 系统对话框：排在绘制之前，避免在画到一半时开模态窗口
        self.run_pick(ctx);

        // 页面切换：识别到换页就重启动画，新内容淡入并轻微上浮
        if self.ui.shown_page != self.ui.page {
            self.ui.shown_page = self.ui.page;
            self.ui.page_t0 = Instant::now();
            self.ui.page_h = 700.0;
        }
        // 标题栏 → 标签导航 → 单列内容 → 弹窗 / 轻提示 / 拖拽
        view::shell(self, ctx);

        // 独立任务窗口：压缩/解压时自己开一个系统窗口，跑完停成结果页
        taskwin::show(self, ctx, &p);

        edge_resize(ctx);

        // 状态持久化：主题、参数、输出目录等，下次启动原样恢复
        self.persist();
    }

    /// 退出前：任务还在跑就先打招呼（置取消标志），给工作线程一小会儿收尾——
    /// 临时文件的守卫在它自己的线程里，进程一退就没人删半截文件了。
    /// 最后落盘一次，保证「拖完滑块立刻关窗」也不丢设置。
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(j) = &self.task.job {
            j.cancel();
            let t0 = Instant::now();
            while !j.is_finished() && t0.elapsed() < std::time::Duration::from_millis(800) {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        self.snapshot().save();
    }
}
