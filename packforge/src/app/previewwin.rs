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

use super::{App, PendingPick};

mod action_view;
mod actions;
#[cfg(feature = "shot")]
mod fixtures;
mod session;
mod tab_view;
use action_view::{menu, rename_dialog, toast};
#[cfg(feature = "shot")]
pub(super) use fixtures::{shot_enter, shot_load, stage_demo};
use session::{enter_dir, request_dir, retry_read};
pub use session::{open, open_entry};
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
mod transfer;
pub(crate) use tabs::Tabs;
use transfer::drag_out;
mod tree;

use crate::widgets::{icon_button, seg_cell};
pub(super) use actions::stage_adds;
use actions::{apply_changes, staged_mark, Action};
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
use mio_services::archives::{Filters as Criteria, SEARCH_CAP};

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
    staged: mio_services::archives::Staging,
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
    drag: Option<transfer::Pending>,
    transferred: Option<tempfile::TempDir>,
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
            && self.drag.is_none()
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
            staged: Default::default(),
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
            drag: None,
            transferred: None,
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
    pub(super) fn native_title(&self) -> String {
        format!("归档管理 · {}", self.name)
    }

    /// 暂存改动只属于这一次窗口会话：关窗即丢弃
    fn staged(&self) -> &[Change] {
        self.staged.items()
    }

    fn stage(&mut self, c: Change) {
        self.staged.stage(c);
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

mod access;
pub(super) use access::ArchiveScreen;
mod screen;
pub(super) use screen::{render_root, show};
pub(super) use session::protect;
use session::{close, CloseIntent};
#[cfg(test)]
mod tree_tests;
