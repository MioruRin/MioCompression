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
use std::time::Duration;

use mioui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::rewrite::Change;
use crate::layout::{Btn, Sk};
use crate::preview::{self, Kind, Peek};
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{winfx, App, PendingPick};

mod actions;
mod content;
mod drawing;
mod filters;
mod grid;
mod loader;
mod panel;
mod panes;
mod selection;
mod table;
mod tabs;
mod toolbar;
pub(crate) use tabs::Tabs;
mod tree;

use crate::widgets::{icon_button, seg_cell};
pub(super) use actions::stage_adds;
use actions::{apply_changes, drag_out, menu, rename_dialog, staged_mark, toast, Action};
use content::draw_content;
use drawing::{pv_tex, sys_tex, wrap_lines};
use grid::grid;
#[cfg(test)]
use grid::{grid_metrics, GRID_PAD};
use loader::{enqueue, pump, start_search};
use panel::{draw_panel, fit_image, kind_icon};
use panes::body;
use selection::handle_row;
use table::table;
use toolbar::{actions, footer, titlebar, toolbar};
use tree::draw_side;
#[cfg(test)]
use tree::tree_rows;

const TITLE_H: f32 = 48.0;
const TOOL_H: f32 = 54.0;
const FOOT_H: f32 = 34.0;
/// 暂存操作条：有改动时出现在状态栏上方
const ACTION_H: f32 = 44.0;
const SIDE_W: f32 = 226.0;
const PANEL_W: f32 = 356.0;
/// 三栏共用同一条栏头：标题落在 24 的中线，48 处一条发丝线，内容从 48 起。
const CRUMB_H: f32 = 46.0;
const ROW_H: f32 = widgets::FILE_ROW_H;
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
    entry_labels: mioui::DisplayCache,
    pub open: bool,
    focus_requested: bool,
    settled_style: Option<(Pal, bool)>,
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
    subdirs: std::sync::Arc<Vec<String>>,
    /// 文件树里已经展开的目录（空字符串 = 归档根）
    expanded: std::collections::HashSet<String>,
    /// 当前目录已加载的文件。只保留看过的页，不随归档变大而膨胀
    rows: std::sync::Arc<Vec<preview::Item>>,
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
    tex: HashMap<String, mioui::TextureHandle>,
    /// 系统文件类型图标（按扩展名缓存）
    sys: HashMap<String, mioui::TextureHandle>,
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
    temp: Option<tempfile::TempDir>,
    nested_rx: Option<std::sync::mpsc::Receiver<Result<(tempfile::TempDir, PathBuf), String>>>,
    filters: filters::Filters,
    extensions: filters::Extensions,
    search_token: std::sync::Arc<()>,
    search_rx: Option<Receiver<Vec<preview::Item>>>,
    /// 搜索结果（Some = 内容区正显示扁平结果列表）
    hits: Option<Vec<preview::Item>>,
    toast: crate::widgets::Toast,
}

impl PvWin {
    // Only reuse a settled view. The receivers below are polled in render(),
    // including receivers whose wake-up is posted to the parent window.
    fn settled(&self) -> bool {
        self.placed
            && self.hwnd.is_some()
            && !self.focus_requested
            && self.loading.is_none()
            && self.open_rx.is_none()
            && self.dir_rx.is_none()
            && self.apply_rx.is_none()
            && self.applying.is_none()
            && self.search_rx.is_none()
            && self.nested_rx.is_none()
            && self.queue.is_empty()
            && self.staged.is_empty()
            && self.menu.is_none()
            && self.rename.is_none()
            && !self.filters.expanded
            && !self.toast.active()
    }

    pub(super) fn invalidate_system_icons(&mut self) {
        self.settled_style = None;
        self.sys.clear();
    }

    /// Drop the archive, decoded content, textures and channel receivers together.
    /// Geometry and layout changes may not have been persisted yet.
    fn release_archive(&mut self, prefs: &crate::prefs::Prefs) {
        *self = Self {
            side: self.side,
            panel: self.panel,
            grid: self.grid,
            geom: self.geom,
            ..Self::new(prefs)
        };
    }

    pub fn new(prefs: &crate::prefs::Prefs) -> Self {
        Self {
            open: false,
            entry_labels: Default::default(),
            focus_requested: false,
            settled_style: None,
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
            subdirs: Default::default(),
            expanded: std::collections::HashSet::new(),
            rows: Default::default(),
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
            temp: None,
            nested_rx: None,
            filters: Default::default(),
            extensions: Default::default(),
            search_token: Default::default(),
            search_rx: None,
            hits: None,
            toast: Default::default(),
        }
    }

    fn expand_current(&mut self) {
        // 树里当前路径的祖先全部展开，否则进到深层目录后左边看不到它
        self.expanded.insert(String::new());
        let mut acc = String::new();
        for seg in self.dir.split('/') {
            if seg.is_empty() {
                continue;
            }
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            self.expanded.insert(acc.clone());
        }
    }

    fn failed(&self) -> bool {
        matches!(self.data, preview::Preview::Failed(_))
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
        let order: HashMap<_, _> = self
            .visible_items()
            .iter()
            .enumerate()
            .map(|(i, it)| (it.name.as_str(), i))
            .collect();
        let mut v = self.sel.clone();
        v.sort_by_key(|n| order.get(n.as_str()).copied().unwrap_or(usize::MAX));
        v
    }

    fn has_selected_dir(&self) -> bool {
        if self.hits.is_some() || self.sel.is_empty() {
            return false;
        }
        let selected: HashSet<_> = self.sel.iter().collect();
        self.subdirs.iter().any(|name| selected.contains(name))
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
fn retry_read(app: &mut App) {
    if let Some(path) = app.pv.path.clone() {
        open(app, path);
    }
}
pub fn open_entry(app: &mut App, path: PathBuf, name: String) {
    open_at(app, path, Some(name))
}
fn open_at(app: &mut App, path: PathBuf, target: Option<String>) {
    if !path.is_file() {
        if app.pv.open && app.pv.path.as_ref() == Some(&path) {
            app.pv
                .toast
                .post("原文件已移动或无法访问，请打开其他文件".into(), true);
        } else {
            app.toast("请选择可访问的归档文件", true);
        }
        return;
    }
    if app.pv.open && (!app.pv.staged.is_empty() || app.pv.applying.is_some()) {
        app.toast("请先在预览窗口应用或放弃现有改动", true);
        return;
    }
    let was = app.pv.open;
    if tabs::prepare(app, &path) && target.is_none() {
        return;
    }
    app.pv.entry_labels.clear();
    app.pv.settled_style = None;
    app.pv.focus_requested = was;
    app.pv.editable = app.pv.temp.is_none()
        && path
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
    app.pv.subdirs = Default::default();
    // 新归档：树只展开根，别把上一个包留下的展开状态带过来
    app.pv.expanded.clear();
    app.pv.expanded.insert(String::new());
    app.pv.rows = Default::default();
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
    app.pv.toast = Default::default();
    // 新开一个归档：旧归档的暂存改动不能带过来
    app.pv.staged.clear();
    app.pv.apply_rx = None;
    app.pv.applying = None;
    app.pv.rename = None;
    app.pv.query.clear();
    app.pv.filters = Default::default();
    app.pv.extensions = Default::default();
    app.pv.search_token = Default::default();
    app.pv.search_rx = None;
    app.pv.hits = None;
    app.pv.open = true;
    if let Some(name) = app.pv.target.as_ref() {
        let parent = name.rsplit_once('/').map(|x| x.0).unwrap_or("").to_owned();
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
    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let wake = app.sys.wake.clone();
    std::thread::spawn(move || {
        preview::load_dir(path, dir, offset, pw, tx);
        wake.request_repaint();
    });
    app.pv.dir_rx = Some(rx);
}

/// 进入某个目录：清掉上一目录的选择与已加载页，再取第一页。
fn enter_dir(app: &mut App, dir: String) {
    app.pv.dir = dir;
    app.pv.reveal_row = Some(0);
    app.pv.expand_current();
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.menu = None;
    // 换目录就退出搜索：结果列表是整棵树的扁平视图，留在上面会和目录内容打架
    app.pv.query.clear();
    app.pv.filters = Default::default();
    app.pv.hits = None;
    app.pv.search_token = Default::default();
    app.pv.search_rx = None;
    app.pv.subdirs = Default::default();
    app.pv.rows = Default::default();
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

pub fn show(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    if !app.pv.open {
        return;
    }
    let view = mioui::ViewportId::from_hash_of("mio-preview");
    let style = (*p, app.ui.prefs.animations);
    let settled = app.pv.settled() && !app.desk.close_prompt && app.ui.pickq.is_none();
    if settled && app.pv.settled_style == Some(style) && ctx.retain_viewport(view) {
        return;
    }
    app.pv.settled_style = settled.then_some(style);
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
    let mut builder = mioui::ViewportBuilder::default()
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
            ctx.send_viewport_cmd(mioui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(mioui::ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(mioui::ViewportCommand::CancelClose);
            close(app);
        }
        theme::apply_style(ctx, p);
        render(app, ctx, p);
        if app.ui.pickq.is_some() {
            ctx.request_repaint_of(mioui::ViewportId::ROOT);
        }
    });
}

pub(super) fn protect(app: &mut App, quit: bool) -> bool {
    if !app.pv.open {
        return false;
    }
    if app.pv.applying.is_some() {
        app.pv.toast.post("写入中，请稍候".into(), false);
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
    app.tabs = Default::default();
    app.pv.release_archive(&app.ui.prefs);
}

fn confirm_changes(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    if app.desk.close_prompt {
        ctx.send_viewport_cmd(mioui::ViewportCommand::Focus);
        let modal = widgets::dialog(
            ctx,
            p,
            "save_changes",
            "还有未保存的归档改动",
            |ui| {
                ui.label(format!("{} 项改动尚未写入。", app.pv.staged.len()));
                widgets::check(
                    ui,
                    p,
                    &mut app.ui.prefs.apply_backup,
                    "写回前保留 .bak 备份",
                );
                widgets::dialog_actions(ui, |ui| {
                    if widgets::button(ui, p, "保存并关闭", None, true, true, 34.).clicked() {
                        app.desk.close_prompt = false;
                        apply_changes(app, ctx);
                        app.desk.after_apply = app.pv.applying.is_some();
                        if !app.desk.after_apply {
                            app.desk.quit = false;
                        }
                    }
                    if widgets::quiet_action(ui, p, "放弃改动", true).clicked() {
                        app.pv.unstage_all();
                        close(app);
                    }
                    if widgets::button(ui, p, "继续编辑", None, false, true, 34.).clicked() {
                        app.desk.close_prompt = false;
                        app.desk.quit = false;
                    }
                });
            },
        );
        if modal.should_close() && app.desk.close_prompt {
            app.desk.close_prompt = false;
            app.desk.quit = false;
        }
    }
}

fn render(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    app.pv.placed = true;
    remember_geom(app, ctx);
    chrome(app, ctx);
    pump(app, ctx);
    render_contents(app, ctx, p);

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

    // 正常完成由后台唤醒。保留低频断线检查，以便异常退出的任务也能恢复。
    if app.pv.loading.is_some()
        || app.pv.open_rx.is_some()
        || app.pv.dir_rx.is_some()
        || app.pv.apply_rx.is_some()
        || app.pv.search_rx.is_some()
    {
        ctx.request_repaint_after(Duration::from_secs(2));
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
            .collect::<Vec<_>>()
            .into();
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

/// 视觉检查专用（仅 shot 版）：把操作窗口画在根窗口上，让 MioUI 的截图能截到。
pub(super) fn render_root(app: &mut App, ctx: &mioui::Context, p: &Pal) {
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
            app.pv.filters.expanded = true;
            start_search(app, ctx);
        }
        for _ in 0..300 {
            pump(app, ctx);
            if app.pv.hits.is_some() && app.pv.sel.is_empty() {
                if let Some(first) = app.pv.visible_items().first() {
                    app.pv.sel = vec![first.name.clone()];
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
        if let Ok(names) = std::env::var("MIO_PV_SELECTION") {
            app.pv.sel = names
                .split(';')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }
    app.pv.placed = true;
    remember_geom(app, ctx);
    pump(app, ctx);
    render_contents(app, ctx, p);
}

fn render_contents(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    selection::shortcuts(app, ctx);

    titlebar(app, ctx, p);
    if !app.pv.failed() {
        toolbar(app, ctx, p);
        filters::bar(app, ctx, p);
        footer(app, ctx, p);
    }
    // Keep staged changes accessible even if a later directory read fails.
    actions(app, ctx, p);
    mioui::CentralPanel::default()
        .frame(mioui::Frame::new().fill(p.sidebar))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            body(app, ui, p);
        });
    menu(app, ctx, p);
    rename_dialog(app, ctx, p);
    confirm_changes(app, ctx, p);
    toast(app, ctx, p);
    super::commands::remember_focus(ctx);
}

fn remember_geom(app: &mut App, ctx: &mioui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else { return };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    if app.pv.geom.is_none_or(|o| o != g) {
        app.pv.geom = Some(g);
    }
}

fn chrome(app: &mut App, ctx: &mioui::Context) {
    if app.pv.hwnd.is_none() {
        app.pv.hwnd = if app.pv_root {
            app.sys.hwnd
        } else {
            winfx::bind_child(
                &app.pv.native_title(),
                app.sys.hwnd,
                &app.scoped_pal("archive"),
            )
        };
    }
    super::edge_resize(ctx);
}

#[cfg(test)]
mod tree_tests {
    use super::*;
    #[test]
    fn repeated_close_releases_preview_data_and_keeps_layout() {
        let prefs = crate::prefs::Prefs::default();
        let mut pv = PvWin::new(&prefs);
        pv.grid = false;
        pv.geom = Some([10., 20., 900., 600.]);
        for _ in 0..100 {
            pv.open = true;
            pv.path = Some("sample.zip".into());
            pv.texts.insert("file".into(), ("x".repeat(65536), false));
            pv.dirs_all.push("folder".into());
            let (tx, rx) = std::sync::mpsc::channel();
            pv.search_rx = Some(rx);
            pv.release_archive(&prefs);
            assert!(tx.send(Vec::new()).is_err());
            assert!(!pv.open && pv.path.is_none() && pv.texts.capacity() == 0);
            assert!(pv.dirs_all.is_empty() && !pv.grid);
            assert_eq!(pv.geom, Some([10., 20., 900., 600.]));
        }
    }

    #[test]
    fn grid_fills_available_width_across_column_changes() {
        assert_eq!(grid_metrics(554.).0, 4);
        assert_eq!(grid_metrics(1058. - SIDE_W - PANEL_W).0, 3);
        assert_eq!(grid_metrics(0.).0, 1);
        for w in 300..1800 {
            let (cols, card, step) = grid_metrics(w as f32);
            assert!(card >= 115.99 && step - card >= 7.99);
            let occupied = (cols - 1) as f32 * step + card + 2. * GRID_PAD;
            assert!((occupied - w as f32).abs() < 0.01);
        }
    }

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
