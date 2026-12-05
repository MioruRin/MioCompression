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

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::engine::{Row, RowState};
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{sysdlg, winfx, App};

/// 窗口标题。`winfx::find_window` 靠它认领自己的 HWND，不能和主窗口重名。
pub const TITLE: &str = "MioCompression 任务";

const TITLE_H: f32 = 44.0;
const FOOT_H: f32 = 58.0;
const PAD: f32 = 22.0;

/// 每帧入口：立即 viewport，和主窗口同一趟渲染。
pub fn show(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.task_open {
        return;
    }
    let view = egui::ViewportId::from_hash_of("mio-task");
    let builder = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("MioCompression.Task")
        .with_inner_size([560.0, 540.0])
        .with_min_inner_size([460.0, 380.0])
        .with_resizable(true)
        .with_icon(app_icon())
        // 和主窗口一样自己画标题栏：两套窗口的观感必须一致
        .with_decorations(false);

    ctx.show_viewport_immediate(view, builder, |ctx, _class| {
        // 第二 viewport 是独立 Context：字体和样式都得再装一次。
        // set_fonts 很贵，只在该 Context 的第一帧做。
        let key = egui::Id::new("mio-task-ready");
        let ready = ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
        if !ready {
            theme::install_fonts(ctx);
            theme::apply_style(ctx, p);
            ctx.data_mut(|d| d.insert_temp(key, true));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            app.task_open = false;
        }
        chrome(app, ctx, p);
        frame(app, ctx, p);
        // 任务卡住等拍板的两个弹窗：归属这个窗口，不画到主窗口去
        super::view::task_modals(app, ctx, p);
        if app.conflict.is_some() || app.pw_ask.is_some() {
            // 等回答期间后台线程不产出进度，得自己催帧，否则弹窗动画停住
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        shot_hook(ctx);
    });
}

/// 视觉回归钩子：`MIO_TASKSHOT=<png 路径>` 时把这个窗口自己截下来。
///
/// 主窗口的截图走 eframe 的 `__screenshot`，它只认第一个 viewport；
/// 任务窗口是第二个，只能向它自己要一帧。
fn shot_hook(ctx: &egui::Context) {
    let Ok(path) = std::env::var("MIO_TASKSHOT") else {
        return;
    };
    let key = egui::Id::new("task-shot-state");
    let done = ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    if done {
        return;
    }
    // 第一帧先把请求发出去，图在下一帧才回来
    let asked = ctx.data(|d| d.get_temp::<bool>(key.with("asked")).unwrap_or(false));
    if !asked {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        ctx.data_mut(|d| d.insert_temp(key.with("asked"), true));
        ctx.request_repaint();
        return;
    }
    let shot = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    let Some(img) = shot else {
        ctx.request_repaint();
        return;
    };
    let [w, h] = img.size;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for c in &img.pixels {
        rgba.extend_from_slice(&c.to_array());
    }
    let _ = crate::icons::write_png(std::path::Path::new(&path), w as u32, h as u32, &rgba);
    ctx.data_mut(|d| d.insert_temp(key, true));
    // 截图模式是一次性的：存好就退，免得后台留个窗口挡住后续操作
    std::process::exit(0);
}

/// 无边框窗口的补正：圆角、深色标题栏、去掉系统按钮。
/// HWND 只能靠标题找，找到一次就记住。
fn chrome(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if app.task_hwnd.is_none() {
        app.task_hwnd = winfx::find_window(TITLE);
        if let Some(h) = app.task_hwnd {
            let _ = winfx::prepare(h, p.dark);
        }
    }
    if let Some(h) = app.task_hwnd {
        let _ = winfx::ensure_no_caption(h);
    }
    super::edge_resize(ctx);
}

fn app_icon() -> std::sync::Arc<egui::IconData> {
    use crate::icons;
    std::sync::Arc::new(egui::IconData {
        rgba: icons::logo_rgba(64),
        width: 64,
        height: 64,
    })
}

fn frame(app: &mut App, ctx: &egui::Context, p: &Pal) {
    titlebar(app, ctx, p);
    footer(app, ctx, p);
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(egui::Margin {
                    left: PAD as i8,
                    right: PAD as i8,
                    top: 14,
                    bottom: 8,
                }),
        )
        .show(ctx, |ui| {
            head(app, ui, p);
            ui.add_space(14.0);
            if let Some((msg, hard)) = app.task_err.clone() {
                alert(ui, p, &msg, hard);
                ui.add_space(10.0);
            }
            list(app, ui, p);
        });
}

// ---------------------------------------------------------------------------
// 标题栏
// ---------------------------------------------------------------------------

fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("task-title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(
                ui.min_rect().min,
                Vec2::new(ui.available_width(), TITLE_H),
            );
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
            super::paint_logo(&painter, &app.logo, logo);

            let running = app.running();
            let action = if app.run_is_extract { "解压" } else { "压缩" };
            let sub = if running { "进行中" } else { "已结束" };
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
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                app.task_open = false;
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

// ---------------------------------------------------------------------------
// 头部：总进度
// ---------------------------------------------------------------------------

fn head(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let Some(pr) = app.prog.clone() else {
        // 还没跑过任务（比如用 MIO_TASK 直接打开）：给一行说明，别留白板
        ui.label(
            egui::RichText::new("暂无任务")
                .font(theme::semibold(15.0))
                .color(p.text2),
        );
        return;
    };
    let running = app.running();
    let (failed, cancelled) = match &app.task_err {
        Some((_, true)) => (true, false),
        Some((_, false)) => (false, true),
        None => (false, false),
    };
    let ratio = if running { pr.ratio() } else { 1.0 };

    // 状态词 + 大号百分比
    ui.horizontal(|ui| {
        let (word, color) = if running {
            (pr.phase(), p.text)
        } else if failed {
            ("任务失败".to_string(), p.err)
        } else if cancelled {
            ("已取消".to_string(), p.warn)
        } else {
            ("全部完成".to_string(), p.text)
        };
        ui.label(egui::RichText::new(word).font(theme::semibold(17.0)).color(color));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("{:.0}%", ratio * 100.0))
                    .font(theme::mono(24.0))
                    .color(if failed {
                        p.err
                    } else if cancelled {
                        p.warn
                    } else {
                        p.accent
                    }),
            );
        });
    });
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
    let radius = CornerRadius::same((h / 2.0) as u8);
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
            // 高光扫过：告诉用户「还在动」，而不是卡住了
            let phase = (ui.input(|i| i.time) as f32 * 0.6).fract();
            let band = fw * 0.26;
            let x = bar.left() - band + (fw + band) * phase;
            painter.with_clip_rect(bar).rect_filled(
                Rect::from_min_max(Pos2::new(x, bar.top()), Pos2::new(x + band, bar.bottom())),
                radius,
                Color32::from_white_alpha(36),
            );
        }
    }
    ui.add_space(9.0);

    // 元信息：字节 / 速度 / 时间
    meta(app, ui, p, &pr, running);
}

/// 一行等宽的小字：`87.4 MB / 128.0 MB · 42.1 MB/s · 剩余 12s`
fn meta(
    app: &App,
    ui: &mut egui::Ui,
    p: &Pal,
    pr: &std::sync::Arc<crate::engine::Progress>,
    running: bool,
) {
    let (done, total) = (pr.done(), pr.total());
    let elapsed = pr.elapsed();
    let mut left = format!(
        "{} / {}",
        widgets::human_bytes(done),
        if total > 0 {
            widgets::human_bytes(total)
        } else {
            "—".into()
        }
    );
    let (fd, ft) = pr.files();
    if ft > 0 {
        left.push_str(&format!("　·　{fd}/{ft} 文件"));
    }

    let mut right = String::new();
    if running {
        right = format!("{}/s", widgets::human_bytes(pr.speed() as u64));
        if let Some(eta) = pr.eta() {
            right.push_str(&format!("　·　剩余 {}", widgets::human_time(eta)));
        }
    } else if let Some(s) = &app.last {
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

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(left).font(theme::mono(11.5)).color(p.text3));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let color = if running { p.accent } else { p.text3 };
            ui.label(egui::RichText::new(right).font(theme::mono(11.5)).color(color));
        });
    });

    // 当前文件：运行中才有，做完就撤掉，不留一行 0%
    if !running {
        return;
    }
    let Some((name, start, size)) = pr.current() else {
        return;
    };
    ui.add_space(14.0);
    let got = pr.done().saturating_sub(start).min(size.max(1));
    let fr = if size > 0 {
        got as f32 / size as f32
    } else {
        0.0
    };
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("当前文件")
                .font(theme::ui(11.0))
                .color(p.text3),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} / {}",
                    widgets::human_bytes(got),
                    widgets::human_bytes(size)
                ))
                .font(theme::mono(10.5))
                .color(p.text3),
            );
        });
    });
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(&name)
            .font(theme::ui(12.5))
            .color(p.text2),
    );
    ui.add_space(6.0);
    widgets::progress_bar_ex(ui, p, fr, 4.0, fr < 0.999);
}

// ---------------------------------------------------------------------------
// 错误横幅
// ---------------------------------------------------------------------------

fn alert(ui: &mut egui::Ui, p: &Pal, msg: &str, hard: bool) {
    let text = msg.trim();
    let color = if hard { p.err } else { p.warn };
    let font = theme::ui(12.0);
    let w = ui.available_width();
    let galley = ui.fonts(|f| f.layout(text.to_owned(), font.clone(), color, w - 44.0));
    let h = galley.size().y + 22.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(10), theme::alpha(color, 20));
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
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
    // 行快照按版本号缓存：60fps 下不必每帧克隆几百行
    let ver = app.prog.as_ref().map(|pr| pr.row_ver()).unwrap_or(0);
    let stale = !matches!(&app.task_rows, Some((v, _)) if *v == ver);
    if stale {
        let rows = app.prog.as_ref().map(|pr| pr.rows()).unwrap_or_default();
        app.task_rows = Some((ver, rows));
    }
    let rows: Vec<Row> = app.task_rows.as_ref().map(|(_, r)| r.clone()).unwrap_or_default();

    let fails = rows.iter().filter(|r| r.state == RowState::Failed).count();
    let active = rows.iter().filter(|r| r.state == RowState::Active).count();

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("文件状态")
                .font(theme::semibold(12.5))
                .color(p.text2),
        );
        ui.label(
            egui::RichText::new(format!("{}
", ""))
                .font(theme::ui(6.0))
                .color(p.text3),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if fails > 0 {
                let on = app.task_only_err;
                let label = format!("只看失败 {fails}");
                let color = if on { p.err } else { p.text3 };
                if widgets::chip_button(ui, p, &label, color, on).clicked() {
                    app.task_only_err = !app.task_only_err;
                }
            }
            let note = if active > 0 {
                format!("{active} 个进行中")
            } else if rows.is_empty() {
                String::new()
            } else {
                format!("{} 项", rows.len())
            };
            if !note.is_empty() {
                ui.label(
                    egui::RichText::new(note)
                        .font(theme::ui(11.0))
                        .color(p.text3),
                );
            }
        });
    });
    ui.add_space(6.0);

    let only = app.task_only_err && fails > 0;
    let shown: Vec<&Row> = rows
        .iter()
        .filter(|r| !only || r.state == RowState::Failed)
        .collect();
    let running = app.running();

    let height = ui.available_height();
    egui::Frame::new()
        .fill(p.surface)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_height(height);
            egui::ScrollArea::vertical()
                .id_salt("task-rows")
                // 运行中始终跟着最新的走：用户关心的是「现在到哪了」
                .stick_to_bottom(running)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if shown.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(if only {
                                "没有失败的文件"
                            } else {
                                "等待文件清单…"
                            })
                            .font(theme::ui(12.0))
                            .color(p.text3),
                        );
                    }
                    let t = ui.input(|i| i.time) as f32;
                    for r in &shown {
                        row(ui, p, r, t);
                    }
                    ui.add_space(2.0);
                });
        });
}

const ROW_H: f32 = 26.0;

fn row(ui: &mut egui::Ui, p: &Pal, r: &Row, t: f32) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::hover());
    let painter = ui.painter().clone();

    if resp.hovered() {
        painter.rect_filled(
            rect.expand2(Vec2::new(6.0, 0.0)),
            CornerRadius::same(7),
            p.hover,
        );
    }

    // 左：状态字形
    let cx = Pos2::new(rect.left() + 12.0, rect.center().y);
    match r.state {
        RowState::Done => widgets::icon(&painter, cx, 13.0, Ic::Check, p.ok, 2.2, p.surface),
        RowState::Failed => widgets::icon(&painter, cx, 13.0, Ic::Warn, p.err, 2.1, p.surface),
        RowState::Active => spinner(&painter, cx, t, p.accent),
        RowState::Skipped => {
            painter.line_segment(
                [
                    Pos2::new(cx.x - 4.0, cx.y),
                    Pos2::new(cx.x + 4.0, cx.y),
                ],
                Stroke::new(2.0, p.text3),
            );
        }
        RowState::Queued => widgets::icon(&painter, cx, 12.0, Ic::File, p.text3, 1.9, p.surface),
    }

    // 右：大小
    let size = if r.size > 0 && !r.state.finished() {
        widgets::human_bytes(r.size)
    } else if r.size > 0 {
        widgets::human_bytes(r.size)
    } else {
        String::new()
    };
    let mut right_w = 0.0;
    if !size.is_empty() {
        let galley = ui.fonts(|f| {
            f.layout_no_wrap(size.clone(), theme::mono(10.5), p.text3)
        });
        right_w = galley.size().x + 10.0;
        painter.galley(
            Pos2::new(rect.right() - galley.size().x - 8.0, rect.center().y - galley.size().y / 2.0),
            galley,
            p.text3,
        );
    }

    // 中：文件名（失败时把原因缀在后面）
    let name_w = rect.width() - 26.0 - right_w;
    let (text, color) = match r.state {
        RowState::Failed => (format!("{}　{}", r.name, r.note), p.err),
        RowState::Skipped => (
            if r.note.is_empty() {
                r.name.clone()
            } else {
                format!("{}　{}", r.name, r.note)
            },
            p.text3,
        ),
        RowState::Queued => (r.name.clone(), p.text3),
        _ => (r.name.clone(), p.text2),
    };
    let font = theme::ui(12.0);
    let shown = widgets::ellipsize(ui, &text, &font, name_w.max(40.0));
    painter.text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        color,
    );
    if resp.hovered() {
        resp.on_hover_text(&text);
    }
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
    egui::TopBottomPanel::bottom("task-foot")
        .exact_height(FOOT_H)
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(egui::Margin {
                    left: PAD as i8,
                    right: PAD as i8,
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
            ui.add_space(12.0);

            let running = app.running();
            ui.horizontal(|ui| {
                // 左：已用时间 / 结果摘要
                let left = match (&app.prog, running) {
                    (Some(pr), true) => format!(
                        "已用 {}　·　{} 线程",
                        widgets::human_time(pr.elapsed()),
                        app.threads
                    ),
                    _ => app
                        .last
                        .as_ref()
                        .map(|s| format!("共 {} 个文件　·　耗时 {:.1}s", s.files, s.seconds))
                        .unwrap_or_default(),
                };
                if !left.is_empty() {
                    ui.label(
                        egui::RichText::new(left)
                            .font(theme::mono(11.0))
                            .color(p.text3),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if running {
                        if widgets::button(ui, p, "取消", None, false, true, 32.0).clicked() {
                            if let Some(j) = &app.job {
                                j.cancel();
                            }
                            if let Some(pr) = &app.prog {
                                pr.set_phase("正在取消…");
                            }
                        }
                    } else {
                        if widgets::button(ui, p, "关闭", None, false, true, 32.0).clicked() {
                            app.task_open = false;
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        // 只在本次任务正常结束时才有「它解出来的那个目录」可开；
                        // 失败或取消后 last 留的是上一次的结果，不能指过去
                        if app.last_ok
                            && app.last.is_some()
                            && widgets::button(ui, p, "打开文件夹", Some(Ic::Folder), true, true, 32.0)
                                .clicked()
                        {
                            sysdlg::reveal_dir(&app.open_target());
                        }
                    }
                });
            });
        });
}
