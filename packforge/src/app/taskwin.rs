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
//! 结束后窗口不自己关：停成结果页，等用户看完点「关闭」。
//!
//! 两种开法：
//! - **程序内**（主界面点压缩 / 解压）：任务一开始就弹这扇窗，直接开跑；
//! - **快捷模式**（右键菜单、双击关联文件、拖到 exe 上）：不出主界面，根窗口本身就是
//!   这扇窗，先停在「准备页」（选位置、输密码、压缩再选格式与算法），点「开始」才跑。
//!   见 [`render`] 与 [`setup`]。

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::engine::{Row, RowState};
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{sysdlg, winfx, App, Page};

/// 窗口标题。`winfx::find_window` 靠它认领自己的 HWND，不能和主窗口重名。
pub const TITLE: &str = "MioCompression 任务";

const TITLE_H: f32 = 44.0;
const FOOT_H: f32 = 58.0;
const PAD: f32 = 22.0;
/// 窗口最小尺寸。高度按「标题 44 + 头部约 150 + 文件表头 30 + 至少 6 行 + 底栏 58」估，
/// 再矮文件列表就只剩一两行，出错时还会被横幅挤没。
/// 宽度要给同名冲突弹窗（470 宽）和底栏那排按钮留出余量：再窄，弹窗会顶到窗口边。
pub const MIN_W: f32 = 520.0;
pub const MIN_H: f32 = 460.0;
/// 快捷窗口的常用初始高度。展开高级设置后可滚动。
pub const QUICK_H: f32 = 610.0;
pub const QUICK_H_LOW: f32 = 608.0;
pub const QUICK_H_MID: f32 = 546.0;

/// 任务窗口当根窗口时的参数：标题、无边框、上次的位置。初始尺寸 560 × [`quick_h`]。
/// `main` 在建 `App` 之前就要它，所以单独成函数。
pub(crate) fn root_viewport() -> egui::ViewportBuilder {
    let h0 = quick_h();
    let mut b = egui::ViewportBuilder::default()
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

/// 快捷窗口的初始高度，按这次任务的准备页来定：
/// 压缩 + ZIP（或填了密码）有六行设置，要 [`QUICK_H`]；非 ZIP 压缩四行用 [`QUICK_H_MID`]；
/// 解压两行用 [`QUICK_H_LOW`]。免得矮的那一页底下空出一大块。
fn quick_h() -> f32 {
    let page = super::hooks::quick().or_else(|| super::startup_args().0);
    if page.is_some_and(|pg| pg == Page::Extract) {
        return QUICK_H_LOW;
    }
    let zip = crate::prefs::Prefs::load().format.eq_ignore_ascii_case("zip")
        // 截图钩子用 MIO_FORMAT 指定格式，不走偏好
        || std::env::var("MIO_FORMAT").is_ok_and(|v| v.eq_ignore_ascii_case("zip"))
        || std::env::var("MIO_COMPW").is_ok_and(|v| !v.is_empty());
    if zip {
        QUICK_H
    } else {
        QUICK_H_MID
    }
}

/// 每帧入口：立即 viewport，和主窗口同一趟渲染。
pub fn show(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.taskwin.open || app.quick {
        return;
    }
    let view = egui::ViewportId::from_hash_of("mio-task");
    let mut builder = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("MioCompression.Task")
        .with_inner_size([560.0, 540.0])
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
        // 第二 viewport 是独立 Context：字体和样式都得再装一次。
        // set_fonts 很贵，只在该 Context 的第一帧做。
        let key = egui::Id::new("mio-task-ready");
        let ready = ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
        if !ready {
            theme::install_fonts(ctx);

            ctx.data_mut(|d| d.insert_temp(key, true));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            close_window(app);
        }
        let old = ctx.style();
        theme::apply_style(ctx, p);
        render(app, ctx, p);
        ctx.set_style(old);
    });
}

/// 任务窗口的一帧：标题栏、内容、底栏，再叠上等用户拍板的弹窗。
///
/// 程序内模式在子 viewport 里调（[`show`]），快捷模式直接画在根窗口上（`update`）。
/// 快捷模式没有主窗口，关闭确认框和所有轻提示也都落在这扇窗上。
pub fn render(app: &mut App, ctx: &egui::Context, p: &Pal) {
    app.taskwin.placed = true;
    remember_geom(app, ctx);
    chrome(app, ctx);
    frame(app, ctx, p);
    // 任务卡住等拍板的两个弹窗：归属这个窗口，不画到主窗口去
    super::view::task_modals(app, ctx, p);
    if app.task.conflict.is_some() || app.pw.pw_ask.is_some() {
        // 等回答期间后台线程不产出进度，得自己催帧，否则弹窗动画停住
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
}

/// 记下窗口现在的位置与大小（逻辑像素）：关闭后下次还在这里弹出。
/// 位置取外框（含系统看不见的边），大小取内框（和 `with_inner_size` 同一口径）。
fn remember_geom(app: &mut App, ctx: &egui::Context) {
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
    app.taskwin.placed = false;
    app.taskwin.hwnd = None;
}

/// 无边框窗口的补正：圆角、深色标题栏、去掉系统按钮。
/// HWND 只能靠标题找，找到一次就记住。
fn chrome(app: &mut App, ctx: &egui::Context) {
    if app.taskwin.hwnd.is_none() {
        app.taskwin.hwnd = if app.quick || app.task_root {
            app.sys.hwnd
        } else {
            winfx::bind_child(TITLE, app.sys.hwnd, &app.scoped_pal("tasks"))
        };
    }
    super::edge_resize(ctx);
}

pub(crate) fn app_icon() -> std::sync::Arc<egui::IconData> {
    use crate::icons;
    std::sync::Arc::new(egui::IconData {
        rgba: icons::logo_rgba(64),
        width: 64,
        height: 64,
    })
}

fn frame(app: &mut App, ctx: &egui::Context, p: &Pal) {
    titlebar(app, ctx, p);
    if app.pw.pw_ask.is_none() {
        footer(app, ctx, p);
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin {
            left: PAD as i8,
            right: PAD as i8,
            top: 14,
            bottom: 8,
        }))
        .show(ctx, |ui| {
            if app.pw.pw_ask.is_some() {
                return;
            }
            // 这一页的行距全由各处的 add_space 决定：主题的 item_spacing 是给
            // 主界面的按钮、开关准备的，叠在定高的文字行上会让行距忽大忽小
            ui.spacing_mut().item_spacing.y = 0.0;
            if app.taskwin.setup {
                // 快捷模式的准备页：还没开始，先选位置 / 密码 / 格式
                super::view::desk::quick(app, ui, p);
                return;
            }
            head(app, ui, p);
            ui.add_space(14.0);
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
                        } else if app.task.run_is_extract {
                            "请检查密码、分卷是否齐全，或尝试校验归档。"
                        } else if app.task.run_is_verify {
                            "请检查密码和分卷，必要时重新获取归档。"
                        } else {
                            "请检查源文件是否被占用、输出目录是否可写。"
                        };
                        ui.label(egui::RichText::new(hint).size(12.5).color(p.text3));
                    });
                }
                ui.add_space(14.0);
            }
            if !app.running() && app.desk.failed.is_some() {
                failed_archives(app, ui, p);
                return;
            }
            if !app.running() {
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
                if !app.running() {
                    ui.vertical_centered(|ui| {
                        let label = if app.desk.details {
                            "收起文件详情"
                        } else {
                            "查看文件详情"
                        };
                        if widgets::inline_link(ui, p, label).clicked() {
                            app.desk.details = !app.desk.details;
                        }
                    });
                }
                ui.add_space(8.);
                if app.running() || app.desk.details {
                    list(app, ui, p);
                }
            }
        });
}

fn failed_archives(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let Some(batch) = &app.desk.failed else {
        return;
    };
    let mut retry = None;
    let mut password = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("待处理归档  ·  {} 项", batch.items.len()))
                .font(theme::semibold(16.))
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if batch.items.len() > 1
                && widgets::button(ui, p, "重试全部失败项", None, false, true, 30.).clicked()
            {
                retry = batch.retry(None);
            }
        });
    });
    ui.add_space(10.);
    widgets::file_head(ui, p, 92.);
    egui::ScrollArea::vertical().show(ui, |ui| {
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
                egui::UiBuilder::new()
                    .max_rect(rect.with_min_x(rect.right() - 92.))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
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
                    egui::RichText::new(reason.to_string())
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
            app.launch_record(ui.ctx(), record);
        }
    }
}

/// 底栏左侧的文字与颜色（准备页）：不能开始的原因直接写在这里，
/// 输出路径已在表单中显示。
fn setup_foot(app: &App) -> (String, Color32) {
    let p = if app.quick {
        app.pal()
    } else {
        app.scoped_pal("tasks")
    };
    if let Some(why) = app.start_blocker() {
        return (why.to_string(), p.warn);
    }
    (String::new(), p.text3)
}

// ---------------------------------------------------------------------------
// 标题栏
// ---------------------------------------------------------------------------

fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("task-title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let painter = ui.painter().clone();

            let drag = ui.interact(
                bar,
                egui::Id::new("task-title-drag"),
                Sense::click_and_drag(),
            );
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            let logo = Rect::from_center_size(
                Pos2::new(bar.left() + 22.0, bar.center().y),
                Vec2::splat(18.0),
            );
            super::paint_logo(&painter, &app.sys.logo, logo.expand(2.));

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
            painter.text(
                Pos2::new(bar.left() + 38.0, bar.center().y),
                Align2::LEFT_CENTER,
                format!("{action}任务 · {sub}"),
                theme::semibold(12.5),
                p.text2,
            );

            // 只给关闭键：这是个对话框，最小化/最大化没有意义
            let r = Rect::from_min_size(
                Pos2::new(bar.right() - 46.0, bar.top()),
                Vec2::new(46.0, TITLE_H),
            );
            if super::window_button(ui, p, r, Ic::Close, true, "task-close") {
                close_window(app);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }

            // 顶部一条分割线，和主窗标题栏的处理一致
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.bottom() - 0.5),
                    Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );
        });
}

/// 系统标题栏 / 任务栏上的标题跟着进度走。文字没变就不下发，别每帧都动窗口。
///
/// 认领到 HWND 之前不能动标题：`winfx::find_window` 靠 [`TITLE`] 找这扇窗。
fn set_native_title(app: &App, ctx: &egui::Context, text: &str) {
    let Some(hwnd) = app.taskwin.hwnd else {
        return;
    };
    let key = egui::Id::new("task-native-title");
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
fn row_rect(ui: &mut egui::Ui, h: f32) -> Rect {
    let w = ui.available_width();
    ui.allocate_exact_size(Vec2::new(w, h), Sense::hover()).0
}

/// 在 `r` 这一行里放一段文字：水平按 `align`，垂直居中，超宽省略
fn put(ui: &egui::Ui, r: Rect, align: Align2, text: &str, font: egui::FontId, color: Color32) {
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
    ui: &egui::Ui,
    r: Rect,
    left: (&str, egui::FontId, Color32),
    right: (&str, egui::FontId, Color32),
) {
    let rw = ui
        .fonts(|f| f.layout_no_wrap(right.0.to_owned(), right.1.clone(), Color32::WHITE))
        .size()
        .x;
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

fn completion_stats(s: &crate::engine::Summary, compress: bool) -> String {
    let elapsed = format!("耗时 {:.2} 秒", s.seconds);
    if !compress || s.in_bytes == 0 {
        return elapsed;
    }
    let ratio = 100. * s.out_bytes as f64 / s.in_bytes as f64;
    let difference = widgets::human_bytes(s.in_bytes.abs_diff(s.out_bytes));
    let change = if s.out_bytes <= s.in_bytes {
        "节省"
    } else {
        "增加"
    };
    format!("{change} {difference}  ·  压缩率 {ratio:.1}%  ·  {elapsed}")
}

#[test]
fn completion_stats_handle_empty_and_larger_archives() {
    let mut s = crate::engine::Summary {
        seconds: 1.25,
        ..Default::default()
    };
    assert_eq!(completion_stats(&s, true), "耗时 1.25 秒");
    s.in_bytes = 10;
    s.out_bytes = 12;
    let text = completion_stats(&s, true);
    assert!(text.contains("增加") && text.contains("120.0%"));
    s.out_bytes = 3;
    let text = completion_stats(&s, true);
    assert!(text.contains("节省") && text.contains("30.0%"));
    assert_eq!(completion_stats(&s, false), "耗时 1.25 秒");
}

fn head(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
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
                egui::RichText::new(format!("批量解压 · {} 个归档待处理", batch.items.len()))
                    .font(theme::semibold(18.))
                    .color(p.warn),
            );
            return;
        }
        if !app.desk.details && !app.task.run_is_verify && !failed && !cancelled {
            ui.add_space(((ui.available_height() - 260.) * 0.42).max(0.));
        }
        ui.add_space(12.);
        ui.vertical_centered(|ui| {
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
            let (r, _) = ui.allocate_exact_size(Vec2::splat(62.), Sense::hover());
            ui.painter()
                .circle_filled(r.center(), 30., theme::mix(p.bg, color, 0.14));
            widgets::icon(ui.painter(), r.center(), 31., ic, color, 2., p.bg);
            ui.add_space(10.);
            ui.label(egui::RichText::new(label).font(theme::semibold(23.)));
            ui.add_space(8.);
            if !failed && !cancelled {
                if let Some(s) = app.task.last.as_ref() {
                    let file = if app.task.run_is_extract || app.task.run_is_verify {
                        app.task.src.as_ref()
                    } else {
                        app.desk.output.as_ref()
                    };
                    if let Some(path) = file {
                        ui.label(widgets::ellipsize(
                            ui,
                            &path.file_name().unwrap_or_default().to_string_lossy(),
                            &theme::ui(14.),
                            ui.available_width(),
                        ))
                        .on_hover_text(path.display().to_string());
                    }
                    ui.add_space(14.);
                    let mut stats = format!(
                        "{} 个文件    ·    {}",
                        s.files,
                        widgets::human_bytes(s.out_bytes)
                    );
                    if !app.task.run_is_extract
                        && !app.task.run_is_verify
                        && s.in_bytes > 0
                        && s.out_bytes > 0
                    {
                        stats = format!(
                            "{}   →   {}",
                            widgets::human_bytes(s.in_bytes),
                            widgets::human_bytes(s.out_bytes)
                        );
                    }
                    if app.task.run_is_verify {
                        stats = format!(
                            "{} 个文件    ·    {}",
                            s.files,
                            widgets::human_bytes(s.in_bytes)
                        );
                    }
                    ui.label(egui::RichText::new(stats).color(p.text2).size(15.));
                    let extra =
                        completion_stats(s, !app.task.run_is_extract && !app.task.run_is_verify);
                    ui.label(egui::RichText::new(extra).color(p.text2).size(13.));
                }
            }
        });
        ui.add_space(12.);
        return;
    }
    let ratio = pr.ratio();

    // 状态词 + 大号百分比，同一行两端对齐
    let (word, color) = if running {
        (pr.phase(), p.text)
    } else if failed {
        ("任务失败".to_string(), p.err)
    } else if cancelled {
        ("已取消".to_string(), p.warn)
    } else {
        ("全部完成".to_string(), p.text)
    };
    let pct_color = if failed {
        p.err
    } else if cancelled {
        p.warn
    } else {
        p.accent
    };
    let r = row_rect(ui, 40.0);
    put_pair(
        ui,
        r,
        (&word, theme::semibold(17.0), color),
        (
            &format!("{:.0}%", ratio * 100.0),
            theme::mono(30.0),
            pct_color,
        ),
    );
    ui.add_space(10.0);

    // 主进度条：9px，圆头。完成后整条变绿，比停在全蓝更像「结束了」
    let h = 9.0;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter().clone();
    let shown = widgets::anim_f32(
        ui.ctx(),
        egui::Id::new("task-ratio"),
        ratio.clamp(0.0, 1.0),
        0.16,
    );
    let radius = CornerRadius::same(theme::RADIUS);
    painter.rect_filled(rect, radius, p.divider);
    if shown > 0.001 {
        let fw = (rect.width() * shown).max(h);
        let bar = Rect::from_min_size(rect.min, Vec2::new(fw, h));
        let fill = if failed {
            p.err
        } else if cancelled {
            p.warn
        } else if running {
            p.accent
        } else {
            p.ok
        };
        painter.rect_filled(bar, radius, fill);
        if running && shown < 0.999 {
            // 高光扫过：告诉用户「还在动」，而不是卡住了。
            // 进度线程 80ms 才刷一次，这里自己按 33ms 催，扫过才顺
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
            let phase = (ui.input(|i| i.time) as f32 * 0.6).fract();
            let band = fw * 0.26;
            let x = bar.left() - band + (fw + band) * phase;
            painter.with_clip_rect(bar).rect_filled(
                Rect::from_min_max(Pos2::new(x, bar.top()), Pos2::new(x + band, bar.bottom())),
                radius,
                p.progress_highlight(),
            );
        }
    }
    ui.add_space(14.0);

    // 元信息一行：左「已处理 / 总量 · 文件数」，右「速度 · 剩余时间」或收尾时的
    // 「原始 → 输出 · 耗时」。全用等宽字体，数字才对得齐
    let (done, total) = (pr.done(), pr.total());
    let elapsed = pr.elapsed();
    let mut left = if app.task.run_is_verify {
        if running {
            "正在校验归档…".to_string()
        } else if let Some(s) = &app.task.last {
            format!(
                "校验通过　·　{} 个文件　·　{}",
                s.files,
                widgets::human_bytes(s.in_bytes)
            )
        } else {
            String::new()
        }
    } else {
        format!(
            "{} / {}",
            widgets::human_bytes(done),
            if total > 0 {
                widgets::human_bytes(total)
            } else {
                "—".into()
            }
        )
    };
    if !app.task.run_is_verify {
        let (fd, ft) = pr.files();
        if ft > 0 {
            left.push_str(&format!("　·　{fd}/{ft} 文件"));
        }
    }
    let mut right = String::new();
    if running {
        right = format!("{}/s", widgets::human_bytes(pr.speed() as u64));
        if let Some(eta) = pr.eta() {
            right.push_str(&format!("　·　剩余 {}", widgets::human_time(eta)));
        }
    } else if app.task.run_is_verify {
        if let Some(s) = &app.task.last {
            right = format!("耗时 {:.1}s", s.seconds);
        }
    } else if let Some(s) = &app.task.last {
        right = format!(
            "{} → {}　·　耗时 {:.1}s",
            widgets::human_bytes(s.in_bytes),
            widgets::human_bytes(s.out_bytes),
            s.seconds
        );
    }
    if right.is_empty() {
        right = format!("已用 {}", widgets::human_time(elapsed));
    }
    let r = row_rect(ui, 18.0);
    put_pair(
        ui,
        r,
        (&left, theme::mono(11.5), p.text3),
        (
            &right,
            theme::mono(11.5),
            if running { p.accent } else { p.text3 },
        ),
    );

    // 当前文件：运行中才有，做完就撤掉，不留一行 0%
    if !running {
        return;
    }
    let Some((name, start, size)) = pr.current() else {
        return;
    };
    let got = pr.done().saturating_sub(start).min(size.max(1));
    let fr = if size > 0 {
        got as f32 / size as f32
    } else {
        0.0
    };
    ui.add_space(12.0);
    let r = row_rect(ui, 18.0);
    put_pair(
        ui,
        r,
        ("当前文件", theme::ui(11.0), p.text3),
        (
            &format!(
                "{} / {}    {:.0}%",
                widgets::human_bytes(got),
                widgets::human_bytes(size),
                100. * fr
            ),
            theme::mono(10.5),
            p.text3,
        ),
    );
    let r = row_rect(ui, 20.0);
    put(ui, r, Align2::LEFT_CENTER, &name, theme::ui(12.5), p.text2);
    ui.add_space(6.0);
    widgets::progress_bar_ex(ui, p, fr, 4.0, fr < 0.999);
}

// ---------------------------------------------------------------------------
// 错误横幅
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 错误横幅
// ---------------------------------------------------------------------------

fn hash_rows(app: &App, ui: &mut egui::Ui, p: &Pal) {
    let Some(list) = app.task.last.as_ref().and_then(|s| s.hashes.as_ref()) else {
        return;
    };
    ui.add_space(10.0);
    for (label, value) in list {
        let r = row_rect(ui, 20.0);
        put_pair(
            ui,
            r,
            (label, theme::mono(10.5), p.text3),
            (value, theme::mono(10.0), p.text2),
        );
    }
    let r = row_rect(ui, 18.0);
    put(
        ui,
        r,
        Align2::LEFT_CENTER,
        "哈希按所选归档文件计算；分卷归档即当前这一卷",
        theme::ui(10.5),
        p.text3,
    );
    ui.add_space(6.0);
}

fn alert(ui: &mut egui::Ui, p: &Pal, msg: &str, hard: bool) {
    let text = msg.trim();
    let color = if hard { p.err } else { p.warn };
    let font = theme::ui(12.0);
    let w = ui.available_width();
    let galley = ui.fonts(|f| f.layout(text.to_owned(), font.clone(), color, w - 44.0));
    let h = galley.size().y + 22.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::RADIUS),
        theme::alpha(color, 20),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::RADIUS),
        Stroke::new(1.0, theme::alpha(color, 70)),
        StrokeKind::Inside,
    );
    widgets::icon(
        &painter,
        Pos2::new(rect.left() + 18.0, rect.center().y),
        15.0,
        Ic::Warn,
        color,
        2.1,
        p.card,
    );
    painter.galley(
        Pos2::new(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

// ---------------------------------------------------------------------------
// 文件状态列表
// ---------------------------------------------------------------------------

fn list(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    // 行快照按版本号缓存：版本没变就不重拷；之后一律借用，不再每帧克隆整张表
    let mut ver = app.taskwin.rows.as_ref().map(|(v, _)| *v).unwrap_or(0);
    let changed = app
        .task
        .prog
        .as_ref()
        .and_then(|pr| pr.rows_if_changed(&mut ver));
    if let Some(rows) = changed {
        app.taskwin.rows = Some((ver, rows));
    }
    let (fails, active, total) = {
        let rows: &[Row] = app
            .taskwin
            .rows
            .as_ref()
            .map(|(_, r)| r.as_slice())
            .unwrap_or(&[]);
        (
            rows.iter().filter(|r| r.state == RowState::Failed).count(),
            rows.iter().filter(|r| r.state == RowState::Active).count(),
            rows.len(),
        )
    };
    let mut only_err = app.taskwin.only_err;

    // 段标题：标题 + 分割线 + 右侧说明，与准备页 / 主界面的段标题同一款式。
    // 右侧先摆（「只看失败」筛选 + 说明文字），量出占了多宽，分割线才画到它前面。
    // 起点取光标而不是 min_rect：后者是这一页已排内容的顶（页头那里）
    let w = ui.available_width();
    let top = ui.cursor().top();
    let mut right_w = 0.0;
    ui.allocate_ui_with_layout(
        Vec2::new(w, 24.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if fails > 0 {
                let on = only_err;
                let label = format!("只看失败 {fails}");
                let color = if on { p.err } else { p.text3 };
                if widgets::chip_button(ui, p, &label, color, on).clicked() {
                    only_err = !only_err;
                }
            }
            let note = if active > 0 {
                format!("{active} 个进行中")
            } else if total == 0 {
                String::new()
            } else {
                format!("{total} 项")
            };
            if !note.is_empty() {
                ui.label(
                    egui::RichText::new(note)
                        .font(theme::ui(11.5))
                        .color(p.text3),
                );
            }
            right_w = ui.min_rect().width();
        },
    );
    sec_head(
        &ui.painter().clone(),
        p,
        Rect::from_min_size(Pos2::new(ui.min_rect().left(), top), Vec2::new(w, 24.0)),
        "文件状态",
        right_w,
    );

    app.taskwin.only_err = only_err;
    let only = only_err && fails > 0;
    let running = app.running();
    let rows: &[Row] = app
        .taskwin
        .rows
        .as_ref()
        .map(|(_, r)| r.as_slice())
        .unwrap_or(&[]);

    // 文件表与底栏之间留 8。
    ui.add_space(8.0);
    let height = (ui.available_height() - 8.0).max(72.0);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(0, 6))
        .show(ui, |ui| {
            ui.set_height((height - 12.0).max(48.0));
            let (header, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), widgets::FILE_HEAD_H),
                Sense::hover(),
            );
            let view = ui.available_rect_before_wrap();
            let vis: Vec<&Row> = rows
                .iter()
                .filter(|r| !only || r.state == RowState::Failed)
                .collect();
            let content = (vis.len() as f32 * ROW_H + 10.0).max(view.height());
            let sp = crate::layout::scroll_begin(
                ui,
                view,
                content,
                "task-rows",
                crate::layout::scroll_bar_x(view),
            );
            // 运行中默认跟到末尾（用户关心的是「现在到哪了」）；
            // 一旦自己拖过条，就不再抢他的位置
            if sp.acted {
                ui.data_mut(|d| d.insert_temp(ui.id().with("task-rows-follow"), false));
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
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        Pos2::new(view.left(), view.top() - off),
                        Vec2::new(viewport.width(), content),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(viewport);
            child.spacing_mut().item_spacing.y = 0.;
            // 筛完一行不剩（空表，或「只看失败」却没有失败行）
            if vis.is_empty() {
                child.add_space(10.0);
                child.label(
                    egui::RichText::new(if only {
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
            let t = ui.input(|i| i.time) as f32;
            let first = (off / ROW_H).floor() as usize;
            let end = ((off + viewport.height()) / ROW_H).ceil() as usize;
            child.add_space(first as f32 * ROW_H);
            for r in vis.iter().take(end).skip(first) {
                row(&mut child, p, r, t);
            }
            crate::layout::scroll_end(ui, sp.at(off), p);
            ui.advance_cursor_after_rect(view);
        });
}

/// 段标题：左侧标题、一条分割线、右侧是调用方已经摆好的控件（宽 `right_w`）。
/// 与准备页的 [`sec_line`] 同一款式，只是按屏幕坐标画
fn sec_head(painter: &egui::Painter, p: &Pal, r: Rect, title: &str, right_w: f32) {
    let tf = theme::ui(12.0);
    painter.text(
        Pos2::new(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        title,
        tf.clone(),
        p.text3,
    );
    let tw = painter
        .layout_no_wrap(title.to_owned(), tf, Color32::WHITE)
        .size()
        .x;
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

fn row(ui: &mut egui::Ui, p: &Pal, r: &Row, t: f32) {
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
    widgets::file_cells(
        ui,
        p,
        rect,
        44.,
        widgets::FileEntry {
            icon: widgets::file_icon(&r.name, folder),
            name: &label,
            kind: &widgets::file_kind(&r.name, folder),
            size: &size,
        },
    );
    let cx = Pos2::new(rect.right() - 20., rect.center().y);
    match r.state {
        RowState::Done => widgets::icon(&painter, cx, 13.0, Ic::Check, p.ok, 2.2, p.surface),
        RowState::Failed => widgets::icon(&painter, cx, 13.0, Ic::Warn, p.err, 2.1, p.surface),
        RowState::Active => spinner(&painter, cx, t, p.accent),
        RowState::Skipped => {
            painter.line_segment(
                [Pos2::new(cx.x - 4.0, cx.y), Pos2::new(cx.x + 4.0, cx.y)],
                Stroke::new(2.0, p.text3),
            );
        }
        RowState::Queued => widgets::icon(&painter, cx, 12.0, Ic::File, p.text3, 1.9, p.surface),
    }

    resp.on_hover_text(label);
}

/// 进行中：一段 270° 的弧在转。比马赛克式跳动更安静，也不会每帧重布局。
fn spinner(painter: &egui::Painter, center: Pos2, t: f32, color: Color32) {
    let r = 5.5;
    let a0 = t * 3.4;
    let n = 18;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (i as f32 / n as f32) * std::f32::consts::TAU * 0.72;
            Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(2.0, color)));
}

// ---------------------------------------------------------------------------
// 底栏
// ---------------------------------------------------------------------------

fn footer(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let setup = app.taskwin.setup;
    let height = if setup {
        widgets::controls::FOOTER
    } else {
        FOOT_H
    };
    egui::TopBottomPanel::bottom("task-foot")
        .show_separator_line(false)
        .exact_height(height)
        .frame(
            egui::Frame::new()
                .fill(if setup { p.bg } else { p.surface })
                .inner_margin(egui::Margin {
                    left: PAD as i8,
                    right: PAD as i8 + if setup { 14 } else { 0 },
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let top = ui.min_rect().top();
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(ui.min_rect().left(), top),
                    Vec2::new(ui.available_width(), 1.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
            // 内容在底栏里垂直居中
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), height - 1.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let running = app.running();
                    let setup = app.taskwin.setup;
                    // 左：已用时间 / 结果摘要 / 准备页的产出说明。
                    // 分三档：完整版 → 短版 → 不画。按钮是右对齐的，给摘要的宽度必须
                    // 按按钮的实际占宽算，否则窗口一窄就压到按钮下面
                    let (full, short, color): (String, Option<String>, Color32) =
                        match (&app.task.prog, running) {
                            (Some(pr), true) => {
                                let used = widgets::human_time(pr.elapsed());
                                (
                                    format!("已用 {used}"),
                                    Some(format!("已用 {used}")),
                                    p.text3,
                                )
                            }
                            _ if setup => {
                                let (t, c) = setup_foot(app);
                                (t, None, c)
                            }
                            // 完成页头部已经写明结果与文件数，底栏左侧不再重复。
                            _ => (String::new(), None, p.text3),
                        };
                    // 先把右侧按钮摆好，量出最左那颗落在哪里；左边的说明再按剩下的宽度省略。
                    // 以前给按钮留死 240，四颗按钮时（打开归档 / 打开文件夹 / 校验 / 关闭）
                    // 实际占得更宽，窗口一缩窄，文字就压到按钮底下。
                    let row = ui.min_rect();
                    let mut btn_left = f32::INFINITY;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if setup {
                            // 准备页：主键「开始」贴右，「取消」在它左边（取消 = 不做了，关窗退出）
                            let en = !app.busy() && app.start_blocker().is_none();
                            let b = widgets::quick_start(ui, p, en);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() && en {
                                app.start(ui.ctx());
                            }
                            if let Some(why) = app.start_blocker() {
                                b.on_hover_text(why);
                            }
                            let b = widgets::quiet_sized(ui, p, "取消", false, 34.);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() {
                                close_window(app);
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        } else if running {
                            if app.desk.current.as_ref().is_some_and(|r| {
                                !r.elevated
                                    && r.opts.mode == crate::engine::Mode::Compress
                                    && (r.opts.format == crate::engine::Format::Csa
                                        || (r.opts.format == crate::engine::Format::Zip
                                            && !r.encrypted))
                            }) && app.task.job.is_some()
                                && app.task.conflict.is_none()
                            {
                                if let Some(pr) = &app.task.prog {
                                    let paused = pr.paused();
                                    let b = widgets::button(
                                        ui,
                                        p,
                                        if paused { "继续" } else { "暂停" },
                                        None,
                                        false,
                                        !pr.cancelled(),
                                        32.,
                                    );
                                    btn_left = btn_left.min(b.rect.left());
                                    if b.on_hover_text("在下一个文件或分块边界暂停").clicked()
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
                            // 顺序按视觉从左到右排：关闭 · 校验 · 打开文件夹 · 打开归档（主键贴右）。
                            // 这一段是 right_to_left 布局，所以先摆最右的主键。
                            // 任务做完直接进操作窗口：不用回主界面再从右键里找
                            if let Some(arc) = open_arc {
                                let b = widgets::button_ex(
                                    ui,
                                    p,
                                    "打开归档",
                                    Some(Ic::Archive),
                                    widgets::BtnKind::Primary,
                                    true,
                                    32.0,
                                );
                                btn_left = btn_left.min(b.rect.left());
                                if b.clicked() {
                                    super::previewwin::open(app, arc);
                                }
                            }
                            // 只在本次任务正常结束时才有「它解出来的那个目录」可开；
                            // 失败或取消后 last 留的是上一次的结果，不能指过去
                            if app.task.last_ok
                                && app.task.last.is_some()
                                && !app.task.run_is_verify
                            {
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
                            let b = widgets::button(ui, p, "关闭", None, false, true, 32.0);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() {
                                close_window(app);
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                    });
                    if !full.is_empty() {
                        let room = btn_left - 12.0 - row.left();
                        let f = theme::mono(11.0);
                        let fits = |s: &str| {
                            ui.fonts(|fo| {
                                fo.layout_no_wrap(s.to_owned(), f.clone(), Color32::WHITE)
                                    .size()
                                    .x
                            }) <= room
                        };
                        let text = if room < 24.0 {
                            None
                        } else if fits(&full) {
                            Some(full.clone())
                        } else if let Some(s) = short.filter(|s| fits(s)) {
                            Some(s)
                        } else {
                            Some(widgets::ellipsize(ui, &full, &f, room))
                        };
                        if let Some(t) = text {
                            ui.painter().text(
                                Pos2::new(row.left(), row.center().y),
                                Align2::LEFT_CENTER,
                                t,
                                f,
                                color,
                            );
                        }
                    }
                },
            );
        });
}
