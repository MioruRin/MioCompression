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

use crate::layout::{Btn, Sk};
use crate::preview::{self, Kind, Peek};
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{winfx, App, PendingPick};

const TITLE_H: f32 = 44.0;
const TOOL_H: f32 = 48.0;
const FOOT_H: f32 = 30.0;
const SIDE_W: f32 = 206.0;
const PANEL_W: f32 = 302.0;
const CRUMB_H: f32 = 30.0;
const ROW_H: f32 = 33.0;
const CELL_W: f32 = 104.0;
const CELL_GAP: f32 = 10.0;

pub struct PvWin {
    pub open: bool,
    pub path: Option<PathBuf>,
    /// 归档文件名（标题栏用）
    pub name: String,
    pub data: preview::Preview,
    /// 当前目录（归档内路径，空串 = 根）
    pub dir: String,
    /// 当前目录的直接子目录（完整路径）
    subdirs: Vec<String>,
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
            path: None,
            name: String::new(),
            data: preview::Preview::Failed(String::new()),
            dir: String::new(),
            subdirs: Vec::new(),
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
            toast: None,
        }
    }

    fn native_title(&self) -> String {
        format!("预览模式 · {}", self.name)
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

/// 打开某个归档的预览。已开着时只换内容，不重置窗口位置。
pub fn open(app: &mut App, path: PathBuf) {
    let was = app.pv.open;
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
    app.pv.open = true;
    request_dir(app, 0);
    if !was {
        app.pv.placed = false;
        app.pv.hwnd = None;
    }
}

/// 取当前目录的一页。`offset == 0` 就是重进目录 / 首次打开。
fn request_dir(app: &mut App, offset: usize) {
    let Some(path) = app.pv.path.clone() else { return };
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
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.menu = None;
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
            builder = builder
                .with_position([x, y])
                .with_inner_size([w.min(cw).max(760.0), h.min(ch).max(480.0)]);
        }
    }

    ctx.show_viewport_immediate(view, builder, |ctx, _| {
        let key = egui::Id::new("mio-pv-ready");
        if !ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
            theme::install_fonts(ctx);
            theme::apply_style(ctx, p);
            ctx.data_mut(|d| d.insert_temp(key, true));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            close(app);
        }
        render(app, ctx, p);
    });
}

fn close(app: &mut App) {
    app.pv.open = false;
    app.pv.placed = false;
    app.pv.hwnd = None;
    app.pv.menu = None;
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
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            body(app, ui, p);
        });
    menu(app, ctx, p);
    toast(app, ctx, p);

    // 读目录 / 读内容期间要自己催帧：后台线程的 repaint 只保证一次
    if app.pv.loading.is_some() || app.pv.open_rx.is_some() || app.pv.dir_rx.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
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
            app.pv.toast = Some((
                "读取目录失败：后台线程已退出".into(),
                Instant::now(),
                true,
            ));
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
            app.pv.texts.insert(name.clone(), (text.clone(), *truncated));
        }
        app.pv.tried.insert(name.clone());
        if app.pv.peek_name.as_deref() == Some(name.as_str()) {
            app.pv.peek = Some(pk);
        }
    }

    // 4) 选中项变了：换预览目标
    let sel_name = app.pv.sel.first().cloned();
    let sel_is_dir = sel_name
        .as_ref()
        .is_some_and(|n| app.pv.subdirs.contains(n))
        || app
            .pv
            .rows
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
                .rows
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
                .rows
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
                    merged.sort_by_key(|d| (d.matches('/').count(), d.to_lowercase()));
                    merged.dedup();
                    // 目录名本身很轻，但极端归档也要有上限
                    merged.truncate(20_000);
                    app.pv.dirs_all = merged;
                }
            }
            app.pv.rows.extend(items);
            app.pv.dir_files = files;
            app.pv.dir_bytes = bytes;
            app.pv.dir_more = more;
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

fn enqueue(app: &mut App, name: &str) {
    if app.pv.queued.contains(name) || app.pv.tried.contains(name) || app.pv.queue.len() > 24 {
        return;
    }
    let kind = app
        .pv
        .rows
        .iter()
        .find(|it| it.name == name)
        .map(|it| preview::kind_of(&it.name, it.is_dir));
    if matches!(kind, Some(Kind::Image) | Some(Kind::Text) | Some(Kind::Video)) {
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
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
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

            // 「预览模式 · 归档名」：中间的点是固定分隔，不是文件名的一部分
            let title = app.pv.native_title();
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
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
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
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TOOL_H));
            let painter = ui.painter().clone();
            let mut sk = Sk::new(ui, p, Pos2::ZERO, 1.0);

            // 左：侧栏开关
            let b1 = Rect::from_center_size(
                Pos2::new(bar.left() + 30.0, bar.center().y),
                Vec2::new(30.0, 28.0),
            );
            if icon_button(&mut sk, b1, Ic::PanelLeft, app.pv.side, "pv-side") {
                app.pv.side = !app.pv.side;
            }

            // 视图切换：列表 / 网格（和主界面的分段控件同一套观感）
            let seg = Rect::from_min_size(
                Pos2::new(bar.left() + 54.0, bar.center().y - 14.0),
                Vec2::new(62.0, 28.0),
            );
            sk.fill(seg, 8.0, p.card_alt);
            let half = Rect::from_min_size(seg.min, Vec2::new(31.0, 28.0));
            let half2 =
                Rect::from_min_size(Pos2::new(seg.left() + 31.0, seg.top()), Vec2::new(31.0, 28.0));
            if seg_cell(&mut sk, half, Ic::List, !app.pv.grid, "pv-vl") {
                app.pv.grid = false;
            }
            if seg_cell(&mut sk, half2, Ic::Grid, app.pv.grid, "pv-vg") {
                app.pv.grid = true;
            }

            // 右：校验当前归档（7z 测试 + SHA-256 / BLAKE3），再右边是预览栏开关
            if let Some(src) = app.pv.path.clone() {
                let vb = Rect::from_center_size(
                    Pos2::new(bar.right() - 92.0, bar.center().y),
                    Vec2::new(64.0, 28.0),
                );
                if sk.button(vb, "校验", None, Btn::Ghost).clicked() {
                    app.start_verify(src);
                }
            }

            // 右：预览栏开关，和左侧栏开关对称贴边（别再留一大段空白）
            let b2 = Rect::from_center_size(
                Pos2::new(bar.right() - 30.0, bar.center().y),
                Vec2::new(30.0, 28.0),
            );
            if icon_button(&mut sk, b2, Ic::PanelRight, app.pv.panel, "pv-panel") {
                app.pv.panel = !app.pv.panel;
            }

            // 中：概览（当前目录；分页只影响「已载入」，不影响统计口径）
            let list_mode = matches!(app.pv.data, preview::Preview::List { .. });
            let info = if !list_mode {
                String::new()
            } else if app.pv.dir_rx.is_some()
                && app.pv.rows.is_empty()
                && app.pv.subdirs.is_empty()
            {
                "正在读取目录…".to_string()
            } else {
                let mut s = format!(
                    "本目录 {} 个文件 · {}",
                    app.pv.dir_files,
                    widgets::human_bytes(app.pv.dir_bytes)
                );
                if app.pv.dir_more {
                    s.push_str(&format!(" · 已载入 {} 项，向下滚动继续", app.pv.rows.len()));
                }
                s
            };
            let f = theme::ui(11.5);
            painter.text(
                Pos2::new(bar.left() + 130.0, bar.center().y),
                Align2::LEFT_CENTER,
                widgets::ellipsize(ui, &info, &f, bar.width() - 390.0),
                f,
                p.text3,
            );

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
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), FOOT_H));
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
                .filter_map(|n| app.pv.rows.iter().find(|it| &it.name == n))
                .map(|it| it.size)
                .sum();
            let left = if app.pv.sel.is_empty() {
                "就绪".to_string()
            } else {
                format!("已选 {} 项 · {}", app.pv.sel.len(), widgets::human_bytes(sel))
            };
            painter.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                left,
                theme::ui(11.0),
                p.text3,
            );

            let right = match &app.pv.data {
                preview::Preview::List { .. } => "双击预览 · 右键解压选中项".to_string(),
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

fn body(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let full = ui.available_rect_before_wrap();
    let side_w = if app.pv.side { SIDE_W } else { 0.0 };
    let panel_w = if app.pv.panel { PANEL_W } else { 0.0 };
    let side = Rect::from_min_max(full.min, Pos2::new(full.left() + side_w, full.bottom()));
    let panel = Rect::from_min_max(Pos2::new(full.right() - panel_w, full.top()), full.max);
    let content = Rect::from_min_max(
        Pos2::new(full.left() + side_w, full.top()),
        Pos2::new(full.right() - panel_w, full.bottom()),
    );

    let mut sk = Sk::new(ui, p, Pos2::ZERO, 1.0);
    sk.fill(full, 0.0, p.bg);

    if app.pv.side {
        draw_side(app, &mut sk, p, side);
    }
    if app.pv.panel {
        draw_panel(app, &mut sk, p, panel);
    }
    draw_content(app, &mut sk, p, content);

    // 分界线最后画，压在两边底色上
    if app.pv.side {
        sk.ui.painter().line_segment(
            [
                Pos2::new(side.right() - 0.5, side.top()),
                Pos2::new(side.right() - 0.5, side.bottom()),
            ],
            Stroke::new(1.0, p.divider),
        );
    }
    if app.pv.panel {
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
    // 目录名由每次扫描顺带收集，侧栏不需要再遍历文件
    let mut dirs = app.pv.dirs_all.clone();
    // 归档根总在第一位
    dirs.insert(0, String::new());

    let rows = {
        let mut s = sk.sub(r);
        s.scroll_rows(r, dirs.len(), 32.0, "pv-dirs")
    };
    for (i, row) in rows {
        let d = &dirs[i];
        let label = if d.is_empty() {
            app.pv.name.clone()
        } else {
            preview::base_of(d).to_string()
        };
        let depth = if d.is_empty() { 0 } else { d.matches('/').count() + 1 };
        let indent = depth as f32 * 14.0;
        let tr = Rect::from_min_size(
            Pos2::new(row.left() + 8.0, row.top() + 2.0),
            Vec2::new(row.width() - 16.0, row.height() - 4.0),
        );
        let resp = sk.ui.interact(tr, egui::Id::new(("pv-dir", i)), Sense::click());
        let on = app.pv.dir == *d;
        let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        if on {
            sk.fill(tr, 7.0, p.accent_dim);
        } else if hv > 0.001 {
            sk.fill(tr, 7.0, theme::alpha(p.text, (16.0 * hv) as u8));
        }
        let cy = tr.center().y;
        let icon_cx = tr.left() + 14.0 + indent;
        let ic = if d.is_empty() { Ic::Archive } else { Ic::Folder };
        sk.icon(icon_cx, cy, 13.0, ic, if on { p.accent } else { p.text3 }, 1.8, p.bg);
        let f = theme::ui(11.5);
        sk.text_clip(
            icon_cx + 13.0,
            cy,
            tr.right() - 8.0 - (icon_cx + 13.0),
            &label,
            f,
            if on { p.text } else { p.text2 },
        );
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            enter_dir(app, d.clone());
        }
    }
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
        .rows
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
        sk.fill(card, 12.0, p.card);
        sk.stroke(card, 12.0, p.border, 1.0);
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
            if wrong {
                "密码不对，再试一次"
            } else {
                "这个 7z 开启了头加密，输入密码后查看目录"
            },
            theme::ui(12.0),
            if wrong { p.warn } else { p.text3 },
        );
        let acts: &[&str] = if app.pw.show_pw { &["隐藏"] } else { &["显示"] };
        if let Some(0) = sk.edit_field(
            cx - 150.0,
            card.top() + 88.0,
            300.0,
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
        let card = Rect::from_center_size(r.center(), Vec2::new(r.width().min(460.0), 230.0));
        sk.fill(card, 12.0, p.card);
        sk.stroke(card, 12.0, p.border, 1.0);
        let mut y = card.top() + 30.0;
        for (k, v) in &lines {
            sk.text(card.left() + 22.0, y, Align2::LEFT_CENTER, k, theme::ui(11.5), p.text3);
            sk.text(
                card.right() - 22.0,
                y,
                Align2::RIGHT_CENTER,
                v,
                theme::ui(11.5),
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
            sk.text(card.left() + 22.0, gy, Align2::LEFT_CENTER, line, theme::ui(12.0), p.text2);
            gy += 20.0;
        }
        return;
    }

    let (dirs, files) = rows_of(app, &app.pv.dir);

    // 面包屑
    let crumb = Rect::from_min_size(r.min, Vec2::new(r.width(), CRUMB_H));
    breadcrumb(app, sk, p, crumb);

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
}

fn breadcrumb(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let mut x = r.left() + 16.0;
    let cy = r.center().y;
    let f = theme::ui(11.5);

    let root = app.pv.name.clone();
    let w = sk.measure(&root, &f);
    let root_r = Rect::from_min_size(Pos2::new(x, r.top() + 6.0), Vec2::new(w + 4.0, 18.0));
    let resp = sk.ui.interact(root_r, egui::Id::new("pv-crumb-root"), Sense::click());
    sk.text(
        x,
        cy,
        Align2::LEFT_CENTER,
        &root,
        f.clone(),
        if app.pv.dir.is_empty() { p.text } else { p.text2 },
    );
    if resp.hovered() && !app.pv.dir.is_empty() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() && !app.pv.dir.is_empty() {
        enter_dir(app, String::new());
        return;
    }
    x += w + 6.0;

    if !app.pv.dir.is_empty() {
        let mut acc = String::new();
        for (i, seg) in app.pv.dir.split('/').enumerate() {
            if i > 0 {
                acc.push('/');
            }
            acc.push_str(seg);
            sk.ui.painter().text(
                Pos2::new(x + 2.0, cy),
                Align2::LEFT_CENTER,
                "›",
                f.clone(),
                p.text3,
            );
            x += 12.0;
            let label = seg.to_string();
            let w = sk.measure(&label, &f);
            let seg_r = Rect::from_min_size(Pos2::new(x, r.top() + 6.0), Vec2::new(w + 2.0, 18.0));
            let resp = sk
                .ui
                .interact(seg_r, egui::Id::new(("pv-crumb", i)), Sense::click());
            let last = acc == app.pv.dir;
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
                enter_dir(app, acc.clone());
                return;
            }
            x += w + 6.0;
        }
    }
}

fn table(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect, dirs: &[String], files: &[Row]) -> bool {
    let n = dirs.len() + files.len();
    let s = sk.sub(r);
    // 自己管滚动：要知道当前偏移，滚到底附近才去取下一页
    let sp = crate::layout::scroll_begin(
        s.ui,
        r,
        n as f32 * ROW_H,
        "pv-table",
        crate::layout::scroll_bar_x(r),
    );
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
        let resp = s.ui.interact(row, egui::Id::new(("pv-row", i)), Sense::click());
        let on = app.pv.sel.contains(&name);
        let hv = widgets::anim_bool(s.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        if on {
            s.fill(row, 0.0, p.accent_dim);
        } else if hv > 0.001 {
            s.fill(row, 0.0, theme::alpha(p.text, (14.0 * hv) as u8));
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
        s.text_clip(
            row.left() + 40.0,
            cy,
            (row.width() - 40.0 - 300.0).max(80.0),
            preview::base_of(&name),
            theme::ui(12.0),
            if on { p.text } else { p.text2 },
        );
        s.text(
            row.right() - 296.0,
            cy,
            Align2::LEFT_CENTER,
            preview::fmt_time(mtime),
            theme::mono(10.5),
            p.text3,
        );
        s.text(
            row.right() - 170.0,
            cy,
            Align2::LEFT_CENTER,
            if is_dir { "文件夹" } else { "" },
            theme::ui(10.5),
            p.text3,
        );
        s.text(
            row.right() - 88.0,
            cy,
            Align2::RIGHT_CENTER,
            if is_dir {
                String::new()
            } else {
                widgets::human_bytes(size)
            },
            theme::mono(10.5),
            p.text3,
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
    let cols = (((r.width() - 28.0 + CELL_GAP) / (CELL_W + CELL_GAP)).floor() as usize).max(1);
    let thumb_h = (CELL_W - 12.0) * 0.75;
    let cell_h = 6.0 + thumb_h + 8.0 + 16.0 + 6.0;
    let n = dirs.len() + files.len();
    let rows_n = n.div_ceil(cols);
    let content = 14.0 + rows_n as f32 * (cell_h + CELL_GAP);

    let s = sk.sub(r);
    let sp = crate::layout::scroll_begin(
        s.ui,
        r,
        content,
        "pv-grid",
        crate::layout::scroll_bar_x(r),
    );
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
                    r.left() + 14.0 + c as f32 * (CELL_W + CELL_GAP),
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
            let resp = s.ui.interact(cell, egui::Id::new(("pv-cell", i)), Sense::click());
            let on = app.pv.sel.contains(&name);
            let hv = widgets::anim_bool(s.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
            if on {
                s.fill(cell, 10.0, p.accent_dim);
                s.stroke(cell, 10.0, p.accent, 1.2);
            } else if hv > 0.001 {
                s.fill(cell, 10.0, theme::alpha(p.text, (14.0 * hv) as u8));
            }

            let thumb = Rect::from_min_size(
                Pos2::new(cell.left() + 6.0, cell.top() + 6.0),
                Vec2::new(CELL_W - 12.0, thumb_h),
            );
            // 不再铺一块灰底：缩略图 / 图标自己就是内容，大面积灰块只会让网格
            // 看起来像一排没画完的占位板。
            if is_dir {
                s.icon(
                    thumb.center().x,
                    thumb.center().y,
                    34.0,
                    Ic::Folder,
                    p.text3,
                    1.6,
                    p.card_alt,
                );
            } else if let Some(t) = pv_tex(app, &name) {
                fit_image(&s, thumb, &t);
            } else {
                let kind = preview::kind_of(&name, false);
                // 图片缩略图还在后台解：先放类型图标，同时排进读取队列
                if kind == Kind::Image {
                    enqueue(app, &name);
                    s.icon(
                        thumb.center().x,
                        thumb.center().y,
                        32.0,
                        kind_icon(kind),
                        theme::alpha(p.text3, 200),
                        1.6,
                        p.card_alt,
                    );
                } else if let Some(t) = sys_tex(app, s.ui.ctx(), &preview::ext_of(&name)) {
                    // 不做内容预览的类型：直接上系统的文件类型图标（原始 32 px，最多 1.5 倍）
                    fit_image_cap(&s, thumb, &t, 1.5);
                } else {
                    s.icon(
                        thumb.center().x,
                        thumb.center().y,
                        32.0,
                        kind_icon(kind),
                        theme::alpha(p.text3, 200),
                        1.6,
                        p.card_alt,
                    );
                }
            }
            s.text_clip(
                cell.left() + 7.0,
                cell.bottom() - 12.0,
                CELL_W - 14.0,
                preview::base_of(&name),
                theme::ui(10.5),
                if on { p.text } else { p.text2 },
            );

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

fn handle_row(app: &mut App, name: &str, is_dir: bool, resp: &egui::Response, i: usize, dirs: &[String]) {
    let ctx = resp.ctx.clone();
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
}

fn order_index(app: &App, name: &str) -> Option<usize> {
    let (dirs_v, files) = rows_of(app, &app.pv.dir);
    if let Some(i) = dirs_v.iter().position(|d| d == name) {
        return Some(i);
    }
    files.iter().position(|f| f.name == name).map(|i| i + dirs_v.len())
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
        sk.icon(r.center().x, cy, 40.0, Ic::Image, theme::alpha(p.text3, 120), 1.6, p.bg);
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
        .rows
        .iter()
        .find(|it| it.name == name)
        .map(|it| (it.is_dir, it.size, it.mtime))
        .or_else(|| {
            app.pv
                .subdirs
                .contains(&name)
                .then_some((true, 0u64, None))
        });
    let Some((is_dir, size, mtime)) = found else {
        return;
    };

    let pad = 14.0;
    let stage = Rect::from_min_size(
        Pos2::new(r.left() + pad, r.top() + pad),
        Vec2::new(r.width() - pad * 2.0, (r.height() * 0.42).clamp(170.0, 300.0)),
    );
    // 不再铺一块灰底：图片自己就是内容，图标也只有字形，
    // 大面积 card_alt 只会让右侧看起来像一块没画完的占位板。
    if is_dir {
        sk.icon(stage.center().x, stage.center().y, 40.0, Ic::Folder, p.text3, 1.6, p.bg);
    } else if let Some(t) = pv_tex(app, &name) {
        fit_image(sk, stage, &t);
    } else if let Some(Peek::Text { text, truncated }) = app.pv.peek.as_ref() {
        // 文本单独给一张卡片底：它需要边界，图片不需要
        sk.fill(stage, 10.0, p.card);
        sk.stroke(stage, 10.0, p.border, 1.0);
        draw_text_peek(sk, p, stage, text, *truncated);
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
        if app.pv.peek.is_none() {
            sk.text(
                stage.center().x,
                stage.bottom() - 14.0,
                Align2::CENTER_CENTER,
                "正在读取…",
                theme::ui(10.5),
                p.text3,
            );
        }
    }

    // 名称 / 元信息
    let mut y = stage.bottom() + 22.0;
    let f = theme::semibold(12.5);
    for line in wrap_lines(sk.ui, preview::base_of(&name), &f, r.width() - pad * 2.0)
        .into_iter()
        .take(2)
    {
        sk.text(r.left() + pad, y, Align2::LEFT_CENTER, line, f.clone(), p.text);
        y += 20.0;
    }
    y += 6.0;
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
        sk.text(r.left() + pad, y, Align2::LEFT_CENTER, k, meta_font.clone(), p.text3);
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
    let pf = theme::mono(10.0);
    for line in wrap_lines(sk.ui, &name, &pf, r.width() - pad * 2.0)
        .into_iter()
        .take(2)
    {
        sk.text(r.left() + pad, y, Align2::LEFT_CENTER, line, pf.clone(), p.text3);
        y += 16.0;
    }

    // 底部动作：文件夹没有可解出的内容
    if !is_dir {
        let bw = (r.width() - pad * 2.0 - 8.0) / 2.0;
        let bh = 34.0;
        let by = r.bottom() - pad - bh;
        let here = Rect::from_min_size(Pos2::new(r.left() + pad, by), Vec2::new(bw, bh));
        let to = Rect::from_min_size(Pos2::new(r.left() + pad + bw + 8.0, by), Vec2::new(bw, bh));
        if sk.mbtn(here, "解压到此处", Some(Ic::Extract), true).clicked() {
            app.pv_extract_here();
        }
        if sk.mbtn(to, "解压到…", Some(Ic::Folder), false).clicked() {
            app.ui.pickq = Some(PendingPick::PreviewExtract);
        }
    }
}

fn draw_text_peek(sk: &Sk, p: &Pal, stage: Rect, text: &str, truncated: bool) {
    let pad = 12.0;
    let inner = stage.shrink2(Vec2::new(pad, pad));
    let font = theme::mono(10.5);
    let shown: String = text.chars().take(4000).collect();
    let galley = sk
        .ui
        .fonts(|f| f.layout(shown, font, p.text2, inner.width()));
    let clip = Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.bottom() - 16.0));
    sk.ui.painter().with_clip_rect(clip).galley(inner.min, galley, p.text2);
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
    let header = if app.pv.sel.len() == 1 {
        preview::base_of(&app.pv.sel[0]).to_string()
    } else {
        format!("已选择 {} 项", app.pv.sel.len())
    };
    let items = [
        ("解压到此处", Some(Ic::Extract), ""),
        ("解压到…", Some(Ic::Folder), ""),
        ("用默认程序打开", Some(Ic::Play), ""),
    ];
    let (open, chosen) = widgets::popup_menu(ctx, p, pos, &header, &items);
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
        _ => {}
    }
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
    let w = ctx
        .fonts(|f| f.layout_no_wrap(msg.clone(), font.clone(), Color32::WHITE).size().x)
        + 28.0;
    let r = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.bottom() - 52.0),
        Vec2::new(w, 30.0),
    );
    let ui = crate::layout::overlay_ui(ctx, "pv-toast", r.expand(8.0));
    let painter = ui.painter();
    painter.rect_filled(
        r,
        CornerRadius::same(8),
        if bad { theme::mix(p.card, p.warn, 0.18) } else { p.card },
    );
    painter.rect_stroke(
        r,
        CornerRadius::same(8),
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
    let resp = sk.ui.interact(r, egui::Id::new((id, "btn")), Sense::click());
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    if on {
        sk.fill(r, 7.0, sk.pal.accent_dim);
    } else if hv > 0.001 {
        sk.fill(r, 7.0, theme::alpha(sk.pal.text, (15.0 * hv) as u8));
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
    let resp = sk.ui.interact(rr, egui::Id::new((id, "seg")), Sense::click());
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    if on {
        sk.fill(rr, 6.0, sk.pal.accent_dim);
    } else if hv > 0.001 {
        sk.fill(rr, 6.0, theme::alpha(sk.pal.text, (12.0 * hv) as u8));
    }
    sk.icon(
        rr.center().x,
        rr.center().y,
        13.0,
        ic,
        if on { sk.pal.text } else { sk.pal.text3 },
        1.7,
        if on { sk.pal.accent_dim } else { sk.pal.card_alt },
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
        let Some(path) = self.pv.path.clone() else { return };
        let dest = path
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| path.clone());
        self.pv_extract(dest);
    }

    /// 用当前选中项起一次解压任务；目标目录由调用方给。
    pub(super) fn pv_extract(&mut self, dest: PathBuf) {
        let Some(path) = self.pv.path.clone() else { return };
        let names = self.pv.ordered_sel();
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
        let Some(path) = self.pv.path.clone() else { return };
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
