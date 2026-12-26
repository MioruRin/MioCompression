//! 应用状态与窗口生命周期。操作分发、文件选择、输入清单各自独立。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use mioui::{Color32, CornerRadius, Pos2, Rect, Sense, Vec2};

use crate::assoc;
use crate::engine::{
    self,
    algo::Algo,
    sys::{self, HwInfo},
    ConflictAct, Format, JobOptions, Mode, Summary,
};
use crate::prefs::Prefs;
use crate::preview;

use crate::theme::{self, Pal};
use crate::vault::Vault;
use crate::widgets::{self, Ic};

mod boundary;
use boundary::Screen;
mod budget;
mod compression;
mod destination;
mod operations;
mod workspace;
use operations::{FileIntent, TaskIntent};
mod commands;
pub(crate) mod hooks;
mod inputs;
mod picker;
use commands::Command;
pub(crate) use picker::PendingPick;
mod appearance_state;
mod integrate;
mod job;
mod paint;
pub(crate) mod previewwin;
use mio_services::{queue, tasks};
pub(crate) mod taskwin;
mod tools;
mod update;
mod view;
mod window_host;

// paint 里的自由函数（logo、窗口按钮、边缘拖拽）原本就和 app 同层，
// taskwin / view 通过 `super::` 直呼，并回来保持原样。
// 其余子模块只有 `impl App` 的方法：方法挂在类型上，不需要并回。
use paint::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Compress,
    Extract,
    Vault,
    Queue,
    Tools,
    Settings,
    Engine,
    /// 主题、主题色（在「更多」里）
    Appearance,
    Integrate,
    About,
}

/// 密码库「新增/编辑」弹窗的状态
pub(crate) struct PwEdit {
    /// 只保留临时记录标识，防止跨窗口重排后改错条目。
    original: Option<crate::vault::EntryId>,
    pw: String,
    note: String,
    reveal: bool,
    error: Option<String>,
}

/// 解压时被加密拦下：在弹窗里补输密码。
/// 密码本身不写回 `App::password` 以外的任何地方，直到用户确认。
pub(crate) struct PwAsk {
    archive: Option<String>,
    pw: String,
    /// 存入密码库时一并保存的备注
    note: String,
    reveal: bool,
    /// 确认后存入常用密码库
    save: bool,
    error: Option<String>,
    /// 刚弹出来时把焦点放进输入框，省一次点击
    focus: bool,
    /// 卡片下方展开了「常用密码库」列表：一次点击就能填进去
    pick: bool,
}

pub(crate) use mio_services::options::Opt;
/// 输入队列与它们的体积缓存
pub(crate) struct Files {
    /// 压缩页的文件队列；与解压页互相独立，互不联动
    pub comp_inputs: Vec<PathBuf>,
    pub input_files: std::collections::HashSet<PathBuf>,
    pub folders: std::collections::HashSet<PathBuf>,
    /// 解压页的归档队列
    pub ext_inputs: Vec<PathBuf>,
    comp_edit: inputs::InputEdit,
    ext_edit: inputs::InputEdit,
    /// 每个输入的大小缓存：递归统计目录很贵，绝不能每帧重算
    pub sizes: std::collections::HashMap<PathBuf, u64>,
    volumes: std::collections::HashMap<PathBuf, inputs::VolumeInfo>,
    size_ctx: mioui::Context,
    /// 后台统计线程的结果通道：目录大时统计要几秒，不能卡住界面
    size_rx: std::sync::mpsc::Receiver<inputs::InputSize>,
    /// 与 `size_rx` 配对的发送端：每批输入起一个线程，各拿一份克隆
    size_tx: std::sync::mpsc::Sender<inputs::InputSize>,
    /// 归档内容预览（解压页）：按来源路径缓存，避免每帧读盘
    pub preview: Option<(PathBuf, preview::Preview)>,
    /// 归档摘要的后台读取通道：大归档也不能卡住主线程
    pub preview_rx: Option<std::sync::mpsc::Receiver<preview::LoadMsg>>,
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
    /// 存入密码库时一并保存的备注（必填）
    pub save_note: String,
    /// 密码库页面：当前展开的那一条（同一时刻只展开一条，避免一屏全是明文）
    pub vault_reveal: Option<crate::vault::EntryId>,
    /// 新增/编辑弹窗
    pub pw_edit: Option<PwEdit>,
    /// 解压到一半才发现要密码：弹窗补输，确认后原样重跑（不用回卡片改再点一次）
    pub pw_ask: Option<PwAsk>,
    /// 「选择常用密码」弹窗
    pub picker: bool,
}

/// 一次正在运行 / 刚结束的任务
pub(crate) struct Task {
    can_pause: bool,
    run: u64,
    question: u64,
    blocked: bool,
    archive: Option<PathBuf>,
    /// 当前任务是否为解压（决定成功后是否把密码入库）
    pub run_is_extract: bool,
    /// 当前任务是否为完整性校验
    pub run_is_verify: bool,
    /// 本次任务对应的归档（解压 / 校验成功后可再次校验）
    pub src: Option<PathBuf>,
    pub prog: Option<tasks::ProgressView>,
    /// 正在等待用户决定的那一条冲突
    pub conflict: Option<engine::ConflictReq>,
    /// 「剩余同名文件按同样方式处理」
    pub conflict_apply: bool,
    pub last: Option<Summary>,
    /// `last` 是否就是刚结束的这次任务的结果。
    ///
    /// 任务失败或取消时 `last` 仍是上一次成功的数据（界面照常显示），但「打开文件夹」
    /// 不能再指向上一个任务的目录。
    pub last_ok: bool,
    pub archive_available: bool,
    /// 用户在关闭确认框里选了「取消任务并退出」：下一帧开头直接关窗，不再被拦
    pub quit_confirmed: bool,
}

/// 任务窗口
pub(crate) struct TaskWin {
    settled: Option<taskwin::FinishedView>,
    /// 任务窗口是否在显示
    pub open: bool,
    /// 任务窗口的文件行快照与它对应的版本号（版本没变就不重拷）
    rows: Option<taskwin::TaskRows>,
    /// 只看失败行
    pub only_err: bool,
    /// 上次任务窗口关闭时的位置与大小：下次在同一个地方弹出来
    pub geom: Option<[f32; 4]>,
    /// 本轮窗口是否已经下发过位置/大小：只在建窗那一帧下发，
    /// 之后每帧再下发会和用户的拖拽/缩放打架
    pub placed: bool,
    /// 快捷模式的准备页：还没开始，等用户选位置 / 密码 / 格式
    pub setup: bool,
    /// 快捷模式的输出目录（只属于这次任务，不写回主界面的「输出目录」偏好）
    pub qout: String,
}

/// 界面状态：主题、页面、动画、偏好、轻提示、系统对话框排队
pub(crate) struct Ui {
    pub page_labels: mioui::DisplayCache,
    pub dark: bool,
    /// 上次下发给 mioui 的 (深浅, 强调色)：色板变了就重刷内建控件的样式。
    /// 只记深浅是不够的——换主题色后超链接 / 文本选中会停在旧蓝上。
    pub applied_pal: Option<Pal>,
    pub page: Page,

    /// 系统深浅 / 强调色缓存（1s 节流，只在需要时读注册表）
    pub sys_dark: Option<bool>,
    pub sys_accent: Option<mioui::Color32>,

    /// 这条轻提示该画在任务窗口而不是主窗口
    pub toast_task: bool,
    pub toast: crate::widgets::Toast,
    /// 注册时是否顺带接管各格式的图标（品牌化）
    pub paint_icons: bool,
    pub pending_icons: Option<crate::icons::Family>,

    /// 各作用域从当前可见色板同步切换。
    /// None 表示当前没有过渡，直接用 `pal()`。换主题色与切深浅共用这一条管线。
    pub theme_fade: Option<widgets::ThemeTransition>,
    pub chrome_applied: Option<window_host::Chrome>,
    pub effects_enabled: bool,
    pub backdrop: crate::material::Backdrop,

    /// 界面偏好（主题、侧栏收起），退出/切换时落盘
    pub prefs: Prefs,
    /// 解压列表 / 快捷模式清单里右键压缩包弹的小菜单：归档路径 + 屏幕坐标
    pub q_pv: Option<(std::path::PathBuf, mioui::Pos2)>,
    /// 主窗口上次的位置与大小，下次启动还在原处（任务窗口 / 预览窗口同一套）
    pub main_geom: Option<[f32; 4]>,
    /// 密码显示仅限本次询问，新一轮必须重新授权显示。
    pub pw_session: u64,
    /// 页面切换淡入起点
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
    file_drag: Option<std::rc::Rc<dyn mioui::extensions::FileDrag<isize>>>,
    pub dialogs: Arc<dyn crate::platform::Dialogs>,
    pub desktop: Arc<dyn crate::platform::Desktop>,
    pub integration: Arc<dyn crate::platform::Integration>,
    pub services: mio_platform::Services,
    pub wake: mioui::Context,
    pub graphics: Option<std::sync::Arc<mioui::render::DeviceInfo>>,
    pub adapters: Option<Vec<mioui::render::Adapter>>,
    pub hw: HwInfo,
    /// 物理内存与系统版本
    pub ram_gb: Option<f64>,
    pub os_label: String,
    /// 角色图纹理（标题栏小标志 + 关于页大标志）
    pub logo: mioui::TextureHandle,
    /// 主窗口句柄（无边框窗口需要自己补边框）
    pub hwnd: Option<isize>,
}

struct Pending {
    /// 排队中的系统对话框请求：下一帧开头执行，避免绘制中途弹窗
    pub pickq: Option<PendingPick>,
    /// 正在等结果的系统对话框（对话框跑在工作线程，主线程继续出帧）
    pub pick_job: Option<(
        PendingPick,
        isize,
        std::sync::mpsc::Receiver<crate::platform::Picked>,
    )>,
    /// 检查更新的状态（关于页显示）与后台线程的结果通道
    pub update: crate::update::State,
    pub update_rx: Option<std::sync::mpsc::Receiver<crate::update::State>>,
}
pub struct App {
    /// 上次已落盘的快照：和当前状态不同才写文件，避免每帧都写磁盘
    saved: Prefs,
    last_write: Instant,

    /// 任务窗口的本机句柄：找到后补一次无边框/圆角/深色标题
    task_hwnd: Option<isize>,
    /// 最近一次任务的异常结语：(说明, 是否为真错误)。
    /// 主动取消不算错误，用同一个字段但按中性色显示。
    task_error: Option<(String, bool)>,
    vault: Vault,
    jobs: tasks::Tasks,
    task_owner: Arc<std::sync::atomic::AtomicIsize>,
    work: workspace::Work,
    pending: Pending,

    integration: integrate::Integration,
    desk: workspace::Desk,
    /// 快捷模式：从右键菜单 / 文件关联 / 拖到 exe 上拉起，不出主界面，
    /// 根窗口本身就是任务窗口（先停在准备页，等用户点开始）
    quick: bool,
    /// 视觉检查专用（仅 shot 版）：程序内的任务窗口不开子窗口，直接画在根窗口上，
    /// 这样 MioUI 自带的截图就能截到它。正式版恒为 false。
    task_root: bool,
    /// 视觉检查专用（仅 shot 版）：操作窗口改画在根窗口上，便于截图。
    pv_root: bool,
    opt: Opt,
    /// 编辑中的分卷大小，仅合法数值同步到任务选项。
    vol_text: String,
    files: Files,
    pw: Pw,
    task: Task,
    taskwin: TaskWin,
    /// 归档内容预览窗口（独立 viewport）
    tabs: previewwin::Tabs,
    tools: tools::Tools,
    pv: previewwin::PvWin,
    ui: Ui,
    sys: Sys,
}

impl App {
    pub fn new(cc: &mioui::desktop::CreationContext<'_>, ports: crate::platform::Ports) -> Self {
        theme::install_host_fonts(&cc.context, cc.extensions);
        let system = cc.extensions.appearance();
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
        // 仅使用用户明确保存的选择
        let vault = Vault::load();
        let save_pw = prefs.save_pw;
        // 跟随系统时首帧就要用系统的深浅，否则会先按上次手动值画一帧再切
        let sys_dark = system.dark;
        let dark = if prefs.follow_dark {
            sys_dark.unwrap_or(prefs.dark)
        } else {
            prefs.dark
        };
        let desktop = ports.desktop;
        let hwnd = desktop.window_id(cc);
        let mut page = hooks::page()
            .or_else(hooks::quick)
            .unwrap_or(Page::Compress);

        // 命令行/右键菜单进来的预填：--open <归档> 或 --compress <路径>
        // 资源管理器右键、双击关联文件都是这条路径。
        let (arg_page, arg_paths) = startup_args();
        if let Some(p) = arg_page {
            page = p;
        }

        let nav_collapsed = prefs.nav_collapsed;
        let (size_tx, size_rx) = std::sync::mpsc::channel();

        let quick = arg_page.is_some() || hooks::quick().is_some();
        let services = mio_platform::Services::from_host(cc.extensions);
        let task_owner = Arc::new(std::sync::atomic::AtomicIsize::new(
            hwnd.unwrap_or_default(),
        ));
        let host = job::TaskHost {
            desktop: desktop.clone(),
            files: services.files.clone(),
            owner: task_owner.clone(),
        };
        let wake = cc.context.clone();
        let jobs = tasks::Tasks::new(Arc::new(host), Arc::new(move || wake.request_repaint()));
        let mut app = Self {
            saved: prefs.clone(),
            last_write: Instant::now(),
            task_hwnd: None,
            task_error: None,
            vault,
            jobs,
            task_owner,
            work: Default::default(),
            pending: Pending {
                pickq: None,
                pick_job: None,
                update: crate::update::State::Idle,
                update_rx: None,
            },
            desk: workspace::Desk::from_prefs(&prefs),
            quick,
            task_root: hooks::task_root(),
            pv_root: hooks::pv_root(),
            opt: Opt {
                format: format_from_code(&prefs.format),
                algo,
                level,
                block_mb: if matches!(prefs.block_mb, 1 | 2 | 4 | 8 | 16) {
                    prefs.block_mb
                } else {
                    4
                },
                // 分卷有六个预设，也允许自定义（1..=格式上限）；旧配置里的 10 / 50 MB
                // 会落进自定义档，仍然可用
                sfx_icon: prefs.sfx_icon.clone(),
                sfx_title: prefs.sfx_title.clone(),
                sfx_desktop: prefs.sfx_desktop,
                codec: prefs.codec,
                vol_mb: if prefs.vol_mb <= 65_536 {
                    prefs.vol_mb
                } else {
                    0
                },
                head_encrypt: prefs.head_encrypt,
                solid: prefs.solid,
                dict_mb: if matches!(prefs.dict_mb, 16 | 32 | 64 | 128 | 256) {
                    prefs.dict_mb
                } else {
                    16
                },
                threads,
                verify: prefs.verify,
                same_dir: prefs.same_dir,
                out_dir,
                out_name: String::new(),
                open_after: prefs.open_after,
            },
            vol_text: String::new(),
            files: Files {
                comp_inputs: Vec::new(),
                input_files: Default::default(),
                folders: Default::default(),
                ext_inputs: Vec::new(),
                comp_edit: Default::default(),
                ext_edit: Default::default(),
                sizes: std::collections::HashMap::new(),
                volumes: Default::default(),
                size_ctx: cc.context.clone(),
                size_rx,
                size_tx,
                preview: None,
                preview_rx: None,
            },
            pw: Pw {
                password: String::new(),
                show_pw: false,
                comp_pw: String::new(),
                comp_pw2: String::new(),
                comp_show_pw: false,
                save_pw,
                save_note: String::new(),
                vault_reveal: None,
                pw_edit: None,
                pw_ask: None,
                picker: false,
            },
            task: Task {
                can_pause: false,
                run: 0,
                question: 0,
                blocked: false,
                archive: None,
                run_is_extract: false,
                run_is_verify: false,
                src: None,
                prog: None,
                conflict: None,
                conflict_apply: false,
                last: None,
                last_ok: false,
                archive_available: false,
                quit_confirmed: false,
            },
            taskwin: TaskWin {
                settled: None,
                open: false,
                rows: None,
                only_err: false,

                geom: prefs.task_geom.map(|g| g.map(|v| v as f32)),
                placed: false,
                setup: false,
                qout: String::new(),
            },
            tabs: Default::default(),
            tools: Default::default(),
            pv: previewwin::PvWin::new(&prefs),
            ui: Ui {
                page_labels: Default::default(),
                dark,
                applied_pal: None,
                page,
                sys_dark,
                sys_accent: system.accent,
                toast: Default::default(),
                toast_task: false,
                demo_busy: false,
                demo_drop: false,
                demo_vault_empty: false,
                paint_icons: true,
                pending_icons: None,
                theme_fade: None,
                chrome_applied: None,
                effects_enabled: system.effects,
                backdrop: Default::default(),

                // 主窗口几何要在 `prefs` 被移动进 ui 之前先取出来
                main_geom: prefs
                    .main_geom
                    .map(|g| [g[0] as f32, g[1] as f32, g[2] as f32, g[3] as f32]),

                confirm_close: false,
                prefs,
                q_pv: None,
                // 首帧直接是最终状态，避免启动就淡入（截图与冷启动都更稳）
                pw_session: 0,
                shown_page: page,
                nav_collapsed,
            },
            integration: Default::default(),
            sys: Sys {
                file_drag: cc
                    .extensions
                    .provider::<dyn mioui::extensions::FileDrag<isize>>(),
                dialogs: ports.dialogs,
                integration: ports.integration,
                services,
                wake: cc.context.clone(),
                graphics: None,
                adapters: None,
                hw,
                hwnd,
                ram_gb: desktop.total_ram_gb(),
                os_label: desktop.os_label(),
                desktop,
                logo: load_logo(&cc.context),
            },
        };
        if !arg_paths.is_empty() {
            app.add_inputs(arg_paths);
        }
        if quick {
            // 快捷模式：根窗口就是任务窗口，先停在准备页。
            // 默认输出到来源所在目录（压缩到源所在目录，解压到归档所在目录）。
            app.taskwin.open = true;
            app.taskwin.placed = true;
            app.taskwin.setup = true;
            app.taskwin.qout = app
                .list()
                .first()
                .and_then(|p| p.parent())
                .map(|d| d.display().to_string())
                .unwrap_or_default();
        }
        hooks::apply(&mut app, &cc.context);
        // 偏好 / 截图环境可能给出「格式 + 算法」不匹配的组合（例如单文件流 + Store），
        // 启动时收一次，后面各入口就不用各写一遍。
        let f = app.opt.format;
        app.set_format(f);
        // 启动时只查一次：关掉「启动时检查更新」就彻底不联网，只有手动点按钮才查。
        // 快捷模式（右键菜单 / 关联文件拉起）不查——用户要的是立刻干活，不是等网络。
        if app.ui.prefs.update_check && !quick {
            app.start_update(&cc.context);
        }
        // 首帧之前就把窗口边框样式定下来：圆角、无系统按钮
        app.sync_chrome(|m| cc.apply_material(m));
        // 视觉回归：`MIO_PREVIEW=<归档路径>` 启动即打开操作窗口
        #[cfg(feature = "shot")]
        if let Some(p) = hooks::env("MIO_PREVIEW") {
            if let Some(path) = hooks::env("MIO_PV_FIRST") {
                previewwin::open(&mut app, path.into());
            }
            if let Some(name) = hooks::env("MIO_ENTRY") {
                previewwin::open_entry(&mut app, p.into(), name)
            } else {
                previewwin::open(&mut app, p.into())
            }
            // `MIO_PV_STAGE=<n>`：顺手铺几条暂存改动，供截图比对
            if let Some(n) = hooks::env("MIO_PV_STAGE").and_then(|v| v.parse::<usize>().ok()) {
                previewwin::stage_demo(&mut app, n);
            }
            // `MIO_PV_DIR=<归档内路径>`：直接进子目录，检查面包屑与文件树
            if let Some(d) = hooks::env("MIO_PV_DIR") {
                previewwin::shot_enter(&mut app, d);
            }
            // `MIO_PV_WAIT`：同步读完根目录再截图，避免截到读取中
            if hooks::env_os("MIO_PV_WAIT") {
                previewwin::shot_load(&mut app);
            }
        }
        app
    }

    /// 滚动区 id 用：换页时每页保留各自的滚动位置
    pub(super) fn page_key(&self) -> u8 {
        match self.ui.page {
            Page::Compress => 0,
            Page::Extract => 1,
            Page::Vault => 2,
            Page::Queue => 7,
            Page::Tools => 9,
            Page::Settings => 8,
            Page::Engine => 3,
            Page::Appearance => 6,
            Page::Integrate => 4,
            Page::About => 5,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.pw.pw_ask.is_some() || self.jobs.phase() != tasks::Phase::Idle
    }

    /// 界面上的「运行中」= 真的有任务，或截图用的伪运行。
    pub(super) fn running(&self) -> bool {
        self.jobs.running() || self.ui.demo_busy
    }

    /// 切换输出格式：把只属于旧格式的参数收回来，避免留下「选了却不生效」的值。
    pub(super) fn set_format(&mut self, f: Format) {
        self.opt.set_format(f);
        self.sync_volume();
    }

    pub(super) fn sync_volume(&mut self) {
        self.vol_text = match self.opt.vol_mb {
            0 => String::new(),
            n => n.to_string(),
        };
    }

    pub(super) fn invalid_volume(&self) -> bool {
        self.opt.format != Format::Raw
            && workspace::parse_volume(&self.vol_text, self.opt.format).is_none()
    }

    /// 切换算法：等级回到该算法的默认值，再按当前格式夹一次范围。
    pub(super) fn set_algo(&mut self, a: Algo) {
        self.opt.set_algo(a);
    }
    /// 主按钮不可用的原因；返回 None 才允许开始。
    /// 把「为什么不能点」直接写在悬停提示里，比点了再报错省一次往返。
    pub(super) fn start_blocker(&self) -> Option<&'static str> {
        if self.quick && self.busy() {
            return Some("任务进行中，请等待完成或先取消");
        }
        let extract = self.ui.page == Page::Extract;
        self.opt.validate(mio_services::options::Validation {
            mode: if extract {
                Mode::Extract
            } else {
                Mode::Compress
            },
            empty: self.list().is_empty(),
            absolute: self.resolve_out().is_absolute(),
            invalid_volume: self.invalid_volume(),
            needs_container: self.needs_container(),
            encrypt: self.desk.encrypt,
            password: if extract {
                &self.pw.password
            } else {
                &self.pw.comp_pw
            },
            confirm: &self.pw.comp_pw2,
            save: self.pw.save_pw,
            note: &self.pw.save_note,
        })
    }
    pub(super) fn toast(&mut self, msg: impl Into<String>, err: bool) {
        self.ui.toast.post(msg.into(), err);
        self.ui.toast_task = false;
    }

    /// 把当前界面状态打包成偏好快照。
    pub(super) fn snapshot(&self) -> Prefs {
        Prefs {
            // 跟随系统时 `ui.dark` 是系统的值，别把它当成用户手选的存下来——
            // 否则关掉开关就回不到「上次自己选的那一档」
            dark: if self.ui.prefs.follow_dark {
                self.ui.prefs.dark
            } else {
                self.ui.dark
            },
            colors: self.ui.prefs.colors.clone(),
            follow_dark: self.ui.prefs.follow_dark,
            animations: self.ui.prefs.animations,
            graphics: self.ui.prefs.graphics,
            frame_limit: self.ui.prefs.frame_limit,
            window_material: self.ui.prefs.window_material,
            file_icons: self.ui.prefs.file_icons,
            nav_collapsed: self.ui.nav_collapsed,
            options_width: self.ui.prefs.options_width,
            route: self.desk.route(true),
            conflict: self.desk.saved_conflict(),
            encrypt: self.desk.encrypt,
            advanced: self.ui.prefs.advanced,
            last_options: self.ui.prefs.last_options.clone(),
            open_after: self.opt.open_after,
            update_check: self.ui.prefs.update_check,
            format: format_code(self.opt.format).to_string(),
            algo: algo_code(self.opt.algo).to_string(),
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            sfx_icon: self.opt.sfx_icon.clone(),
            sfx_title: self.opt.sfx_title.clone(),
            sfx_desktop: self.opt.sfx_desktop,
            codec: self.opt.codec,
            vol_mb: self.opt.vol_mb,
            head_encrypt: self.opt.head_encrypt,
            solid: self.opt.solid,
            dict_mb: self.opt.dict_mb,
            threads: self.opt.threads,
            verify: self.opt.verify,
            same_dir: self.opt.same_dir,
            out_dir: self.opt.out_dir.clone(),
            save_pw: self.pw.save_pw,
            apply_backup: self.ui.prefs.apply_backup,
            task_geom: self.taskwin.geom.map(|g| g.map(|v| v.round() as i32)),
            pv_side: self.pv.side,
            pv_panel: self.pv.panel,
            pv_view: if self.pv.grid {
                "grid".into()
            } else {
                "list".into()
            },
            pv_geom: self.pv.geom.map(|g| g.map(|v| v.round() as i32)),
            main_geom: self.ui.main_geom.map(|g| g.map(|v| v.round() as i32)),
        }
    }

    /// 状态有变化就落盘（节流 0.6s，拖动滑块不会狂写磁盘）。
    pub(super) fn persist(&mut self) {
        let snap = self.snapshot();
        if snap == self.saved {
            return;
        }
        let wait = std::time::Duration::from_millis(600).saturating_sub(self.last_write.elapsed());
        if !wait.is_zero() {
            self.sys.wake.request_repaint_after(wait);
            return;
        }
        if snap.save_changes(&self.saved).is_ok() {
            self.saved = snap;
        }
        self.last_write = Instant::now();
    }

    pub(super) fn resolve_out(&self) -> PathBuf {
        self.opt.output(
            self.list(),
            self.ui.page == Page::Extract && self.desk.route(self.list().len() > 1).per_source(),
            self.quick.then_some(self.taskwin.qout.as_str()),
            || self.out_root(),
        )
    }
    /// 用户填的输出目录。地址框能被清空，空串回落到默认目录，
    /// 别让引擎拿空路径去 `create_dir_all`。
    pub(super) fn out_root(&self) -> PathBuf {
        let d = self.opt.out_dir.trim();
        if d.is_empty() {
            PathBuf::from(default_out_dir())
        } else {
            PathBuf::from(d)
        }
    }

    /// 输出文件名（整名，带扩展名）：填了自定义名就用它，留空按输入推导。
    ///
    /// 名字只在这一点算：卡片上的说明、任务窗口底栏、引擎落盘都取它，
    /// 三处才不会各拼一套。扩展名由格式决定，所以只写「备份」也能得到 `备份.zip`；
    /// 已经写了本格式的扩展名就照用（`.tar.gz` 这种复合扩展名整段比）。
    pub(super) fn out_file_name(&self) -> String {
        self.opt.out_file_name(
            &self.files.comp_inputs,
            self.files
                .comp_inputs
                .first()
                .is_some_and(|p| self.files.input_files.contains(p)),
        )
    }
    /// 「打开文件夹 / 完成后打开」应该落在哪个目录。
    ///
    /// 解压单个包：进它的顶级目录（`Summary::tops`，引擎在决定落盘位置时一并算出，
    /// 不是事后去猜）。多个包、压缩任务、或刚结束的任务失败/取消时：输出目录。
    pub(super) fn open_target(&self) -> PathBuf {
        if let Some(path) = self
            .task
            .last
            .as_ref()
            .filter(|_| self.task.last_ok)
            .and_then(tasks::output_folder)
        {
            return path;
        }
        self.resolve_out()
    }

    /// 任务进行中点主窗口的关闭：拦下来弹确认框，避免一关了之丢掉正在跑的任务。
    /// 没有任务在跑时不打扰，照常关闭。
    pub(super) fn guard_close(&mut self, ctx: &mioui::Context) {
        let pending = self.busy()
            || self.ui.demo_busy
            || self.tools.busy()
            || !self.work.queue.waiting.is_empty();
        if self.ui.confirm_close && !pending {
            // 任务在确认框开着的时候自己结束了：没必要再问
            self.ui.confirm_close = false;
        }
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if previewwin::protect(self, true) {
            ctx.send_viewport_cmd(mioui::ViewportCommand::CancelClose);
            return;
        }
        if !pending {
            return;
        }
        ctx.send_viewport_cmd(mioui::ViewportCommand::CancelClose);
        if !self.ui.confirm_close {
            self.ui.confirm_close = true;
        }
    }
}

pub(super) fn format_code(f: Format) -> &'static str {
    match f {
        Format::Csa => "csa",
        Format::Sfx => "exe",
        Format::Zip => "zip",
        Format::SevenZ => "7z",
        Format::Tar => "tar",
        Format::Raw => "raw",
    }
}

pub(super) fn format_from_code(s: &str) -> Format {
    match s {
        "exe" => Format::Sfx,
        "zip" => Format::Zip,
        "7z" => Format::SevenZ,
        "tar" => Format::Tar,
        "raw" => Format::Raw,
        _ => Format::Csa,
    }
}

/// 算法 → 配置文件里的短名（与 `algo_from_name` 对称）
pub(super) fn algo_code(a: Algo) -> &'static str {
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

pub(super) fn default_out_dir() -> String {
    mio_platform::host_files()
        .output_dir()
        .display()
        .to_string()
}

pub(crate) fn startup_args() -> (Option<Page>, Vec<PathBuf>) {
    let (mode, paths) = mio_services::inputs::startup(std::env::args().skip(1).collect());
    (
        mode.map(|m| {
            if m == Mode::Extract {
                Page::Extract
            } else {
                Page::Compress
            }
        }),
        paths,
    )
}

impl mioui::desktop::App for App {
    #[cfg(feature = "shot")]
    fn raw_input_hook(&mut self, _: &mioui::Context, input: &mut mioui::RawInput) {
        crate::capture::isolate(input);
        if hooks::env_os("MIO_RENDER_PROBE") {
            let time = input.time.unwrap_or_default();
            let y = if time < 2. && ((time * 4.) as u32).is_multiple_of(2) {
                414.
            } else {
                280.
            };
            input
                .events
                .push(mioui::Event::PointerMoved(mioui::pos2(415., y)));
        }
        if let Some(pos) = std::env::var("MIO_POINTER").ok().and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some(mioui::pos2(x.parse().ok()?, y.parse().ok()?))
        }) {
            input.events.push(mioui::Event::PointerMoved(pos));
        }
    }
    fn clear_color(&self, _visuals: &mioui::Visuals) -> [f32; 4] {
        if self.ui.backdrop.material() != crate::material::WindowMaterial::Solid {
            [0.; 4]
        } else {
            self.pal().bg.to_normalized_gamma_f32()
        }
    }

    fn update(&mut self, ctx: &mioui::Context, frame: &mut mioui::desktop::Frame) {
        #[cfg(feature = "shot")]
        let _sample = hooks::measure_update(ctx);
        #[cfg(feature = "shot")]
        if (crate::capture::capture(ctx) || hooks::capture_popup(ctx))
            && hooks::env_os("MIO_PENDING_DEMO")
        {
            // Only the screenshot harness populates the synthetic queue.
            self.task.quit_confirmed = true;
        }
        if self.task.quit_confirmed {
            self.tools.poll();
            if self.tools.busy() {
                self.tools.cancel();
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
            return;
        }
        // 归档行右键菜单只属于解压页；翻页就收起，避免下次回来时凭空弹出
        if self.ui.page != Page::Extract {
            self.ui.q_pv = None;
        }
        // 窗口句柄每帧重新认领。只在建 App 时取一次的话，窗口一旦被系统重建
        // （安全桌面回来之后偶发），缓存的就是个失效句柄，
        // 后面所有「摘标题栏」的补正都打在死句柄上——用户看到系统标题栏「返祖」。
        {
            if let Some(hwnd) = self
                .sys
                .desktop
                .window_id(frame)
                .filter(|h| Some(*h) != self.sys.hwnd)
            {
                self.sys.hwnd = Some(hwnd);
                // 换了新句柄：样式、圆角、边框色都得重新下发
                self.ui.chrome_applied = None;
                self.ui.backdrop = Default::default();
                // 快捷 / 截图模式下任务窗口就是这扇根窗口，句柄直接跟着换。
                if (self.quick || self.task_root) && self.taskwin.open {
                    self.task_hwnd = Some(hwnd);
                } else {
                    self.task_hwnd = None;
                }
            }
        }
        mio_platform::motion(ctx, frame, self.ui.prefs.animations);
        ctx.set_frame_rate(mioui::FrameRate::from_hz(self.ui.prefs.frame_limit));
        #[cfg(feature = "shot")]
        if hooks::env_os("MIO_RENDER_PROBE") {
            hooks::render_probe(ctx, frame);
        }
        let device = frame.graphics();
        if device.fallback && self.sys.graphics.as_ref().is_none_or(|old| !old.fallback) {
            self.toast("硬件加速不可用，已切换到 WARP 软件渲染", false);
        }
        self.sys.graphics = Some(device);
        if ctx.input(|i| i.viewport().system_changed) {
            self.sys.adapters = None;
        }
        if self.ui.page == Page::Engine && self.sys.adapters.is_none() {
            self.sys.adapters = Some(frame.adapters().unwrap_or_default());
        }
        self.sync_sys_theme(ctx, frame.appearance);
        self.sync_chrome(|m| frame.apply_material(m));
        // 主题过渡：过渡中每帧用插值色板刷样式并请求重绘，直到完成。
        if self
            .ui
            .theme_fade
            .as_mut()
            .is_some_and(|fade| !fade.tick(ctx))
        {
            self.ui.theme_fade = None;
        }
        let p = self.pal();
        if self.ui.applied_pal != Some(p) {
            theme::apply_style(ctx, &p);
            self.ui.applied_pal = Some(p);
        }

        self.poll(ctx);
        self.poll_sizes();
        self.poll_menu(ctx);
        self.poll_assoc_job(ctx);
        if self.ui.page == Page::Integrate {
            integrate::refresh(self, ctx);
        }
        self.poll_update(ctx);
        self.take_dropped(ctx);
        self.shortcuts(ctx);
        self.tools.poll();
        self.guard_close(ctx);
        // 系统对话框：排在绘制之前，避免在画到一半时开模态窗口
        self.run_pick(ctx);

        if self.quick || self.task_root {
            // 快捷模式：根窗口就是任务窗口，主界面整层不画
            // （视觉检查的 task_root 同理，只为能截图）
            taskwin::render(&mut Screen::bind(self), ctx, &p);
        } else if self.pv_root && self.pv.open {
            // 视觉检查：操作窗口画在根窗口上，MioUI 截图才截得到
            previewwin::render_root(&mut previewwin::ArchiveScreen::bind(self), ctx, &p);
        } else {
            // 标题栏、侧栏、工作区与覆盖层
            let pal = view::navigation(&mut Screen::bind(self), ctx);
            if self.ui.page == Page::Extract {
                self.ensure_preview(ctx);
            }
            view::shell(&mut Screen::bind(self), ctx, pal);

            // 独立任务窗口：压缩/解压时自己开一个系统窗口，跑完停成结果页
            let colors = self.scoped_pal("tasks");
            taskwin::show(&mut Screen::bind(self), ctx, &colors);
        }

        // 预览窗口和主 / 任务窗口同级：快捷模式下根窗口是任务窗口，
        // 预览仍要能单独弹出来，所以不能塞进上面两个分支里
        if !(self.pv_root && self.pv.open) {
            let colors = self.scoped_pal("archive");
            previewwin::show(&mut previewwin::ArchiveScreen::bind(self), ctx, &colors);
        }

        if self.work.quit && !self.pv.open {
            self.work.quit = false;
            ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
        }
        commands::remember_focus(ctx);
        edge_resize(ctx);

        // 状态持久化：主题、参数、输出目录等，下次启动原样恢复
        if self.ui.confirm_close != self.task.blocked && !self.task.quit_confirmed {
            self.task.blocked = self.ui.confirm_close;
            self.jobs.block_queue(self.ui.confirm_close);
        }
        self.persist();
    }

    /// 退出前：任务还在跑就先打招呼（置取消标志），给工作线程一小会儿收尾——
    /// 临时文件的守卫在它自己的线程里，进程一退就没人删半截文件了。
    /// 最后落盘一次，保证「拖完滑块立刻关窗」也不丢设置。
    fn on_exit(&mut self) {
        self.jobs.shutdown();
        let _ = self.snapshot().save_changes(&self.saved);
    }
}

fn wake(ctx: &mioui::Context) -> mio_services::Wake {
    let ctx = ctx.clone();
    Arc::new(move || ctx.request_repaint())
}
