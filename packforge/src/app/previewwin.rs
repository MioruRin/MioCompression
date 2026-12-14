//! 归档内容预览窗口。
//!
//! 从解压列表 / 快捷模式右键「预览」进来，先看清包里有什么，再决定解出谁：
//! - 左侧目录栏、中间列表 / 网格、右侧详情三块，开关状态跟着偏好走；
//! - 双击文件 = 解到临时目录并用系统默认程序打开；双击文件夹 = 进入；
//! - 选中后右键：「解压到此处」（归档所在目录）/「解压到…」/「用默认程序打开」。
//!
//! 解压走的是同一条任务管线（[`App::begin_job`] + `Mode::Extract` + `entries`），
//! 所以不论是主界面还是快捷模式点进来，最后弹出的都是那扇熟悉的任务窗口。
//!
//! 内容读取（图片解码 / 文本解码）在后台线程里做，结果回收到这里的纹理缓存；
//! 界面自己不做 IO，滚动和选择只读缓存。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::engine::rewrite::Change;
use crate::layout::{Btn, Sk};
use crate::preview::{self, Kind, Peek};
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{winfx, App, PendingPick};

const TITLE_H: f32 = 44.0;
const TOOL_H: f32 = 64.0;
const FOOT_H: f32 = 30.0;
/// 暂存操作条：有改动时出现在状态栏上方
const ACTION_H: f32 = 44.0;
const SIDE_W: f32 = 226.0;
const PANEL_W: f32 = 356.0;
const CRUMB_H: f32 = 54.0;
const ROW_H: f32 = 39.0;
const CELL_W: f32 = 126.0;
const CELL_GAP: f32 = 10.0;
/// 搜索最多收这么多条结果、扫这么多页：够用，又不会在巨型归档上跑太久
const SEARCH_CAP: usize = 2000;
const SEARCH_PAGES: usize = 20000;

/// 重命名对话框的临时状态。
struct Rename {
    /// 归档内完整路径
    from: String,
    text: String,
    /// 名字非法时标红
    bad: bool,
}

pub struct PvWin {
    pub open: bool,
    focus_requested: bool,
    editable: bool,
    enter_wrapper: bool,
    target: Option<String>,
    reveal_row: Option<usize>,
    pub path: Option<PathBuf>,
    /// 归档文件名（标题栏用）
    pub name: String,
    /// 暂存改动：删除 / 改名 / 添加。点「应用改动」才写进归档
    staged: Vec<Change>,
    /// 「应用改动」后台回执
    apply_rx: Option<Receiver<Result<String, String>>>,
    /// 正在应用改动的提示（有值时底部换成进度文案）
    applying: Option<String>,
    rename: Option<Rename>,
    pub data: preview::Preview,
    /// 当前目录（归档内路径，空串 = 根）
    pub dir: String,
    /// 当前目录的直接子目录（完整路径）
    /// 左侧目录树的全部子目录（扁平收集，按路径排序后按父子关系过滤）
    subdirs: Vec<String>,
    /// 文件树里已经展开的目录（空字符串 = 归档根）
    expanded: std::collections::HashSet<String>,
    /// 当前目录已加载的文件。只保留看过的页，不随归档变大而膨胀
    rows: Vec<preview::Item>,
    /// 侧栏用：归档里发现过的所有目录（只有目录名，内存很轻）
    dirs_all: Vec<String>,
    /// 当前目录的完整统计（整目录，不只是已加载的页）
    dir_files: usize,
    dir_bytes: u64,
    /// 当前目录后面还有页
    dir_more: bool,
    /// 目录分页读取的接收端
    dir_rx: Option<Receiver<preview::DirMsg>>,
    /// 选中的条目名（归档内完整路径）
    pub sel: Vec<String>,
    /// Shift 连选的锚点
    anchor: Option<String>,
    pub side: bool,
    pub panel: bool,
    pub grid: bool,
    pub geom: Option<[f32; 4]>,
    pub placed: bool,
    pub hwnd: Option<isize>,

    /// 预览栏正在显示 / 正在读取的条目
    peek_name: Option<String>,
    peek: Option<Peek>,
    /// 图片纹理（条目名 → 纹理）。右侧大图和网格缩略图共用
    tex: HashMap<String, egui::TextureHandle>,
    /// 系统文件类型图标（按扩展名缓存）
    sys: HashMap<String, egui::TextureHandle>,
    /// 待读取队列（条目名）
    queue: VecDeque<String>,
    queued: HashSet<String>,
    /// 已经读过（无论成败）的条目。没有它，解码失败的图片会在网格里每帧重排一次
    tried: HashSet<String>,
    /// 文本预览缓存：条目名 → (文本, 是否截断)。
    /// 图片有纹理缓存，文本没有的话，来回切换选择时每次都要重读，
    /// 选中已读过的文本会一直停在「正在读取…」。
    texts: HashMap<String, (String, bool)>,
    loading: Option<(String, Receiver<Peek>)>,
    /// 双击打开的回执
    open_rx: Option<Receiver<Result<String, String>>>,
    /// 右键菜单的弹出位置（None = 没开）
    menu: Option<Pos2>,
    /// 归档内搜索：输入框内容与后台结果
    pub query: String,
    search_rx: Option<Receiver<Vec<preview::Item>>>,
    /// 搜索结果（Some = 内容区正显示扁平结果列表）
    hits: Option<Vec<preview::Item>>,
    toast: Option<(String, Instant, bool)>,
}

/// 当前目录下的一条文件。目录用单独的字符串列表，所以这里不需要 `is_dir`。
struct Row {
    name: String,
    size: u64,
    mtime: Option<i64>,
}

impl PvWin {
    pub fn new(prefs: &crate::prefs::Prefs) -> Self {
        Self {
            open: false,
            focus_requested: false,
            editable: false,
            enter_wrapper: false,
            target: None,
            reveal_row: None,
            path: None,
            name: String::new(),
            staged: Vec::new(),
            apply_rx: None,
            applying: None,
            rename: None,
            data: preview::Preview::Failed(String::new()),
            dir: String::new(),
            subdirs: Vec::new(),
            expanded: std::collections::HashSet::new(),
            rows: Vec::new(),
            dirs_all: Vec::new(),
            dir_files: 0,
            dir_bytes: 0,
            dir_more: false,
            dir_rx: None,
            sel: Vec::new(),
            anchor: None,
            side: prefs.pv_side,
            panel: prefs.pv_panel,
            grid: prefs.pv_view != "list",
            geom: prefs.pv_geom.map(|g| g.map(|v| v as f32)),
            placed: false,
            hwnd: None,
            peek_name: None,
            peek: None,
            tex: HashMap::new(),
            sys: HashMap::new(),
            queue: VecDeque::new(),
            queued: HashSet::new(),
            tried: HashSet::new(),
            texts: HashMap::new(),
            loading: None,
            open_rx: None,
            menu: None,
            query: String::new(),
            search_rx: None,
            hits: None,
            toast: None,
        }
    }

    fn visible_items(&self) -> &[preview::Item] {
        self.hits.as_deref().unwrap_or(&self.rows)
    }
    fn native_title(&self) -> String {
        format!("归档管理 · {}", self.name)
    }

    /// 暂存改动只属于这一次窗口会话：关窗即丢弃
    fn staged(&self) -> &[Change] {
        &self.staged
    }

    fn stage(&mut self, c: Change) {
        // 同一个目标重复操作就替换掉，避免暂存里堆一串自相矛盾的改动
        self.staged.retain(|x| !same_target(x, &c));
        self.staged.push(c);
    }

    fn unstage_all(&mut self) {
        self.staged.clear();
    }

    /// 选中项按归档顺序排好——解压顺序和用户看到的一致
    fn ordered_sel(&self) -> Vec<String> {
        let mut v = self.sel.clone();
        v.sort_by_key(|n| {
            self.rows
                .iter()
                .position(|it| it.name == *n)
                .unwrap_or(usize::MAX)
        });
        v
    }
}

fn same_target(a: &Change, b: &Change) -> bool {
    match (a, b) {
        (Change::Delete(x), Change::Delete(y)) => x == y,
        (Change::Rename { from: x, .. }, Change::Rename { from: y, .. }) => x == y,
        (Change::Add { dest: x, .. }, Change::Add { dest: y, .. }) => x == y,
        _ => false,
    }
}

/// 打开某个归档的预览。已开着时只换内容，不重置窗口位置。
pub fn open(app: &mut App, path: PathBuf) {
    open_at(app, path, None)
}
pub fn open_entry(app: &mut App, path: PathBuf, name: String) {
    open_at(app, path, Some(name))
}
fn open_at(app: &mut App, path: PathBuf, target: Option<String>) {
    if !path.is_file() {
        app.toast("请选择可访问的归档文件", true);
        return;
    }
    if app.pv.open && (!app.pv.staged.is_empty() || app.pv.applying.is_some()) {
        app.toast("请先在预览窗口应用或放弃现有改动", true);
        return;
    }
    let was = app.pv.open;
    app.pv.focus_requested = was;
    app.pv.editable = path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("zip") || s.eq_ignore_ascii_case("7z"))
        && crate::engine::archive::volume_set(&path).is_none()
        && path.metadata().is_ok_and(|m| !m.permissions().readonly());
    app.pv.enter_wrapper = target.is_none();
    app.pv.target = target;
    app.pv.reveal_row = Some(0);
    app.pv.name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    // 目录按页读：打开只取根目录第一页，滚动到底再取下一页
    app.pv.data = preview::Preview::List {
        items: Vec::new(),
        files: 0,
        bytes: 0,
        more: false,
    };
    app.pv.path = Some(path);
    app.pv.dir.clear();
    app.pv.subdirs.clear();
    // 新归档：树只展开根，别把上一个包留下的展开状态带过来
    app.pv.expanded.clear();
    app.pv.expanded.insert(String::new());
    app.pv.rows.clear();
    app.pv.dirs_all.clear();
    app.pv.dir_files = 0;
    app.pv.dir_bytes = 0;
    app.pv.dir_more = false;
    app.pv.dir_rx = None;
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.peek = None;
    app.pv.peek_name = None;
    app.pv.tex.clear();
    app.pv.sys.clear();
    app.pv.queue.clear();
    app.pv.queued.clear();
    app.pv.tried.clear();
    app.pv.texts.clear();
    app.pv.loading = None;
    app.pv.open_rx = None;
    app.pv.menu = None;
    app.pv.toast = None;
    // 新开一个归档：旧归档的暂存改动不能带过来
    app.pv.staged.clear();
    app.pv.apply_rx = None;
    app.pv.applying = None;
    app.pv.rename = None;
    app.pv.query.clear();
    app.pv.search_rx = None;
    app.pv.hits = None;
    app.pv.open = true;
    if let Some(name) = app.pv.target.as_ref() {
        let parent = name.rsplit_once('/').map(|x| x.0).unwrap_or("").to_owned();
        app.pv.panel = true;
        enter_dir(app, parent);
    } else {
        request_dir(app, 0);
    }
    if !was {
        app.pv.placed = false;
        app.pv.hwnd = None;
    }
}

/// 取当前目录的一页。`offset == 0` 就是重进目录 / 首次打开。
fn request_dir(app: &mut App, offset: usize) {
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let dir = app.pv.dir.clone();
    // 头加密 7z 必须带密码才能读到文件表；空密码就让后台回 Locked
    let pw = (!app.pw.password.trim().is_empty()).then(|| app.pw.password.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || preview::load_dir(path, dir, offset, pw, tx));
    app.pv.dir_rx = Some(rx);
}

/// 进入某个目录：清掉上一目录的选择与已加载页，再取第一页。
fn enter_dir(app: &mut App, dir: String) {
    app.pv.dir = dir;
    app.pv.reveal_row = Some(0);
    // 树里当前路径的祖先全部展开，否则进到深层目录后左边看不到它
    app.pv.expanded.insert(String::new());
    let mut acc = String::new();
    for seg in app.pv.dir.split('/') {
        if seg.is_empty() {
            continue;
        }
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(seg);
        app.pv.expanded.insert(acc.clone());
    }
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.menu = None;
    // 换目录就退出搜索：结果列表是整棵树的扁平视图，留在上面会和目录内容打架
    app.pv.query.clear();
    app.pv.hits = None;
    app.pv.search_rx = None;
    app.pv.subdirs.clear();
    app.pv.rows.clear();
    app.pv.dir_files = 0;
    app.pv.dir_bytes = 0;
    app.pv.dir_more = false;
    app.pv.dir_rx = None;
    app.pv.queue.clear();
    app.pv.queued.clear();
    app.pv.peek = None;
    app.pv.peek_name = None;
    request_dir(app, 0);
}

pub fn show(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.pv.open {
        return;
    }
    let view = egui::ViewportId::from_hash_of("mio-preview");
    // 小屏上 1060×668 会超出显示器，底部按钮被切成两半：
    // 按显示器尺寸收一收，但别破 760×480 的下限
    let (w0, h0) = ctx
        .input(|i| i.viewport().monitor_size)
        .map(|m| {
            (
                (m.x - 80.0).clamp(760.0, 1060.0),
                (m.y - 80.0).clamp(480.0, 668.0),
            )
        })
        .unwrap_or((1060.0, 668.0));
    let mut builder = egui::ViewportBuilder::default()
        .with_title(app.pv.native_title())
        .with_app_id("MioCompression.Preview")
        .with_inner_size([w0, h0])
        .with_min_inner_size([760.0, 480.0])
        .with_resizable(true)
        .with_icon(super::taskwin::app_icon())
        .with_decorations(false);
    // 只在建窗那一帧套用上次的几何：之后系统回报的尺寸总慢一拍
    if !app.pv.placed {
        if let Some([x, y, w, h]) = app.pv.geom {
            let mon = ctx.input(|i| i.viewport().monitor_size);
            let (cw, ch) = mon
                .map(|m| ((m.x - 80.0).max(760.0), (m.y - 80.0).max(480.0)))
                .unwrap_or((w, h));
            let size = Vec2::new(w.min(cw).max(760.), h.min(ch).max(480.));
            let mut pos = Pos2::new(x, y);
            if let Some(main) = ctx.input(|i| i.viewport().outer_rect) {
                if !Rect::from_min_size(pos, size).intersects(main) {
                    pos = main.center() - size * 0.5;
                }
            }
            builder = builder.with_position(pos).with_inner_size(size);
        } else if let Some(main) = ctx.input(|i| i.viewport().outer_rect) {
            let size = Vec2::new(
                w0.min(main.width()).max(760.),
                h0.min(main.height()).max(480.),
            );
            builder = builder
                .with_inner_size(size)
                .with_position(main.center() - size * 0.5);
        }
    }

    ctx.show_viewport_immediate(view, builder, |ctx, _| {
        if std::mem::take(&mut app.pv.focus_requested) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let key = egui::Id::new("mio-pv-ready");
        if !ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
            theme::install_fonts(ctx);
            theme::apply_style(ctx, p);
            ctx.data_mut(|d| d.insert_temp(key, true));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            close(app);
        }
        render(app, ctx, p);
    });
}

pub(super) fn protect(app: &mut App, quit: bool) -> bool {
    if !app.pv.open {
        return false;
    }
    if app.pv.applying.is_some() {
        app.pv.toast = Some(("写入中，请稍候".into(), Instant::now(), false));
        return true;
    }
    if app.pv.staged.is_empty() {
        return false;
    }
    app.desk.close_prompt = true;
    app.desk.quit |= quit;
    true
}
fn close(app: &mut App) {
    if protect(app, false) {
        return;
    }
    app.desk.close_prompt = false;
    app.desk.after_apply = false;
    app.pv.open = false;
    app.pv.placed = false;
    app.pv.hwnd = None;
    app.pv.menu = None;
    app.pv.rename = None;
    // 关窗就把暂存改动一起收了：没应用本来也不该留到下次
    app.pv.staged.clear();
    app.pv.applying = None;
    app.pv.apply_rx = None;
    // 后台还在读的请求不再有人要；线程自己跑完就退出
    app.pv.loading = None;
    app.pv.dir_rx = None;
    app.pv.queue.clear();
    app.pv.queued.clear();
}

fn render(app: &mut App, ctx: &egui::Context, p: &Pal) {
    app.pv.placed = true;
    remember_geom(app, ctx);
    chrome(app, ctx, p);
    pump(app, ctx);

    titlebar(app, ctx, p);
    toolbar(app, ctx, p);
    footer(app, ctx, p);
    actions(app, ctx, p);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            body(app, ui, p);
        });
    menu(app, ctx, p);
    rename_dialog(app, ctx, p);
    if app.desk.close_prompt {
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        egui::Modal::new("save_changes".into()).show(ctx, |ui| {
            ui.heading("还有未保存的归档改动");
            ui.label(format!("{} 项改动尚未写入。", app.pv.staged.len()));
            widgets::check(
                ui,
                p,
                &mut app.ui.prefs.apply_backup,
                "写回前保留 .bak 备份",
            );
            ui.horizontal(|ui| {
                if ui.button("继续编辑").clicked() {
                    app.desk.close_prompt = false;
                    app.desk.quit = false;
                }
                if ui.button("放弃改动").clicked() {
                    app.pv.unstage_all();
                    close(app);
                }
                if ui.button("保存并关闭").clicked() {
                    app.desk.close_prompt = false;
                    apply_changes(app, ctx);
                    app.desk.after_apply = app.pv.applying.is_some();
                    if !app.desk.after_apply {
                        app.desk.quit = false;
                    }
                }
            });
        });
    }
    toast(app, ctx, p);

    // 拖入：文件直接进当前目录的暂存区，点了「应用改动」才写进归档
    let dropped: Vec<PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    if !dropped.is_empty() {
        stage_adds(app, dropped);
    }

    // 读目录 / 读内容期间要自己催帧：后台线程的 repaint 只保证一次
    if app.pv.loading.is_some()
        || app.pv.open_rx.is_some()
        || app.pv.dir_rx.is_some()
        || app.pv.apply_rx.is_some()
    {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// 视觉检查专用（仅 shot 版）：直接进到某个子目录，便于比对面包屑与树。
#[cfg(feature = "shot")]
pub(super) fn shot_enter(app: &mut App, dir: String) {
    enter_dir(app, dir);
}

/// 视觉检查专用（仅 shot 版）：同步读完根目录再截图，避免截到“正在读取”。
#[cfg(feature = "shot")]
pub(super) fn shot_load(app: &mut App) {
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let data = preview::load_pw(&path, None);
    if let preview::Preview::List {
        items,
        files,
        bytes,
        more,
    } = &data
    {
        app.pv.dir_files = *files;
        app.pv.dir_bytes = *bytes;
        app.pv.dir_more = *more;
        app.pv.subdirs = items
            .iter()
            .filter(|i| i.is_dir)
            .map(|i| i.name.clone())
            .collect();
        app.pv.dirs_all = items
            .iter()
            .filter(|i| i.is_dir)
            .map(|i| i.name.clone())
            .collect();
    }
    app.pv.data = data;
    app.pv.expanded.insert(String::new());
}

/// 视觉检查专用（仅 shot 版）：铺几条暂存改动，让底部暂存条与划线状态能截图。
#[cfg(feature = "shot")]
pub(super) fn stage_demo(app: &mut App, n: usize) {
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let preview::Preview::List { items, .. } = preview::load_pw(&path, None) else {
        return;
    };
    let names: Vec<String> = items
        .into_iter()
        .filter(|i| !i.is_dir)
        .map(|i| i.name)
        .collect();
    for name in names.iter().skip(1).take(n) {
        app.pv.stage(Change::Delete(name.clone()));
    }
    if let Some(first) = names.first() {
        app.pv.stage(Change::Rename {
            from: first.clone(),
            to: format!("renamed-{}", preview::base_of(first)),
        });
    }
}

/// 视觉检查专用（仅 shot 版）：把操作窗口画在根窗口上，让 eframe 的截图能截到。
pub(super) fn render_root(app: &mut App, ctx: &egui::Context, p: &Pal) {
    #[cfg(feature = "shot")]
    if !app.pv.placed && std::env::var_os("MIO_WAIT_CONTENT").is_some() {
        if std::env::var_os("MIO_GRID").is_some() {
            app.pv.grid = true;
        }
        if std::env::var_os("MIO_LIST").is_some() {
            app.pv.grid = false;
        }
        if let Ok(query) = std::env::var("MIO_SEARCH") {
            app.pv.query = query;
            start_search(app, ctx);
        }
        for _ in 0..300 {
            pump(app, ctx);
            if app.pv.hits.is_some() && app.pv.sel.is_empty() {
                if let Some(first) = app.pv.visible_items().first() {
                    app.pv.sel = vec![first.name.clone()];
                    app.pv.panel = true;
                }
            }
            if app.pv.dir_rx.is_none() && app.pv.search_rx.is_none() && app.pv.sel.is_empty()
                || app.pv.peek.is_some()
                || !app.pv.tex.is_empty()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    app.pv.placed = true;
    remember_geom(app, ctx);
    pump(app, ctx);
    titlebar(app, ctx, p);
    toolbar(app, ctx, p);
    footer(app, ctx, p);
    actions(app, ctx, p);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            body(app, ui, p);
        });
    menu(app, ctx, p);
    rename_dialog(app, ctx, p);
    if app.desk.close_prompt {
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        egui::Modal::new("save_changes".into()).show(ctx, |ui| {
            ui.heading("还有未保存的归档改动");
            ui.label(format!("{} 项改动尚未写入。", app.pv.staged.len()));
            widgets::check(
                ui,
                p,
                &mut app.ui.prefs.apply_backup,
                "写回前保留 .bak 备份",
            );
            ui.horizontal(|ui| {
                if ui.button("继续编辑").clicked() {
                    app.desk.close_prompt = false;
                    app.desk.quit = false;
                }
                if ui.button("放弃改动").clicked() {
                    app.pv.unstage_all();
                    close(app);
                }
                if ui.button("保存并关闭").clicked() {
                    app.desk.close_prompt = false;
                    apply_changes(app, ctx);
                    app.desk.after_apply = app.pv.applying.is_some();
                    if !app.desk.after_apply {
                        app.desk.quit = false;
                    }
                }
            });
        });
    }
    toast(app, ctx, p);
}

fn remember_geom(app: &mut App, ctx: &egui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else { return };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    if app.pv.geom.is_none_or(|o| o != g) {
        app.pv.geom = Some(g);
    }
}

fn chrome(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if app.pv.hwnd.is_none() {
        app.pv.hwnd = winfx::find_window(&app.pv.native_title());
        if let Some(h) = app.pv.hwnd {
            let _ = winfx::prepare(h, p.dark);
            // 和任务窗口同一套：认领到句柄后把「无装饰」再通知 winit 一次，
            // 否则它会在窗口状态变化时把系统标题栏写回来
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
            // 挂到主窗口名下：预览窗跟着主窗口收起，也不会被它盖住
            if Some(h) != app.sys.hwnd {
                if let Some(owner) = app.sys.hwnd {
                    winfx::set_owner(h, owner);
                }
            }
        }
    }
    if let Some(h) = app.pv.hwnd {
        let _ = winfx::ensure_no_caption(h);
    }
    super::edge_resize(ctx);
}

// ---------------------------------------------------------------------------
// 内容读取（后台）
// ---------------------------------------------------------------------------

fn pump(app: &mut App, ctx: &egui::Context) {
    use std::sync::mpsc::TryRecvError;

    // 0) 收「应用改动」的回执
    let mut applied = None;
    if let Some(rx) = &app.pv.apply_rx {
        match rx.try_recv() {
            Ok(r) => applied = Some(r),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => applied = Some(Err("后台线程已退出".to_string())),
        }
    }
    if let Some(r) = applied {
        app.pv.apply_rx = None;
        app.pv.applying = None;
        match r {
            Ok(msg) => {
                app.pv.unstage_all();
                app.files.preview = None;
                app.files.preview_rx = None;
                app.pv.tex.clear();
                app.pv.texts.clear();
                app.pv.tried.clear();
                app.pv.loading = None;
                if app.desk.after_apply {
                    close(app);
                    return;
                }
                app.pv.toast = Some((msg, Instant::now(), false));
                // 条目变了：重进当前目录拿新列表
                let d = app.pv.dir.clone();
                enter_dir(app, d);
            }
            Err(e) => {
                app.desk.after_apply = false;
                app.desk.quit = false;
                app.pv.toast = Some((e, Instant::now(), true));
            }
        }
    }

    // 0.5) 收搜索结果
    let mut found = None;
    if let Some(rx) = &app.pv.search_rx {
        match rx.try_recv() {
            Ok(v) => found = Some(v),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => found = Some(Vec::new()),
        }
    }
    if let Some(v) = found {
        app.pv.search_rx = None;
        app.pv.hits = Some(v);
        // 结果列表替换了目录内容，旧的高亮容易指到不存在的条目
        app.pv.sel.clear();
    }

    // 1) 收双击打开的回执
    let mut msg = None;
    if let Some(rx) = &app.pv.open_rx {
        match rx.try_recv() {
            Ok(r) => msg = Some(Some(r)),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => msg = Some(None),
        }
    }
    if let Some(r) = msg {
        app.pv.open_rx = None;
        app.pv.toast = Some(match r {
            Some(Ok(m)) => (m, Instant::now(), false),
            Some(Err(e)) => (e, Instant::now(), true),
            None => ("打开失败：后台线程已退出".into(), Instant::now(), true),
        });
    }

    // 2) 收目录分页结果（每次请求只回一页）
    let mut page = None;
    let mut dead = false;
    if let Some(rx) = &app.pv.dir_rx {
        match rx.try_recv() {
            Ok(m) => page = Some(m),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => dead = true,
        }
    }
    if dead {
        app.pv.dir_rx = None;
        // 线程没了就别再自动重试，否则会每帧起一个线程
        app.pv.dir_more = false;
        if app.pv.rows.is_empty() && app.pv.subdirs.is_empty() {
            app.pv.toast = Some(("读取目录失败：后台线程已退出".into(), Instant::now(), true));
        }
    }
    if let Some(m) = page {
        app.pv.dir_rx = None;
        apply_dir(app, m);
    }

    // 3) 收内容读取的结果
    let mut done = None;
    if let Some((name, rx)) = &app.pv.loading {
        match rx.try_recv() {
            Ok(pk) => done = Some((name.clone(), pk)),
            Err(TryRecvError::Empty) => {}
            // 线程崩了也要落回 Meta：否则 loading 永远占着后面的队列，
            // 之后每个文件都会卡在「正在读取…」
            Err(TryRecvError::Disconnected) => done = Some((name.clone(), Peek::Meta)),
        }
    }
    if let Some((name, pk)) = done {
        app.pv.loading = None;
        if let Peek::Image { rgba, w, h } = &pk {
            let img = egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], rgba);
            let t = ctx.load_texture(format!("pv-{name}"), img, egui::TextureOptions::LINEAR);
            // 纹理缓存不设上限会把整包图片都拉进显存：超过 180 张整体清一次，
            // 之后按需重建（看到哪读到哪）
            if app.pv.tex.len() > 180 {
                app.pv.tex.clear();
                app.pv.tried.clear();
            }
            app.pv.tex.insert(name.clone(), t);
        }
        if let Peek::Text { text, truncated } = &pk {
            app.pv
                .texts
                .insert(name.clone(), (text.clone(), *truncated));
        }
        app.pv.tried.insert(name.clone());
        if app.pv.peek_name.as_deref() == Some(name.as_str()) {
            app.pv.peek = Some(pk);
        }
    }

    // 4) 选中项变了：换预览目标
    let sel_name = if app.pv.panel && app.pv.sel.len() == 1 {
        app.pv.sel.first().cloned()
    } else {
        None
    };
    let sel_is_dir = sel_name
        .as_ref()
        .is_some_and(|n| app.pv.subdirs.contains(n))
        || app
            .pv
            .visible_items()
            .iter()
            .find(|it| Some(&it.name) == sel_name.as_ref())
            .is_some_and(|it| it.is_dir);
    let want = if sel_is_dir { None } else { sel_name };
    if app.pv.peek_name != want {
        app.pv.peek_name = want;
        app.pv.peek = None;
    }
    let pending = app.pv.peek_name.clone();
    if let Some(n) = pending {
        if !app.pv.tex.contains_key(&n) {
            let kind = app
                .pv
                .visible_items()
                .iter()
                .find(|it| it.name == n)
                .map(|it| preview::kind_of(&it.name, it.is_dir));
            match kind {
                Some(Kind::Image) | Some(Kind::Video) => {
                    if app.pv.tried.contains(&n) {
                        // 解码失败 / 不支持：别反复重试，也别让「正在读取…」常驻
                        app.pv.peek = Some(Peek::Meta);
                    } else {
                        enqueue(app, &n);
                    }
                }
                Some(Kind::Text) => {
                    if let Some((text, truncated)) = app.pv.texts.get(&n) {
                        if app.pv.peek.is_none() {
                            app.pv.peek = Some(Peek::Text {
                                text: text.clone(),
                                truncated: *truncated,
                            });
                        }
                    } else if app.pv.tried.contains(&n) {
                        app.pv.peek = Some(Peek::Meta);
                    } else {
                        enqueue(app, &n);
                    }
                }
                // 不做内容预览的类型：直接给「元信息」，预览栏用系统图标顶上
                _ => app.pv.peek = Some(Peek::Meta),
            }
        }
    }

    // 4) 起一个读取任务
    if app.pv.loading.is_none() {
        if let Some(name) = app.pv.queue.pop_front() {
            app.pv.queued.remove(&name);
            let found = app
                .pv
                .visible_items()
                .iter()
                .find(|it| it.name == name)
                .map(|it| (it.index, it.size, it.mtime));
            if let Some((idx, sz, mt)) = found {
                let path = app.pv.path.clone();
                let pw = app.pw.password.clone();
                let req = name.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    let it = preview::Item {
                        index: idx,
                        name: req,
                        is_dir: false,
                        size: sz,
                        mtime: mt,
                    };
                    let pk = match &path {
                        Some(p) => preview::peek::read(
                            p,
                            &it,
                            (!pw.trim().is_empty()).then_some(pw.as_str()),
                        ),
                        None => Peek::Meta,
                    };
                    let _ = tx.send(pk);
                    ctx2.request_repaint();
                });
                app.pv.loading = Some((name, rx));
            }
        }
    }
}

/// 把一页目录结果落进来。目录已经切换时旧结果直接丢弃。
fn apply_dir(app: &mut App, msg: preview::DirMsg) {
    match msg {
        preview::DirMsg::Page {
            dir,
            offset,
            items,
            subdirs,
            all_dirs,
            files,
            bytes,
            more,
        } => {
            if dir != app.pv.dir {
                return;
            }
            app.pv.subdirs = subdirs;
            if offset == 0 {
                app.pv.rows.clear();
                if !all_dirs.is_empty() {
                    let mut merged = std::mem::take(&mut app.pv.dirs_all);
                    merged.extend(all_dirs);
                    merged.sort_by(|a, b| a.split('/').cmp(b.split('/')));
                    merged.dedup();
                    // 目录名本身很轻，但极端归档也要有上限
                    merged.truncate(20_000);
                    app.pv.dirs_all = merged;
                }
            }
            if std::mem::take(&mut app.pv.enter_wrapper)
                && dir.is_empty()
                && files == 0
                && app.pv.subdirs.len() == 1
                && app.pv.query.is_empty()
                && app.pv.staged.is_empty()
            {
                let child = app.pv.subdirs[0].clone();
                enter_dir(app, child);
                return;
            }
            app.pv.rows.extend(items);
            app.pv.dir_files = files;
            app.pv.dir_bytes = bytes;
            app.pv.dir_more = more;
            if let Some(name) = app.pv.target.take() {
                if let Some(index) = app.pv.rows.iter().position(|r| r.name == name) {
                    app.pv.reveal_row = Some(app.pv.subdirs.len() + index);
                    app.pv.sel = vec![name.clone()];
                    app.pv.anchor = Some(name);
                } else if more && !app.pv.rows.is_empty() && app.pv.rows.len() < 5000 {
                    app.pv.target = Some(name);
                    let offset = app.pv.rows.len();
                    request_dir(app, offset);
                } else {
                    app.pv.toast = Some((
                        "未找到这项文件，请重新读取目录".into(),
                        Instant::now(),
                        true,
                    ));
                }
            }
        }
        preview::DirMsg::Info { lines, note } => {
            app.pv.data = preview::Preview::Info { lines, note };
        }
        preview::DirMsg::Locked { wrong } => {
            // 目录被加密时列表区换成解锁卡，旧目录内容不能再留着
            app.pv.rows.clear();
            app.pv.subdirs.clear();
            app.pv.dir_files = 0;
            app.pv.dir_bytes = 0;
            app.pv.dir_more = false;
            app.pv.data = preview::Preview::Locked { wrong };
        }
        preview::DirMsg::Failed(e) => {
            app.pv.data = preview::Preview::Failed(e);
        }
    }
}

/// 归档内搜索：后台按目录分页扫一遍归档，按名字（不区分大小写）匹配。
fn start_search(app: &mut App, ctx: &egui::Context) {
    app.pv.sel.clear();
    app.pv.menu = None;
    let q = app.pv.query.trim().to_lowercase();
    if q.is_empty() {
        app.pv.hits = None;
        app.pv.search_rx = None;
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let pw = (!app.pw.password.trim().is_empty()).then(|| app.pw.password.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    app.pv.hits = Some(Vec::new());
    app.pv.search_rx = Some(rx);
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        let mut hits: Vec<preview::Item> = Vec::new();
        let mut queue = vec![String::new()];
        let mut pages = 0usize;
        while let Some(dir) = queue.pop() {
            if hits.len() >= SEARCH_CAP || pages > SEARCH_PAGES {
                break;
            }
            let mut offset = 0usize;
            loop {
                let (t2, r2) = std::sync::mpsc::channel();
                preview::load_dir(path.clone(), dir.clone(), offset, pw.clone(), t2);
                let Ok(msg) = r2.recv() else { break };
                let preview::DirMsg::Page {
                    items,
                    subdirs,
                    more,
                    ..
                } = msg
                else {
                    break;
                };
                if offset == 0 {
                    queue.extend(subdirs);
                }
                let n = items.len();
                for it in items {
                    if preview::base_of(&it.name).to_lowercase().contains(&q) {
                        hits.push(it);
                        if hits.len() >= SEARCH_CAP {
                            break;
                        }
                    }
                }
                pages += 1;
                if !more || n == 0 || hits.len() >= SEARCH_CAP {
                    break;
                }
                offset += n;
            }
        }
        let _ = tx.send(hits);
        ctx2.request_repaint();
    });
}

fn enqueue(app: &mut App, name: &str) {
    if app.pv.queued.contains(name) || app.pv.tried.contains(name) || app.pv.queue.len() > 24 {
        return;
    }
    let kind = app
        .pv
        .visible_items()
        .iter()
        .find(|it| it.name == name)
        .map(|it| preview::kind_of(&it.name, it.is_dir));
    if matches!(
        kind,
        Some(Kind::Image) | Some(Kind::Text) | Some(Kind::Video)
    ) {
        app.pv.queued.insert(name.to_string());
        app.pv.queue.push_back(name.to_string());
    }
}

// ---------------------------------------------------------------------------
// 窗口骨架
// ---------------------------------------------------------------------------

fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("pv-title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let painter = ui.painter().clone();

            let drag = ui.interact(bar, egui::Id::new("pv-title-drag"), Sense::click_and_drag());
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            let logo = Rect::from_center_size(
                Pos2::new(bar.left() + 22.0, bar.center().y),
                Vec2::splat(18.0),
            );
            super::paint_logo(&painter, &app.sys.logo, logo);

            // 「归档管理 · 归档名」：中间的点是固定分隔，不是文件名的一部分
            let title = format!("MioCompression    /    {}", app.pv.name);
            let font = theme::semibold(12.5);
            let shown = widgets::ellipsize(ui, &title, &font, bar.width() - 110.0);
            painter.text(
                Pos2::new(bar.left() + 38.0, bar.center().y),
                Align2::LEFT_CENTER,
                shown,
                font,
                p.text2,
            );

            let r = Rect::from_min_size(
                Pos2::new(bar.right() - 46.0, bar.top()),
                Vec2::new(46.0, TITLE_H),
            );
            if super::window_button(ui, p, r, Ic::Close, true, "pv-close") {
                close(app);
                if !app.pv.open {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }

            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.bottom() - 0.5),
                    Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );
        });
}

fn toolbar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("pv-tool")
        .exact_height(TOOL_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TOOL_H));
            let painter = ui.painter().clone();
            let mut sk = Sk::new(ui, p, Pos2::ZERO, 1.0);

            if !matches!(app.pv.data, preview::Preview::List { .. }) {
                let title = match app.pv.data {
                    preview::Preview::Locked { .. } => "解锁归档",
                    preview::Preview::Failed(_) => "无法浏览归档",
                    _ => "归档信息",
                };
                sk.text(
                    bar.left() + 18.,
                    bar.center().y,
                    Align2::LEFT_CENTER,
                    title,
                    theme::semibold(14.),
                    p.text,
                );
                if matches!(app.pv.data, preview::Preview::Failed(_)) {
                    let r = Rect::from_center_size(
                        bar.right_center() - Vec2::new(60., 0.),
                        Vec2::new(88., 30.),
                    );
                    if sk.button(r, "重新读取", None, Btn::Ghost).clicked() {
                        if let Some(path) = app.pv.path.clone() {
                            open(app, path);
                        }
                    }
                }
                return;
            }
            let cy = bar.center().y;
            let at = |x: f32, w: f32| {
                Rect::from_center_size(Pos2::new(x + w * 0.5, cy), Vec2::new(w, 32.))
            };
            let auto_hidden = bar.width() - PANEL_W.min(bar.width() * 0.39) < 636.
                && app.pv.panel
                && app.pv.sel.len() == 1
                && !app.pv.subdirs.contains(&app.pv.sel[0]);
            if icon_button(
                &mut sk,
                at(14., 32.),
                Ic::PanelLeft,
                app.pv.side && !auto_hidden,
                "pv-side",
            ) {
                if auto_hidden {
                    app.pv.panel = false;
                    app.pv.side = true;
                } else {
                    app.pv.side = !app.pv.side;
                }
                ctx.request_repaint();
            }
            sk.text(
                58.,
                cy,
                Align2::LEFT_CENTER,
                "归档管理",
                theme::semibold(19.),
                p.text,
            );
            sk.text(
                148.,
                cy,
                Align2::LEFT_CENTER,
                if app.pv.editable {
                    "可编辑"
                } else {
                    "只读"
                },
                theme::ui(11.),
                p.text3,
            );
            let right = bar.right() - 16.;
            if icon_button(
                &mut sk,
                at(right - 32., 32.),
                Ic::PanelRight,
                app.pv.panel,
                "pv-panel",
            ) {
                app.pv.panel = !app.pv.panel;
            }
            let mut edge = right - 46.;
            let files_only =
                !app.pv.sel.is_empty() && !app.pv.sel.iter().any(|n| app.pv.subdirs.contains(n));
            let one_folder = app.pv.sel.len() == 1 && !files_only;
            let mut hit = None;
            for (id, label, icon, width) in [
                (0, "校验", Ic::Check, 74.),
                (1, "添加", Ic::Plus, 74.),
                (2, "暂存删除", Ic::Trash, 96.),
                (
                    3,
                    if one_folder {
                        "进入目录"
                    } else {
                        "解压所选"
                    },
                    if one_folder { Ic::Folder } else { Ic::Extract },
                    106.,
                ),
            ] {
                if (id == 1 || id == 2) && !app.pv.editable
                    || id == 2 && !files_only
                    || id == 3 && !one_folder && !files_only
                {
                    continue;
                }
                edge -= width;
                let btn = at(edge, width);
                let clicked = if id == 3 {
                    sk.button(btn, label, Some(icon), Btn::Primary).clicked()
                } else {
                    let resp = sk
                        .ui
                        .interact(btn, egui::Id::new(("pv-act", id)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.hovered() {
                        sk.fill(btn, theme::RADIUS as f32, p.hover);
                    }
                    let fg = if id == 2 && resp.hovered() {
                        p.err
                    } else {
                        p.text2
                    };
                    sk.icon(edge + 16., cy, 15., icon, fg, 1.6, p.bg);
                    sk.text(
                        edge + 30.,
                        cy,
                        Align2::LEFT_CENTER,
                        label,
                        theme::ui(13.),
                        fg,
                    );
                    resp.clicked()
                };
                if clicked {
                    hit = Some(id);
                }
                edge -= 4.;
            }
            match hit {
                Some(0) => {
                    if let Some(src) = app.pv.path.clone() {
                        app.start_verify(src)
                    }
                }
                Some(1) => app.ui.pickq = Some(PendingPick::PreviewAdd),
                Some(2) => stage_selected_delete(app),
                Some(3) if one_folder => {
                    let dir = app.pv.sel[0].clone();
                    enter_dir(app, dir);
                }
                Some(3) => app.ui.pickq = Some(PendingPick::PreviewExtract),
                _ => {}
            }
            let before = app.pv.query.clone();
            let start = if bar.width() < 850. {
                194.
            } else {
                SIDE_W + 16.
            };
            let sr = at(start, (edge - start - 14.).clamp(96., 368.));
            sk.edit_field(
                sr.left(),
                sr.top(),
                sr.width(),
                sr.height(),
                &mut app.pv.query,
                "搜索整个归档",
                true,
                &[],
            );
            if app.pv.query != before {
                start_search(app, ctx);
            }
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.bottom() - 0.5),
                    Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );
        });
}

fn footer(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::bottom("pv-foot")
        .exact_height(FOOT_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), FOOT_H));
            let painter = ui.painter().clone();
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.top() + 0.5),
                    Pos2::new(bar.right(), bar.top() + 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );

            let sel: u64 = app
                .pv
                .sel
                .iter()
                .filter_map(|n| app.pv.visible_items().iter().find(|it| &it.name == n))
                .map(|it| it.size)
                .sum();
            let left = if app.pv.sel.is_empty() {
                match &app.pv.data {
                    preview::Preview::Failed(_) => "打开失败",
                    preview::Preview::Locked { .. } => "等待密码",
                    _ if app.pv.dir_rx.is_some() => "读取中…",
                    _ if app.pv.editable => "可编辑",
                    _ => "只读",
                }
                .to_string()
            } else {
                format!(
                    "已选 {} 项 · {}",
                    app.pv.sel.len(),
                    widgets::human_bytes(sel)
                )
            };
            let left = if app.pv.sel.is_empty()
                && app.pv.dir_rx.is_none()
                && matches!(app.pv.data, preview::Preview::List { .. })
            {
                if let Some(hits) = &app.pv.hits {
                    format!("找到 {} 项", hits.len())
                } else if app.pv.dir_files == 0 {
                    format!("{} 个文件夹", app.pv.subdirs.len())
                } else {
                    format!(
                        "{} 个文件夹   /   {} 个文件   ·   {}",
                        app.pv.subdirs.len(),
                        app.pv.dir_files,
                        widgets::human_bytes(app.pv.dir_bytes)
                    )
                }
            } else {
                left
            };
            painter.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                left,
                theme::ui(11.0),
                p.text3,
            );

            // 状态栏只读：改动数和按钮在它上面的独立操作条里，不再挤进 30 px
            let right = match &app.pv.data {
                preview::Preview::List { .. } => "单击预览 · 双击打开 · 右键更多操作".to_string(),
                preview::Preview::Info { .. } => "这类归档没有逐文件目录".to_string(),
                preview::Preview::Locked { .. } => "目录已加密 · 输入密码后查看".to_string(),
                preview::Preview::Failed(e) => e.clone(),
            };
            painter.text(
                Pos2::new(bar.right() - 16.0, bar.center().y),
                Align2::RIGHT_CENTER,
                widgets::ellipsize(ui, &right, &theme::ui(11.0), bar.width() - 240.0),
                theme::ui(11.0),
                p.text3,
            );
        });
}

/// 暂存操作条：列表底部独立一条，只在有改动 / 正在写入时出现。
/// 高度、按钮字号与主界面按钮规范一致（30 高、8 间距、圆角 9）。
fn actions(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let n = app.pv.staged().len();
    if n == 0 && app.pv.applying.is_none() {
        return;
    }
    egui::TopBottomPanel::bottom("pv-actions")
        .exact_height(ACTION_H)
        .frame(egui::Frame::new().fill(p.surface))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), ACTION_H));
            let painter = ui.painter().clone();
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.top() + 0.5),
                    Pos2::new(bar.right(), bar.top() + 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );

            let mut del = 0;
            let mut ren = 0;
            let mut add = 0;
            for c in app.pv.staged() {
                match c {
                    Change::Delete(_) => del += 1,
                    Change::Rename { .. } => ren += 1,
                    Change::Add { .. } => add += 1,
                }
            }
            let mut summary = format!("{n} 个待应用改动");
            if del + ren + add > 0 {
                summary.push_str(&format!(" · 删除 {del} · 改名 {ren} · 添加 {add}"));
            }
            painter.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                summary,
                theme::ui(11.5),
                p.warn,
            );

            let bh = 30.0;
            let sk = Sk::new(ui, p, Pos2::ZERO, 1.0);
            if let Some(msg) = app.pv.applying.clone() {
                painter.text(
                    Pos2::new(bar.right() - 16.0, bar.center().y),
                    Align2::RIGHT_CENTER,
                    msg,
                    theme::ui(11.5),
                    p.accent,
                );
                return;
            }
            let apply_r = Rect::from_min_size(
                Pos2::new(bar.right() - 16.0 - 92.0, bar.center().y - bh * 0.5),
                Vec2::new(92.0, bh),
            );
            let drop_r = Rect::from_min_size(
                Pos2::new(apply_r.left() - 8.0 - 60.0, bar.center().y - bh * 0.5),
                Vec2::new(60.0, bh),
            );
            if sk.button(apply_r, "应用改动", None, Btn::Primary).clicked() {
                apply_changes(app, ctx);
            }
            if sk.button(drop_r, "放弃", None, Btn::Ghost).clicked() {
                app.pv.unstage_all();
            }
        });
}

fn body(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let full = ui.available_rect_before_wrap();
    let is_list = matches!(app.pv.data, preview::Preview::List { .. });
    let panel_size = PANEL_W.min(full.width() * 0.39);
    let show_panel = app.pv.panel
        && app.pv.sel.len() == 1
        && is_list
        && app
            .pv
            .visible_items()
            .iter()
            .any(|it| !it.is_dir && it.name == app.pv.sel[0]);
    let show_tree = app.pv.side && is_list && (!show_panel || full.width() - panel_size >= 636.);
    let tree_t = widgets::sidebar_motion(ui.ctx(), "archive-tree-width", show_tree);
    let peek_t = widgets::sidebar_motion(ui.ctx(), "archive-preview-width", show_panel);
    let side_w = SIDE_W * tree_t;
    let panel_w = (panel_size * peek_t).min((full.width() - side_w - 406.).max(0.));
    // Move full-size panes beyond the viewport instead of reflowing their text every frame.
    let side = Rect::from_min_size(
        full.min - Vec2::new(SIDE_W - side_w, 0.),
        Vec2::new(SIDE_W, full.height()),
    );
    let panel = Rect::from_min_size(
        Pos2::new(full.right() - panel_w, full.top()),
        Vec2::new(panel_size, full.height()),
    );
    let content = Rect::from_min_max(
        Pos2::new(full.left() + side_w, full.top()),
        Pos2::new(full.right() - panel_w, full.bottom()),
    );

    let mut sk = Sk::new(ui, p, Pos2::ZERO, 1.0);
    sk.fill(full, 0.0, p.bg);

    if side_w > 0. {
        sk.fill(side, 0., p.surface);
        let mut child = sk.ui.new_child(egui::UiBuilder::new().max_rect(side));
        child.set_clip_rect(side.intersect(full));
        child.set_opacity(egui::remap_clamp(tree_t, 0.4..=1., 0.0..=1.));
        let mut sk = Sk::new(&mut child, p, Pos2::ZERO, 1.);
        sk.text(
            side.left() + 18.,
            side.top() + 27.,
            Align2::LEFT_CENTER,
            "目录",
            theme::semibold(14.),
            p.text,
        );
        sk.text(
            side.right() - 16.,
            side.top() + 27.,
            Align2::RIGHT_CENTER,
            "TREE",
            theme::mono(10.),
            p.text3,
        );
        sk.fill(
            Rect::from_min_size(
                side.min + Vec2::new(18., 48.),
                Vec2::new(side.width() - 34., 1.),
            ),
            0.,
            p.divider,
        );
        let tree = Rect::from_min_max(side.min + Vec2::new(0., 57.), side.max);
        draw_side(app, &mut sk.sub(tree), p, tree);
    }
    if panel_w > 0. {
        sk.fill(panel, 0., p.card);
        let mut child = sk.ui.new_child(egui::UiBuilder::new().max_rect(panel));
        child.set_clip_rect(panel.intersect(full));
        child.set_opacity(egui::remap_clamp(peek_t, 0.45..=1., 0.0..=1.));
        let mut sk = Sk::new(&mut child, p, Pos2::ZERO, 1.);
        sk.text(
            panel.left() + 16.,
            panel.top() + 27.,
            Align2::LEFT_CENTER,
            "文件预览",
            theme::semibold(14.),
            p.text,
        );
        let close = Rect::from_center_size(
            Pos2::new(panel.right() - 24., panel.top() + 27.),
            Vec2::splat(26.),
        );
        if sk
            .icon_action(close, egui::Id::new("hide-peek"), Ic::Close, p.text)
            .clicked()
        {
            app.pv.panel = false;
            sk.ui.ctx().request_repaint();
        }
        let peek = Rect::from_min_max(panel.min + Vec2::new(0., 40.), panel.max);
        draw_panel(app, &mut sk.sub(peek), p, peek);
    }
    draw_content(app, &mut sk, p, content);

    // 分界线最后画，压在两边底色上
    if side_w > 0. {
        sk.ui.painter().line_segment(
            [
                Pos2::new(side.right() - 0.5, side.top()),
                Pos2::new(side.right() - 0.5, side.bottom()),
            ],
            Stroke::new(1.0, p.divider),
        );
    }
    if panel_w > 0. {
        sk.ui.painter().line_segment(
            [
                Pos2::new(panel.left() + 0.5, panel.top()),
                Pos2::new(panel.left() + 0.5, panel.bottom()),
            ],
            Stroke::new(1.0, p.divider),
        );
    }
}

// ---------------------------------------------------------------------------
// 左：目录栏
// ---------------------------------------------------------------------------

fn draw_side(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let rows = tree_rows(&app.pv.dirs_all, &app.pv.expanded);
    let drawn = sk.scroll_rows(r, rows.len(), 34., "pv-dirs");
    let mut toggle = None;
    let mut navigate = None;
    let guide = |level: usize| r.left() + 22. + level.min(7) as f32 * 16.;
    for (i, row) in drawn {
        let (path, depth, children) = rows[i];
        let selected = app.pv.dir == path;
        let expanded = app.pv.expanded.contains(path);
        let label = if depth == 0 {
            app.pv.name.as_str()
        } else {
            preview::base_of(path)
        };
        let cy = row.center().y;
        let x = guide(depth);
        let text_x = if children || depth == 0 {
            x + 11.
        } else {
            x - 4.
        };
        let text_rect = Rect::from_min_max(
            Pos2::new(text_x - 3., row.top() + 1.),
            Pos2::new(row.right() - 10., row.bottom() - 1.),
        );
        let resp = sk
            .ui
            .interact(
                text_rect,
                egui::Id::new(("tree-name", path)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            sk.fill(text_rect, theme::RADIUS as f32, p.hover);
        }
        if resp.clicked() {
            navigate = Some(path.to_owned());
        }
        resp.on_hover_text(if depth == 0 { label } else { path });
        for level in 0..depth.min(7) {
            let gx = guide(level);
            let end = if rows.get(i + 1).is_some_and(|n| n.1 > level) {
                row.bottom()
            } else {
                row.bottom() - 6.
            };
            let start = if i > 0 && rows[i - 1].1 == level {
                row.top() + 2.
            } else {
                row.top()
            };
            sk.painter().line_segment(
                [Pos2::new(gx, start), Pos2::new(gx, end)],
                Stroke::new(1., p.border),
            );
        }
        if selected && depth > 0 {
            let gx = guide((depth - 1).min(6));
            sk.painter().line_segment(
                [Pos2::new(gx, cy - 9.), Pos2::new(gx, cy + 9.)],
                Stroke::new(2., p.accent),
            );
        }
        if children {
            let tri = Rect::from_center_size(Pos2::new(x, cy), Vec2::new(16., 28.));
            let hit = sk
                .ui
                .interact(tri, egui::Id::new(("tree-arrow", path)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.clicked() {
                toggle = Some((path.to_owned(), expanded));
            }
            let t = widgets::anim_bool(sk.ui.ctx(), hit.id.with("angle"), expanded, 0.13);
            let rot = egui::emath::Rot2::from_angle(t * std::f32::consts::FRAC_PI_2);
            let points = [
                Vec2::new(-2.5, -3.6),
                Vec2::new(3.2, 0.),
                Vec2::new(-2.5, 3.6),
            ]
            .into_iter()
            .map(|v| tri.center() + rot * v)
            .collect();
            sk.painter().add(egui::Shape::convex_polygon(
                points,
                if hit.hovered() || expanded {
                    p.text
                } else {
                    p.text3
                },
                Stroke::NONE,
            ));
        }
        let font = if selected || depth == 0 {
            theme::semibold(13.)
        } else {
            theme::ui(12.5)
        };
        sk.text_clip(
            text_x,
            cy,
            (text_rect.right() - text_x - 4.).max(18.),
            label,
            font,
            if selected {
                p.accent
            } else if expanded || depth == 0 {
                p.text
            } else {
                p.text2
            },
        );
    }
    if let Some((path, open)) = toggle {
        if open {
            app.pv.expanded.remove(&path);
        } else {
            app.pv.expanded.insert(path);
        }
    }
    if let Some(path) = navigate {
        enter_dir(app, path);
    }
}

// Paths are sorted by component when the directory page arrives. A collapsed
// branch hides its descendants while retaining their own expansion state.
fn tree_rows<'a>(
    dirs: &'a [String],
    expanded: &std::collections::HashSet<String>,
) -> Vec<(&'a str, usize, bool)> {
    let mut rows = vec![("", 0, !dirs.is_empty())];
    if !expanded.contains("") {
        return rows;
    }
    let mut open_depth = 0;
    for (idx, path) in dirs.iter().enumerate() {
        let depth = path.matches('/').count() + 1;
        if depth > open_depth + 1 {
            continue;
        }
        let children = dirs.get(idx + 1).is_some_and(|next| {
            next.strip_prefix(path.as_str())
                .is_some_and(|tail| tail.starts_with('/'))
        });
        rows.push((path.as_str(), depth, children));
        open_depth = if expanded.contains(path) {
            depth
        } else {
            depth - 1
        };
    }
    rows
}

// ---------------------------------------------------------------------------
// 中：列表 / 网格
// ---------------------------------------------------------------------------

/// 某个目录下的直接子项：目录名 + 文件行
/// 当前目录的直接子项：子目录（扫描时已排好序）+ 已加载的文件页。
fn rows_of(app: &App, _dir: &str) -> (Vec<String>, Vec<Row>) {
    let dirs = app.pv.subdirs.clone();
    let files = app
        .pv
        .visible_items()
        .iter()
        .map(|it| Row {
            name: it.name.clone(),
            size: it.size,
            mtime: it.mtime,
        })
        .collect();
    (dirs, files)
}

fn draw_content(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    // 头加密 7z：给一个原地解锁卡，输入密码后立即重试目录读取
    let locked = match &app.pv.data {
        preview::Preview::Locked { wrong } => Some(*wrong),
        _ => None,
    };
    if let Some(wrong) = locked {
        let card = Rect::from_center_size(r.center(), Vec2::new(r.width().min(460.0), 250.0));
        sk.fill(card, theme::RADIUS as f32, p.card);
        sk.stroke(card, theme::RADIUS as f32, p.border, 1.0);
        let cx = card.center().x;
        sk.text(
            cx,
            card.top() + 40.0,
            Align2::CENTER_CENTER,
            "目录已加密",
            theme::ui(15.0),
            p.text,
        );
        sk.text(
            cx,
            card.top() + 66.0,
            Align2::CENTER_CENTER,
            widgets::ellipsize(
                sk.ui,
                if wrong {
                    "密码不对，再试一次"
                } else {
                    "这个 7z 开启了头加密，输入密码后查看目录"
                },
                &theme::ui(12.0),
                card.width() - 44.0,
            ),
            theme::ui(12.0),
            if wrong { p.warn } else { p.text3 },
        );
        let acts: &[&str] = if app.pw.show_pw {
            &["隐藏"]
        } else {
            &["显示"]
        };
        // 输入框跟着卡片收：内容区在窄窗口下只有两百来像素，固定 300 会捅出卡片
        let fw = (card.width() - 48.0).clamp(120.0, 300.0);
        if let Some(0) = sk.edit_field(
            cx - fw / 2.0,
            card.top() + 88.0,
            fw,
            34.0,
            &mut app.pw.password,
            "解压密码",
            app.pw.show_pw,
            acts,
        ) {
            app.pw.show_pw = !app.pw.show_pw;
        }
        let btn = Rect::from_center_size(Pos2::new(cx, card.top() + 152.0), Vec2::new(110.0, 32.0));
        if sk.button(btn, "解锁", None, Btn::Primary).clicked() {
            // 交给正常目录流程：request_dir 会带上刚输入的密码
            app.pv.data = preview::Preview::List {
                items: Vec::new(),
                files: 0,
                bytes: 0,
                more: false,
            };
            enter_dir(app, app.pv.dir.clone());
        }
        return;
    }
    if !matches!(app.pv.data, preview::Preview::List { .. }) {
        let (lines, note) = match &app.pv.data {
            preview::Preview::Info { lines, note } => (lines.clone(), note.clone()),
            preview::Preview::Failed(e) => (Vec::new(), e.clone()),
            _ => (Vec::new(), String::new()),
        };
        let h = if lines.is_empty() {
            (wrap_lines(sk.ui, &note, &theme::ui(12.), 416.).len() as f32 * 20. + 48.)
                .clamp(76., 230.)
        } else {
            230.
        };
        let card = Rect::from_center_size(r.center(), Vec2::new(r.width().min(460.0), h));
        sk.fill(card, theme::RADIUS as f32, p.card);
        sk.stroke(card, theme::RADIUS as f32, p.border, 1.0);
        let mut y = card.top() + 30.0;
        for (k, v) in &lines {
            let kf = theme::ui(11.5);
            sk.text(
                card.left() + 22.0,
                y,
                Align2::LEFT_CENTER,
                k,
                kf.clone(),
                p.text3,
            );
            // 值右对齐；窄卡片下先把值收到标签右侧，否则两段会叠在一起
            let kw = sk.measure(k, &kf);
            let vw = (card.width() - 44.0 - kw - 12.0).max(48.0);
            sk.text(
                card.right() - 22.0,
                y,
                Align2::RIGHT_CENTER,
                widgets::ellipsize(sk.ui, v, &kf, vw),
                kf,
                p.text,
            );
            y += 24.0;
        }
        let mut gy = if lines.is_empty() {
            card.top() + 34.0
        } else {
            y + 12.0
        };
        for line in wrap_lines(sk.ui, &note, &theme::ui(12.0), card.width() - 44.0) {
            if gy > card.bottom() - 18.0 {
                break;
            }
            sk.text(
                card.left() + 22.0,
                gy,
                Align2::LEFT_CENTER,
                line,
                theme::ui(12.0),
                p.text2,
            );
            gy += 20.0;
        }
        return;
    }

    if app.pv.hits.is_some() {
        search_results(app, sk, p, r);
        return;
    }

    let (dirs, files) = rows_of(app, &app.pv.dir);

    // 面包屑
    let crumb = Rect::from_min_size(r.min, Vec2::new(r.width(), CRUMB_H));
    let cy = crumb.center().y;
    let up = Rect::from_center_size(Pos2::new(crumb.left() + 28., cy), Vec2::splat(28.));
    if !app.pv.dir.is_empty() {
        if sk
            .icon_action(up, egui::Id::new("up-dir"), Ic::ArrowUp, p.accent)
            .on_hover_text("上一级目录")
            .clicked()
        {
            let dir = app
                .pv
                .dir
                .rsplit_once('/')
                .map(|d| d.0.to_owned())
                .unwrap_or_default();
            enter_dir(app, dir);
            return;
        }
    } else {
        sk.icon(up.center().x, cy, 18., Ic::Zip, p.accent, 1.7, p.bg);
    }
    let switch = Rect::from_center_size(Pos2::new(crumb.right() - 48., cy), Vec2::new(64., 30.));
    sk.fill(switch, theme::RADIUS as f32, p.card_alt);
    let first = Rect::from_min_size(switch.min, Vec2::new(32., 30.));
    if seg_cell(sk, first, Ic::List, !app.pv.grid, "pv-vl") {
        app.pv.grid = false;
    }
    if seg_cell(
        sk,
        first.translate(Vec2::new(32., 0.)),
        Ic::Grid,
        app.pv.grid,
        "pv-vg",
    ) {
        app.pv.grid = true;
    }
    breadcrumb(
        app,
        sk,
        p,
        Rect::from_min_max(
            crumb.min + Vec2::new(30., 0.),
            crumb.max - Vec2::new(84., 0.),
        ),
    );
    sk.fill(
        Rect::from_min_size(
            crumb.left_bottom() - Vec2::new(0., 1.),
            Vec2::new(crumb.width(), 1.),
        ),
        0.,
        p.divider,
    );

    let list = Rect::from_min_max(Pos2::new(r.left(), r.top() + CRUMB_H), r.max);
    if dirs.is_empty() && files.is_empty() {
        sk.text(
            list.center().x,
            list.center().y,
            Align2::CENTER_CENTER,
            if app.pv.dir_rx.is_some() {
                "正在读取目录…"
            } else {
                "这个文件夹是空的"
            },
            theme::ui(12.0),
            p.text3,
        );
        return;
    }
    let want_more = if app.pv.grid {
        grid(app, sk, p, list, &dirs, &files)
    } else {
        table(app, sk, p, list, &dirs, &files)
    };
    // 看到底部才取下一页：内存里只保留看过的页
    if want_more && app.pv.dir_more && app.pv.dir_rx.is_none() {
        let off = app.pv.rows.len();
        request_dir(app, off);
    }

    // 拖动文件悬停在窗口上：底部给一块虚线提示，说明拖进来是「加入暂存」
    let hovering = sk.ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    if hovering && app.pv.editable {
        let zone = Rect::from_min_size(
            Pos2::new(list.left() + 12.0, list.bottom() - 52.0),
            Vec2::new(list.width() - 24.0, 40.0),
        );
        sk.fill(zone, theme::RADIUS as f32, theme::alpha(p.accent, 22));
        sk.stroke(zone, theme::RADIUS as f32, p.accent, 1.0);
        sk.text(
            zone.center().x,
            zone.center().y,
            Align2::CENTER_CENTER,
            "把文件拖进这个窗口即可加入归档（先进暂存）",
            theme::ui(11.5),
            p.accent,
        );
    }
}

/// 虚线框：egui 只有实线描边，这里按 9 px 一段自己画。
/// 搜索结果：整个归档的扁平列表（只列文件，单击选中、双击打开）。
fn search_results(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let hits: Vec<_> = app
        .pv
        .hits
        .iter()
        .flatten()
        .map(|it| it.name.clone())
        .collect();
    let head = Rect::from_min_size(r.min, Vec2::new(r.width(), CRUMB_H));
    let q = app.pv.query.clone();
    // 关键词可能很长：给右侧「清除」留 84，文字按剩余宽度收口
    sk.text_clip(
        head.left() + 16.0,
        head.center().y,
        (head.width() - 16.0 - 84.0).max(60.0),
        &format!("搜索「{}」· {} 项", q, hits.len()),
        theme::ui(11.5),
        p.text2,
    );
    let cr = Rect::from_min_size(
        Pos2::new(head.right() - 72.0, head.center().y - 14.0),
        Vec2::new(56.0, 28.0),
    );
    if sk.button(cr, "清除", None, Btn::Ghost).clicked() {
        app.pv.query.clear();
        app.pv.search_rx = None;
        app.pv.sel.clear();
        app.pv.hits = None;
        return;
    }
    let list = Rect::from_min_max(Pos2::new(r.left(), r.top() + CRUMB_H), r.max);
    if hits.is_empty() {
        sk.text(
            list.center().x,
            list.center().y,
            Align2::CENTER_CENTER,
            if app.pv.search_rx.is_some() {
                "正在搜索…"
            } else {
                "没有匹配的条目"
            },
            theme::ui(12.0),
            p.text3,
        );
        return;
    }

    let s = sk.sub(list);
    let sp = crate::layout::scroll_begin(
        s.ui,
        list,
        hits.len() as f32 * ROW_H,
        "pv-hits",
        crate::layout::scroll_bar_x(list),
    );
    let off = sp.off;
    let first = (off / ROW_H).floor() as usize;
    let last = (((off + list.height()) / ROW_H).ceil() as usize + 1).min(hits.len());
    for i in first..last {
        let row = Rect::from_min_size(
            Pos2::new(list.left(), list.top() + i as f32 * ROW_H - off),
            Vec2::new(list.width(), ROW_H),
        );
        let cy = row.center().y;
        let name = hits[i].clone();
        let resp =
            s.ui.interact(row, egui::Id::new(("pv-hit", i)), Sense::click_and_drag());
        let on = app.pv.sel.contains(&name);
        let hv = widgets::anim_bool(
            s.ui.ctx(),
            resp.id.with("h"),
            s.ui.rect_contains_pointer(row),
            0.1,
        );
        if on {
            s.fill(row, theme::RADIUS as f32, p.accent_dim);
        } else if hv > 0.001 {
            s.fill(
                row,
                theme::RADIUS as f32,
                theme::alpha(p.text, (14.0 * hv) as u8),
            );
        }
        s.icon(
            row.left() + 20.0,
            cy,
            15.0,
            kind_icon(preview::kind_of(&name, false)),
            if on { p.accent } else { p.text3 },
            1.7,
            p.bg,
        );
        s.text_clip(
            row.left() + 40.0,
            cy,
            row.width() - 80.0,
            &name,
            theme::ui(12.0),
            if on { p.text } else { p.text2 },
        );
        if resp.hovered() {
            s.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.pv.sel = vec![name.clone()];
            app.pv.menu = None;
        }
        if resp.secondary_clicked() {
            if !app.pv.sel.iter().any(|n| n == &name) {
                app.pv.sel = vec![name.clone()];
            }
            app.pv.menu = resp.ctx.pointer_latest_pos();
        }
        if resp.double_clicked() {
            app.pv_open_item(name, &resp.ctx);
        }
    }
    crate::layout::scroll_end(s.ui, sp, p);
}

fn breadcrumb(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let cy = r.center().y;
    let f = theme::semibold(13.);
    let left = r.left() + 16.0;
    let right = r.right() - 16.0;
    let avail = (right - left).max(60.0);
    let segs: Vec<String> = if app.pv.dir.is_empty() {
        Vec::new()
    } else {
        app.pv.dir.split('/').map(str::to_string).collect()
    };

    // 根名最多占 38%：归档名往往很长，先截断再谈路径，
    // 不截的话整条面包屑会直接画进右侧详情栏（这就是之前“地址栏重叠”的原因）
    let root = app.pv.name.clone();
    let cap = (avail * 0.38).clamp(70.0, 220.0);
    let root_label = widgets::ellipsize(sk.ui, &root, &f, cap);
    let root_w = sk.measure(&root_label, &f);
    let mut x = left;
    let root_r = Rect::from_min_size(Pos2::new(x, cy - 12.), Vec2::new(root_w + 2.0, 24.));
    let resp = sk
        .ui
        .interact(root_r, egui::Id::new("pv-crumb-root"), Sense::click());
    sk.text(
        x,
        cy,
        Align2::LEFT_CENTER,
        &root_label,
        f.clone(),
        if segs.is_empty() { p.text } else { p.text2 },
    );
    if resp.hovered() && !segs.is_empty() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() && !segs.is_empty() {
        enter_dir(app, String::new());
        return;
    }
    x += root_w;
    if segs.is_empty() {
        return;
    }

    // 分隔符：所有绘制都按 right 收口，放不下的段落直接不画，
    // 宁可少一段也不能越界压到别的面板上
    let sep = |sk: &mut Sk, x: &mut f32| -> bool {
        if *x + 12.0 > right {
            return false;
        }
        sk.ui.painter().text(
            Pos2::new(*x + 4.0, cy),
            Align2::LEFT_CENTER,
            "›",
            f.clone(),
            p.text3,
        );
        *x += 12.0;
        true
    };
    if !sep(sk, &mut x) {
        return;
    }

    // 层级太深：先试全部放下；放不下再折成「…」，并从末尾尽可能多保留几段
    let widths: Vec<f32> = segs.iter().map(|s| sk.measure(s, &f)).collect();
    let total: f32 = widths.iter().map(|w| w + 12.0).sum::<f32>();
    let mut tail_start = 0usize;
    let mut ellipsis = false;
    if root_w + 12.0 + total > avail {
        ellipsis = true;
        let mut budget = right - x - 13.0 - 12.0;
        let mut start = segs.len();
        for i in (0..segs.len()).rev() {
            let need = widths[i] + 12.0;
            if need > budget {
                break;
            }
            budget -= need;
            start = i;
        }
        // 最后一段无论如何都留一个位置（下面会按剩余宽度再截断）
        if start == segs.len() {
            start = segs.len() - 1;
        }
        tail_start = start;
    }
    if ellipsis {
        if x + 25.0 > right {
            return;
        }
        sk.ui.painter().text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            "…",
            f.clone(),
            p.text3,
        );
        x += 13.0;
        if !sep(sk, &mut x) {
            return;
        }
    }

    for i in tail_start..segs.len() {
        let last = i + 1 == segs.len();
        let mut label = segs[i].clone();
        let mut w = sk.measure(&label, &f);
        let room = right - x - if last { 0.0 } else { 12.0 };
        if w > room.max(0.0) {
            if room < 12.0 {
                return;
            }
            label = widgets::ellipsize(sk.ui, &segs[i], &f, room);
            w = sk.measure(&label, &f);
        }
        let acc = segs[..=i].join("/");
        let seg_r = Rect::from_min_size(Pos2::new(x, cy - 12.), Vec2::new(w + 2.0, 24.));
        let resp = sk
            .ui
            .interact(seg_r, egui::Id::new(("pv-crumb", i)), Sense::click());
        sk.text(
            x,
            cy,
            Align2::LEFT_CENTER,
            &label,
            f.clone(),
            if last { p.text } else { p.text2 },
        );
        if resp.hovered() && !last {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !last {
            enter_dir(app, acc);
            return;
        }
        x += w;
        if !last && !sep(sk, &mut x) {
            return;
        }
    }
}

fn table(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect, dirs: &[String], files: &[Row]) -> bool {
    let n = dirs.len() + files.len();
    let header = Rect::from_min_size(r.min, Vec2::new(r.width(), 32.));
    let tall = r.width() >= 550.;
    let cy = header.center().y;
    sk.fill(header, 0., theme::mix(p.surface, p.bg, 0.3));
    sk.text(
        r.left() + 22.,
        cy,
        Align2::LEFT_CENTER,
        "名称",
        theme::ui(11.5),
        p.text3,
    );
    if tall {
        sk.text(
            r.right() - 290.,
            cy,
            Align2::LEFT_CENTER,
            "修改时间",
            theme::ui(11.5),
            p.text3,
        );
    }
    sk.text(
        r.right() - 146.,
        cy,
        Align2::LEFT_CENTER,
        "类型",
        theme::ui(11.5),
        p.text3,
    );
    sk.text(
        r.right() - 24.,
        cy,
        Align2::RIGHT_CENTER,
        "大小",
        theme::ui(11.5),
        p.text3,
    );
    let r = Rect::from_min_max(header.left_bottom(), r.max);
    let s = sk.sub(r);
    // 自己管滚动：要知道当前偏移，滚到底附近才去取下一页
    let sp = crate::layout::scroll_begin(
        s.ui,
        r,
        n as f32 * ROW_H,
        "pv-table",
        crate::layout::scroll_bar_x(r),
    );
    let mut sp = sp;
    if let Some(i) = app.pv.reveal_row.take() {
        sp.off = (i as f32 * ROW_H - r.height() * 0.3).clamp(0., sp.max);
    }
    let off = sp.off;
    let first = (off / ROW_H).floor() as usize;
    let last = (((off + r.height()) / ROW_H).ceil() as usize + 1).min(n);
    for i in first..last {
        let row = Rect::from_min_size(
            Pos2::new(r.left(), r.top() + i as f32 * ROW_H - off),
            Vec2::new(r.width(), ROW_H),
        );
        let cy = row.center().y;
        let (name, is_dir, size, mtime) = if i < dirs.len() {
            (dirs[i].clone(), true, 0u64, None)
        } else {
            let f = &files[i - dirs.len()];
            (f.name.clone(), false, f.size, f.mtime)
        };
        let resp =
            s.ui.interact(row, egui::Id::new(("pv-row", i)), Sense::click_and_drag());
        let on = app.pv.sel.contains(&name);
        let hv = widgets::anim_bool(
            s.ui.ctx(),
            resp.id.with("h"),
            s.ui.rect_contains_pointer(row),
            0.1,
        );
        if on {
            s.fill(row, theme::RADIUS as f32, p.accent_dim);
        } else if hv > 0.001 {
            s.fill(
                row,
                theme::RADIUS as f32,
                theme::alpha(p.text, (14.0 * hv) as u8),
            );
        }

        let kind = if is_dir {
            Kind::Folder
        } else {
            preview::kind_of(&name, false)
        };
        s.icon(
            row.left() + 20.0,
            cy,
            15.0,
            kind_icon(kind),
            if on { p.accent } else { p.text3 },
            1.7,
            p.bg,
        );
        let name_w = (row.width() - if tall { 346. } else { 202. }).max(50.);
        s.text_clip(
            row.left() + 40.0,
            cy,
            name_w,
            preview::base_of(&name),
            theme::ui(13.0),
            if on { p.text } else { p.text2 },
        );
        // 暂存标记压在最上面：待删除的名字划一道，一眼看得出哪些改动还没落地
        let mark = staged_mark(app, &name);
        if mark.is_some() {
            let tw = s
                .measure(preview::base_of(&name), &theme::ui(12.0))
                .min(name_w);
            s.ui.painter().line_segment(
                [
                    Pos2::new(row.left() + 40.0, cy + 0.5),
                    Pos2::new(row.left() + 40.0 + tw, cy + 0.5),
                ],
                Stroke::new(1.0, p.warn),
            );
        }
        if tall && !is_dir {
            s.text(
                row.right() - 290.,
                cy,
                Align2::LEFT_CENTER,
                preview::fmt_time(mtime),
                theme::mono(11.),
                p.text3,
            );
        }
        let ext = preview::ext_of(&name).to_uppercase();
        let kind = if let Some(m) = mark {
            m
        } else if is_dir {
            "文件夹"
        } else if ext.is_empty() {
            "文件"
        } else {
            &ext
        };
        s.text_clip(
            row.right() - 146.,
            cy,
            48.,
            kind,
            theme::ui(11.5),
            if mark.is_some() { p.warn } else { p.text2 },
        );
        if !is_dir {
            s.text(
                row.right() - 24.,
                cy,
                Align2::RIGHT_CENTER,
                widgets::human_bytes(size),
                theme::mono(11.5),
                p.text2,
            );
        }
        s.fill(
            Rect::from_min_size(
                row.left_bottom() + Vec2::new(16., -1.),
                Vec2::new(row.width() - 32., 1.),
            ),
            0.,
            theme::mix(p.bg, p.divider, 0.56),
        );
        if resp.hovered() {
            s.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        handle_row(app, &name, is_dir, &resp, i, dirs);
    }
    let near_bottom = sp.max > 0.0 && off >= sp.max - ROW_H * 6.0;
    crate::layout::scroll_end(s.ui, sp, p);
    near_bottom
}

fn grid(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect, dirs: &[String], files: &[Row]) -> bool {
    let pad = 14.0;
    let cols = (((r.width() - pad * 2.0 + CELL_GAP) / (CELL_W + CELL_GAP)).floor() as usize).max(1);
    // 单元格按「可用宽度均分」放置：左右留一样宽，右边不会再甩出一大块空白
    let step = (r.width() - pad * 2.0) / cols as f32;
    let thumb_h = (CELL_W - 12.0) * 0.75;
    let cell_h = 6.0 + thumb_h + 8.0 + 16.0 + 6.0;
    let n = dirs.len() + files.len();
    let rows_n = n.div_ceil(cols);
    let content = 14.0 + rows_n as f32 * (cell_h + CELL_GAP);

    let s = sk.sub(r);
    let sp =
        crate::layout::scroll_begin(s.ui, r, content, "pv-grid", crate::layout::scroll_bar_x(r));
    let mut sp = sp;
    if let Some(i) = app.pv.reveal_row.take() {
        sp.off = ((i / cols) as f32 * (cell_h + CELL_GAP) - r.height() * 0.3).clamp(0., sp.max);
    }
    let off = sp.off;
    let first = ((off - 14.0).max(0.0) / (cell_h + CELL_GAP)).floor() as usize;
    let last = (((off + r.height()) / (cell_h + CELL_GAP)).ceil() as usize + 1).min(rows_n);

    for rw in first..last {
        for c in 0..cols {
            let i = rw * cols + c;
            if i >= n {
                break;
            }
            let cell = Rect::from_min_size(
                Pos2::new(
                    r.left() + pad + c as f32 * step + ((step - CELL_W) * 0.5).max(0.0),
                    r.top() + 14.0 + rw as f32 * (cell_h + CELL_GAP) - off,
                ),
                Vec2::new(CELL_W, cell_h),
            );
            if cell.bottom() < r.top() || cell.top() > r.bottom() {
                continue;
            }
            let (name, is_dir) = if i < dirs.len() {
                (dirs[i].clone(), true)
            } else {
                (files[i - dirs.len()].name.clone(), false)
            };
            let resp =
                s.ui.interact(cell, egui::Id::new(("pv-cell", i)), Sense::click_and_drag());
            s.fill(cell, theme::RADIUS as f32, p.card);
            let on = app.pv.sel.contains(&name);
            let hv = widgets::anim_bool(
                s.ui.ctx(),
                resp.id.with("h"),
                s.ui.rect_contains_pointer(cell),
                0.1,
            );
            if on {
                s.fill(cell, theme::RADIUS as f32, p.accent_dim);
                s.stroke(cell, theme::RADIUS as f32, p.accent, 1.2);
            } else if hv > 0.001 {
                s.fill(
                    cell,
                    theme::RADIUS as f32,
                    theme::alpha(p.text, (14.0 * hv) as u8),
                );
            }

            let thumb = Rect::from_min_size(
                Pos2::new(cell.left() + 6.0, cell.top() + 6.0),
                Vec2::new(CELL_W - 12.0, thumb_h),
            );
            // 不再铺一块灰底：缩略图 / 图标自己就是内容，大面积灰块只会让网格
            // 看起来像一排没画完的占位板。
            if is_dir {
                let center = thumb.center();
                let dark = theme::mix(p.border, p.accent, 0.44);
                let tray = Rect::from_center_size(center, Vec2::new(56., 38.));
                s.fill(
                    Rect::from_min_size(tray.min - Vec2::new(0., 5.), Vec2::new(23., 9.)),
                    theme::RADIUS as f32,
                    dark,
                );
                s.fill(tray, theme::RADIUS as f32, dark);
                s.fill(tray.shrink(4.), theme::RADIUS as f32, p.card);
                s.fill(
                    Rect::from_min_max(tray.min + Vec2::new(0., 9.), tray.max),
                    theme::RADIUS as f32,
                    theme::mix(p.border, p.accent, 0.16),
                );
            } else if let Some(t) = pv_tex(app, &name) {
                fit_image(&s, thumb, &t);
            } else {
                let kind = preview::kind_of(&name, false);
                if kind == Kind::Image {
                    enqueue(app, &name);
                }
                let icon = thumb.center() - Vec2::new(0., 7.);
                s.icon(icon.x, icon.y, 31., kind_icon(kind), p.text2, 1.6, p.card);
                let ext = preview::ext_of(&name).to_uppercase();
                let ext = widgets::ellipsize(s.ui, &ext, &theme::mono(10.), thumb.width() - 12.);
                s.text(
                    icon.x,
                    icon.y + 26.,
                    Align2::CENTER_CENTER,
                    ext,
                    theme::mono(10.),
                    p.text3,
                );
            }
            let mark = staged_mark(app, &name);
            s.text_clip(
                cell.left() + 7.0,
                cell.bottom() - 15.0,
                CELL_W - 14.0,
                preview::base_of(&name),
                theme::ui(12.),
                if mark.is_some() {
                    p.warn
                } else if on {
                    p.text
                } else {
                    p.text2
                },
            );
            if let Some(m) = mark {
                let tag = Rect::from_min_size(
                    Pos2::new(cell.left() + 6.0, cell.top() + 4.0),
                    Vec2::new(44.0, 16.0),
                );
                s.fill(tag, theme::RADIUS as f32, theme::alpha(p.warn, 46));
                s.text(
                    tag.center().x,
                    tag.center().y,
                    Align2::CENTER_CENTER,
                    m,
                    theme::ui(9.5),
                    p.warn,
                );
            }

            if resp.hovered() {
                s.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            handle_row(app, &name, is_dir, &resp, i, dirs);
        }
    }
    let near_bottom = sp.max > 0.0 && off >= sp.max - (cell_h + CELL_GAP) * 2.0;
    crate::layout::scroll_end(s.ui, sp, p);
    near_bottom
}

fn handle_row(
    app: &mut App,
    name: &str,
    is_dir: bool,
    resp: &egui::Response,
    i: usize,
    dirs: &[String],
) {
    let ctx = resp.ctx.clone();
    resp.clone().on_hover_text(name);
    if resp.clicked() {
        let (ctrl, shift) = ctx.input(|inp| (inp.modifiers.command, inp.modifiers.shift));
        if shift {
            if let Some(a) = app.pv.anchor.as_ref().and_then(|a| order_index(app, a)) {
                let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
                app.pv.sel.clear();
                for k in lo..=hi {
                    if let Some(n) = name_at(app, k, dirs) {
                        app.pv.sel.push(n);
                    }
                }
            } else {
                app.pv.sel = vec![name.to_string()];
                app.pv.anchor = Some(name.to_string());
            }
        } else if ctrl {
            if let Some(pos) = app.pv.sel.iter().position(|n| n == name) {
                app.pv.sel.remove(pos);
            } else {
                app.pv.sel.push(name.to_string());
            }
            app.pv.anchor = Some(name.to_string());
        } else {
            app.pv.sel = vec![name.to_string()];
            app.pv.anchor = Some(name.to_string());
        }
        app.pv.menu = None;
    }
    if resp.secondary_clicked() {
        if !app.pv.sel.iter().any(|n| n == name) {
            app.pv.sel = vec![name.to_string()];
            app.pv.anchor = Some(name.to_string());
        }
        app.pv.menu = ctx.pointer_latest_pos();
    }
    if resp.double_clicked() {
        if is_dir {
            enter_dir(app, name.trim_end_matches('/').to_string());
        } else {
            app.pv_open_item(name.to_string(), &ctx);
        }
    }
    // 拖出：拖到资源管理器 / 别的程序，等于「解压到目标位置」
    if resp.drag_started() {
        let names = if app.pv.sel.iter().any(|n| n == name) {
            app.pv.ordered_sel()
        } else {
            vec![name.to_string()]
        };
        drag_out(app, &ctx, names);
    }
}

fn order_index(app: &App, name: &str) -> Option<usize> {
    let (dirs_v, files) = rows_of(app, &app.pv.dir);
    if let Some(i) = dirs_v.iter().position(|d| d == name) {
        return Some(i);
    }
    files
        .iter()
        .position(|f| f.name == name)
        .map(|i| i + dirs_v.len())
}

fn name_at(app: &App, i: usize, dirs: &[String]) -> Option<String> {
    if i < dirs.len() {
        return Some(dirs[i].clone());
    }
    let (_, files) = rows_of(app, &app.pv.dir);
    files.get(i - dirs.len()).map(|f| f.name.clone())
}

// ---------------------------------------------------------------------------
// 右：预览栏
// ---------------------------------------------------------------------------

fn draw_panel(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let Some(name) = app.pv.sel.first().cloned() else {
        let cy = r.center().y - 20.0;
        sk.icon(
            r.center().x,
            cy,
            40.0,
            Ic::Image,
            theme::alpha(p.text3, 120),
            1.6,
            p.bg,
        );
        sk.text(
            r.center().x,
            cy + 42.0,
            Align2::CENTER_CENTER,
            "选择一个文件查看预览",
            theme::ui(11.5),
            p.text3,
        );
        return;
    };
    let found = app
        .pv
        .visible_items()
        .iter()
        .find(|it| it.name == name)
        .map(|it| (it.is_dir, it.size, it.mtime))
        .or_else(|| app.pv.subdirs.contains(&name).then_some((true, 0u64, None)));
    let Some((is_dir, size, mtime)) = found else {
        return;
    };

    let pad = 14.0;
    let stage = Rect::from_min_size(
        Pos2::new(r.left() + pad, r.top() + pad),
        Vec2::new(r.width() - pad * 2.0, (r.height() - 214.).clamp(82., 540.)),
    );
    // 不再铺一块灰底：图片自己就是内容，图标也只有字形，
    // 大面积 card_alt 只会让右侧看起来像一块没画完的占位板。
    if is_dir {
        sk.icon(
            stage.center().x,
            stage.center().y,
            40.0,
            Ic::Folder,
            p.text3,
            1.6,
            p.bg,
        );
    } else if let Some(t) = pv_tex(app, &name) {
        fit_image(sk, stage, &t);
    } else if let Some(Peek::Text { text, truncated }) = app.pv.peek.as_ref() {
        // 文本单独给一张卡片底：它需要边界，图片不需要
        sk.fill(stage, theme::RADIUS as f32, p.card);
        sk.stroke(stage, theme::RADIUS as f32, p.border, 1.0);
        draw_text_peek(sk, p, stage, &name, text, *truncated);
    } else {
        let kind = preview::kind_of(&name, false);
        let ext = preview::ext_of(&name);
        if let Some(t) = sys_tex(app, sk.ui.ctx(), &ext) {
            // 系统图标的原始尺寸只有 32 px，最多放到 2 倍；再大就是马赛克
            fit_image_cap(sk, stage, &t, 2.0);
        } else {
            sk.icon(
                stage.center().x,
                stage.center().y,
                40.0,
                kind_icon(kind),
                theme::alpha(p.text3, 200),
                1.6,
                p.bg,
            );
        }
        {
            sk.text(
                stage.center().x,
                stage.bottom() - 14.0,
                Align2::CENTER_CENTER,
                if app.pv.peek.is_none() {
                    "正在读取…"
                } else {
                    "暂无内容预览 · 双击可用系统程序打开"
                },
                theme::ui(10.5),
                p.text3,
            );
        }
    }

    // 名称 / 元信息
    let mut y = stage.bottom() + 18.0;
    let f = theme::semibold(12.5);
    for line in wrap_lines(sk.ui, preview::base_of(&name), &f, r.width() - pad * 2.0)
        .into_iter()
        .take(2)
    {
        sk.text(
            r.left() + pad,
            y,
            Align2::LEFT_CENTER,
            line,
            f.clone(),
            p.text,
        );
        y += 20.0;
    }
    y += 6.0;
    if let Some(m) = staged_mark(app, &name) {
        let pr = Rect::from_min_size(Pos2::new(r.left() + pad, y - 9.0), Vec2::new(112.0, 18.0));
        sk.fill(pr, theme::RADIUS as f32, theme::alpha(p.warn, 42));
        sk.text(
            pr.center().x,
            pr.center().y,
            Align2::CENTER_CENTER,
            format!("已暂存 · {m}"),
            theme::ui(10.0),
            p.warn,
        );
        y += 18.0;
    }
    let meta_font = theme::ui(11.0);
    let rows = [
        ("类型", preview::type_label(&name, is_dir)),
        (
            "大小",
            if is_dir {
                "—".to_string()
            } else {
                widgets::human_bytes(size)
            },
        ),
        ("修改时间", preview::fmt_time(mtime)),
    ];
    for (k, v) in rows {
        sk.text(
            r.left() + pad,
            y,
            Align2::LEFT_CENTER,
            k,
            meta_font.clone(),
            p.text3,
        );
        sk.text(
            r.left() + pad + 56.0,
            y,
            Align2::LEFT_CENTER,
            widgets::ellipsize(sk.ui, &v, &meta_font, r.width() - pad * 2.0 - 56.0),
            meta_font.clone(),
            p.text2,
        );
        y += 22.0;
    }
    if y + 16. > r.bottom() {
        return;
    }
    let pf = theme::mono(10.0);
    for line in wrap_lines(sk.ui, &name, &pf, r.width() - pad * 2.0)
        .into_iter()
        .take(2)
    {
        sk.text(
            r.left() + pad,
            y,
            Align2::LEFT_CENTER,
            line,
            pf.clone(),
            p.text3,
        );
        y += 16.0;
    }
}

fn draw_text_peek(sk: &mut Sk, p: &Pal, stage: Rect, name: &str, text: &str, truncated: bool) {
    let pad = 12.0;
    let inner = stage.shrink2(Vec2::new(pad, pad));
    let clip = Rect::from_min_max(
        inner.min,
        Pos2::new(
            inner.right(),
            inner.bottom() - if truncated { 18. } else { 0. },
        ),
    );
    let mut ui = sk.ui.new_child(
        egui::UiBuilder::new()
            .max_rect(clip)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    ui.set_clip_rect(clip);
    ui.spacing_mut().scroll.floating = false;
    egui::ScrollArea::vertical()
        .id_salt(("text", name))
        .show(&mut ui, |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(text).font(theme::ui(13.)).color(p.text))
                    .wrap(),
            );
        });
    if truncated {
        sk.text(
            inner.right(),
            inner.bottom() - 6.0,
            Align2::RIGHT_CENTER,
            "内容过长，仅显示开头",
            theme::ui(10.0),
            p.text3,
        );
    }
}

fn fit_image(sk: &Sk, dst: Rect, t: &egui::TextureHandle) {
    fit_image_cap(sk, dst, t, f32::INFINITY);
}

/// 把纹理按比例放进 `dst`。`max_scale` 用来限制放大倍数：
/// 系统类型图标只有 32 px，拉到 300 px 只会得到一团马赛克。
fn fit_image_cap(sk: &Sk, dst: Rect, t: &egui::TextureHandle, max_scale: f32) {
    let size = t.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (dst.width() / size.x)
        .min(dst.height() / size.y)
        .min(max_scale);
    let shown = Vec2::new(size.x * scale, size.y * scale);
    let img = Rect::from_center_size(dst.center(), shown);
    sk.ui.painter().image(
        t.id(),
        img,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn kind_icon(k: Kind) -> Ic {
    match k {
        Kind::Folder => Ic::Folder,
        Kind::Image => Ic::Image,
        Kind::Text => Ic::Doc,
        Kind::Video => Ic::Video,
        Kind::Audio => Ic::Music,
        Kind::Archive => Ic::Zip,
        Kind::File => Ic::File,
    }
}

// ---------------------------------------------------------------------------
// 右键菜单 / 轻提示
// ---------------------------------------------------------------------------

fn menu(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(pos) = app.pv.menu else { return };
    if app.pv.sel.is_empty() {
        app.pv.menu = None;
        return;
    }
    if let Some(dir) = app
        .pv
        .sel
        .iter()
        .find(|s| app.pv.subdirs.contains(s))
        .cloned()
    {
        let (open, choice) = widgets::popup_menu(
            ctx,
            p,
            pos,
            preview::base_of(&dir),
            &[("进入目录", Some(Ic::Folder), "")],
        );
        if !open {
            app.pv.menu = None;
        }
        if choice.is_some() {
            enter_dir(app, dir);
        }
        return;
    }
    let header = if app.pv.sel.len() == 1 {
        preview::base_of(&app.pv.sel[0]).to_string()
    } else {
        format!("已选择 {} 项", app.pv.sel.len())
    };
    let items = [
        ("解压到此处", Some(Ic::Extract), ""),
        ("解压到…", Some(Ic::Folder), ""),
        ("用默认程序打开", Some(Ic::Play), ""),
        ("删除（暂存）", Some(Ic::Trash), ""),
        ("重命名…", None, ""),
    ];
    let items = if app.pv.editable {
        &items[..]
    } else {
        &items[..3]
    };
    let (open, chosen) = widgets::popup_menu(ctx, p, pos, &header, items);
    if !open {
        app.pv.menu = None;
    }
    match chosen {
        Some(0) => app.pv_extract_here(),
        Some(1) => {
            app.ui.pickq = Some(PendingPick::PreviewExtract);
        }
        Some(2) => {
            if let Some(n) = app.pv.sel.first().cloned() {
                app.pv_open_item(n, ctx);
            }
        }
        Some(3) => stage_selected_delete(app),
        Some(4) => {
            if let Some(n) = app.pv.sel.first().cloned() {
                app.pv.rename = Some(Rename {
                    from: n.clone(),
                    text: preview::base_of(&n).to_string(),
                    bad: false,
                });
            }
        }
        _ => {}
    }
}

/// 拖出：先把选中的文件解到临时目录（拖放只能指向真实存在的文件），
/// 再交给系统拖放；拖到资源管理器 / 别的程序就相当于「解压到目标位置」。
fn drag_out(app: &mut App, ctx: &egui::Context, names: Vec<String>) {
    if app.pv.applying.is_some() {
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let files: Vec<String> = names
        .into_iter()
        .filter(|n| {
            !n.is_empty()
                && !app.pv.subdirs.iter().any(|d| d == n)
                && !app.pv.rows.iter().any(|it| it.is_dir && &it.name == n)
        })
        .collect();
    if files.is_empty() {
        app.pv.toast = Some((
            "请进入文件夹，选择要拖出的文件".into(),
            Instant::now(),
            true,
        ));
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "miocompression-drag-{}-{stamp}",
        std::process::id()
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        app.pv.toast = Some(("拖出失败：临时目录不可写".into(), Instant::now(), true));
        return;
    }
    let pw = (!app.pw.password.trim().is_empty()).then(|| app.pw.password.clone());
    let prog = crate::engine::Progress::new();
    let conflicts = crate::engine::conflicts::Conflicts::with_policy(
        crate::engine::conflicts::ConflictAct::Overwrite,
    );
    if let Err(e) = crate::engine::archive::extract_entries(
        &path,
        &dir,
        &files,
        pw.as_deref(),
        &prog,
        &conflicts,
    ) {
        app.pv.toast = Some((format!("拖出失败：{e:#}"), Instant::now(), true));
        return;
    }
    let got: Vec<PathBuf> = files
        .iter()
        .filter_map(|n| {
            let rel = crate::engine::fsutil::safe_rel(std::path::Path::new(
                &crate::engine::rewrite::norm(n),
            ))?;
            let p = dir.join(rel);
            p.exists().then_some(p)
        })
        .collect();
    if got.is_empty() {
        app.pv.toast = Some(("拖出失败：没有解出任何文件".into(), Instant::now(), true));
        return;
    }
    if !crate::app::dragout::run(app.pv.hwnd.unwrap_or(0), &got) {
        app.pv.toast = Some(("拖出失败：系统没有接受拖放".into(), Instant::now(), true));
    }
    ctx.request_repaint();
}

/// 把选中项标成待删除。目录按前缀整棵删，和重写时的口径一致。
fn stage_selected_delete(app: &mut App) {
    let names = app.pv.ordered_sel();
    if names.is_empty() {
        app.pv.toast = Some(("先选中要删除的文件".into(), Instant::now(), true));
        app.pv.menu = None;
        return;
    }
    let n = names.len();
    for name in names {
        app.pv.stage(Change::Delete(name));
    }
    app.pv.toast = Some((
        format!("已暂存 {n} 个删除 · 点「应用改动」才写入"),
        Instant::now(),
        false,
    ));
    app.pv.menu = None;
}

/// 拖入 / 「添加」选中的文件进当前目录的暂存区。
pub(super) fn stage_adds(app: &mut App, files: Vec<PathBuf>) {
    if !app.pv.editable || !matches!(app.pv.data, preview::Preview::List { .. }) {
        app.pv.toast = Some(("当前归档无法添加文件".into(), Instant::now(), true));
        return;
    }
    if files.is_empty() {
        return;
    }
    let dir = app.pv.dir.clone();
    let n = files.len();
    for src in files {
        let Some(base) = src.file_name().map(|s| s.to_string_lossy().to_string()) else {
            continue;
        };
        if base.is_empty() {
            continue;
        }
        let dest = if dir.is_empty() {
            base
        } else {
            format!("{dir}/{base}")
        };
        app.pv.stage(Change::Add { src, dest });
    }
    app.pv.toast = Some((
        format!("已加入暂存 · {n} 个文件 · 点「应用改动」后写入归档"),
        Instant::now(),
        false,
    ));
}

/// 归档内某个条目的暂存状态标签。
fn staged_mark(app: &App, name: &str) -> Option<&'static str> {
    for c in app.pv.staged() {
        match c {
            Change::Delete(n) if crate::engine::rewrite::hit(n, name) => return Some("待删除"),
            Change::Rename { from, .. } if crate::engine::rewrite::hit(from, name) => {
                return Some("已改名")
            }
            _ => {}
        }
    }
    None
}

/// 重命名对话框：只改暂存里的名字，原归档要等「应用改动」才动。
fn rename_dialog(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut rn) = app.pv.rename.take() else {
        return;
    };
    let screen = ctx.screen_rect();
    let card = Rect::from_center_size(screen.center(), Vec2::new(392.0, 176.0));
    let mut ui = crate::layout::overlay_ui(ctx, "pv-rename", screen);
    let painter = ui.painter().clone();
    painter.rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(96));
    painter.rect_filled(card, CornerRadius::same(theme::RADIUS), p.card);
    painter.rect_stroke(
        card,
        CornerRadius::same(theme::RADIUS),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(card.left() + 20.0, card.top() + 26.0),
        Align2::LEFT_CENTER,
        "重命名",
        theme::semibold(13.0),
        p.text,
    );
    painter.text(
        Pos2::new(card.left() + 20.0, card.top() + 48.0),
        Align2::LEFT_CENTER,
        widgets::ellipsize(&ui, &rn.from, &theme::ui(10.5), card.width() - 40.0),
        theme::ui(10.5),
        p.text3,
    );

    let mut sk = Sk::new(&mut ui, p, Pos2::ZERO, 1.0);
    sk.edit_field(
        card.left() + 20.0,
        card.top() + 64.0,
        card.width() - 40.0,
        34.0,
        &mut rn.text,
        "新名称",
        true,
        &[],
    );

    let bw = 84.0;
    let by = card.bottom() - 20.0 - 30.0;
    let ok_r = Rect::from_min_size(Pos2::new(card.right() - 20.0 - bw, by), Vec2::new(bw, 30.0));
    let cancel_r = Rect::from_min_size(Pos2::new(ok_r.left() - 8.0 - bw, by), Vec2::new(bw, 30.0));
    let mut done = false;
    if sk.button(cancel_r, "取消", None, Btn::Ghost).clicked() {
        done = true;
    }
    if sk.button(ok_r, "确定", None, Btn::Primary).clicked() {
        let name = rn.text.trim().to_string();
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            rn.bad = true;
        } else {
            let dir = rn.from.rfind('/').map(|i| &rn.from[..i + 1]).unwrap_or("");
            app.pv.stage(Change::Rename {
                from: rn.from.clone(),
                to: format!("{dir}{name}"),
            });
            app.pv.toast = Some((
                "已暂存改名 · 点「应用改动」才写入".into(),
                Instant::now(),
                false,
            ));
            done = true;
        }
    }
    if !done {
        app.pv.rename = Some(rn);
    }
}

/// 「应用改动」：后台重写归档。成功才清空暂存，失败原文件不动。
fn apply_changes(app: &mut App, ctx: &egui::Context) {
    if app.pv.applying.is_some() {
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let changes: Vec<Change> = app.pv.staged().to_vec();
    if changes.is_empty() {
        return;
    }
    // 分卷归档：重写只认单文件，动任何一卷都会把整组写坏，直接挡掉
    if crate::engine::archive::volume_set(&path).is_some() {
        app.pv.toast = Some((
            "分卷归档暂不支持应用改动，请先合并成一卷".into(),
            Instant::now(),
            true,
        ));
        return;
    }
    // 前端先挡一道：不支持的格式不必起线程再失败
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "zip" && ext != "7z" {
        app.pv.toast = Some((
            "这种格式暂不支持应用改动（当前支持 ZIP / 7z）".into(),
            Instant::now(),
            true,
        ));
        return;
    }
    let pw = (!app.pw.password.trim().is_empty()).then(|| app.pw.password.clone());
    let backup = app.ui.prefs.apply_backup;
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx2 = ctx.clone();
    app.pv.applying = Some("正在应用改动…".into());
    app.pv.apply_rx = Some(rx);
    std::thread::spawn(move || {
        if backup {
            let mut bak = path.clone().into_os_string();
            bak.push(".bak");
            let _ = std::fs::copy(&path, PathBuf::from(bak));
        }
        let prog = crate::engine::Progress::new();
        let r = crate::engine::rewrite::apply(&path, &changes, pw.as_deref(), &prog)
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(r);
        ctx2.request_repaint();
    });
}

fn toast(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some((msg, t0, bad)) = app.pv.toast.clone() else {
        return;
    };
    if t0.elapsed() > Duration::from_secs(3) {
        app.pv.toast = None;
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(80));
    let screen = ctx.screen_rect();
    let font = theme::ui(11.5);
    let w = ctx.fonts(|f| {
        f.layout_no_wrap(msg.clone(), font.clone(), Color32::WHITE)
            .size()
            .x
    }) + 28.0;
    let r = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.bottom() - 52.0),
        Vec2::new(w, 30.0),
    );
    let ui = crate::layout::overlay_ui(ctx, "pv-toast", r.expand(8.0));
    let painter = ui.painter();
    painter.rect_filled(
        r,
        CornerRadius::same(theme::RADIUS),
        if bad {
            theme::mix(p.card, p.warn, 0.18)
        } else {
            p.card
        },
    );
    painter.rect_stroke(
        r,
        CornerRadius::same(theme::RADIUS),
        Stroke::new(1.0, if bad { p.warn } else { p.border }),
        StrokeKind::Inside,
    );
    painter.text(
        r.center(),
        Align2::CENTER_CENTER,
        msg,
        font,
        if bad { p.warn } else { p.text },
    );
}

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

fn icon_button(sk: &mut Sk, r: Rect, ic: Ic, on: bool, id: &str) -> bool {
    let resp = sk
        .ui
        .interact(r, egui::Id::new((id, "btn")), Sense::click());
    let tip = match id {
        "pv-side" => "目录栏",
        "pv-panel" => "文件预览栏",
        "pv-vl" => "列表视图",
        _ => "网格视图",
    };
    let resp = resp.on_hover_text(tip);
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    if on {
        sk.fill(r, theme::RADIUS as f32, sk.pal.accent_dim);
    } else if hv > 0.001 {
        sk.fill(
            r,
            theme::RADIUS as f32,
            theme::alpha(sk.pal.text, (15.0 * hv) as u8),
        );
    }
    let (color, bg) = if on {
        (sk.pal.accent, sk.pal.accent_dim)
    } else {
        (sk.pal.text3, sk.pal.bg)
    };
    sk.icon(r.center().x, r.center().y, 15.0, ic, color, 1.8, bg);
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn seg_cell(sk: &mut Sk, r: Rect, ic: Ic, on: bool, id: &str) -> bool {
    let rr = r.shrink(2.0);
    let resp = sk
        .ui
        .interact(rr, egui::Id::new((id, "seg")), Sense::click());
    let tip = match id {
        "pv-side" => "目录栏",
        "pv-panel" => "文件预览栏",
        "pv-vl" => "列表视图",
        _ => "网格视图",
    };
    let resp = resp.on_hover_text(tip);
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    if on {
        sk.fill(rr, theme::RADIUS as f32, sk.pal.accent_dim);
    } else if hv > 0.001 {
        sk.fill(
            rr,
            theme::RADIUS as f32,
            theme::alpha(sk.pal.text, (12.0 * hv) as u8),
        );
    }
    sk.icon(
        rr.center().x,
        rr.center().y,
        13.0,
        ic,
        if on { sk.pal.text } else { sk.pal.text3 },
        1.7,
        if on {
            sk.pal.accent_dim
        } else {
            sk.pal.card_alt
        },
    );
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn wrap_lines(ui: &egui::Ui, text: &str, font: &egui::FontId, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut w = 0.0f32;
        for ch in para.chars() {
            let cw = ui.fonts(|f| f.glyph_width(font, ch));
            if w + cw > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
                w = 0.0;
            }
            line.push(ch);
            w += cw;
        }
        out.push(line);
    }
    out
}

// ---------------------------------------------------------------------------
// 纹理缓存：系统图标 + 从归档读出的图片
// ---------------------------------------------------------------------------

fn pv_tex(app: &App, name: &str) -> Option<egui::TextureHandle> {
    app.pv.tex.get(name).cloned()
}

fn sys_tex(app: &mut App, ctx: &egui::Context, ext: &str) -> Option<egui::TextureHandle> {
    if !app.pv.sys.contains_key(ext) {
        let (rgba, w, h) = crate::shellicon::icon_rgba(ext)?;
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let t = ctx.load_texture(format!("pvsys-{ext}"), img, egui::TextureOptions::LINEAR);
        app.pv.sys.insert(ext.to_string(), t);
    }
    app.pv.sys.get(ext).cloned()
}

// ---------------------------------------------------------------------------
// 动作：解压选中项 / 默认程序打开
// ---------------------------------------------------------------------------

impl App {
    /// 「解压到此处」：归档所在目录。只解选中的文件，保留包内结构。
    pub(super) fn pv_extract_here(&mut self) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let dest = path
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| path.clone());
        self.pv_extract(dest);
    }

    /// 用当前选中项起一次解压任务；目标目录由调用方给。
    pub(super) fn pv_extract(&mut self, dest: PathBuf) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let names = self.pv.ordered_sel();
        self.extract_selection(path, names, dest);
    }
    pub(super) fn extract_selection(&mut self, path: PathBuf, names: Vec<String>, dest: PathBuf) {
        if self.busy() {
            self.toast("请等待当前任务完成", true);
            return;
        }
        if names.is_empty() {
            self.pv.toast = Some(("先选中要解出的文件".into(), Instant::now(), true));
            return;
        }
        let opts = crate::engine::JobOptions {
            mode: crate::engine::Mode::Extract,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            volume_mb: self.opt.vol_mb,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: self.opt.threads.max(1),
            verify: self.opt.verify,
            inputs: vec![path],
            out_dir: dest,
            out_name: None,
            password: (!self.pw.password.trim().is_empty()).then(|| self.pw.password.clone()),
            entries: Some(names),
        };
        self.begin_job(opts, crate::engine::Mode::Extract);
        self.pv.menu = None;
    }

    /// 双击文件：解到临时目录，再交给系统默认程序。
    pub(super) fn pv_open_item(&mut self, name: String, ctx: &egui::Context) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let pw = self.pw.password.clone();
        let dest = std::env::temp_dir().join("MioCompression").join("preview");
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        self.pv.toast = Some((
            format!("正在解出 {}…", preview::base_of(&name)),
            Instant::now(),
            false,
        ));
        self.pv.open_rx = Some(rx);
        std::thread::spawn(move || {
            let prog = crate::engine::Progress::new();
            let conflicts =
                crate::engine::Conflicts::with_policy(crate::engine::ConflictAct::Overwrite);
            let res = crate::engine::archive::extract_entries(
                &path,
                &dest,
                std::slice::from_ref(&name),
                (!pw.trim().is_empty()).then_some(pw.as_str()),
                &prog,
                &conflicts,
            );
            let msg = match res {
                Ok(_) => {
                    // 落点就是「临时目录 + 归档内相对路径」
                    let mut target = dest.clone();
                    for seg in name.split('/').filter(|s| !s.is_empty()) {
                        target.push(seg);
                    }
                    crate::sysdlg::open_path(&target);
                    Ok(format!("已用默认程序打开 {}", preview::base_of(&name)))
                }
                Err(e) => Err(format!("{e:#}")),
            };
            let _ = tx.send(msg);
            ctx2.request_repaint();
        });
    }
}

#[cfg(test)]
mod tree_tests {
    use super::*;
    #[test]
    fn collapse_hides_all_descendants_and_keeps_sibling_branches() {
        let dirs = ["a", "a/b", "a/b/c", "a-d", "a-d/e"].map(str::to_owned);
        let mut open = std::collections::HashSet::from(["", "a/b", "a-d"].map(str::to_owned));
        assert_eq!(
            tree_rows(&dirs, &open),
            vec![
                ("", 0, true),
                ("a", 1, true),
                ("a-d", 1, true),
                ("a-d/e", 2, false)
            ]
        );
        open.insert("a".to_owned());
        assert_eq!(tree_rows(&dirs, &open)[3], ("a/b/c", 3, false));
        open.remove("");
        assert_eq!(tree_rows(&dirs, &open).len(), 1);
    }
}
