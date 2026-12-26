//! 独立任务窗口。
//!
//! 压缩 / 解压一开始就弹出自己的系统窗口，而不是在主界面里盖一层遮罩：
//! 任务常常跑几分钟，用户要能把它挪到一边继续干别的，主窗口也可以同时操作。
//!
//! 窗口里只回答四个问题：
//! 1. 现在在干什么（阶段 + 总进度 + 速度 + 剩余时间）；
//! 2. 正在处理哪个文件（第二条进度条，按本文件字节算）；
//! 3. 每个文件结果如何（排队 / 进行中 / 完成 / 跳过 / 失败，失败带原因）；
//! 4. 出问题怎么办（红色横幅写清原因，可只看失败行）。
//!
//! 任务结束后保留结果，用户可查看详情或点击「完成」。
//!
//! 两种开法：
//! - **程序内**（主界面点压缩 / 解压）：任务一开始就弹这扇窗，直接开跑；
//! - **快捷模式**（右键菜单、双击关联文件、拖到 exe 上）：不出主界面，根窗口本身就是
//!   这扇窗，先停在「准备页」（选位置、输密码、压缩再选格式与算法），点「开始」才跑。
//!   见 [`render`] 与 [`setup`]。

use mioui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::{Row, RowState};
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{sysdlg, winfx, App, Page};

/// 窗口标题。`winfx::find_window` 靠它认领自己的 HWND，不能和主窗口重名。
pub const TITLE: &str = "MioCompression 任务";

const FOOT_H: f32 = widgets::controls::FOOTER;
/// 窗口最小尺寸。高度按「标题 44 + 头部约 150 + 文件表头 30 + 至少 6 行 + 底栏 58」估，
/// 再矮文件列表就只剩一两行，出错时还会被横幅挤没。
/// 宽度要给同名冲突弹窗（470 宽）和底栏那排按钮留出余量：再窄，弹窗会顶到窗口边。
pub const MIN_W: f32 = 520.0;
pub const MIN_H: f32 = 460.0;
/// 快捷窗口的常用初始高度。展开高级设置后可滚动。
pub const QUICK_H: f32 = 594.;
pub const QUICK_H_LOW: f32 = 570.;
pub const QUICK_H_MID: f32 = 532.;

/// 任务窗口当根窗口时的参数：标题、无边框、上次的位置。初始尺寸 560 × [`quick_h`]。
/// `main` 在建 `App` 之前就要它，所以单独成函数。
pub(crate) fn root_viewport() -> mioui::ViewportBuilder {
    let h0 = quick_h();
    let mut b = mioui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([560.0, h0])
        .with_min_inner_size([MIN_W, MIN_H])
        .with_resizable(true)
        .with_icon(app_icon())
        .with_decorations(false);
    if let Some([x, y, w, _]) = crate::prefs::Prefs::load().task_geom {
        // 位置和宽度沿用上次的；高度按这次任务的准备页定，免得矮的那一页底下空出一大块
        b = b
            .with_position([x as f32, y as f32])
            .with_inner_size([(w as f32).max(MIN_W), h0]);
    }
    b
}

/// Quick forms reserve room for stacked labels. Progress-only windows
/// retain their original footprint. All forms remain scrollable.
fn quick_h() -> f32 {
    match super::hooks::quick().or_else(|| super::startup_args().0) {
        Some(Page::Extract) => QUICK_H_LOW,
        Some(Page::Compress) => QUICK_H,
        _ => QUICK_H_MID,
    }
}

/// Only successful, immutable results may reuse the compositor surface.
/// Weak identity distinguishes successive jobs even when row counts agree.
pub(super) struct FinishedView {
    progress: std::sync::Weak<crate::engine::Progress>,
    version: u64,
    palette: Pal,
    animations: bool,
    details: bool,
}

impl FinishedView {
    fn current(app: &App, p: &Pal) -> Option<Self> {
        let progress = app.task.prog.as_ref()?;
        if !app.taskwin.placed
            || app.taskwin.hwnd.is_none()
            || app.running()
            || app.taskwin.setup
            || !app.task.last_ok
            || app.task.last.is_none()
            || app.taskwin.err.is_some()
            || app.task.conflict.is_some()
            || app.desk.failed.is_some()
            || app.ui.pickq.is_some()
        {
            return None;
        }
        Some(Self {
            progress: std::sync::Arc::downgrade(progress),
            version: progress.row_ver(),
            palette: *p,
            animations: app.ui.prefs.animations,
            details: app.desk.details,
        })
    }
    fn matches(&self, next: &Self) -> bool {
        self.progress.ptr_eq(&next.progress)
            && self.version == next.version
            && self.palette == next.palette
            && self.animations == next.animations
            && self.details == next.details
    }
}

pub fn show(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    if !app.taskwin.open || app.quick {
        return;
    }
    let view = mioui::ViewportId::from_hash_of("mio-task");
    let settled = FinishedView::current(app, p);
    if app
        .taskwin
        .settled
        .as_ref()
        .zip(settled.as_ref())
        .is_some_and(|(old, new)| old.matches(new))
        && ctx.retain_viewport(view)
    {
        return;
    }
    app.taskwin.settled = settled;
    let mut builder = mioui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("MioCompression.Task")
        .with_inner_size([560., QUICK_H_MID])
        .with_min_inner_size([MIN_W, MIN_H])
        .with_resizable(true)
        .with_icon(app_icon())
        // 和主窗口一样自己画标题栏：两套窗口的观感必须一致
        .with_decorations(false);
    // 只在建窗那一帧套用上次的位置和大小。窗口已经在了就不再下发尺寸：
    // 系统回报的尺寸总比用户刚拖出来的慢一拍，每帧都下发会把它顶回去。
    if !app.taskwin.placed {
        if let Some([x, y, w, h]) = app.taskwin.geom {
            builder = builder
                // 存过的尺寸可能来自更老的版本（当时最小高度更小），夹到现在的下限
                .with_position([x, y])
                .with_inner_size([w.max(MIN_W), h.max(MIN_H)]);
        }
    }

    ctx.show_viewport_immediate(view, builder, |ctx, _class| {
        if ctx.input(|i| i.viewport().close_requested()) {
            close_window(app);
        }
        theme::apply_style(ctx, p);
        render(app, ctx, p);
    });
}

/// 任务窗口的一帧：标题栏、内容、底栏，再叠上等用户拍板的弹窗。
///
/// 程序内模式在子 viewport 里调（[`show`]），快捷模式直接画在根窗口上（`update`）。
/// 快捷模式没有主窗口，关闭确认框和所有轻提示也都落在这扇窗上。
pub fn render(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    app.taskwin.placed = true;
    remember_geom(app, ctx);
    chrome(app, ctx);
    frame(app, ctx, p);
    // 任务卡住等拍板的两个弹窗：归属这个窗口，不画到主窗口去
    super::view::task_modals(app, ctx, p);
}

/// 记下窗口现在的位置与大小（逻辑像素）：关闭后下次还在这里弹出。
/// 位置取外框（含系统看不见的边），大小取内框（和 `with_inner_size` 同一口径）。
fn remember_geom(app: &mut App, ctx: &mioui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else {
        return;
    };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    // 只有真的变了才写：偏好落盘靠「快照变了」触发，别每帧都标脏
    if app.taskwin.geom.is_none_or(|o| o != g) {
        app.taskwin.geom = Some(g);
    }
}

/// 关窗时清掉的东西：窗口一关 HWND 就作废（下次重开是新的，得重新找），
/// 位置/大小留到下次建窗那一帧再下发。
fn close_window(app: &mut App) {
    app.pw.pw_ask = None;
    app.taskwin.open = false;
    // 重开任务时还会用到业务快照，排版和绘制记录只属于本次窗口。
    if let Some(snapshot) = &app.taskwin.rows {
        snapshot.labels.clear();
    }
    app.taskwin.placed = false;
    app.taskwin.settled = None;
    app.taskwin.hwnd = None;
}

/// 无边框窗口的补正：圆角、深色标题栏、去掉系统按钮。
/// HWND 只能靠标题找，找到一次就记住。
fn chrome(app: &mut App, ctx: &mioui::Context) {
    if app.taskwin.hwnd.is_none() {
        app.taskwin.hwnd = if app.quick || app.task_root {
            app.sys.hwnd
        } else {
            winfx::bind_child(TITLE, app.sys.hwnd, &app.scoped_pal("tasks"))
        };
    }
    super::edge_resize(ctx);
}

#[test]
fn window_icon_pixels_are_shared() {
    let icon = app_icon();
    assert!(std::sync::Arc::ptr_eq(&icon, &app_icon()));
    assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
}

pub(crate) fn app_icon() -> std::sync::Arc<mioui::IconData> {
    use std::sync::{Arc, OnceLock};
    static ICON: OnceLock<Arc<mioui::IconData>> = OnceLock::new();
    ICON.get_or_init(|| {
        Arc::new(mioui::IconData {
            rgba: crate::icons::logo_rgba(64),
            width: 64,
            height: 64,
        })
    })
    .clone()
}

fn frame(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    titlebar(app, ctx, p);
    if app.pw.pw_ask.is_none() {
        footer(app, ctx, p);
    }
    if app.pw.pw_ask.is_some() {
        mioui::CentralPanel::default()
            .frame(mioui::Frame::NONE.fill(p.sidebar))
            .show(ctx, |_| {});
        return;
    }
    widgets::controls::task_panel(ctx, p, |ui| {
        // 这一页的行距全由各处的 add_space 决定：主题的 item_spacing 是给
        // 主界面的按钮、开关准备的，叠在定高的文字行上会让行距忽大忽小
        let mut stage = widgets::stage(
            ui,
            "task-body",
            (app.taskwin.setup, app.running(), app.taskwin.err.is_some()),
            if app.taskwin.setup {
                widgets::Route::Back
            } else {
                widgets::Route::Forward
            },
        );
        let ui = &mut stage;
        ui.spacing_mut().item_spacing.y = 0.0;
        if app.taskwin.setup {
            // 快捷模式的准备页：还没开始，先选位置 / 密码 / 格式
            super::view::desk::quick(app, ui, p);
            return;
        }
        widgets::form_gutters(ui);
        head(app, ui, p);
        ui.add_space(12.0);
        // 准备页的右键菜单不该跟到进度页上
        app.ui.q_pv = None;
        if let Some((msg, hard)) = app.taskwin.err.clone() {
            alert(ui, p, &msg, hard);
            if hard {
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if widgets::inline_link(ui, p, "复制错误详情").clicked() {
                        let mut detail = msg.clone();
                        if let Some(batch) = &app.desk.failed {
                            for (index, cause) in &batch.items {
                                detail.push_str(&format!(
                                    "\n{}：{cause}",
                                    batch.record.opts.inputs[*index].display()
                                ));
                            }
                        } else if let Some(path) = &app.task.src {
                            detail.push_str(&format!("\n来源：{}", path.display()));
                        }
                        ctx.copy_text(detail);
                        app.toast_job("已复制错误详情", false);
                    }
                    let hint = if app.desk.failed.is_some() {
                        "在下方处理失败项，已完成的归档不会重复解压。"
                    } else if msg.contains("占用") || msg.contains("正在使用") {
                        "请关闭占用该文件的程序后重试。"
                    } else if msg.contains("空间不足") {
                        "请清理磁盘空间或更换输出位置后重试。"
                    } else if app.task.run_is_extract {
                        "请检查密码、分卷是否齐全，或尝试校验归档。"
                    } else if app.task.run_is_verify {
                        "请检查密码和分卷，必要时重新获取归档。"
                    } else {
                        "请检查源文件是否被占用、输出目录是否可写。"
                    };
                    widgets::description(ui, p, hint);
                });
            }
            ui.add_space(14.0);
        }
        if !app.running() && app.desk.failed.is_some() {
            failed_archives(app, ui, p);
            return;
        }
        if !app.running() && app.taskwin.err.is_none() {
            hash_rows(app, ui, p);
        }
        // 校验没有逐文件产物，列表留空反而像出错了
        if !app.task.run_is_verify {
            if app.quick
                && !app.running()
                && app.taskwin.err.is_some()
                && widgets::button(ui, p, "修改设置并重试", None, true, true, 32.).clicked()
            {
                app.taskwin.setup = true;
                app.taskwin.err = None;
            }
            ui.add_space(6.);
            list(app, ui, p);
        }
    });
}

fn failed_archives(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    let Some(batch) = &app.desk.failed else {
        return;
    };
    let mut retry = None;
    let mut password = None;
    ui.horizontal(|ui| {
        ui.label(
            mioui::RichText::new(format!("待处理归档  ·  {} 项", batch.items.len()))
                .font(theme::semibold(16.))
                .color(p.text),
        );
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if batch.items.len() > 1
                && widgets::button(ui, p, "重试全部失败项", None, false, true, 30.).clicked()
            {
                retry = batch.retry(None);
            }
        });
    });
    ui.add_space(10.);
    widgets::file_head(ui, p, 92.);
    mioui::ScrollArea::vertical().show(ui, |ui| {
        for (index, reason) in &batch.items {
            use crate::engine::Fail;
            let path = &batch.record.opts.inputs[*index];
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let size = app
                .files
                .sizes
                .get(path)
                .copied()
                .map(widgets::human_bytes)
                .unwrap_or_else(|| "—".into());
            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), widgets::FILE_ROW_H),
                Sense::hover(),
            );
            widgets::file_cells(
                ui,
                p,
                rect,
                92.,
                widgets::FileEntry {
                    icon: Ic::Zip,
                    name: &name,
                    kind: &widgets::file_kind(&name, false),
                    size: &size,
                },
            );
            resp.on_hover_text(path.display().to_string());
            let mut actions = ui.new_child(
                mioui::UiBuilder::new()
                    .max_rect(rect.with_min_x(rect.right() - 92.))
                    .layout(mioui::Layout::right_to_left(mioui::Align::Center)),
            );
            let needs_pw = matches!(reason, Fail::NeedPassword | Fail::WrongPassword);
            let label = if needs_pw { "输入密码" } else { "重试" };
            if widgets::inline_link(&mut actions, p, label).clicked() {
                if needs_pw {
                    password = Some(matches!(reason, Fail::WrongPassword));
                }
                retry = batch.retry(Some(*index));
            }
            ui.horizontal_wrapped(|ui| {
                ui.add_space(32.);
                ui.label(
                    mioui::RichText::new(reason.to_string())
                        .size(12.5)
                        .color(p.err),
                );
            });
            ui.separator();
        }
    });
    if let Some(record) = retry {
        if let Some(wrong) = password {
            app.prompt_for_archive(record, wrong);
        } else {
            app.launch_job(ui.ctx(), record);
        }
    }
}

/// 底栏左侧的文字与颜色（准备页）：不能开始的原因直接写在这里，
/// 底栏显示实际输出路径或阻止开始的原因。
fn setup_foot(app: &App) -> (String, Color32) {
    let p = if app.quick {
        app.pal()
    } else {
        app.scoped_pal("tasks")
    };
    if let Some(why) = app.start_blocker() {
        return (why.to_string(), p.warn);
    }
    (
        super::view::extract::destination(app).replace('/', "\\"),
        p.text3,
    )
}

// ---------------------------------------------------------------------------
// 标题栏
// ---------------------------------------------------------------------------

fn titlebar(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    let running = app.running();
    // 还没开始时按当前页面判断：设置阶段 run_is_extract 还没被置上，只看它会
    // 把解压的任务窗口写成「压缩任务」
    let action = if app.task.run_is_verify {
        "校验"
    } else if app.pw.pw_ask.is_some()
        || app.task.run_is_extract
        || (app.taskwin.setup && app.ui.page == Page::Extract)
    {
        "解压"
    } else {
        "压缩"
    };
    // 标题带百分比：任务栏缩略图 / Alt+Tab 上扫一眼就知道到哪了
    let pct = app
        .task
        .prog
        .as_ref()
        .map(|pr| (pr.ratio().clamp(0.0, 1.0) * 100.0).round() as u32)
        .unwrap_or(0);
    let sub = if app.pw.pw_ask.is_some() {
        "等待密码".to_string()
    } else if running {
        format!("进行中 {pct}%")
    } else if app.taskwin.setup {
        "等待开始".to_string()
    } else {
        "已结束".to_string()
    };
    set_native_title(app, ctx, &format!("{action}任务 · {sub}"));

    let title = format!("MioCompression   /   {action}任务");
    let logo = app.sys.logo.id();
    if widgets::controls::task_header(ctx, logo, &title, theme::semibold(12.5), p, |ui, r| {
        super::window_button(ui, p, r, Ic::Close, true, "task-close")
    }) {
        close_window(app);
        ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
    }
}

/// 系统标题栏 / 任务栏上的标题跟着进度走。文字没变就不下发，别每帧都动窗口。
///
/// 认领到 HWND 之前不能动标题：`winfx::find_window` 靠 [`TITLE`] 找这扇窗。
fn set_native_title(app: &App, ctx: &mioui::Context, text: &str) {
    let Some(hwnd) = app.taskwin.hwnd else {
        return;
    };
    let key = mioui::Id::new("task-native-title");
    if ctx.data(|d| d.get_temp::<String>(key)).as_deref() == Some(text) {
        return;
    }
    // 直接 SetWindowTextW：走 ViewportCommand::Title 会让 winit 重走一遍窗口属性，
    // 无边框样式有机会被写回来（系统标题栏「返祖」）。
    winfx::set_text(hwnd, text);
    ctx.data_mut(|d| d.insert_temp(key, text.to_string()));
}

// ---------------------------------------------------------------------------
// 头部：总进度
// ---------------------------------------------------------------------------
//
// 这一页不用 `ui.label` 排版：文字行的高度取自字体度量，行距又叠着主题的
// 全局 `item_spacing`（主界面的按钮、开关还要用它），叠在一起行距忽大忽小。
// 进度页的每一行都由这里定高，和准备页、主界面一样是「算出来的版式」。

/// 定高的一整行：行高由这里定
fn row_rect(ui: &mut mioui::Ui, h: f32) -> Rect {
    let w = ui.available_width();
    ui.allocate_exact_size(Vec2::new(w, h), Sense::hover()).0
}

/// 在 `r` 这一行里放一段文字：水平按 `align`，垂直居中，超宽省略
fn put(ui: &mioui::Ui, r: Rect, align: Align2, text: &str, font: mioui::FontId, color: Color32) {
    let shown = widgets::ellipsize(ui, text, &font, r.width());
    ui.painter().text(
        Pos2::new(
            if align == Align2::RIGHT_CENTER {
                r.right()
            } else {
                r.left()
            },
            r.center().y,
        ),
        align,
        shown,
        font,
        color,
    );
}

/// 同一行左右各一段：右段优先占宽，左段只用剩下的空间。
///
/// `put` 左右两段都按整行宽度截断，窗口缩窄后两边会从中间压到一起；
/// 任务窗口最小 460 宽，哈希那种长串一定会撞上左边的标签。
fn put_pair(
    ui: &mioui::Ui,
    r: Rect,
    left: (&str, mioui::FontId, Color32),
    right: (&str, mioui::FontId, Color32),
) {
    let rw = ui.fonts(|f| f.text_width(right.0, &right.1));
    let room = (r.width() - rw - 12.0).max(48.0);
    let shown = widgets::ellipsize(ui, left.0, &left.1, room);
    let painter = ui.painter();
    painter.text(
        Pos2::new(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        shown,
        left.1,
        left.2,
    );
    painter.text(
        Pos2::new(r.right(), r.center().y),
        Align2::RIGHT_CENTER,
        right.0,
        right.1,
        right.2,
    );
}

fn space_change(before: u64, after: u64) -> (&'static str, String) {
    let label = match after.cmp(&before) {
        std::cmp::Ordering::Less => "节省空间",
        std::cmp::Ordering::Equal => "大小不变",
        std::cmp::Ordering::Greater => "增加空间",
    };
    (label, widgets::human_bytes(before.abs_diff(after)))
}
fn completion_stats(s: &crate::engine::Summary) -> String {
    let elapsed = format!("耗时 {:.2} 秒", s.seconds);
    if s.in_bytes == 0 {
        return format!("{} 个文件   ·   {elapsed}", s.files);
    }
    let ratio = 100. * s.out_bytes as f64 / s.in_bytes as f64;
    format!(
        "{} 个文件   ·   压缩率 {ratio:.1}%   ·   {elapsed}",
        s.files
    )
}

#[test]
fn completion_stats_handle_empty_and_larger_archives() {
    let mut s = crate::engine::Summary {
        seconds: 1.25,
        ..Default::default()
    };
    assert!(!completion_stats(&s).contains("压缩率"));
    s.in_bytes = 10;
    s.out_bytes = 12;
    let text = completion_stats(&s);
    assert!(text.contains("个文件") && text.contains("120.0%"));
    s.out_bytes = 3;
    let text = completion_stats(&s);
    assert!(text.contains("个文件") && text.contains("30.0%"));
    assert_eq!(space_change(10, 12).0, "增加空间");
    assert_eq!(space_change(10, 3).0, "节省空间");
    assert_eq!(space_change(10, 10).0, "大小不变");
}

fn head(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    let Some(pr) = app.task.prog.clone() else {
        // 还没跑过任务：给一行说明，别留白板
        let r = row_rect(ui, 24.0);
        put(
            ui,
            r,
            Align2::LEFT_CENTER,
            "暂无任务",
            theme::semibold(15.0),
            p.text2,
        );
        return;
    };
    let running = app.running();
    let (failed, cancelled) = match &app.taskwin.err {
        Some((_, true)) => (true, false),
        Some((_, false)) => (false, true),
        None => (false, false),
    };
    if !running {
        if let Some(batch) = &app.desk.failed {
            ui.label(
                mioui::RichText::new(format!("批量解压 · {} 个归档待处理", batch.items.len()))
                    .font(theme::semibold(18.))
                    .color(p.warn),
            );
            return;
        }
        let (ic, color, label) = if failed {
            (Ic::Warn, p.err, "任务失败")
        } else if cancelled {
            (Ic::Stop, p.warn, "已取消")
        } else {
            (
                Ic::Check,
                p.ok,
                if app.task.run_is_verify {
                    "校验通过"
                } else if app.task.run_is_extract {
                    "解压完成"
                } else {
                    "压缩完成"
                },
            )
        };
        let compact = (!app.task.run_is_verify && app.desk.details)
            || ui.available_height() < 340.
            || failed
            || cancelled;
        if !compact {
            ui.add_space(((ui.available_height() - 260.) * 0.32).max(0.));
        }
        let file = if app.task.run_is_extract || app.task.run_is_verify || failed || cancelled {
            app.task.src.as_ref()
        } else {
            app.desk.output.as_ref()
        };
        let name = file
            .and_then(|path| path.file_name())
            .map(|v| v.to_string_lossy());
        let heading = widgets::controls::TaskHeading {
            icon: ic,
            color,
            title: label,
            detail: name.as_deref(),
            ratio: None,
            font: theme::semibold(if compact { 17. } else { 20. }),
        };
        let top = ui.cursor().min;
        let height = if compact { 50. } else { 60. };
        widgets::controls::task_heading(ui, p, height, heading);
        if let Some(path) = file {
            let hit = Rect::from_min_size(
                top + mioui::vec2(50., height * 0.5),
                mioui::vec2(ui.available_width() - 50., height * 0.5),
            );
            ui.interact(hit, ui.id().with("finished-path"), Sense::hover())
                .on_hover_text(path.display().to_string());
        }
        if !failed && !cancelled {
            if let Some(s) = app.task.last.as_ref() {
                let compress = !app.task.run_is_verify && !app.task.run_is_extract;
                let bytes = widgets::human_bytes;
                let values = if compress {
                    [
                        ("压缩前", bytes(s.in_bytes)),
                        ("压缩后", bytes(s.out_bytes)),
                        space_change(s.in_bytes, s.out_bytes),
                    ]
                } else {
                    [
                        ("文件数", s.files.to_string()),
                        (
                            if app.task.run_is_verify {
                                "校验大小"
                            } else {
                                "解压大小"
                            },
                            bytes(if app.task.run_is_verify {
                                s.in_bytes
                            } else {
                                s.out_bytes
                            }),
                        ),
                        ("耗时", format!("{:.2} 秒", s.seconds)),
                    ]
                };
                ui.add_space(if compact { 6. } else { 16. });
                widgets::readings(
                    ui,
                    p,
                    values,
                    if compact { 62. } else { 72. },
                    (compress && s.out_bytes < s.in_bytes).then_some(2),
                );
                if compress {
                    ui.add_space(10.);
                    let r = row_rect(ui, 20.);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        completion_stats(s),
                        theme::ui(12.),
                        p.text2,
                    );
                }
            }
        }
        return;
    }
    let ratio = pr.ratio();

    let ic = if app.task.run_is_verify {
        Ic::Check
    } else if app.task.run_is_extract {
        Ic::Folder
    } else {
        Ic::Archive
    };
    widgets::controls::task_heading(
        ui,
        p,
        44.,
        widgets::controls::TaskHeading {
            icon: ic,
            color: p.accent,
            title: if pr.paused() {
                "已暂停"
            } else if app.task.run_is_verify {
                "正在校验"
            } else if app.task.run_is_extract {
                "正在解压"
            } else {
                "正在压缩"
            },
            detail: Some(&pr.phase()),
            ratio: Some(ratio),
            font: theme::semibold(16.),
        },
    );
    ui.add_space(8.);
    widgets::progress_bar_ex(ui, p, ratio, 6., !pr.paused());
    ui.add_space(10.);
    let (fd, ft) = pr.files();
    let mut left = if app.task.run_is_verify {
        "正在校验归档".to_owned()
    } else {
        format!(
            "{} / {}",
            widgets::human_bytes(pr.done()),
            if pr.total() > 0 {
                widgets::human_bytes(pr.total())
            } else {
                "—".into()
            }
        )
    };
    if !app.task.run_is_verify && ft > 0 {
        left.push_str(&format!("  ·  {fd}/{ft} 文件"));
    }
    let mut right = if pr.speed() > 0. {
        format!("{}/s", widgets::human_bytes(pr.speed() as u64))
    } else {
        String::new()
    };
    if let Some(eta) = pr.eta().filter(|_| !right.is_empty()) {
        right.push_str(&format!("  ·  剩余 {}", widgets::human_time(eta)));
    }
    let r = row_rect(ui, 18.);
    put_pair(
        ui,
        r,
        (&left, theme::ui(12.), p.text2),
        (&right, theme::ui(12.), p.text2),
    );
    let Some((name, start, size)) = pr.current() else {
        return;
    };
    let got = pr.done().saturating_sub(start).min(size);
    let fr = if size > 0 {
        got as f32 / size as f32
    } else {
        0.
    };
    ui.add_space(12.);
    let r = row_rect(ui, 54.);
    let detail = if size > 0 {
        format!(
            "{} / {}   ·   {:.0}%",
            widgets::human_bytes(got),
            widgets::human_bytes(size),
            fr * 100.
        )
    } else {
        "正在处理".to_string()
    };
    let label = crate::preview::base_of(&name);
    if widgets::source_label(ui, p, r, widgets::file_icon(label, false), label, &detail)
        || label != name
    {
        ui.interact(r, ui.id().with("current-file"), Sense::hover())
            .on_hover_text(&name);
    }
    if size > 0 {
        let mut secondary = *p;
        secondary.accent = theme::mix(p.accent, p.panel(), 0.38);
        widgets::progress_bar_ex(ui, &secondary, fr, 3., fr < 0.999 && !pr.paused());
    }
}

fn hash_rows(app: &App, ui: &mut mioui::Ui, p: &Pal) {
    let Some(list) = app.task.last.as_ref().and_then(|s| s.hashes.as_ref()) else {
        return;
    };
    for (label, value) in list {
        widgets::digest_row(ui, p, label, value);
    }
}

fn alert(ui: &mut mioui::Ui, p: &Pal, msg: &str, hard: bool) {
    let color = if hard { p.text } else { p.text2 };
    mioui::Frame::NONE
        .fill(p.panel())
        .corner_radius(theme::RADIUS)
        .inner_margin(mioui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            mioui::ScrollArea::vertical()
                .id_salt("task-alert")
                .auto_shrink([false, true])
                .max_height(72.)
                .show(ui, |ui| {
                    ui.add(
                        mioui::Label::new(
                            mioui::RichText::new(msg.trim())
                                .font(theme::ui(13.))
                                .color(color),
                        )
                        .wrap(),
                    );
                });
        });
}

// ---------------------------------------------------------------------------
// 文件状态列表
// ---------------------------------------------------------------------------

/// Rebuild counts and the failure index once per progress version. Scrolling
/// then visits just the visible rows, including in the filtered view.
#[derive(Default)]
pub(super) struct TaskRows {
    labels: mioui::DisplayCache,
    version: u64,
    rows: Vec<Row>,
    failed: Vec<usize>,
    active: usize,
}

impl TaskRows {
    fn update(&mut self, progress: &crate::engine::Progress) {
        let Some(rows) = progress.rows_if_changed(&mut self.version) else {
            return;
        };
        self.active = 0;
        self.failed.clear();
        for (index, row) in rows.iter().enumerate() {
            match row.state {
                RowState::Failed => self.failed.push(index),
                RowState::Active => self.active += 1,
                _ => {}
            }
        }
        self.rows = rows;
    }

    fn get(&self, index: usize, only_failed: bool) -> &Row {
        &self.rows[if only_failed {
            self.failed[index]
        } else {
            index
        }]
    }
}

#[test]
fn filtered_task_rows_follow_the_progress_version() {
    let progress = crate::engine::Progress::new();
    let mut snapshot = TaskRows::default();
    let first = progress.push_row("first", 20);
    let second = progress.push_row("second", 10);
    progress.touch_row(first);
    progress.set_row(second, RowState::Failed, "failed");
    snapshot.update(&progress);
    assert_eq!(snapshot.active, 1);
    assert_eq!(snapshot.get(0, false).id, first);
    assert_eq!(snapshot.get(0, true).id, second);
    progress.set_row(first, RowState::Failed, "failed");
    progress.set_row(second, RowState::Done, "");
    snapshot.update(&progress);
    assert_eq!(snapshot.active, 0);
    assert_eq!(snapshot.failed, [0]);
    assert_eq!(snapshot.get(0, true).id, first);
}

fn list(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    let snapshot = app.taskwin.rows.get_or_insert_with(TaskRows::default);
    if let Some(progress) = &app.task.prog {
        snapshot.update(progress);
    }
    let (fails, active, total) = (snapshot.failed.len(), snapshot.active, snapshot.rows.len());
    let mut only_err = app.taskwin.only_err;

    // 段标题：标题 + 分割线 + 右侧说明，与准备页 / 主界面的段标题同一款式。
    // 右侧先摆（「只看失败」筛选 + 说明文字），量出占了多宽，分割线才画到它前面。
    // 起点取光标而不是 min_rect：后者是这一页已排内容的顶（页头那里）
    let w = ui.available_width();
    let top = ui.cursor().top();
    let head_h = if app.running() { 24. } else { 34. };
    let mut right_w = 0.0;
    ui.allocate_ui_with_layout(
        Vec2::new(w, head_h),
        mioui::Layout::right_to_left(mioui::Align::Center),
        |ui| {
            if fails > 0 {
                let on = only_err;
                let label = format!("只看失败 {fails}");
                let color = if on { p.err } else { p.text3 };
                if widgets::chip_button(ui, p, &label, color, on).clicked() {
                    only_err = !only_err;
                }
            }
            let note = if active > 0 && app.task.prog.as_ref().is_some_and(|pr| pr.paused()) {
                format!("{active} 个已暂停")
            } else if active > 0 {
                format!("{active} 个进行中")
            } else if total == 0 {
                String::new()
            } else {
                format!("{total} 项")
            };
            if !note.is_empty() {
                ui.label(
                    mioui::RichText::new(note)
                        .font(theme::ui(11.5))
                        .color(p.text3),
                );
            }
            right_w = ui.min_rect().width();
        },
    );
    let header = Rect::from_min_size(Pos2::new(ui.min_rect().left(), top), Vec2::new(w, head_h));
    if app.running() {
        sec_head(ui.painter(), p, header, "文件状态", right_w);
    } else {
        let target = header.with_max_x(header.right() - right_w - 8.);
        let id = ui.id().with("toggle-details");
        let hit = widgets::Row::field_hit(ui, id, target);
        widgets::disclosure_header(
            ui,
            p,
            id.with("open"),
            hit,
            "文件详情",
            &mut app.desk.details,
        );
    }
    app.taskwin.only_err = only_err;
    let only = only_err && fails > 0;
    let running = app.running();
    let count = if only { fails } else { total };
    let rows = app.taskwin.rows.as_ref().unwrap();

    // 文件表与底栏之间留 8。
    widgets::reveal_area(ui, "task-details", running || app.desk.details, |ui| {
        ui.add_space(2.);
        let height = ui.available_height().max(72.);
        mioui::Frame::new()
            .inner_margin(mioui::Margin::symmetric(0, 6))
            .show(ui, |ui| {
                ui.set_height((height - 12.0).max(48.0));
                let (header, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), widgets::FILE_HEAD_H),
                    Sense::hover(),
                );
                let area = ui.available_rect_before_wrap();
                let lines = (area.height() / ROW_H).floor().max(1.);
                let view = area.with_max_y((area.top() + lines * ROW_H).min(area.bottom()));
                let content = (count as f32 * ROW_H).max(view.height());
                let sp = crate::layout::scroll_begin(
                    ui,
                    view,
                    content,
                    "task-rows",
                    crate::layout::scroll_bar_x(view),
                );
                // 运行中默认跟到末尾（用户关心的是「现在到哪了」）；
                // 一旦自己拖过条，就不再抢他的位置
                let wheel = ui.input(|i| {
                    i.pointer.hover_pos().is_some_and(|pt| view.contains(pt))
                        && i.smooth_scroll_delta.y.abs() > 0.
                });
                if sp.acted || wheel {
                    let at_end =
                        sp.off >= sp.max - 1. && ui.input(|i| i.smooth_scroll_delta.y <= 0.);
                    ui.data_mut(|d| d.insert_temp(ui.id().with("task-rows-follow"), at_end));
                }
                let mut follow = ui.data(|d| {
                    d.get_temp::<bool>(ui.id().with("task-rows-follow"))
                        .unwrap_or(true)
                });
                if !running {
                    follow = true;
                    ui.data_mut(|d| d.insert_temp(ui.id().with("task-rows-follow"), true));
                }
                let off = if running && follow { sp.max } else { sp.off };
                let viewport = sp.content_rect();
                widgets::paint_file_head(ui, p, header, 44. + header.right() - viewport.right());
                let mut child = ui.new_child(
                    mioui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            Pos2::new(view.left(), view.top() - off),
                            Vec2::new(viewport.width(), content),
                        ))
                        .layout(mioui::Layout::top_down(mioui::Align::Min)),
                );
                child.shrink_clip_rect(viewport);
                child.spacing_mut().item_spacing.y = 0.;
                // 筛完一行不剩（空表，或「只看失败」却没有失败行）
                if count == 0 {
                    child.add_space(10.0);
                    child.label(
                        mioui::RichText::new(if only {
                            "没有失败的文件"
                        } else if running {
                            "等待文件清单…"
                        } else {
                            // 任务在列清单之前就失败了（比如选错文件），
                            // 再挂「等待…」会让人以为还在跑
                            "本次任务没有产生文件"
                        })
                        .font(theme::ui(12.0))
                        .color(p.text3),
                    );
                }
                let first = (off / ROW_H).floor() as usize;
                let end = ((off + viewport.height()) / ROW_H).ceil() as usize;
                child.add_space(first as f32 * ROW_H);
                for i in first..end.min(count) {
                    let r = rows.get(i, only);
                    let redundant = app
                        .taskwin
                        .err
                        .as_ref()
                        .is_some_and(|(msg, _)| !r.note.is_empty() && msg.contains(&r.note));
                    // Error notes may include private content. Keep them out of the row cache.
                    child.set_display_cache(r.note.is_empty().then_some(&rows.labels));
                    row(&mut child, p, r, redundant);
                }
                crate::layout::scroll_end(ui, sp.at(off), p);
                ui.advance_cursor_after_rect(view);
            });
    });
}

/// 段标题：左侧标题、一条分割线、右侧是调用方已经摆好的控件（宽 `right_w`）。
/// 与准备页的 [`sec_line`] 同一款式，只是按屏幕坐标画
fn sec_head(painter: &mioui::Painter, p: &Pal, r: Rect, title: &str, right_w: f32) {
    let tf = theme::ui(12.0);
    painter.text(
        Pos2::new(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        title,
        tf.clone(),
        p.text3,
    );
    let tw = painter.text_width(title, &tf);
    let from = r.left() + tw + 12.0;
    let to = r.right() - right_w - 12.0;
    if to > from + 20.0 {
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(from, r.center().y - 0.5),
                Pos2::new(to, r.center().y + 0.5),
            ),
            CornerRadius::ZERO,
            p.divider,
        );
    }
}

const ROW_H: f32 = widgets::FILE_ROW_H;

fn row(ui: &mut mioui::Ui, p: &Pal, r: &Row, redundant: bool) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::hover());
    let painter = ui.painter().clone();

    widgets::file_row_bg(ui, p, rect);
    let size = if r.size > 0 {
        widgets::human_bytes(r.size)
    } else {
        "—".into()
    };
    let folder = r.name.ends_with(['/', '\\']);
    let label = if r.note.is_empty() {
        r.name.clone()
    } else {
        format!("{}　{}", r.name, r.note)
    };
    let cropped = widgets::annotated_file_cells(
        ui,
        p,
        rect,
        44.,
        widgets::FileEntry {
            icon: widgets::file_icon(&r.name, folder),
            name: &r.name,
            kind: &widgets::file_kind(&r.name, folder),
            size: &size,
        },
        (!r.note.is_empty() && !redundant).then_some((r.note.as_str(), p.text3)),
    );
    let cx = Pos2::new(rect.right() - 20., rect.center().y);
    match r.state {
        RowState::Done => widgets::icon(&painter, cx, 13.0, Ic::Check, p.ok, 2.2, p.surface),
        RowState::Failed => widgets::icon(&painter, cx, 13.0, Ic::Warn, p.err, 2.1, p.surface),
        RowState::Active => widgets::icon(&painter, cx, 16., Ic::Queue, p.accent, 1.35, p.surface),
        RowState::Skipped => {
            painter.line_segment(
                [Pos2::new(cx.x - 4.0, cx.y), Pos2::new(cx.x + 4.0, cx.y)],
                Stroke::new(2.0, p.text3),
            );
        }
        RowState::Queued => widgets::icon(&painter, cx, 12.0, Ic::File, p.text3, 1.9, p.surface),
    }

    if cropped || !r.note.is_empty() {
        resp.on_hover_text(label);
    }
}

/// 底栏始终按当前阶段分配操作与状态文字的空间。
fn footer(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    widgets::controls::task_footer(ctx, FOOT_H, p, |ui| {
        let running = app.running();
        let setup = app.taskwin.setup;
        // 左：已用时间 / 结果摘要 / 准备页的产出说明。
        let (full, color) = match (&app.task.prog, running) {
            (Some(pr), true) => (
                format!("已用 {}", widgets::human_time(pr.elapsed())),
                p.text3,
            ),
            _ if setup => setup_foot(app),
            _ => (String::new(), p.text3),
        };
        // 先把右侧按钮摆好，量出最左那颗落在哪里；左边的说明再按剩下的宽度省略。
        // 以前给按钮留死 240，四颗按钮时（打开归档 / 打开文件夹 / 校验 / 关闭）
        // 实际占得更宽，窗口一缩窄，文字就压到按钮底下。
        let row = ui.available_rect_before_wrap();
        let mut btn_left = f32::INFINITY;
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if setup {
                // 准备页：主键「开始」贴右，「取消」在它左边（取消 = 不做了，关窗退出）
                let en = !app.busy() && app.start_blocker().is_none();
                let b = widgets::quick_start(ui, p, en);
                btn_left = btn_left.min(b.rect.left());
                if b.clicked() && en {
                    app.dispatch(ui.ctx(), super::Command::Start);
                }
                if let Some(why) = app.start_blocker() {
                    b.on_hover_text(why);
                }
                let b = widgets::quiet_sized(ui, p, "取消", false, 34.);
                btn_left = btn_left.min(b.rect.left());
                if b.clicked() {
                    close_window(app);
                    ui.ctx().send_viewport_cmd(mioui::ViewportCommand::Close);
                }
            } else if running {
                if app.desk.current.as_ref().is_some_and(|r| {
                    !r.elevated
                        && r.opts.mode == crate::engine::Mode::Compress
                        && (r.opts.format == crate::engine::Format::Csa
                            || (r.opts.format == crate::engine::Format::Zip
                                && r.opts.password.is_none()))
                }) && app.task.job.is_some()
                    && app.task.conflict.is_none()
                {
                    if let Some(pr) = &app.task.prog {
                        let paused = pr.paused();
                        let b = widgets::button(
                            ui,
                            p,
                            if paused { "继续" } else { "暂停" },
                            Some(if paused { Ic::Play } else { Ic::Pause }),
                            false,
                            !pr.cancelled(),
                            32.,
                        );
                        btn_left = btn_left.min(b.rect.left());
                        if b.on_hover_text(if paused {
                            "继续当前任务"
                        } else {
                            "在下一个文件或分块边界暂停"
                        })
                        .clicked()
                        {
                            pr.set_paused(!paused);
                        }
                    }
                }
                let b = widgets::button(ui, p, "取消", None, false, true, 32.0);
                btn_left = btn_left.min(b.rect.left());
                if b.clicked() {
                    app.cancel_job();
                    if let Some(pr) = &app.task.prog {
                        pr.set_phase("正在取消…");
                    }
                }
            } else {
                // 本次任务真正产出的归档：压缩任务看输出文件，解压/校验看来源
                let open_arc = if app.task.last_ok {
                    if app.task.run_is_extract || app.task.run_is_verify {
                        app.task.src.clone().filter(|p| p.exists())
                    } else {
                        app.desk.output.clone().filter(|p| p.is_file())
                    }
                } else {
                    None
                };
                let ok = app.task.last_ok;
                let label = if ok { "完成" } else { "关闭" };
                let b = widgets::button(ui, p, label, None, ok, true, 32.0);
                btn_left = btn_left.min(b.rect.left());
                if b.clicked() {
                    close_window(app);
                    ui.ctx().send_viewport_cmd(mioui::ViewportCommand::Close);
                }
                // 只在本次任务正常结束时才有「它解出来的那个目录」可开；
                // 失败或取消后 last 留的是上一次的结果，不能指过去
                if app.task.last_ok && app.task.last.is_some() && !app.task.run_is_verify {
                    let b = widgets::button_ex(
                        ui,
                        p,
                        "打开文件夹",
                        Some(Ic::Folder),
                        widgets::BtnKind::Ghost,
                        true,
                        32.0,
                    );
                    btn_left = btn_left.min(b.rect.left());
                    if b.clicked() {
                        sysdlg::reveal_dir(&app.open_target());
                    }
                }
                // 解压成功后可以直接对原归档做完整性校验
                if app.task.last_ok && app.task.run_is_extract {
                    if let Some(src) = app.task.src.clone() {
                        let b = widgets::button_ex(
                            ui,
                            p,
                            "校验",
                            Some(Ic::Check),
                            widgets::BtnKind::Ghost,
                            true,
                            32.0,
                        );
                        btn_left = btn_left.min(b.rect.left());
                        if b.clicked() {
                            app.start_verify(src);
                        }
                    }
                }
                if let Some(arc) = open_arc {
                    let b = widgets::button_ex(
                        ui,
                        p,
                        "打开归档",
                        Some(Ic::OpenArchive),
                        widgets::BtnKind::Ghost,
                        true,
                        32.0,
                    );
                    btn_left = btn_left.min(b.rect.left());
                    if b.clicked() {
                        super::previewwin::open(app, arc);
                    }
                }
            }
        });
        if !full.is_empty() {
            let room = btn_left - 12.0 - row.left();
            let f = theme::mono(11.0);
            if room >= 24.0 {
                let t = if setup {
                    widgets::compact_destination(ui, &full, &f, room)
                } else {
                    widgets::ellipsize(ui, &full, &f, room)
                };
                ui.painter().text(
                    Pos2::new(row.left(), row.center().y),
                    Align2::LEFT_CENTER,
                    t,
                    f,
                    color,
                );
            }
        }
    });
}
