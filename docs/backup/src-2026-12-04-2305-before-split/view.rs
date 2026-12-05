//! 界面层（重写版）：按 design/gen.py 的设计稿坐标 1:1 落地。
//!
//! 结构：标题栏 44 + 标签栏 48 + 页面（内容区 1000 宽，顶部 100）+ 状态行 30。
//! 页面内全部绝对定位，滚动只在「文件列表 / 归档内容」这类不定长区域里发生。

use std::time::Instant;

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::{self, Format};
use crate::layout::{
    Btn, Sk, BODY_DY, GAP, LINE, LINE_S, PAD_X, TAIL_DY, TITLE_DY, DW,
};
use crate::preview;
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{App, Page, PendingPick};

const TITLE_H: f32 = 44.0;
const TAB_H: f32 = 48.0;
/// 页面内容的总高度：设计稿最底一行在 688 附近，留 12 余量
const PAGE_H: f32 = 700.0;
/// 内容不足一屏的静态页，整块最多往下挪这么多（再大的窗口宁可底下留白，
/// 也不让标题飘到页面中间）
const CENTER_MAX: f32 = 160.0;

// ---------------------------------------------------------------------------
// 骨架
// ---------------------------------------------------------------------------

pub fn shell(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal();
    titlebar(app, ctx, &pal);
    tabbar(app, ctx, &pal);
    dock(app, ctx, &pal);

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(pal.bg))
        .show(ctx, |ui| {
            let avail = ui.available_width();
            let k = ((avail - 48.0) / DW).clamp(0.55, 1.0);
            let w = DW * k;
            let pad = ((avail - w) / 2.0).max(0.0);
            // 页面可视区的高度：内容比它短时，页面底部会空出一块
            let view_h = (ui.available_height() - 8.0).max(0.0);
            egui::ScrollArea::vertical()
                .id_salt(("page", app.page_key()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(pad);
                        // 压缩 / 解压页有列表卡，富余的高度补给列表（见 `spare`），页面顶对齐；
                        // 其余页面没有可伸缩的东西，内容不足一屏时整块上下居中。
                        // 用上一帧量到的高度：静态页的高度只随数据变，差一帧看不出来。
                        let natural = app.ui.page_h;
                        let dy = if matches!(app.ui.page, Page::Compress | Page::Extract)
                            || natural <= 0.0
                            || !view_h.is_finite()
                        {
                            0.0
                        } else {
                            ((view_h - natural) / 2.0).clamp(0.0, CENTER_MAX)
                        };
                        // 可滚范围 = 内容高度与可视高度取大；窗口比 700 矮时以可视高度为准，
                        // 不再滚过头露出底下一截空白
                        let ph = natural.max(view_h.min(PAGE_H));
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(w, ph), Sense::hover());
                        let t = app.page_anim();
                        ui.set_opacity(t);
                        let mut sk = Sk::new(
                            ui,
                            &pal,
                            rect.min + Vec2::new(0.0, (1.0 - t) * 6.0 + dy),
                            k,
                        );
                        sk.avail_h = view_h;
                        page(app, &mut sk);
                    });
                });
        });

    // 覆盖层：弹窗 → 轻提示 → 拖拽。
    // 注意这里只有「主窗口自己的」弹窗；任务进行中的决策（同名冲突、补输密码）
    // 画在任务窗口里，见 `task_modals`。两类弹窗的 ctx 不能混，混了就盖错窗口。
    pw_add_modal(app, ctx, &pal);
    pw_pick_modal(app, ctx, &pal);
    close_confirm_modal(app, ctx, &pal);
    // 兜底：任务窗口被关掉而决策还挂着时，仍然要有人来问，
    // 否则后台线程在闸门上永远等不到回答。
    if !app.taskwin.open {
        pw_ask_modal(app, ctx, &pal);
        conflict_modal(app, ctx, &pal);
    }
    if let Some((msg, t0, err)) = app.ui.toast.clone() {
        if !app.ui.toast_task || !app.taskwin.open {
            toast(ctx, &pal, &msg, err, t0);
        }
    }
    drop_overlay(app, ctx, &pal);
}

/// 任务窗口的覆盖层：只放「任务卡住、等用户拍板」的那几件。
///
/// 这些弹窗先前画在主窗口，而用户眼睛盯着任务窗口：任务卡在「等待确认同名文件 0%」，
/// 该点的按钮却在另一个窗口背后。归属改到任务窗口后，遮罩也只盖任务窗口，
/// 主窗口仍然可以操作。
pub(crate) fn task_modals(app: &mut App, ctx: &egui::Context, p: &Pal) {
    pw_ask_modal(app, ctx, p);
    conflict_modal(app, ctx, p);
    if let Some((msg, t0, err)) = app.ui.toast.clone() {
        if app.ui.toast_task {
            toast(ctx, p, &msg, err, t0);
        }
    }
}

/// 排查用：验证自绘覆盖层能否进入截图。
/// 覆盖层用的 Ui：直接挂到 Foreground 图层。
///
/// 不能用 `egui::Area`——它在首帧的 sizing pass 里会把画笔永久标记为「渐变到透明」，
/// 之后 `set_opacity` 也救不回来，弹窗在自己实现的淡入动画里就整层消失了。
fn overlay_ui(ctx: &egui::Context, id: &str, rect: Rect) -> egui::Ui {
    let lid = egui::LayerId::new(egui::Order::Foreground, egui::Id::new(id));
    let mut ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new((id, "ui")),
        egui::UiBuilder::new().layer_id(lid).max_rect(rect),
    );
    ui.set_clip_rect(rect);
    ui
}

/// 弹窗卡片：只靠卡面底色与 1px 描边分层，不再画落影。
/// 各页返回自己用了多少高度，交给外层 ScrollArea 决定能滚多远。
fn page(app: &mut App, sk: &mut Sk) {
    let h = match app.ui.page {
        Page::Compress => compress(app, sk),
        Page::Extract => extract(app, sk),
        Page::Vault => {
            vault(app, sk);
            PAGE_H
        }
        Page::Engine => {
            engine_page(app, sk);
            PAGE_H
        }
        Page::Integrate => {
            integrate(app, sk);
            PAGE_H
        }
        Page::About => {
            about(app, sk);
            PAGE_H
        }
    };
    app.ui.page_h = h;
}

// ---------------------------------------------------------------------------
// 标题栏
// ---------------------------------------------------------------------------

fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let drag = ui.interact(bar, egui::Id::new("titlebar"), Sense::click_and_drag());
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
            }

            let logo = Rect::from_min_size(
                Pos2::new(bar.left() + 12.0, bar.center().y - 10.0),
                Vec2::splat(20.0),
            );
            super::paint_logo(&ui.painter().clone(), &app.sys.logo, logo);
            ui.painter().text(
                Pos2::new(bar.left() + 38.0, bar.center().y),
                Align2::LEFT_CENTER,
                "MioCompression",
                theme::semibold(12.5),
                p.text2,
            );

            let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            let mut x = bar.right();
            for (id, ic, close) in [
                ("close", Ic::Close, true),
                ("max", if maxed { Ic::WinRestore } else { Ic::WinMax }, false),
                ("min", Ic::WinMin, false),
            ] {
                x -= 46.0;
                let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(46.0, TITLE_H));
                if super::window_button(ui, p, r, ic, close, id) {
                    match id {
                        "close" => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        "max" => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)),
                        _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    }
                }
            }
        });
}

// ---------------------------------------------------------------------------
// 标签栏
// ---------------------------------------------------------------------------

fn tabbar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("tabs")
        .exact_height(TAB_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TAB_H));
            let mut x = bar.left() + 16.0;
            for (pg, label) in [
                (Page::Compress, "压缩"),
                (Page::Extract, "解压"),
                (Page::Vault, "密码库"),
            ] {
                let w = ui
                    .fonts(|f| f.layout_no_wrap(label.into(), theme::ui(13.0), p.text).size().x)
                    + 24.0;
                let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(w, TAB_H));
                if nav_tab(ui, p, r, label, app.ui.page == pg, false) {
                    app.ui.page = pg;
                }
                x += w + 4.0;
            }

            let more_on = matches!(app.ui.page, Page::Engine | Page::Integrate | Page::About);
            let w = ui
                .fonts(|f| f.layout_no_wrap("更多".into(), theme::ui(13.0), p.text).size().x)
                + 24.0
                + 14.0;
            let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(w, TAB_H));
            if nav_tab(ui, p, r, "更多", more_on, true) {
                let key = egui::Id::new("more-open");
                let cur = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
                ui.data_mut(|d| d.insert_temp(key, !cur));
            }
            more_menu(app, ui, p, r);

            // 主题切换：描边方块，30×30
            let tr = Rect::from_min_size(
                Pos2::new(bar.right() - 46.0, bar.center().y - 15.0),
                Vec2::splat(30.0),
            );
            let resp = ui.interact(tr, egui::Id::new("theme-btn"), Sense::click());
            let hov = widgets::anim_bool(ctx, resp.id.with("h"), resp.hovered(), 0.12);
            let fill = theme::mix(p.bg, p.card_alt, hov);
            ui.painter()
                .rect_filled(tr, CornerRadius::same(10), fill);
            ui.painter().rect_stroke(
                tr,
                CornerRadius::same(10),
                Stroke::new(1.0, theme::mix(p.border, p.accent, hov * 0.5)),
                egui::StrokeKind::Inside,
            );
            widgets::icon(
                &ui.painter().clone(),
                tr.center(),
                15.0,
                if app.ui.dark { Ic::Sun } else { Ic::Moon },
                if app.ui.dark { p.text2 } else { p.text2 },
                1.7,
                fill,
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                let next = !app.ui.dark;
                app.fade_to(next, ctx);
                app.ui.prefs.dark = next;
            }
        });
}

fn nav_tab(ui: &mut egui::Ui, p: &Pal, r: Rect, label: &str, on: bool, chev: bool) -> bool {
    let resp = ui.interact(r, egui::Id::new(("tab", label)), Sense::click());
    let t = widgets::anim_bool(ui.ctx(), resp.id.with("s"), on, 0.16);
    let h = widgets::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let painter = ui.painter().clone();
    if h > 0.001 && t < 0.5 {
        painter.rect_filled(
            r.shrink2(Vec2::new(0.0, 8.0)),
            CornerRadius::same(8),
            theme::alpha(p.text3, (20.0 * h) as u8),
        );
    }
    let font = if on {
        theme::semibold(13.0)
    } else {
        theme::ui(13.0)
    };
    let col = theme::mix(theme::mix(p.text2, p.text, h), p.text, t);
    let tw = ui
        .fonts(|f| f.layout_no_wrap(label.into(), font.clone(), p.text).size().x);
    let cx = if chev {
        r.center().x - 6.0
    } else {
        r.center().x
    };
    painter.text(Pos2::new(cx, r.center().y), Align2::CENTER_CENTER, label, font, col);
    if chev {
        widgets::icon(
            &painter,
            Pos2::new(cx + tw * 0.5 + 8.0, r.center().y + 1.0),
            8.0,
            Ic::ChevronDown,
            theme::mix(p.text3, p.text, t),
            1.6,
            p.bg,
        );
    }
    if t > 0.001 {
        let bw = (tw + if chev { 12.0 } else { 0.0 }) * t;
        painter.rect_filled(
            Rect::from_center_size(
                Pos2::new(cx, r.bottom() - 4.0),
                Vec2::new(bw, 2.0),
            ),
            CornerRadius::same(2),
            p.accent,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn more_menu(app: &mut App, ui: &mut egui::Ui, p: &Pal, tab: Rect) {
    let key = egui::Id::new("more-open");
    let mut open = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    if !open {
        return;
    }
    let items = [
        (Page::Engine, "引擎与硬件", Ic::Gear),
        (Page::Integrate, "系统集成", Ic::Layers),
        (Page::About, "关于", Ic::Info),
    ];
    const PW: f32 = 186.0;
    const IH: f32 = 32.0;
    const PAD: f32 = 6.0;
    let menu = Rect::from_min_size(
        Pos2::new(tab.left(), tab.bottom() + 4.0),
        Vec2::new(PW, PAD * 2.0 + IH * items.len() as f32),
    );
    let ctx = ui.ctx().clone();
    let mut hit = None;
    let a = widgets::anim_bool(&ctx, egui::Id::new("more-a"), true, 0.12);
    let mut oui = overlay_ui(&ctx, "more-menu", menu.expand(24.0));
    oui.set_opacity(a);
    let painter = oui.painter().clone();
    painter.rect_filled(menu, CornerRadius::same(12), p.card);
    painter.rect_stroke(
        menu,
        CornerRadius::same(12),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    for (i, (pg, label, ic)) in items.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(menu.left() + PAD, menu.top() + PAD + i as f32 * IH),
            Vec2::new(PW - PAD * 2.0, IH),
        );
        let resp = oui.interact(r, egui::Id::new(("more-item", i)), Sense::click());
        let h = widgets::anim_bool(&ctx, resp.id.with("h"), resp.hovered(), 0.10);
        if h > 0.001 {
            painter.rect_filled(
                r,
                CornerRadius::same(8),
                theme::mix(Color32::TRANSPARENT, p.card_alt, h),
            );
        }
        let on = app.ui.page == *pg;
        widgets::icon(
            &painter,
            Pos2::new(r.left() + 16.0, r.center().y),
            15.0,
            *ic,
            if on { p.accent } else { p.text3 },
            1.7,
            p.card,
        );
        painter.text(
            Pos2::new(r.left() + 32.0, r.center().y),
            Align2::LEFT_CENTER,
            *label,
            theme::ui(12.5),
            if on { p.accent } else { p.text2 },
        );
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            hit = Some(*pg);
        }
    }
    let out = ui.ctx().input(|i| i.pointer.any_click())
        && ui
            .ctx()
            .pointer_latest_pos()
            .map(|pos| !menu.contains(pos) && !tab.contains(pos))
            .unwrap_or(false);
    if let Some(pg) = hit {
        app.ui.page = pg;
        if pg == Page::Integrate {
            app.ui.assoc_cache = None;
        }
        open = false;
    }
    if out {
        open = false;
    }
    ui.data_mut(|d| d.insert_temp(key, open));
}

// ---------------------------------------------------------------------------
// 状态行
// ---------------------------------------------------------------------------

fn dock(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let running = app.running();
    let busy = app.busy();
    egui::TopBottomPanel::bottom("dock")
        .exact_height(30.0)
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(egui::Margin {
                    left: 20,
                    right: 20,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), 30.0));
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width(), 1.0)),
                CornerRadius::ZERO,
                p.divider,
            );
            let time = ui.input(|i| i.time) as f32;
            let a = if running {
                0.55 + 0.45 * (time * 4.0).sin().abs()
            } else {
                1.0
            };
            ui.painter().circle_filled(
                Pos2::new(bar.left() + 3.5, bar.center().y),
                3.5,
                widgets::fade(if running { p.accent } else { p.ok }, a),
            );
            let line = if running {
                app.task.prog
                    .as_ref()
                    .map(|pr| pr.phase())
                    .unwrap_or_else(|| "进行中…".into())
            } else {
                "就绪".into()
            };
            ui.painter().text(
                Pos2::new(bar.left() + 14.0, bar.center().y),
                Align2::LEFT_CENTER,
                line,
                theme::ui(12.0),
                p.text2,
            );

            let mut rx = bar.right();
            let th = format!("{} 线程", app.opt.threads);
            let tw = ui.fonts(|f| f.layout_no_wrap(th.clone(), theme::ui(11.5), p.text3).size().x);
            ui.painter().text(
                Pos2::new(rx, bar.center().y),
                Align2::RIGHT_CENTER,
                &th,
                theme::ui(11.5),
                p.text3,
            );
            rx -= tw + 12.0;

            if busy || app.task.last.is_some() {
                let label = if busy { "查看进度" } else { "查看结果" };
                let bw = ui
                    .fonts(|f| f.layout_no_wrap(label.into(), theme::ui(11.5), p.text2).size().x)
                    + 20.0;
                let r = Rect::from_min_size(
                    Pos2::new(rx - bw, bar.center().y - 10.0),
                    Vec2::new(bw, 20.0),
                );
                let resp = ui.interact(r, egui::Id::new("dock-task"), Sense::click());
                let h = widgets::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
                ui.painter().rect_filled(
                    r,
                    CornerRadius::same(6),
                    theme::mix(Color32::TRANSPARENT, p.card_alt, h),
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    theme::ui(11.5),
                    theme::mix(p.text2, p.text, h),
                );
                if resp.clicked() {
                    app.taskwin.open = true;
                }
                rx -= bw + 12.0;
            }
            if busy {
                if let Some(pr) = &app.task.prog {
                    let s = format!("{}/s", widgets::human_bytes(pr.speed() as u64));
                    ui.painter().text(
                        Pos2::new(rx, bar.center().y),
                        Align2::RIGHT_CENTER,
                        s,
                        theme::mono(11.5),
                        p.accent,
                    );
                }
            } else if let Some(s) = &app.task.last {
                let t = format!(
                    "上次 · {} → {}",
                    widgets::human_bytes(s.in_bytes),
                    widgets::human_bytes(s.out_bytes)
                );
                ui.painter().text(
                    Pos2::new(rx, bar.center().y),
                    Align2::RIGHT_CENTER,
                    t,
                    theme::ui(11.5),
                    p.text3,
                );
            }
        });
}

// ---------------------------------------------------------------------------
// 压缩页
// ---------------------------------------------------------------------------

fn compress(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("压缩", "拖入文件或文件夹，选一种格式，按开始。");

    // 页头按钮：主按钮贴右，副按钮在它左边
    let pw = sk.btn_w("开始压缩", true, Btn::Primary);
    let pr = sk.rect(DW - pw, 0.0, pw, 38.0);
    let en = !app.files.comp_inputs.is_empty() && app.start_blocker().is_none() && !app.busy();
    let resp = sk.button(pr, "开始压缩", Some(Ic::Play), Btn::Primary);
    if resp.clicked() && en {
        app.start(sk.ui.ctx());
    }
    if let Some(why) = app.start_blocker() {
        resp.on_hover_text(why);
    }
    let gw = sk.btn_w("压缩到…", false, Btn::Ghost);
    let gr = sk.rect(DW - pw - 12.0 - gw, 0.0, gw, 38.0);
    if sk.button(gr, "压缩到…", None, Btn::Ghost).clicked() {
        app.pick(PendingPick::BrowseOut);
    }

    // ---- 队列卡：内容不足一屏时，把富余的高度补给它 ----
    // 队列下方的高度是固定的：格式 88 + 算法 132 + 参数 144，ZIP 再加密码卡 96
    let rest = 66.0 + 24.0 + 88.0 + 132.0 + 144.0
        + if app.opt.format == Format::Zip { 96.0 } else { 0.0 };
    let n = app.files.comp_inputs.len();
    let extra = spare(sk, rest + if n == 0 { list_h(0) } else { queue_h(n) });
    let qb = if n == 0 {
        dropcard(app, sk, 66.0, false, extra);
        list_h(0) + extra
    } else {
        queue_card(app, sk, 66.0, false, extra);
        queue_h(n) + extra
    };
    let mut y = 66.0 + qb + 24.0;

    // ---- 输出格式 ----
    let fmt_desc = match app.opt.format {
        Format::Csa => "自研容器 · 分块并行 · 可选校验",
        Format::Zip => "通用兼容 · 多线程压缩 · 可设 AES-256 密码",
        Format::Tar => "仅打包不压缩 · 适合再交给别的工具",
        Format::Raw => "无目录 · 单文件压缩流",
    };
    sk.sec(y, "输出格式", Some((fmt_desc, p.text3)));
    seg_card(app, sk, y + 12.0);
    y += 12.0 + 52.0 + 24.0;

    // ---- 压缩算法 ----
    let tail = format!("{} · 等级 {} · {}", app.opt.algo.label(), app.opt.level, app.opt.algo.desc());
    sk.sec(y, "压缩算法", Some((&tail, p.text3)));
    algo_grid(app, sk, y + 12.0);
    y += 12.0 + 96.0 + 24.0;

    // ---- 参数 / 输出 ----
    param_pane(app, sk, y);
    out_pane(app, sk, y);
    y += 144.0;

    // ---- 压缩密码：只有 ZIP 带标准加密，别的格式不出这张卡 ----
    if app.opt.format == Format::Zip {
        y += 20.0;
        pw_pane(app, sk, y);
        y += 76.0;
    }
    y
}

/// 空态落点：一行高、带图标、整条可点击。
/// 压缩页与解压页共用，和「只有一个文件」时的行高一致。
/// 「选择文件 / 选择文件夹」二选一菜单。
///
/// Windows 的 IFileOpenDialog 只能选文件或选文件夹，不能混选；
/// 两个入口都得给到，否则用户对着文件夹点「打开」只会钻进目录里。
/// 返回 (是否继续保持展开, Some(true)=选了文件夹 / Some(false)=选了文件)。
fn add_pick_menu(
    sk: &mut Sk,
    p: &Pal,
    mr: Rect,
    trigger: Rect,
    row_h: f32,
) -> (bool, Option<bool>) {
    let ctx = sk.ui.ctx().clone();
    let oui = overlay_ui(&ctx, "queue-add-menu", mr.expand(16.0));
    let painter = oui.painter().clone();
    painter.rect_filled(mr, CornerRadius::same(9), p.card);
    painter.rect_stroke(
        mr,
        CornerRadius::same(9),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    let mut chosen: Option<u8> = None;
    for (i, label) in ["选择文件…", "选择文件夹…"].iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(mr.left() + 3.0, mr.top() + 3.0 + i as f32 * (row_h + 2.0)),
            Vec2::new(mr.width() - 6.0, row_h),
        );
        let resp = oui.interact(row, egui::Id::new(("qadd", i)), Sense::click());
        let hv = widgets::anim_bool(&ctx, resp.id.with("h"), resp.hovered(), 0.10);
        if hv > 0.001 {
            painter.rect_filled(
                row,
                CornerRadius::same(6),
                theme::alpha(p.text2, (18.0 * hv) as u8),
            );
        }
        painter.text(
            row.center(),
            Align2::CENTER_CENTER,
            *label,
            theme::ui(12.0),
            if resp.hovered() { p.text } else { p.text2 },
        );
        if resp.clicked() {
            chosen = Some(i as u8);
        }
    }
    // 点菜单外、且不是点刚才那个触发按钮，才收起
    let outside = ctx.input(|i| i.pointer.any_click())
        && ctx
            .pointer_latest_pos()
            .map(|pos| !mr.contains(pos) && !trigger.contains(pos))
            .unwrap_or(false);
    let open = chosen.is_none() && !outside;
    (open, chosen.map(|k| k == 1))
}

/// `extra`：页面富余的高度，整块加进来——空态从一行变成一个更大的落点，文字仍垂直居中。
fn dropcard(app: &mut App, sk: &mut Sk, y: f32, extract: bool, extra: f32) {
    let p = sk.pal.clone();
    let h = list_h(0) + extra;
    let r = sk.rect(0.0, y, DW, h);
    let tint = if p.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 4)
    } else {
        theme::alpha(p.accent, 6)
    };
    sk.fill(r, 12.0, tint);
    dashed(
        &sk.painter(),
        r,
        12.0,
        Stroke::new(
            1.0,
            if p.dark {
                Color32::from_rgb(0x39, 0x40, 0x5A)
            } else {
                Color32::from_rgb(0xC6, 0xD1, 0xE6)
            },
        ),
    );

    let cy = y + h / 2.0;
    let (label, tip, icon) = if extract {
        (
            "拖入压缩包，或点击选择",
            "· 支持 zip / rar / 7z / tar / gz / csa",
            Ic::Archive,
        )
    } else {
        ("拖入文件或文件夹，或点击选择", "· 可选格式与算法，按开始压缩", Ic::File)
    };
    let lf = theme::semibold(12.5);
    let lw = sk.measure(label, &lf);
    let tf = theme::ui(11.5);
    let tw = sk.measure(tip, &tf);
    let total = 20.0 + 10.0 + lw + 8.0 + tw;
    let x0 = (DW - total) / 2.0;
    sk.icon(x0 + 10.0, cy, 19.0, icon, p.text3, 1.7, p.bg);
    sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text);
    sk.text(x0 + 30.0 + lw + 8.0, cy, Align2::LEFT_CENTER, tip, tf, p.text3);
    let hit = sk.ui.interact(r, egui::Id::new("dropcard"), Sense::click());
    if hit.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if extract {
        // 解压只认归档文件，选文件夹没有意义，不弹二选一菜单
        if hit.clicked() {
            app.pick(PendingPick::AddInputs);
        }
    } else {
        let menu_key = egui::Id::new("queue-add-open");
        let pos_key = egui::Id::new("queue-add-pos");
        let mut menu_open = sk.ui.data(|d| d.get_temp::<bool>(menu_key).unwrap_or(false));
        if hit.clicked() {
            menu_open = !menu_open;
            // 只在点开的这一帧取鼠标位置，之后固定住，否则菜单跟着指针跑没法点
            if menu_open {
                let at = sk.ui.ctx().pointer_latest_pos().unwrap_or_else(|| r.center());
                sk.ui.data_mut(|d| d.insert_temp(pos_key, at));
            }
        }
        if menu_open {
            // 位置夹在卡片内部，不能半截露到卡片外
            let mw = sk.w(146.0);
            const MH: f32 = 56.0;
            let pt = sk.ui.data(|d| d.get_temp::<Pos2>(pos_key).unwrap_or_else(|| r.center()));
            let mr = Rect::from_min_size(
                Pos2::new(
                    pt.x.clamp(r.left(), (r.right() - mw).max(r.left())),
                    pt.y.clamp(r.top(), (r.bottom() - MH).max(r.top())),
                ),
                Vec2::new(mw, MH),
            );
            let (open, chosen) = add_pick_menu(sk, &p, mr, r, 24.0);
            menu_open = open;
            if let Some(folder) = chosen {
                app.pick(if folder {
                    PendingPick::AddFolders
                } else {
                    PendingPick::AddInputs
                });
            }
        }
        sk.ui.data_mut(|d| d.insert_temp(menu_key, menu_open));
    }
}

/// 输入队列卡：表头 40（项数 + 添加/清空）+ 列表（内部滚动）
/// `extra`：页面富余的高度，全部给卡内的列表区（表头高度不变），多露几行。
fn queue_card(app: &mut App, sk: &mut Sk, y: f32, extract: bool, extra: f32) {
    let p = sk.pal.clone();
    let files: Vec<std::path::PathBuf> = if extract {
        app.files.ext_inputs.clone()
    } else {
        app.files.comp_inputs.clone()
    };
    let n = files.len();
    let h = queue_h(n) + extra;
    sk.card(0.0, y, DW, h);
    sk.hair(0.0, y + 34.0, DW);
    let total = app.total_input();
    sk.text(
        16.0,
        y + 17.0,
        Align2::LEFT_CENTER,
        format!("{} 项 · {}", n, widgets::human_bytes(total)),
        theme::semibold(12.0),
        p.text2,
    );
    // 右上：清空 / 当前目录 / 添加▾。
    // Windows 的 IFileOpenDialog 只能二选一（文件模式或文件夹模式），没法混选；
    // 所以「添加」弹一个小菜单，别让用户对着文件夹点「打开」却进到目录里面去。
    let menu_key = egui::Id::new("queue-add-open");
    let mut menu_open = sk.ui.data(|d| d.get_temp::<bool>(menu_key).unwrap_or(false));
    let mut add_trigger = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
    let mut right = DW - 12.0;
    for (label, kind) in [("清空", 0u8), ("当前目录", 3), ("添加 ▾", 1)] {
        let f = theme::ui(11.5);
        let bw = sk.measure(label, &f) + 20.0;
        right -= bw;
        let r = sk.rect(right, y + 4.0, bw, 26.0);
        if kind == 1 {
            add_trigger = r;
        }
        let resp = sk.ui.interact(r, egui::Id::new(("q", label)), Sense::click());
        let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        if hv > 0.001 {
            sk.fill(r, 7.0, theme::alpha(p.text2, (24.0 * hv) as u8));
        }
        sk.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            f,
            theme::mix(p.text2, p.text, hv),
        );
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            match kind {
                0 => {
                    app.clear_inputs();
                    menu_open = false;
                }
                1 => menu_open = !menu_open,
                _ => {
                    let dir = std::path::PathBuf::from(&app.opt.out_dir);
                    app.add_inputs(vec![dir]);
                    menu_open = false;
                }
            }
        }
        right -= 2.0;
    }

    if menu_open {
        let mr = sk.rect(DW - 158.0, y + 32.0, 146.0, 68.0);
        let (open, chosen) = add_pick_menu(sk, &p, mr, add_trigger, 30.0);
        menu_open = open;
        if let Some(folder) = chosen {
            app.pick(if folder {
                PendingPick::AddFolders
            } else {
                PendingPick::AddInputs
            });
        }
    }
    sk.ui.data_mut(|d| d.insert_temp(menu_key, menu_open));

    let list = sk.rect(0.0, y + 40.0, DW, h - 40.0);
    let mut remove = None;
    for (i, r) in scroll_rows(sk, list, n, ROW_H, "q-rows") {
        let path = files[i].clone();
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        let is_dir = path.is_dir();
        let size = app.size_of(&path);
        let kind = if is_dir {
            "文件夹".to_string()
        } else {
            path.extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                .map(|e| format!("{e} 文档"))
                .unwrap_or_else(|| "文件".into())
        };
        let sub = format!("{} · {}", kind, path.display());
        let mut s2 = sk.sub(list);
        if prow(&mut s2, &p, r, &name, &sub, size, is_dir, i) {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        app.remove_input(i);
    }
}

// ---- 列表卡（密码库 / 队列 / 归档内容）的统一度量 ----------------------
/// 行高：三张列表卡一致。两行文字 24 + 上下各 10。
const ROW_H: f32 = 44.0;
/// 列表卡上下内边距
const LIST_PAD: f32 = 8.0;
/// 显示上限，超过后卡内滚动
const LIST_MAX: usize = 6;

/// 无表头列表卡的高度。空态与 1 行同高——空态就是一行「带图标的提示行」。
fn list_h(n: usize) -> f32 {
    LIST_PAD * 2.0 + ROW_H * n.clamp(1, LIST_MAX) as f32
}

/// 带表头（40：项数 + 操作）的列表卡高度。
fn queue_h(n: usize) -> f32 {
    40.0 + ROW_H * n.clamp(1, LIST_MAX) as f32 + LIST_PAD
}

/// 内容不足一屏时的富余高度：页面自然高度 `h` 离可视区底部还差多少。
/// 交给列表卡吸收——列表多露几行、空态变成更大的落点，页面底部不再空出一块。
/// 页面已经比可视区高（要滚动）时为 0。
fn spare(sk: &Sk, h: f32) -> f32 {
    (sk.avail_h - h).max(0.0)
}


/// 绝对定位的滚动列表：返回当前应当绘制的行的矩形（已扣掉滚动偏移）。
/// egui 的 ScrollArea 在「先 allocate 再自绘」的组合里会把内容放到错误的 y 上，
/// 这里索性自己算偏移：滚轮、裁剪、滚动条都由我们控制。
fn scroll_rows(
    sk: &mut Sk,
    rect: Rect,
    n: usize,
    row_h: f32,
    id: &str,
) -> Vec<(usize, Rect)> {
    let key = sk.ui.id().with(id);
    let content = n as f32 * row_h;
    let max = (content - rect.height()).max(0.0);
    let mut off = sk
        .ui
        .data(|d| d.get_temp::<f32>(key).unwrap_or(0.0))
        .clamp(0.0, max);
    let hovered = rect.contains(sk.ui.ctx().pointer_latest_pos().unwrap_or(Pos2::ZERO));
    if hovered {
        // 卡内滚轮吃掉事件：滚到底就停住，不会把整页一起带滚。
        // 鼠标移到卡外，事件才落到外层 ScrollArea。
        let dy = sk.ui.input_mut(|i| {
            let dy = i.smooth_scroll_delta.y;
            if dy.abs() > 0.01 {
                i.smooth_scroll_delta = Vec2::ZERO;
            }
            dy
        });
        if dy.abs() > 0.01 {
            off = (off - dy).clamp(0.0, max);
        }
    }
    sk.ui.data_mut(|d| d.insert_temp(key, off));

    let first = (off / row_h).floor() as usize;
    let last = (((off + rect.height()) / row_h).ceil() as usize).min(n);
    let mut out = Vec::with_capacity(last.saturating_sub(first));
    for i in first..last {
        let top = rect.top() + i as f32 * row_h - off;
        out.push((
            i,
            Rect::from_min_size(Pos2::new(rect.left(), top), Vec2::new(rect.width(), row_h)),
        ));
    }

    if max > 0.5 {
        let p = sk.pal;
        let track = Rect::from_min_size(
            Pos2::new(rect.right() - 5.0, rect.top() + 2.0),
            Vec2::new(3.0, rect.height() - 4.0),
        );
        let p3 = sk.sub(rect);
        p3.fill(track, 2.0, theme::alpha(p.text, 12));
        let h = (track.height() * rect.height() / content).max(24.0);
        let t = if max > 0.0 { off / max } else { 0.0 };
        let bar = Rect::from_min_size(
            Pos2::new(track.left(), track.top() + (track.height() - h) * t),
            Vec2::new(3.0, h),
        );
        p3.fill(bar, 2.0, theme::alpha(p.text, 56));
    }
    out
}

/// 队列里的一行：22 方块图标 + 两行文字 + 大小 + 悬停删除
fn prow(sk: &mut Sk, p: &Pal, r: Rect, name: &str, sub: &str, size: u64, is_dir: bool, i: usize) -> bool {
    let resp = sk
        .ui
        .interact(r, egui::Id::new(("prow", i)), Sense::click());
    // 删除钮必须有自己的命中区。挂在整行的 resp 上，点行任意位置都会删，
    // 而且 hover 动画没到阈值时点了还不生效——之前「点了没反应」就是这个。
    let xr = Rect::from_center_size(
        Pos2::new(r.right() - 22.0, r.center().y),
        Vec2::splat(26.0),
    );
    let xresp = sk
        .ui
        .interact(xr, egui::Id::new(("prow-x", i)), Sense::click());
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered() || xresp.hovered(), 0.1);
    let painter = sk.painter();
    if hv > 0.001 {
        painter.rect_filled(
            r.shrink2(Vec2::new(6.0, 2.0)),
            CornerRadius::same(8),
            theme::alpha(p.accent, (22.0 * hv) as u8),
        );
    }
    let ic_r = Rect::from_center_size(Pos2::new(r.left() + 27.0, r.center().y), Vec2::splat(22.0));
    painter.rect_filled(ic_r, CornerRadius::same(6), p.card_alt);
    widgets::icon(
        &painter,
        ic_r.center(),
        13.0,
        if is_dir { Ic::Folder } else { Ic::File },
        if is_dir { p.accent } else { p.text3 },
        1.7,
        p.card_alt,
    );
    let tx = r.left() + 48.0;
    let sz = widgets::human_bytes(size);
    let szf = theme::ui(11.0);
    let szw = sk.measure(&sz, &szf);
    let maxw = (r.right() - 44.0 - tx) / sk.k - szw - 8.0;
    painter.text(
        Pos2::new(tx, r.center().y - 6.5),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, name, &theme::ui(11.5), maxw * sk.k),
        theme::ui(11.5),
        p.text,
    );
    painter.text(
        Pos2::new(tx, r.center().y + 6.5),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, sub, &theme::ui(10.0), maxw * sk.k),
        theme::ui(10.0),
        p.text3,
    );
    painter.text(
        Pos2::new(r.right() - 46.0, r.center().y),
        Align2::RIGHT_CENTER,
        sz,
        szf,
        p.text3,
    );
    if hv > 0.001 {
        let hot = xresp.hovered();
        widgets::icon(
            &painter,
            xr.center(),
            11.0,
            Ic::Close,
            if hot { p.err } else { theme::mix(p.text3, p.err, hv * 0.85) },
            1.4,
            p.card,
        );
    }
    xresp.clicked()
}

/// 输出格式：一整张卡 + 4 个等分分段
fn seg_card(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    let r = sk.rect(0.0, y, DW, 52.0);
    sk.fill(r, 12.0, p.card);
    let items = [
        (Format::Csa, "自研 .csa", "分块并行", Ic::Archive),
        (Format::Zip, "ZIP", "通用兼容", Ic::Zip),
        (Format::Tar, "TAR", "仅打包", Ic::Layers),
        (Format::Raw, "单文件流", "无目录", Ic::Stream),
    ];
    for (i, (f, title, hint, ic)) in items.iter().enumerate() {
        let x = i as f32 * 250.0;
        let sr = sk.rect(x, y, 250.0, 52.0);
        let resp = sk
            .ui
            .interact(sr, egui::Id::new(("seg", i)), Sense::click());
        let on = app.opt.format == *f;
        let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        // 首尾分段必须跟着卡片外圆角走，否则悬停底色会探出直角边
        let cr = CornerRadius {
            nw: if i == 0 { 11 } else { 0 },
            sw: if i == 0 { 11 } else { 0 },
            ne: if i == 3 { 11 } else { 0 },
            se: if i == 3 { 11 } else { 0 },
        };
        if on {
            sk.painter().rect_filled(sr, cr, p.sel);
        } else if hv > 0.001 {
            sk.painter()
                .rect_filled(sr, cr, theme::alpha(p.card_alt, (200.0 * hv) as u8));
        }
        // 段间发丝线
        if i > 0 {
            sk.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(sk.x(x), sk.y(y) + 1.0),
                    Vec2::new(1.0, 50.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
        }
        let (fg, sub) = if on { (p.text, p.text3) } else { (p.text2, p.text3) };
        let icb = Rect::from_center_size(
            Pos2::new(sk.x(x + 28.0), sk.y(y + 26.0)),
            Vec2::splat(24.0),
        );
        // 选中态用实心强调底 + 白字形：半透明蓝底配蓝字形，深色主题下
        // 几乎糊成一个色块（浅色主题反而看得清，所以一直没暴露）。
        sk.fill(
            icb,
            7.0,
            if on {
                p.accent
            } else if p.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 13)
            } else {
                theme::alpha(p.text, 12)
            },
        );
        widgets::icon(
            &sk.painter(),
            icb.center(),
            14.0,
            *ic,
            if on { p.on_accent } else { p.text3 },
            1.7,
            p.card,
        );
        sk.text(x + 50.0, y + 20.0, Align2::LEFT_CENTER, *title, theme::semibold(12.5), fg);
        sk.text(x + 50.0, y + 35.0, Align2::LEFT_CENTER, *hint, theme::ui(10.5), sub);
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.opt.format = *f;
        }
    }
    sk.stroke(r, 12.0, p.border, 1.0);
}

/// 压缩算法：一整张卡 + 4×2 网格，只留发丝线
fn algo_grid(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    let r = sk.rect(0.0, y, DW, 96.0);
    sk.fill(r, 12.0, p.card);
    let algos = crate::engine::algo::Algo::ALL;
    for (i, a) in algos.iter().enumerate() {
        let col = i % 4;
        let row = i / 4;
        let cx = col as f32 * 250.0;
        let cy = y + row as f32 * 48.0;
        let cr = sk.rect(cx, cy, 250.0, 48.0);
        let resp = sk
            .ui
            .interact(cr, egui::Id::new(("acell", i)), Sense::click());
        let on = app.opt.algo == *a;
        let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        // 贴到卡片边缘的格子必须跟着卡片外圆角走：选中填色是直角的，
        // 压到 12px 圆角上会在拐角露出一个尖角。
        let last_row = (algos.len() - 1) / 4 == row;
        let cc = CornerRadius {
            nw: if col == 0 && row == 0 { 11 } else { 0 },
            ne: if col == 3 && row == 0 { 11 } else { 0 },
            sw: if col == 0 && last_row { 11 } else { 0 },
            se: if col == 3 && last_row { 11 } else { 0 },
        };
        if on {
            sk.painter().rect_filled(cr, cc, p.sel);
        } else if hv > 0.001 {
            sk.painter()
                .rect_filled(cr, cc, theme::alpha(p.card_alt, (170.0 * hv) as u8));
        }
        // 分隔线
        if col > 0 {
            sk.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(sk.x(cx), sk.y(cy)),
                    Vec2::new(1.0, 48.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
        }
        if row == 1 {
            sk.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(sk.x(cx), sk.y(cy)),
                    Vec2::new(sk.w(250.0), 1.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
        }
        let name = a.label();
        let cname = a.cname();
        let (sp, ra) = (a.speed() as f32 * 20.0, a.ratio() as f32 * 20.0);
        let fg = if on { p.text } else { p.text2 };
        sk.text(cx + 14.0, cy + 15.0, Align2::LEFT_CENTER, name, theme::semibold(12.5), fg);
        let nw = sk.measure(name, &theme::semibold(12.5));
        sk.text(
            cx + 14.0 + nw + 6.0,
            cy + 16.0,
            Align2::LEFT_CENTER,
            cname,
            theme::ui(10.0),
            if on { p.text3 } else { p.text3 },
        );
        // 两根 3px 指标条
        for (k, (lb, v)) in [("速度", sp), ("压缩", ra)].iter().enumerate() {
            let bx = cx + 14.0 + k as f32 * 118.0;
            sk.text(bx, cy + 32.0, Align2::LEFT_CENTER, *lb, theme::ui(9.0), p.text3);
            let track = Rect::from_min_size(
                Pos2::new(sk.x(bx + 20.0), sk.y(cy + 32.0) - 1.5),
                Vec2::new(sk.w(76.0), 3.0),
            );
            sk.painter().rect_filled(
                track,
                CornerRadius::same(2),
                if p.dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 26)
                } else {
                    theme::alpha(p.text, 20)
                },
            );
            sk.painter().rect_filled(
                Rect::from_min_size(
                    track.min,
                    Vec2::new(track.width() * v / 100.0, 3.0),
                ),
                CornerRadius::same(2),
                if on {
                    p.accent
                } else if p.dark {
                    Color32::from_rgb(0x9E, 0xA4, 0xB6)
                } else {
                    Color32::from_rgb(0x5A, 0x62, 0x78)
                },
            );
        }
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.opt.algo = *a;
            app.opt.level = a.default_level();
        }
    }
    sk.stroke(r, 12.0, p.border, 1.0);
}

fn param_pane(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    sk.card(0.0, y, 490.0, 144.0);
    sk.text(18.0, y + 19.0, Align2::LEFT_CENTER, "压缩参数", theme::ui(11.5), p.text3);

    // 列：30 / 1fr / 20 / 46，间距 10
    let lx = 18.0;
    let tx = 58.0;
    let tw = 328.0;
    let vx = 472.0;

    // 等级
    let (lo, hi) = app.opt.algo.level_range();
    let lv_cy = y + 46.0;
    sk.text(lx, lv_cy, Align2::LEFT_CENTER, "等级", theme::ui(12.0), p.text2);
    let mut lv = app.opt.level;
    let sr = sk.rect(tx, lv_cy - 2.0, tw, 4.0);
    if sk.slider(sr, &mut lv, lo, hi).changed() {
        app.opt.level = lv;
    } else if !app.opt.algo.has_level() {
        app.opt.level = lo;
    }
    sk.text(
        vx - 56.0,
        lv_cy,
        Align2::RIGHT_CENTER,
        if app.opt.algo.has_level() {
            app.opt.level.to_string()
        } else {
            "—".into()
        },
        theme::mono(11.0),
        p.accent,
    );

    // 线程
    let th_cy = y + 82.0;
    sk.text(lx, th_cy, Align2::LEFT_CENTER, "线程", theme::ui(12.0), p.text2);
    let mut th = app.opt.threads as i32;
    let sr = sk.rect(tx, th_cy - 2.0, tw, 4.0);
    if sk.slider(sr, &mut th, 1, app.sys.hw.logical.max(1) as i32).changed() {
        app.opt.threads = th.max(1) as usize;
    }
    sk.text(vx - 56.0, th_cy, Align2::RIGHT_CENTER, app.opt.threads.to_string(), theme::mono(11.0), p.accent);
    let auto = sk.rect(426.0, th_cy - 12.0, 46.0, 24.0);
    if sk.button(auto, "自动", None, Btn::Card).clicked() {
        app.opt.threads = crate::engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
    }

    // 分块 + BLAKE3
    let bl_cy = y + 118.0;
    sk.text(lx, bl_cy, Align2::LEFT_CENTER, "分块", theme::ui(12.0), p.text2);
    let sel = match app.opt.block_mb {
        1 => 0,
        2 => 1,
        4 => 2,
        8 => 3,
        _ => 4,
    };
    if let Some(i) = sk.seg(tx, bl_cy - 14.0, &["1M", "2M", "4M", "8M", "16M"], sel, 34.0, "blk") {
        app.opt.block_mb = [1, 2, 4, 8, 16][i];
    }
    let sw_x = 274.0;
    if sk.switch(sw_x, bl_cy, app.opt.verify).clicked() {
        app.opt.verify = !app.opt.verify;
    }
    sk.text(sw_x + 40.0, bl_cy, Align2::LEFT_CENTER, "BLAKE3", theme::ui(11.5), p.text2);
}

fn out_pane(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    sk.card(510.0, y, 490.0, 144.0);
    sk.text(528.0, y + 19.0, Align2::LEFT_CENTER, "输出", theme::ui(11.5), p.text3);

    let stem = compress_stem(app);
    let name = format!("{stem}.{}", app.opt.format.ext(app.opt.algo));
    let full = app.resolve_out().join(&name);
    let shown = full.display().to_string();
    if sk
        .path_field(528.0, y + 31.0, 454.0, 34.0, Ic::Folder, &shown, false, &["更改"])
        == Some(0)
    {
        app.pick(PendingPick::BrowseOut);
    }

    let cy = y + 88.0;
    if sk.switch(528.0, cy, app.opt.same_dir).clicked() {
        app.opt.same_dir = !app.opt.same_dir;
    }
    sk.text(568.0, cy, Align2::LEFT_CENTER, "存到源目录", theme::ui(11.5), p.text2);
    if sk.switch(672.0, cy, app.opt.open_after).clicked() {
        app.opt.open_after = !app.opt.open_after;
        app.ui.prefs.open_after = app.opt.open_after;
    }
    sk.text(712.0, cy, Align2::LEFT_CENTER, "完成后打开", theme::ui(11.5), p.text2);

    let total = app.total_input();
    let eta = if total == 0 {
        "选好文件后显示预计大小与耗时".to_string()
    } else {
        let out = (total as f64 * 0.62) as u64;
        let secs = total as f64 / (app.opt.threads.max(1) as f64 * 9.0e6);
        format!(
            "压缩后约 {} · 预计 {}",
            widgets::human_bytes(out),
            widgets::human_time(secs)
        )
    };
    sk.text(528.0, y + 116.0, Align2::LEFT_CENTER, eta, theme::ui(11.5), p.text3);
}

/// 压缩密码：密码 + 确认两个框，列位置与解压页「解压密码 / 解压到」对齐。
/// 两次输入不一致时，开始按钮不可点，原因写在悬停提示里（见 `App::start_blocker`）。
fn pw_pane(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    sk.card(0.0, y, DW, 76.0);

    let pw = app.pw.comp_pw.trim();
    let pw2 = app.pw.comp_pw2.trim();
    // 两边都输了才比较：输入到一半不打扰
    let mismatch = !pw.is_empty() && !pw2.is_empty() && pw != pw2;

    sk.text(18.0, y + 24.0, Align2::LEFT_CENTER, "压缩密码", theme::ui(11.5), p.text3);
    sk.text(
        518.0,
        y + 24.0,
        Align2::LEFT_CENTER,
        if mismatch { "两次输入不一致" } else { "确认密码" },
        theme::ui(11.5),
        if mismatch { p.err } else { p.text3 },
    );
    sk.text(
        DW - 18.0,
        y + 24.0,
        Align2::RIGHT_CENTER,
        "留空则不加密 · AES-256",
        theme::ui(11.5),
        p.text3,
    );

    let acts: &[&str] = if app.pw.comp_show_pw { &["隐藏"] } else { &["显示"] };
    if let Some(0) = sk.edit_field(
        18.0,
        y + 37.0,
        484.0,
        34.0,
        Ic::Key,
        &mut app.pw.comp_pw,
        "输入密码",
        app.pw.comp_show_pw,
        acts,
    ) {
        app.pw.comp_show_pw = !app.pw.comp_show_pw;
    }
    sk.edit_field(
        518.0,
        y + 37.0,
        464.0,
        34.0,
        Ic::Key,
        &mut app.pw.comp_pw2,
        "再输一次",
        app.pw.comp_show_pw,
        &[],
    );
}

fn compress_stem(app: &App) -> String {
    match (app.files.comp_inputs.len(), app.files.comp_inputs.first()) {
        (0, _) => "归档".to_string(),
        (1, Some(p0)) if p0.is_file() => engine::archive::base_stem(p0),
        (_, Some(p0)) => p0
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into()),
        _ => "archive".into(),
    }
}

// ---------------------------------------------------------------------------
// 解压页
// ---------------------------------------------------------------------------

fn extract(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("解压", "自动识别格式，安全展开到目标目录。");

    let pw = sk.btn_w("开始解压", true, Btn::Primary);
    let pr = sk.rect(DW - pw, 0.0, pw, 38.0);
    let en = !app.files.ext_inputs.is_empty() && app.start_blocker().is_none() && !app.busy();
    let resp = sk.button(pr, "开始解压", Some(Ic::Play), Btn::Primary);
    if resp.clicked() && en {
        app.start(sk.ui.ctx());
    }
    if let Some(why) = app.start_blocker() {
        resp.on_hover_text(why);
    }
    let gw = sk.btn_w("解压到…", false, Btn::Ghost);
    let gr = sk.rect(DW - pw - 12.0 - gw, 0.0, gw, 38.0);
    if sk.button(gr, "解压到…", None, Btn::Ghost).clicked() {
        app.pick(PendingPick::BrowseOut);
    }

    // 归档内容（先算出来：下面要按它的高度决定两张列表卡怎么分富余空间）
    app.ensure_preview();
    let (files, bytes) = match &app.files.preview {
        Some((_, preview::Preview::List { files, bytes, .. })) => (*files, *bytes),
        _ => (0, 0),
    };

    // ---- 两张列表卡平分富余高度：队列卡（空态时是落点）+ 归档内容 ----
    // 队列与归档内容之外的高度是固定的：66 + 24 + (12 + 24) + (12 + 194) = 332
    let rest = 332.0;
    let n = app.files.ext_inputs.len();
    let q_natural = if n == 0 { list_h(0) } else { queue_h(n) };
    let a_natural = list_h(files);
    let extra = spare(sk, rest + q_natural + a_natural);
    let (q_extra, a_extra) = (extra / 2.0, extra - extra / 2.0);
    let qb = if n == 0 {
        dropcard(app, sk, 66.0, true, q_extra);
        list_h(0) + q_extra
    } else {
        queue_card(app, sk, 66.0, true, q_extra);
        queue_h(n) + q_extra
    };
    let mut y = 66.0 + qb + 24.0;

    let tail = if files == 0 {
        "—".to_string()
    } else {
        format!("共 {} 项 · 解压后 {}", files, widgets::human_bytes(bytes))
    };
    sk.sec(y, "归档内容", Some((&tail, p.text3)));
    y += 12.0;

    let ah = a_natural + a_extra;
    sk.card(0.0, y, DW, ah);
    if app.files.ext_inputs.is_empty() {
        empty_archive(app, sk, y, a_extra);
    } else {
        preview_list(app, sk, y, ah);
    }
    y += ah + 24.0;

    sk.sec(y, "解压设置", None);
    extract_settings(app, sk, y + 12.0);
    y + 12.0 + 194.0
}

/// 归档内容空态：和「只有一个文件」时同样高的一行，带图标、整条可点。
fn empty_archive(app: &mut App, sk: &mut Sk, y: f32, extra: f32) {
    let p = sk.pal.clone();
    let h = list_h(0) + extra;
    let r = sk.rect(0.0, y, DW, h);
    let cy = y + h / 2.0;
    let label = "添加归档后，这里会列出其中的文件";
    let lf = theme::ui(12.5);
    let lw = sk.measure(label, &lf);
    let tip = "· 超过 5000 项时按需加载";
    let tf = theme::ui(11.5);
    let tw = sk.measure(tip, &tf);
    let total = 26.0 + 8.0 + lw + 8.0 + tw;
    let x0 = (DW - total) / 2.0;
    sk.icon(x0 + 11.0, cy, 18.0, Ic::Archive, p.text3, 1.7, p.card);
    sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text2);
    sk.text(x0 + 30.0 + lw + 8.0, cy, Align2::LEFT_CENTER, tip, tf, p.text3);
    let hit = sk.ui.interact(r, egui::Id::new("empty-archive"), Sense::click());
    if hit.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if hit.clicked() {
        app.pick(PendingPick::AddInputs);
    }
}

fn preview_list(app: &mut App, sk: &mut Sk, y: f32, h: f32) {
    let p = sk.pal.clone();
    let mut rows: Vec<(String, String, u64, bool)> = Vec::new();
    let mut note: Option<String> = None;
    match &app.files.preview {
        Some((_, preview::Preview::List { items, .. })) => {
            for it in items.iter().take(400) {
                rows.push((it.name.clone(), String::new(), it.size, it.is_dir));
            }
        }
        Some((_, preview::Preview::Info { lines, note: n })) => {
            for (k, v) in lines {
                rows.push((k.clone(), v.clone(), 0, false));
            }
            note = Some(n.clone());
        }
        Some((_, preview::Preview::Failed(e))) => {
            note = Some(e.clone());
        }
        None => {}
    }

    if let Some(n) = note {
        sk.text(18.0, y + 24.0, Align2::LEFT_CENTER, n, theme::ui(12.0), p.text3);
    }

    let list = sk.rect(0.0, y + LIST_PAD, DW, h - LIST_PAD * 2.0);
    let rects = scroll_rows(sk, list, rows.len(), ROW_H, "pv-rows");
    for (i, r) in rects.iter() {
        let (name, extra, size, is_dir) = &rows[*i];
        let mut s2 = sk.sub(list);
        frow(&mut s2, &p, *r, name, extra, *size, *is_dir);
    }
}

fn frow(sk: &mut Sk, p: &Pal, r: Rect, name: &str, extra: &str, size: u64, is_dir: bool) {
    let resp = sk.ui.interact(r, egui::Id::new(("frow", name)), Sense::hover());
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    let painter = sk.painter();
    if hv > 0.001 {
        painter.rect_filled(
            r,
            CornerRadius::same(8),
            theme::alpha(p.text, (if p.dark { 10.0 } else { 14.0 } * hv) as u8),
        );
    }
    let ic_r = Rect::from_center_size(Pos2::new(r.left() + 32.0, r.center().y), Vec2::splat(28.0));
    painter.rect_filled(ic_r, CornerRadius::same(8), p.card_alt);
    widgets::icon(
        &painter,
        ic_r.center(),
        15.0,
        if is_dir { Ic::Folder } else { Ic::File },
        if is_dir { p.accent } else { p.text3 },
        1.7,
        p.card_alt,
    );
    let sz = if size == 0 {
        String::new()
    } else {
        widgets::human_bytes(size)
    };
    let meta = extra.to_string();
    let max = r.width() - 48.0 - 330.0;
    painter.text(
        Pos2::new(r.left() + 54.0, r.center().y),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, name, &theme::ui(12.5), max),
        theme::ui(12.5),
        p.text,
    );
    painter.text(
        Pos2::new(r.right() - 120.0, r.center().y),
        Align2::RIGHT_CENTER,
        sz,
        theme::mono(11.5),
        p.text3,
    );
    if !meta.is_empty() {
        painter.text(
            Pos2::new(r.right() - 12.0, r.center().y),
            Align2::RIGHT_CENTER,
            widgets::ellipsize(sk.ui, &meta, &theme::ui(11.5), 190.0),
            theme::ui(11.5),
            p.text3,
        );
    }
}

fn extract_settings(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    sk.card(0.0, y, DW, 194.0);

    // 左：密码；右：解压到
    sk.text(18.0, y + 24.0, Align2::LEFT_CENTER, "解压密码", theme::ui(11.5), p.text3);
    let acts: &[&str] = if app.pw.show_pw { &["隐藏", "密码库"] } else { &["显示", "密码库"] };
    let reveal = app.pw.show_pw;
    // 真的能敲：底自己画，输入交给 TextEdit（光标、选区、粘贴、输入法都归它）
    if let Some(i) = sk.edit_field(
        18.0,
        y + 37.0,
        484.0,
        34.0,
        Ic::Key,
        &mut app.pw.password,
        "没有密码就留空",
        reveal,
        acts,
    ) {
        match i {
            0 => app.pw.show_pw = !app.pw.show_pw,
            1 => app.pw.picker = true,
            _ => {}
        }
    }

    sk.text(518.0, y + 24.0, Align2::LEFT_CENTER, "解压到", theme::ui(11.5), p.text3);
    let dest = if app.opt.same_dir {
        "自动：与压缩包同目录".to_string()
    } else {
        app.opt.out_dir.clone()
    };
    if sk.path_field(518.0, y + 37.0, 464.0, 34.0, Ic::Folder, &dest, app.opt.same_dir, &["更改"])
        == Some(0)
    {
        app.pick(PendingPick::BrowseOut);
    }

    sk.hair(18.0, y + 86.0, 964.0);

    let cy = y + 111.0;
    if sk.switch(18.0, cy, app.opt.same_dir).clicked() {
        app.opt.same_dir = !app.opt.same_dir;
    }
    sk.text(58.0, cy, Align2::LEFT_CENTER, "存到源目录", theme::ui(11.5), p.text2);
    if sk.switch(160.0, cy, app.opt.open_after).clicked() {
        app.opt.open_after = !app.opt.open_after;
        app.ui.prefs.open_after = app.opt.open_after;
    }
    sk.text(200.0, cy, Align2::LEFT_CENTER, "完成后打开", theme::ui(11.5), p.text2);
    if sk.switch(300.0, cy, app.pw.save_pw).clicked() {
        app.pw.save_pw = !app.pw.save_pw;
    }
    sk.text(
        340.0,
        cy,
        Align2::LEFT_CENTER,
        "记住密码（存进密码库）",
        theme::ui(11.5),
        p.text2,
    );

    sk.text(
        18.0,
        y + 137.0,
        Align2::LEFT_CENTER,
        "同名文件会逐个询问，可以选覆盖、跳过，或对剩余全部应用。",
        theme::ui(11.5),
        p.text3,
    );
    sk.text(
        18.0,
        y + 156.0,
        Align2::LEFT_CENTER,
        "记住的密码按来源归档去重，可在「密码库」页查看与删除。",
        theme::ui(11.5),
        p.text3,
    );
}

// ---------------------------------------------------------------------------
// 密码库
// ---------------------------------------------------------------------------

fn vault(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("密码库", "解压成功后自动收集；也可以手动保存一次性密码。");

    let bw = sk.btn_w("添加密码", true, Btn::Primary);
    let br = sk.rect(DW - bw, 0.0, bw, 38.0);
    if sk.button(br, "添加密码", Some(Ic::Plus), Btn::Primary).clicked() {
        app.pw.pw_edit = Some(super::PwEdit {
            idx: None,
            pw: String::new(),
            reveal: true,
            error: None,
        });
        app.ui.dlg_t0 = Instant::now();
    }

    let n = app.pw.vault.entries.len();
    let tail = format!("{} 条 · 最多 40 条", n);
    sk.sec(62.0, "常用密码", Some((&tail, p.text3)));
    let ch = list_h(n);
    sk.card(0.0, 86.0, DW, ch);

    let mut act: Option<(usize, u8)> = None;
    if n == 0 {
        // 空态就是一行，和「只有一条密码」时等高：图标 + 提示，整条可点
        let r = sk.rect(0.0, 86.0, DW, ch);
        let cy = 86.0 + ch / 2.0;
        let label = "还没有保存的密码";
        let lf = theme::ui(12.5);
        let lw = sk.measure(label, &lf);
        let tip = "· 解压一次并勾选「记住密码」就会出现在这里";
        let tf = theme::ui(11.5);
        let tw = sk.measure(tip, &tf);
        let total = 26.0 + 8.0 + lw + 8.0 + tw;
        let x0 = (DW - total) / 2.0;
        sk.icon(x0 + 11.0, cy, 18.0, Ic::Key, p.text3, 1.7, p.card);
        sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text2);
        sk.text(x0 + 30.0 + lw + 8.0, cy, Align2::LEFT_CENTER, tip, tf, p.text3);
        let hit = sk.ui.interact(r, egui::Id::new("vault-empty"), Sense::click());
        if hit.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hit.clicked() {
            app.pw.pw_edit = Some(super::PwEdit {
                idx: None,
                pw: String::new(),
                reveal: true,
                error: None,
            });
            app.ui.dlg_t0 = Instant::now();
        }
    } else {
        let list = sk.rect(0.0, 86.0 + LIST_PAD, DW, ch - LIST_PAD * 2.0);
        for (i, r) in scroll_rows(sk, list, n, ROW_H, "v-rows") {
            let e = &app.pw.vault.entries[i];
            // scroll_rows 返回屏幕坐标；sk.text/sk.rect 还会加一次页原点 o.y，
            // 不换回设计坐标的话文字和图标会落到卡片外面。
            let ry = r.top() - sk.o.y;
            let resp = sk.ui.interact(r, egui::Id::new(("vrow", i)), Sense::click());
            let ir = Rect::from_center_size(
                Pos2::new(sk.x(18.0 + 14.0), sk.y(ry + ROW_H / 2.0)),
                Vec2::splat(28.0),
            );
            sk.fill(ir, 8.0, p.card_alt);
            widgets::icon(&sk.painter(), ir.center(), 15.0, Ic::Key, p.text3, 1.7, p.card_alt);

            let reveal = app.pw.vault_reveal.as_deref() == Some(e.password.as_str());
            let shown = if reveal {
                e.password.clone()
            } else {
                "•".repeat(e.password.chars().count().min(14))
            };
            sk.text(48.0, ry + ROW_H / 2.0, Align2::LEFT_CENTER, shown, theme::mono(12.5), if reveal { p.accent } else { p.text2 });

            let src = "解压密码";
            sk.text_clip(250.0, ry + ROW_H / 2.0, 380.0, src, theme::ui(11.5), p.text3);
            let used = if e.uses == 0 {
                "从未".to_string()
            } else {
                format!("{} 次", e.uses)
            };
            sk.text(700.0, ry + ROW_H / 2.0, Align2::RIGHT_CENTER, used, theme::ui(11.5), p.text3);

            // 四个动作：填入 / 显示 / 编辑 / 删除
            let mut rx = 976.0;
            for (k, label) in [(3u8, "删除"), (2, "编辑"), (1, "显示"), (0, "填入")] {
                let (w, txt) = if k == 3 { (26.0, "") } else { (44.0, label) };
                let tr = sk.rect(rx - w, ry + 10.0, w, 24.0);
                let ar = sk.ui.interact(tr, egui::Id::new(("vact", i, k)), Sense::click());
                let ah = widgets::anim_bool(sk.ui.ctx(), ar.id.with("h"), ar.hovered(), 0.1);
                if ah > 0.001 {
                    sk.fill(tr, 6.0, theme::alpha(p.text2, (22.0 * ah) as u8));
                }
                if k == 3 {
                    widgets::icon(
                        &sk.painter(),
                        tr.center(),
                        12.0,
                        Ic::Trash,
                        theme::mix(p.text3, p.err, ah),
                        1.6,
                        p.card,
                    );
                } else {
                    sk.painter().text(
                        tr.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        theme::ui(11.5),
                        theme::mix(p.text2, p.text, ah),
                    );
                }
                if ar.clicked() {
                    act = Some((i, k));
                }
                rx -= w + 2.0;
            }
            if resp.clicked() && act.is_none() {
                act = Some((i, 1));
            }
        }
    }

    // 保存位置说明
    let mut y = 86.0 + ch + 24.0;
    sk.sec(y, "这些密码保存在哪里", Some(("清空密码库", p.err)));
    let wipe = {
        let f = theme::ui(11.5);
        let w = sk.measure("清空密码库", &f);
        let r = sk.rect(DW - w - 4.0, y - 10.0, w + 8.0, 20.0);
        let resp = sk.ui.interact(r, egui::Id::new("vault-wipe"), Sense::click());
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    };

    y += 12.0;
    let info_last = y + BODY_DY + 2.0 * 30.0;
    sk.card_auto(0.0, y, DW, info_last);
    let loc = {
        let mut s = crate::vault::Vault::path().display().to_string();
        if let Ok(ad) = std::env::var("APPDATA") {
            s = s.replace(&ad, "%APPDATA%");
        }
        s
    };
    let row0 = y + BODY_DY;
    for (i, (k, v)) in [
        ("保存位置", loc.as_str()),
        ("保护方式", "字节混淆，不是加密——能挡住随意一瞥，挡不住有意读取。"),
        ("适用场景", "只放解压密码这类一次性信息，不要保存网银与常用账号。"),
    ]
    .iter()
    .enumerate()
    {
        let yy = row0 + i as f32 * 30.0;
        sk.text(18.0, yy, Align2::LEFT_CENTER, *k, theme::ui(11.5), p.text3);
        if i == 0 {
            // 等宽字体的字面中心比 MiSans 低约 1px，手动补回来
            sk.text(106.0, yy - 1.0, Align2::LEFT_CENTER, *v, theme::mono(11.5), p.text2);
        } else {
            sk.text(106.0, yy, Align2::LEFT_CENTER, *v, theme::ui(11.5), p.text2);
        }
    }

    // 明文警告条
    y = info_last + TAIL_DY + 20.0;
    let wr = sk.rect(0.0, y, DW, 44.0);
    sk.fill(wr, 10.0, theme::alpha(p.warn, 20));
    sk.stroke(wr, 10.0, theme::alpha(p.warn, 56), 1.0);
    widgets::icon(
        &sk.painter(),
        Pos2::new(sk.x(24.0), sk.y(y + 22.0)),
        15.0,
        Ic::Warn,
        p.warn,
        1.8,
        p.card,
    );
    sk.text(
        40.0,
        y + 22.0,
        Align2::LEFT_CENTER,
        "密码以明文语义保存，只是做了混淆。共用电脑请勿使用此功能。",
        theme::ui(12.0),
        theme::mix(p.warn, p.text, 0.25),
    );

    y += 44.0 + 24.0;
    sk.sec(y, "自动收集规则", None);
    y += 12.0;
    let rule0 = y + BODY_DY;
    let rule_last = rule0 + 24.0;
    sk.card_auto(0.0, y, DW, rule_last);
    let col_w = (DW - 36.0) / 3.0;
    for (i, (title, body)) in [
        ("什么时候写入", "解压成功后自动加入，失败的密码不会保存。"),
        ("去重", "同一密码只保留一条，重复使用会刷新最近使用时间。"),
        ("上限", "最多 40 条，超出后淘汰最久未使用的那条。"),
    ]
    .iter()
    .enumerate()
    {
        let x = 18.0 + i as f32 * col_w;
        sk.text(x, rule0, Align2::LEFT_CENTER, *title, theme::ui(12.0), p.text2);
        sk.text(x, rule0 + 24.0, Align2::LEFT_CENTER, *body, theme::ui(11.5), p.text3);
    }

    if wipe {
        app.pw.vault.clear();
        app.pw.vault_reveal = None;
        app.toast("密码库已清空", false);
    }
    if let Some((i, k)) = act {
        if let Some(e) = app.pw.vault.entries.get(i).cloned() {
            match k {
                0 => {
                    app.pw.password = e.password.clone();
                    app.pw.vault.touch(&e.password);
                    app.ui.page = Page::Extract;
                    app.toast("已填入解压页的密码框", false);
                }
                1 => {
                    app.pw.vault_reveal = if app.pw.vault_reveal.as_deref() == Some(e.password.as_str()) {
                        None
                    } else {
                        Some(e.password.clone())
                    };
                }
                2 => {
                    app.pw.pw_edit = Some(super::PwEdit {
                        idx: Some(i),
                        pw: e.password.clone(),
                        reveal: true,
                        error: None,
                    });
                    app.ui.dlg_t0 = Instant::now();
                }
                _ => {
                    app.pw.vault.remove(&e.password);
                    if app.pw.vault_reveal.as_deref() == Some(e.password.as_str()) {
                        app.pw.vault_reveal = None;
                    }
                    app.toast("已删除 1 条密码", false);
                }
            }
        }
    }
    rule_last + TAIL_DY
}

// ---------------------------------------------------------------------------
// 引擎与硬件
// ---------------------------------------------------------------------------

fn engine_page(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("引擎与硬件", "这台机器实际能跑多快，取决于下面这些数字。");

    // ---- 处理器 ----
    let y = 62.0;
    let t1 = y + TITLE_DY;
    let model = t1 + 24.0;
    let num = model + 36.0;
    let lbl = num + 20.0;
    let isa = lbl + 34.0;
    sk.card_auto(0.0, y, 612.0, isa);
    sk.text(PAD_X, t1, Align2::LEFT_CENTER, "处理器", theme::semibold(13.0), p.text);
    // 胶囊与标题共用一条中线，左缘跟在标题宽度后面
    let tw = sk.measure("处理器", &theme::semibold(13.0));
    let chip = app.sys.hw.accel_summary();
    chip_pill(sk, PAD_X + tw + 12.0, t1, &chip, p.accent, theme::alpha(p.accent, 30));
    sk.text_clip(PAD_X, model, 576.0, &app.sys.hw.model, theme::ui(11.5), p.text3);

    let ram = app.sys.ram_gb
        .map(|g| format!("{g:.0}"))
        .unwrap_or_else(|| "—".into());
    let os_short = {
        let n = app.sys.os_label.chars().count();
        if n > 12 {
            format!("{}…", app.sys.os_label.chars().take(12).collect::<String>())
        } else {
            app.sys.os_label.clone()
        }
    };
    let specs = [
        (format!("{}", app.sys.hw.physical), "物理核心", Ic::Cpu),
        (format!("{}", app.sys.hw.logical), "逻辑处理器", Ic::Layers),
        (ram, "物理内存 GB", Ic::Drive),
        (os_short, "操作系统", Ic::Desktop),
    ];
    for (i, (v, k, ic)) in specs.iter().enumerate() {
        let x = PAD_X + i as f32 * 146.0;
        let f = if i == 3 {
            theme::semibold(13.0)
        } else {
            theme::semibold(18.0)
        };
        sk.text_clip(x, num, 136.0, v, f, p.text);
        // 标签行左侧一个 13 号图标，四个标签统一从 x+18 起排
        sk.icon(x + 7.0, lbl, 13.0, *ic, p.text3, 1.6, p.card);
        sk.text(x + 20.0, lbl, Align2::LEFT_CENTER, *k, theme::ui(11.5), p.text3);
    }
    sk.text(PAD_X, isa, Align2::LEFT_CENTER, "指令集", theme::ui(11.5), p.text3);
    let mut cx = PAD_X + sk.measure("指令集", &theme::ui(11.5)) + 12.0;
    for isa_name in ["AVX2", "AVX-512", "SHA-NI", "BMI2", "AES-NI"] {
        let w = chip_pill(sk, cx, isa, isa_name, p.accent, theme::alpha(p.accent, 30));
        cx += w + 6.0;
    }

    // ---- 硬件加速 ----
    let y2 = isa + TAIL_DY + 16.0;
    let t2 = y2 + TITLE_DY;
    let r1 = t2 + 38.0;
    let r2 = r1 + 34.0;
    sk.card_auto(0.0, y2, 612.0, r2);
    sk.text(PAD_X, t2, Align2::LEFT_CENTER, "硬件加速", theme::semibold(13.0), p.text);
    let tw = sk.measure("硬件加速", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t2, "运行时探测", p.text3, p.card_alt);
    sk.hair(PAD_X, t2 + 20.0, 576.0);
    for (i, (k, v, tag, ok)) in [
        ("BLAKE3 校验", "AVX-512 向量化 + rayon 分片", "生效", true),
        ("解码派发", "多后端并行", &format!("{} 线程", app.opt.threads), true),
    ]
    .iter()
    .enumerate()
    {
        let yy = if i == 0 { r1 } else { r2 };
        sk.text(PAD_X, yy, Align2::LEFT_CENTER, *k, theme::ui(12.0), p.text2);
        sk.text(168.0, yy, Align2::LEFT_CENTER, *v, theme::mono(11.5), p.text3);
        let (c, bg) = if *ok { (p.ok, theme::alpha(p.ok, 30)) } else { (p.text3, p.card_alt) };
        let w = sk.measure(tag, &theme::ui(11.0)) + 16.0;
        chip_pill(sk, 594.0 - w, yy, tag, c, bg);
    }

    // ---- 默认参数 ----
    let y3 = r2 + TAIL_DY + 16.0;
    let t3 = y3 + TITLE_DY;
    let p1 = t3 + 42.0;
    let p3 = p1 + 62.0;
    sk.card_auto(0.0, y3, 612.0, p3);
    sk.text(PAD_X, t3, Align2::LEFT_CENTER, "默认参数", theme::semibold(13.0), p.text);
    let tw = sk.measure("默认参数", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t3, "每次任务可在压缩页调整", p.text3, p.card_alt);
    for (i, (k, v, rt, col)) in [
        ("线程", "物理核心数 · 自动", app.opt.threads.to_string(), p.text2),
        ("分块大小", "吞吐与内存的平衡点", format!("{} MB", app.opt.block_mb), p.text2),
        ("BLAKE3 校验", "压缩完成后校验一遍", if app.opt.verify { "开".into() } else { "关".into() }, if app.opt.verify { p.ok } else { p.text3 }),
    ]
    .iter()
    .enumerate()
    {
        let yy = p1 + i as f32 * 31.0;
        if i < 2 {
            sk.hair(PAD_X, yy + 15.0, 576.0);
        }
        sk.text(PAD_X, yy, Align2::LEFT_CENTER, *k, theme::ui(12.0), p.text2);
        sk.text(150.0, yy, Align2::LEFT_CENTER, *v, theme::mono(11.5), p.text3);
        sk.text(594.0, yy, Align2::RIGHT_CENTER, rt.as_str(), theme::mono(11.5), *col);
    }

    // ---- 算法与后端 ----
    let rx = 628.0;
    let t4 = 62.0 + TITLE_DY;
    let sub4 = t4 + 24.0;
    let h1 = sub4 + 24.0;
    let h8 = h1 + 7.0 * 34.0;
    sk.card_auto(rx, 62.0, 372.0, h8);
    sk.text(rx + PAD_X, t4, Align2::LEFT_CENTER, "算法与后端", theme::semibold(13.0), p.text);
    sk.text(rx + PAD_X, sub4, Align2::LEFT_CENTER, "等级区间 · 实现库 · 原生多线程 · 速度 / 压缩率", theme::ui(11.5), p.text3);
    let algos = crate::engine::algo::Algo::ALL;
    let rows: Vec<(&str, String, &str, &str, f32, f32)> = algos
        .iter()
        .map(|a| {
            let (lo, hi) = a.level_range();
            let lv = if lo == hi {
                "—".to_string()
            } else {
                format!("{lo}–{hi}")
            };
            (
                a.label(),
                lv,
                a.backend(),
                if a.native_mt() { "原生" } else { "—" },
                a.speed() as f32 * 20.0,
                a.ratio() as f32 * 20.0,
            )
        })
        .collect();
    for (i, (n, lv, be, mt, sp, ra)) in rows.iter().enumerate() {
        let yy = h1 + i as f32 * 34.0;
        if i < 7 {
            sk.hair(rx + PAD_X, yy + 17.0, 336.0);
        }
        sk.text(rx + PAD_X, yy, Align2::LEFT_CENTER, *n, theme::ui(12.0), p.text);
        sk.text(rx + 116.0, yy, Align2::LEFT_CENTER, lv, theme::mono(11.0), p.text3);
        sk.text_clip(rx + 158.0, yy, 66.0, be, theme::ui(11.0), p.text3);
        sk.text(
            rx + 230.0,
            yy,
            Align2::LEFT_CENTER,
            *mt,
            theme::ui(10.5),
            if *mt == "—" { p.text3 } else { p.ok },
        );
        for (k, v) in [(0.0, *sp), (42.0, *ra)] {
            let base = Rect::from_min_size(
                Pos2::new(sk.x(rx + 266.0 + k), sk.y(yy) - 2.0),
                Vec2::new(38.0, 4.0),
            );
            sk.fill(base, 2.0, p.card_alt);
            sk.painter().rect_filled(
                Rect::from_min_size(base.min, Vec2::new(38.0 * v / 100.0, 4.0)),
                CornerRadius::same(2),
                if p.dark {
                    Color32::from_rgb(0x96, 0x9C, 0xAC)
                } else {
                    Color32::from_rgb(0x6A, 0x72, 0x88)
                },
            );
        }
    }

    // ---- 外观 ----
    let y5 = h8 + TAIL_DY + 16.0;
    let t5 = y5 + TITLE_DY;
    let seg_top = t5 + 24.0;
    sk.card_auto(rx, y5, 372.0, seg_top + 28.0);
    sk.text(rx + PAD_X, t5, Align2::LEFT_CENTER, "外观", theme::semibold(13.0), p.text);
    let seg_r = sk.rect(rx + PAD_X, seg_top, 132.0, 28.0);
    sk.fill(seg_r, 8.0, p.card_alt);
    for (i, lb) in ["浅色", "深色"].iter().enumerate() {
        let on = (i == 0) == !app.ui.dark;
        let cr = Rect::from_min_size(
            Pos2::new(seg_r.left() + 2.0 + i as f32 * sk.w(64.0), seg_r.top() + 2.0),
            Vec2::new(sk.w(64.0), 24.0),
        );
        if on {
            sk.fill(cr, 6.0, p.sel);
        }
        let resp = sk.ui.interact(cr, egui::Id::new(("thm", i)), Sense::click());
        sk.painter().text(
            cr.center(),
            Align2::CENTER_CENTER,
            *lb,
            theme::ui(11.5),
            if on { p.text } else { p.text3 },
        );
        if resp.clicked() && !on {
            let next = i == 1;
            app.fade_to(next, sk.ui.ctx());
            app.ui.prefs.dark = next;
        }
    }
    sk.text(rx + 372.0 - PAD_X, seg_top + 14.0, Align2::RIGHT_CENTER, "标题栏与内容同色", theme::ui(11.5), p.text3);

    // ---- 底部三栏 ----
    let col_bottom = (p3 + TAIL_DY).max(seg_top + 28.0 + TAIL_DY) + 16.0;
    let b1 = col_bottom + 22.0;
    let b3 = b1 + 42.0;
    sk.card_auto(0.0, col_bottom, DW, b3);
    for (i, (t, l1, l2)) in [
        ("指令集", "启动时按 CPUID 探测一次；有 AVX-512 时校验走 512 位路径，", "没有则回落到 AVX2 / 标量。"),
        ("线程", "默认取物理核心数；超过核心数时收益递减，", "只在 I/O 等待多的场景有意义。"),
        ("分块", "块越大压缩率越高、并行粒度越粗；", "4 MB 是吞吐与内存占用的平衡点。"),
    ]
    .iter()
    .enumerate()
    {
        let x = PAD_X + i as f32 * 326.0;
        sk.text(x, b1, Align2::LEFT_CENTER, *t, theme::ui(12.0), p.text2);
        sk.text(x, b1 + 22.0, Align2::LEFT_CENTER, *l1, theme::ui(11.0), p.text3);
        sk.text(x, b1 + 38.0, Align2::LEFT_CENTER, *l2, theme::ui(11.0), p.text3);
    }

    b3 + TAIL_DY
}

/// 小药丸标签，返回宽度
fn chip_pill(sk: &Sk, x: f32, cy: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    let f = theme::ui(11.0);
    let w = sk.measure(text, &f) + 16.0;
    let r = sk.rect(x, cy - 10.0, w, 20.0);
    sk.fill(r, 6.0, bg);
    sk.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, f, fg);
    w
}

// ---------------------------------------------------------------------------
// 系统集成
// ---------------------------------------------------------------------------

fn integrate(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("系统集成", "把 MioCompression 接进资源管理器的右键与「打开方式」。");

    poll_assoc(app, sk.ui.ctx());
    let (state, count) = app
        .ui
        .assoc_cache
        .map(|(s, c, _)| (s, c))
        .unwrap_or((crate::assoc::State::None, 0));
    let menu_ok = crate::menu::installed();
    let menu_ready = crate::menu::available();

    let mut do_register = false;
    let mut do_unregister = false;
    let mut open_settings = false;
    let mut menu_install = false;
    let mut menu_uninstall = false;
    // 注册 / 移除在后台跑的那几秒：按钮先按住，免得重复排队
    let assoc_busy = app.ui.assoc_job.is_some();

    // 文件关联
    let lw = 640.0;
    let y1 = 62.0;
    let t1 = y1 + TITLE_DY;
    let d1 = t1 + 24.0;
    let d2 = d1 + LINE;
    let bcy = d2 + GAP + 16.0;
    let chk = bcy + 32.0;
    sk.card_auto(0.0, y1, lw, chk);

    sk.text(PAD_X, t1, Align2::LEFT_CENTER, "文件关联与图标", theme::semibold(13.0), p.text);
    let (txt, col) = match state {
        crate::assoc::State::Ok => (format!("已启用 · {count}/12"), p.ok),
        crate::assoc::State::Stale => ("图标文件丢失，需修复".into(), p.warn),
        crate::assoc::State::None => ("未启用".into(), p.text3),
    };
    let tw = sk.measure("文件关联与图标", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t1, &txt, col, theme::alpha(col, 30));

    sk.text(PAD_X, d1, Align2::LEFT_CENTER, "启用后，MioCompression 会出现在「打开方式」候选列表里，并接管 .csa 的默认打开方式；", theme::ui(12.5), p.text2);
    sk.text(PAD_X, d2, Align2::LEFT_CENTER, "同时可以把 12 种格式的图标换成 MioCompression 的配色版本。", theme::ui(12.5), p.text2);

    let mut bx = PAD_X;
    let w1 = sk.btn_w("启用 / 修复", true, Btn::Primary);
    let r1 = sk.button(
        sk.rect(bx, bcy - 16.0, w1, 32.0),
        "启用 / 修复",
        Some(Ic::Check),
        Btn::Primary,
    );
    if r1.clicked() && !assoc_busy {
        do_register = true;
    }
    if assoc_busy {
        r1.on_hover_text("上一次操作还没结束，请稍候");
    }
    bx += w1 + 8.0;
    let w2 = sk.btn_w("移除关联", true, Btn::Ghost);
    if sk
        .button(
            sk.rect(bx, bcy - 16.0, w2, 32.0),
            "移除关联",
            Some(Ic::Trash),
            Btn::Ghost,
        )
        .clicked()
        && !assoc_busy
    {
        do_unregister = true;
    }
    bx += w2 + 8.0;
    let w3 = sk.btn_w("默认应用设置", true, Btn::Ghost);
    if sk.button(sk.rect(bx, bcy - 16.0, w3, 32.0), "默认应用设置", Some(Ic::Gear), Btn::Ghost).clicked() {
        open_settings = true;
    }

    if sk.check(PAD_X, chk, app.ui.paint_icons).clicked() {
        app.ui.paint_icons = !app.ui.paint_icons;
    }
    sk.text(44.0, chk, Align2::LEFT_CENTER, "同时接管这 12 种格式的图标（即使默认程序还不是它）", theme::ui(12.0), p.text2);

    // 右键菜单
    let y2 = chk + TAIL_DY + 16.0;
    let t2 = y2 + TITLE_DY;
    let e1 = t2 + 24.0;
    let e3 = e1 + 2.0 * LINE;
    let b2 = e3 + GAP + 16.0;
    let n2 = b2 + 16.0 + GAP + 11.0;
    sk.card_auto(0.0, y2, lw, n2);

    sk.text(PAD_X, t2, Align2::LEFT_CENTER, "资源管理器右键菜单", theme::semibold(13.0), p.text);
    let (mtxt, mcol) = if menu_ok {
        ("已安装", p.ok)
    } else if menu_ready {
        ("可安装", p.text3)
    } else {
        ("组件缺失", p.warn)
    };
    let tw = sk.measure("资源管理器右键菜单", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t2, mtxt, mcol, theme::alpha(mcol, 30));
    sk.text(PAD_X, e1, Align2::LEFT_CENTER, "文件或文件夹右键 → 「使用 MioCompression 压缩」；压缩包右键 → 「打开（解压）」。", theme::ui(12.5), p.text2);
    sk.text(PAD_X, e1 + LINE, Align2::LEFT_CENTER, "用 Win11 稀疏包 + IExplorerCommand 实现，出现在新版右键菜单和「应用扩展」设置里。", theme::ui(12.5), p.text2);
    sk.text(PAD_X, e3, Align2::LEFT_CENTER, "COM 组件跑在代理进程，DLL 用版本化文件名，不会再拖垮资源管理器。", theme::ui(12.5), p.text2);

    let m1 = sk.btn_w("安装右键菜单", true, Btn::Primary);
    if sk.button(sk.rect(PAD_X, b2 - 16.0, m1, 32.0), "安装右键菜单", Some(Ic::Layers), Btn::Primary).clicked() {
        menu_install = true;
    }
    let m2 = sk.btn_w("卸载", true, Btn::Ghost);
    if sk.button(sk.rect(PAD_X + m1 + 8.0, b2 - 16.0, m2, 32.0), "卸载", Some(Ic::Trash), Btn::Ghost).clicked() {
        menu_uninstall = true;
    }
    sk.text(PAD_X, n2, Align2::LEFT_CENTER, "安装 / 卸载只作用于当前用户，不需要管理员；菜单未刷新时重启资源管理器即可。", theme::ui(11.5), p.text3);

    // 右侧状态
    let rx = 660.0;
    let r1t = y1 + TITLE_DY;
    let r1_1 = r1t + 24.0;
    let r1_4 = r1_1 + 3.0 * 24.0;
    sk.card_auto(rx, y1, 340.0, r1_4);
    sk.text(rx + PAD_X, r1t, Align2::LEFT_CENTER, "当前状态", theme::semibold(13.0), p.text);
    for (i, (label, val, col)) in [
        ("格式关联", format!("{count}/12"), if state == crate::assoc::State::Ok { p.ok } else { p.warn }),
        ("右键菜单", if menu_ok { "已注册".into() } else { "未安装".into() }, if menu_ok { p.ok } else { p.text3 }),
        ("菜单方式", "稀疏包 · 新菜单".into(), p.ok),
        ("图标接管", if app.ui.paint_icons { "已勾选".into() } else { "未勾选".into() }, if app.ui.paint_icons { p.ok } else { p.warn }),
    ]
    .iter()
    .enumerate()
    {
        let yy = r1_1 + i as f32 * 24.0;
        sk.painter()
            .circle_filled(Pos2::new(sk.x(rx + PAD_X + 3.5), sk.y(yy)), 3.5, *col);
        sk.text(rx + PAD_X + 14.0, yy, Align2::LEFT_CENTER, *label, theme::ui(12.0), p.text2);
        sk.text(rx + 340.0 - PAD_X, yy, Align2::RIGHT_CENTER, val, theme::ui(11.5), p.text3);
    }

    let y2t = r1_4 + TAIL_DY + 16.0;
    let t3 = y2t + TITLE_DY;
    let s1 = t3 + 24.0;
    let s6 = s1 + 5.0 * LINE_S;
    sk.card_auto(rx, y2t, 340.0, s6);
    sk.text(rx + PAD_X, t3, Align2::LEFT_CENTER, "为什么换成稀疏包", theme::semibold(13.0), p.text);
    for (i, line) in [
        "旧版把 COM DLL 常驻在 explorer.exe，",
        "升级覆盖后留下悬空映射，右键就崩桌面。",
        "现在用 SurrogateServer 把 COM 放到代理进程，",
        "DLL 按版本命名、从不覆盖已加载文件。",
        "",
        "菜单进新版主菜单，可在设置里单独开关。",
    ]
    .iter()
    .enumerate()
    {
        sk.text(rx + PAD_X, s1 + i as f32 * LINE_S, Align2::LEFT_CENTER, *line, theme::ui(11.5), p.text3);
    }

    // 命令行
    let y6 = n2.max(s6).max(r1_4).max(s6) + TAIL_DY + 24.0;
    let y6 = y6.max(n2 + TAIL_DY + 24.0);
    let t6 = y6 + TITLE_DY;
    let c1 = t6 + 24.0;
    let c2 = c1 + LINE;
    sk.card_auto(0.0, y6, DW, c2);
    sk.text(PAD_X, t6, Align2::LEFT_CENTER, "命令行", theme::semibold(13.0), p.text);
    let tw = sk.measure("命令行", &theme::semibold(13.0));
    sk.text(PAD_X + tw + 12.0, t6, Align2::LEFT_CENTER, "批处理与脚本可以直接调用，不弹界面", theme::ui(11.5), p.text3);
    sk.text(PAD_X, c1, Align2::LEFT_CENTER, "MioCompression.exe --extract <归档> [-o 目标目录] [-p 密码]", theme::mono(11.5), p.text2);
    sk.text(PAD_X, c2, Align2::LEFT_CENTER, "MioCompression.exe --list <归档> [-p 密码]", theme::mono(11.5), p.text2);

    // 文件关联：写注册表 + 现画 12 种图标，同样放后台线程，结果由 App::poll_assoc_job 回收
    if do_register {
        app.start_assoc_job(sk.ui.ctx(), true);
    }
    if do_unregister {
        app.start_assoc_job(sk.ui.ctx(), false);
    }
    if open_settings {
        crate::assoc::open_default_apps();
    }
    // 注册稀疏包要起 PowerShell，几秒到十几秒；同步调用会让窗口被系统判「未响应」，
    // 所以统一扔给后台线程，结果由 App::poll_menu 回收。
    if menu_install {
        app.start_menu_job(sk.ui.ctx(), true);
    }
    if menu_uninstall {
        app.start_menu_job(sk.ui.ctx(), false);
    }
    c2 + TAIL_DY
}

fn assoc_state() -> crate::assoc::State {
    crate::assoc::state()
}

fn assoc_count() -> usize {
    crate::assoc::registered_count()
}

/// 集成页的注册状态在后台线程里查（要开十几个注册表键，放 UI 线程会卡一拍），
/// 结果缓存 [`ASSOC_TTL`]；过期后后台刷新，刷新期间继续显示上一次的结果。
const ASSOC_TTL: std::time::Duration = std::time::Duration::from_secs(2);
static ASSOC_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ASSOC_RESULT: std::sync::Mutex<Option<(crate::assoc::State, usize)>> =
    std::sync::Mutex::new(None);

fn poll_assoc(app: &mut App, ctx: &egui::Context) {
    use std::sync::atomic::Ordering;
    // 后台线程查完了：收下结果
    if let Some(r) = ASSOC_RESULT.lock().ok().and_then(|mut g| g.take()) {
        app.ui.assoc_cache = Some((r.0, r.1, Instant::now()));
        ASSOC_BUSY.store(false, Ordering::Release);
    }
    let fresh = app
        .ui
        .assoc_cache
        .as_ref()
        .is_some_and(|(_, _, t)| t.elapsed() < ASSOC_TTL);
    if fresh || ASSOC_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let r = (assoc_state(), assoc_count());
        if let Ok(mut g) = ASSOC_RESULT.lock() {
            *g = Some(r);
        }
        ctx.request_repaint();
    });
}

// ---------------------------------------------------------------------------
// 关于
// ---------------------------------------------------------------------------

fn about(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("关于", "版本信息、格式支持范围，以及它为什么这么快。");

    // ---- 品牌卡：logo 与文本块同高居中 ----
    let y = 62.0;
    let t1 = y + 28.0;
    let ver = t1 + 24.0;
    let body = ver + 24.0;
    let body2 = body + LINE;
    sk.card_auto(0.0, y, DW, body2);
    let logo = Rect::from_min_size(
        Pos2::new(sk.x(PAD_X + 4.0), sk.y(y + 30.0)),
        Vec2::splat(64.0),
    );
    super::paint_logo(&sk.painter(), &app.sys.logo, logo);
    sk.text(104.0, t1, Align2::LEFT_CENTER, "MioCompression · 压缩工坊", theme::semibold(18.0), p.text);
    sk.text(104.0, ver, Align2::LEFT_CENTER, format!("版本 {} · Rust 2021 构建 · 仅支持 Windows 10/11 x64", env!("CARGO_PKG_VERSION")), theme::ui(11.5), p.text3);
    sk.text(104.0, body, Align2::LEFT_CENTER, "一款以「吃满现代硬件」为设计目标的压缩工具。核心思路是把压缩任务切分成可并行的小块，", theme::ui(12.5), p.text2);
    sk.text(104.0, body2, Align2::LEFT_CENTER, "让单线程编码器也能用上全部核心；同时对校验、内存拷贝、指令集选择做了针对性优化。", theme::ui(12.5), p.text2);

    // ---- 支持的格式 ----
    let mut y2 = body2 + TAIL_DY + 24.0;
    sk.sec(y2, "支持的格式", None);
    y2 += 12.0;
    let f1 = y2 + 22.0;
    let f3 = f1 + 2.0 * 34.0;
    sk.card_auto(0.0, y2, DW, f3);
    for (i, (k, v)) in [
        ("压缩输出", "17 种：.csa（自研并行容器）· .zip · .tar / .tar.zst / .tar.gz / .tar.xz / .tar.bz2 / .tar.lz4 / .tar.br / .tar.sz · 单文件流 .zst / .gz / .xz / .bz2 / .lz4 / .br / .sz"),
        ("解压识别", ".csa .zip .rar .tar .tar.* .gz .xz .bz2 .zst .lz4 .br（含 RAR4/RAR5 固实包、加密 ZIP / RAR；按魔数识别，改扩展名也能解）"),
        ("完整性", "分块 CRC32（硬件加速）+ 整文件 BLAKE3（可关闭）"),
    ]
    .iter()
    .enumerate()
    {
        let yy = f1 + i as f32 * 34.0;
        sk.text(PAD_X + 2.0, yy, Align2::LEFT_CENTER, *k, theme::ui(12.0), p.text3);
        sk.text(112.0, yy, Align2::LEFT_CENTER, *v, theme::ui(11.5), p.text2);
    }

    // ---- 构建信息 ----
    let mut y3 = f3 + TAIL_DY + 24.0;
    sk.sec(y3, "构建信息", None);
    y3 += 12.0;
    let b1 = y3 + 22.0;
    sk.card_auto(0.0, y3, DW, b1);
    for (i, t) in [
        "界面 egui 0.31",
        "引擎 zstd / brotli / xz / bzip2 / lz4 / snappy",
        "校验 BLAKE3 + CRC32",
    ]
    .iter()
    .enumerate()
    {
        let x = PAD_X + i as f32 * 246.0;
        sk.text(x, b1, Align2::LEFT_CENTER, *t, theme::ui(11.5), p.text3);
    }
    sk.text(DW - PAD_X, b1, Align2::RIGHT_CENTER, "© 2026 Mio", theme::ui(11.5), p.text3);

    b1 + TAIL_DY
}

// ---------------------------------------------------------------------------
// 覆盖层：轻提示 / 拖拽
// ---------------------------------------------------------------------------

fn toast(ctx: &egui::Context, p: &Pal, msg: &str, err: bool, t0: Instant) {
    let dt = t0.elapsed().as_secs_f32();
    let a = if dt < 0.16 {
        dt / 0.16
    } else if dt > 3.7 {
        ((4.0 - dt) / 0.3).max(0.0)
    } else {
        1.0
    };
    if a <= 0.0 {
        return;
    }
    let screen = ctx.screen_rect();
    let font = theme::ui(13.0);
    // 按窗口宽度限宽并换行：RAR 密码错误那种带长文件名的消息，
    // 原先按整串算宽度会撑出窗口，居中后左边被裁、文字还断开。
    let max_w = (screen.width() - 32.0).min(560.0).max(120.0);
    let text_w = max_w - 52.0;
    // 成功绿、失败红，统一实心底 + 白字。
    // galley 必须直接用 fg 排版：已排好版的 galley 再传 tint 给 painter.galley 不生效，
    // 之前浅底白字的根因就是这里。
    let (bg, fg, icbg) = if err {
        (p.err, Color32::WHITE, Color32::from_rgba_unmultiplied(255, 255, 255, 40))
    } else {
        (p.ok, Color32::WHITE, Color32::from_rgba_unmultiplied(255, 255, 255, 34))
    };
    let mut text = msg.to_string();
    let mut galley = ctx.fonts(|f| f.layout(text.clone(), font.clone(), fg, text_w));
    if galley.size().y > 120.0 {
        // 再长就截短，免得提示盖住半个窗口
        text = format!("{}…", text.chars().take(90).collect::<String>());
        galley = ctx.fonts(|f| f.layout(text.clone(), font.clone(), fg, text_w));
    }
    let w = galley.size().x + 52.0;
    let h = (galley.size().y + 22.0).max(40.0);
    let x = screen.center().x - w / 2.0;
    let y = screen.bottom() - 56.0 - h + (1.0 - a) * 10.0;

    {
        let mut ui = overlay_ui(
            ctx,
            "toast",
            Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)),
        );
        {
            ui.set_opacity(a);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
            let painter = ui.painter().clone();
            painter.rect_filled(r, CornerRadius::same(11), bg);
            let cr = Rect::from_center_size(Pos2::new(r.left() + 20.0, r.center().y), Vec2::splat(18.0));
            painter.circle_filled(cr.center(), 9.0, icbg);
            widgets::icon(
                &painter,
                cr.center(),
                9.0,
                if err { Ic::Warn } else { Ic::Check },
                fg,
                1.8,
                bg,
            );
            painter.galley(
                Pos2::new(r.left() + 36.0, r.center().y - galley.size().y / 2.0),
                galley,
                Color32::WHITE,
            );
        }
    }
}

fn drop_overlay(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty()) || app.ui.demo_drop;
    let key = egui::Id::new("drop-veil");
    let t = if app.ui.demo_drop {
        1.0
    } else {
        widgets::anim_bool(ctx, key, hovering, 0.12)
    };
    if t <= 0.001 {
        return;
    }
    let screen = ctx.screen_rect();
    // 视觉中心对准内容区（标题栏 44 + 标签栏 48 之下），而不是整个窗口
    let mid = (screen.top() + TITLE_H + TAB_H + screen.bottom()) / 2.0;
    {
        let mut ui = overlay_ui(ctx, "drop-veil", screen);
        {
            ui.set_opacity(t);
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            let painter = ui.painter().clone();
            painter.rect_filled(
                r,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(15, 17, 23, (176.0 * t) as u8),
            );
            let card = r.shrink(22.0);
            painter.rect_filled(
                card,
                CornerRadius::same(18),
                Color32::from_rgba_unmultiplied(28, 31, 43, 242),
            );
            dashed(&painter, card, 18.0, Stroke::new(2.0, p.accent));

            let cx = card.center().x;
            let cy = mid;
            let tile = Rect::from_center_size(Pos2::new(cx, cy - 64.0), Vec2::splat(56.0));
            painter.rect_filled(tile, CornerRadius::same(21), p.accent);
            widgets::icon(&painter, tile.center(), 26.0, Ic::FilePlus, p.on_accent, 1.8, p.accent);
            painter.text(
                Pos2::new(cx, cy + 20.0),
                Align2::CENTER_CENTER,
                "松开即可添加到输入列表",
                theme::semibold(17.0),
                Color32::from_rgb(0xF1, 0xF4, 0xF8),
            );
            painter.text(
                Pos2::new(cx, cy + 48.0),
                Align2::CENTER_CENTER,
                "文件与文件夹都可以；解析后直接开始压缩",
                theme::ui(12.5),
                Color32::from_rgb(0x7D, 0x82, 0x96),
            );
        }
    }
    let _ = app;
}

/// 虚线圆角矩形：egui 没有 stroke-dasharray，只能沿着周长自己排段。
///
/// 先把圆角矩形的周长采样成折线，再按弧长交替「画 / 跳过」，
/// 这样四个圆角都是连续的小段，不会出现半截弧线拼出来的毛刺。
fn dashed(p: &egui::Painter, r: Rect, radius: f32, stroke: Stroke) {
    const DASH: f32 = 6.0;
    const GAP: f32 = 4.0;
    const STEP: f32 = 1.2;

    let (l, t, rr, b) = (r.left(), r.top(), r.right(), r.bottom());
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut path: Vec<Pos2> = Vec::new();
    // 顺时针：上边 → 右上角 → 右边 → 右下角 → 下边 → 左下角 → 左边 → 左上角
    let mut x = l + rad;
    while x < rr - rad {
        path.push(Pos2::new(x, t));
        x += STEP;
    }
    push_arc(&mut path, Pos2::new(rr - rad, t + rad), rad, -90.0, 0.0);
    let mut y = t + rad;
    while y < b - rad {
        path.push(Pos2::new(rr, y));
        y += STEP;
    }
    push_arc(&mut path, Pos2::new(rr - rad, b - rad), rad, 0.0, 90.0);
    let mut x = rr - rad;
    while x > l + rad {
        path.push(Pos2::new(x, b));
        x -= STEP;
    }
    push_arc(&mut path, Pos2::new(l + rad, b - rad), rad, 90.0, 180.0);
    let mut y = b - rad;
    while y > t + rad {
        path.push(Pos2::new(l, y));
        y -= STEP;
    }
    push_arc(&mut path, Pos2::new(l + rad, t + rad), rad, 180.0, 270.0);
    path.push(Pos2::new(l + rad, t));

    let mut acc = 0.0f32;
    let mut on = true;
    let mut seg: Vec<Pos2> = vec![path[0]];
    for w in path.windows(2) {
        acc += w[0].distance(w[1]);
        if on {
            seg.push(w[1]);
        }
        let limit = if on { DASH } else { GAP };
        if acc >= limit {
            if on && seg.len() >= 2 {
                p.add(egui::Shape::line(std::mem::take(&mut seg), stroke));
            }
            seg.clear();
            seg.push(w[1]);
            acc = 0.0;
            on = !on;
        }
    }
    if on && seg.len() >= 2 {
        p.add(egui::Shape::line(seg, stroke));
    }
}

fn push_arc(path: &mut Vec<Pos2>, c: Pos2, rad: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() / 6.0).ceil().max(2.0) as usize;
    for i in 0..=steps {
        let a = (from + (to - from) * (i as f32 / steps as f32)).to_radians();
        path.push(Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin()));
    }
}

// ---------------------------------------------------------------------------
// 弹窗
// ---------------------------------------------------------------------------

/// 统一模态外壳。`body` 的坐标原点 = 卡片内容区左上角（已扣掉 20 内边距）。
///
/// 点遮罩 = **完全忽略**：不关弹窗，也不当作任何一种选择。弹窗要么等用户点按钮，
/// 要么（能取消的那几种）按 Esc 关掉。遮罩只负责吞掉点击，底下的页面不该被误触。
fn modal<R>(
    ctx: &egui::Context,
    p: &Pal,
    id: &str,
    size: Vec2,
    t0: Option<Instant>,
    body: impl FnOnce(&mut Sk) -> R,
) -> R {
    let screen = ctx.screen_rect();
    let dt = t0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(1.0);
    let a = (dt / 0.16).clamp(0.0, 1.0);
    let lift = (1.0 - a) * 10.0;

    let mut ui = overlay_ui(ctx, id, screen);
    ui.set_opacity(a);
    // 遮罩吞掉点击：底下的页面不该被误触
    let _veil = ui.allocate_rect(screen, Sense::click());
    let painter = ui.painter().clone();
    painter.rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(150));

    let card = Rect::from_center_size(screen.center() + Vec2::new(0.0, lift), size);
    painter.rect_filled(card, CornerRadius::same(15), p.card);
    painter.rect_stroke(
        card,
        CornerRadius::same(15),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );

    let inner = card.shrink(20.0);
    let out = {
        let mut sk = Sk::new(&mut ui, p, inner.min, 1.0);
        body(&mut sk)
    };

    out
}

fn pw_add_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut ed) = app.pw.pw_edit.take() else {
        return;
    };
    let mut save = false;
    let mut close = false;
    modal(
        ctx,
        p,
        "pw_add",
        Vec2::new(420.0, 286.0),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(0.0, 11.0, Align2::LEFT_CENTER, "添加密码", theme::semibold(16.0), p.text);
            sk.text(
                0.0,
                44.0,
                Align2::LEFT_CENTER,
                "只需要密码本身；解压时会在密码框里自动填入。",
                theme::ui(12.0),
                p.text3,
            );

            let fr = sk.rect(0.0, 74.0, 380.0, 34.0);
            sk.fill(fr, 6.0, p.card_alt);
            sk.stroke(fr, 6.0, p.border, 1.0);
            let mut te = egui::TextEdit::singleline(&mut ed.pw)
                .frame(false)
                .font(theme::ui(13.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(0));
            if !ed.reveal {
                te = te.password(true);
            }
            sk.ui.put(fr.shrink2(Vec2::new(10.0, 6.0)), te);

            if sk.check(0.0, 126.0, ed.reveal).clicked() {
                ed.reveal = !ed.reveal;
            }
            sk.text(26.0, 126.0, Align2::LEFT_CENTER, "显示明文", theme::ui(13.0), p.text2);

            if let Some(e) = &ed.error {
                widgets::icon(
                    &sk.painter(),
                    Pos2::new(sk.x(7.0), sk.y(168.0)),
                    13.0,
                    Ic::Warn,
                    p.err,
                    1.8,
                    p.card,
                );
                sk.text(20.0, 168.0, Align2::LEFT_CENTER, e.clone(), theme::ui(12.0), p.err);
            }

            // 底栏按钮统一靠右：主键贴卡片右缘（内容区宽 380），次键在它左边
            if sk
                .mbtn(sk.rect(172.0, 212.0, 76.0, 32.0), "取消", None, false)
                .clicked()
            {
                close = true;
            }
            if sk
                .mbtn(sk.rect(264.0, 212.0, 116.0, 32.0), "保存", Some(Ic::Check), true)
                .clicked()
            {
                save = true;
            }
        },
    );

    if save {
        match app.pw.vault.upsert(ed.idx, &ed.pw) {
            Ok(()) => {
                app.pw.vault_reveal = None;
                app.toast("密码已保存", false);
                close = true;
            }
            Err(e) => ed.error = Some(e),
        }
    }
    app.pw.pw_edit = if close { None } else { Some(ed) };
}

/// 解压时被加密拦下：就地补输密码，确认后原样重跑。
///
/// 这是「任务卡住等拍板」，画在**任务窗口**的 ctx 里（见 `task_modals`），
/// 不跟着主窗口走——用户的眼睛在任务窗口上。
fn pw_ask_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut ask) = app.pw.pw_ask.take() else {
        return;
    };
    // 密码库快照：闭包要写回 app，先拷出行来，避免同时借两个字段
    let vault: Vec<(String, u32)> = if app.ui.demo_vault_empty {
        Vec::new()
    } else {
        app.pw.vault
            .entries
            .iter()
            .map(|e| (e.password.clone(), e.uses.max(1)))
            .collect()
    };
    // 展开时卡片向下长高：一行 34，最多露 4 行，多的给一句「去密码库页」
    // 展开后固定 4 行高度，超出的在卡内滚
    const VIS: usize = 4;
    const RH: f32 = 34.0;
    let list_h = if ask.pick {
        if vault.is_empty() {
            48.0
        } else {
            24.0 + VIS as f32 * RH
        }
    } else {
        0.0
    };
    let mut go = false;
    let mut close = false;
    modal(
        ctx,
        p,
        "pw_ask",
        Vec2::new(420.0, 298.0 + list_h),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(
                0.0,
                11.0,
                Align2::LEFT_CENTER,
                "这个压缩包需要密码",
                theme::semibold(16.0),
                p.text,
            );
            sk.text(
                0.0,
                43.0,
                Align2::LEFT_CENTER,
                "输入后会接着解压，不用回上一页重来。",
                theme::ui(12.0),
                p.text3,
            );

            // 收窄 84：右边给「密码库」。解压到一半才要密码时，用户十有八九
            // 是存过这条的，不该逼他切回主窗口翻一遍。
            let fr = sk.rect(0.0, 68.0, 296.0, 34.0);
            sk.fill(fr, 6.0, p.card_alt);
            sk.stroke(fr, 6.0, p.border, 1.0);
            let mut te = egui::TextEdit::singleline(&mut ask.pw)
                .id(egui::Id::new("pw_ask_field"))
                .frame(false)
                .font(theme::mono(13.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(0))
                .hint_text(
                    egui::RichText::new("输入密码")
                        .color(p.text3)
                        .font(theme::ui(12.0)),
                );
            if !ask.reveal {
                te = te.password(true);
            }
            let resp = sk.ui.put(fr.shrink2(Vec2::new(10.0, 6.0)), te);
            if ask.focus {
                resp.request_focus();
                ask.focus = false;
            }
            if sk
                .mbtn(
                    sk.rect(304.0, 69.0, 76.0, 32.0),
                    "密码库",
                    Some(Ic::Key),
                    ask.pick,
                )
                .clicked()
            {
                ask.pick = !ask.pick;
            }

            if sk.check(0.0, 124.0, ask.reveal).clicked() {
                ask.reveal = !ask.reveal;
            }
            sk.text(26.0, 124.0, Align2::LEFT_CENTER, "显示明文", theme::ui(13.0), p.text2);

            if sk.check(0.0, 152.0, ask.save).clicked() {
                ask.save = !ask.save;
            }
            sk.text(
                26.0,
                152.0,
                Align2::LEFT_CENTER,
                "存入常用密码库",
                theme::ui(13.0),
                p.text2,
            );

            if let Some(e) = &ask.error {
                widgets::icon(
                    &sk.painter(),
                    Pos2::new(sk.x(7.0), sk.y(186.0)),
                    13.0,
                    Ic::Warn,
                    p.err,
                    1.8,
                    p.card,
                );
                sk.text(20.0, 186.0, Align2::LEFT_CENTER, e.clone(), theme::ui(12.0), p.err);
            }

            if sk
                .mbtn(sk.rect(172.0, 212.0, 76.0, 32.0), "取消", None, false)
                .clicked()
            {
                close = true;
            }
            if sk
                .mbtn(sk.rect(264.0, 212.0, 116.0, 32.0), "继续解压", Some(Ic::Play), true)
                .clicked()
            {
                go = true;
            }

            // 展开的常用密码库：点一行就地填入，不用跳页
            if !ask.pick {
                return;
            }
            sk.text(
                0.0,
                262.0,
                Align2::LEFT_CENTER,
                "选择常用密码",
                theme::ui(11.0),
                p.text3,
            );
            if vault.is_empty() {
                sk.text(
                    0.0,
                    288.0,
                    Align2::LEFT_CENTER,
                    "密码库还是空的。勾选「存入常用密码库」解压一次即可收录。",
                    theme::ui(11.5),
                    p.text3,
                );
                return;
            }
            let list = sk.rect(0.0, 276.0, 380.0, VIS as f32 * RH);
            for (i, r) in scroll_rows(sk, list, vault.len(), RH, "pwask-pick-rows") {
                let (pw, uses) = &vault[i];
                let ry = r.top() - sk.o.y;
                let resp = sk
                    .ui
                    .interact(r, egui::Id::new(("pwask-pick", i)), Sense::click());
                let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
                if hv > 0.001 {
                    sk.fill(r, 4.0, theme::alpha(p.accent, (30.0 * hv) as u8));
                }
                sk.text(
                    8.0,
                    ry + 15.0,
                    Align2::LEFT_CENTER,
                    pw,
                    theme::mono(12.0),
                    p.text2,
                );
                sk.text(
                    372.0,
                    ry + 15.0,
                    Align2::RIGHT_CENTER,
                    format!("用过 {uses} 次"),
                    theme::ui(10.5),
                    p.text3,
                );
                if resp.hovered() {
                    sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    ask.pw = pw.clone();
                    ask.pick = false;
                    ask.focus = true;
                }
            }
        },
    );

    if go {
        let pw = ask.pw.trim().to_string();
        if pw.is_empty() {
            ask.error = Some("请输入密码".into());
            ask.focus = true;
        } else {
            // 密码先落到卡片上，重跑才会带上；入库等解压成功后再做，
            // 免得把打不开的错误密码也存进库
            app.pw.password = pw;
            app.pw.save_pw = ask.save;
            app.pw.pw_ask = None;
            app.start(ctx);
            return;
        }
    }
    if close {
        app.pw.pw_ask = None;
        return;
    }
    app.pw.pw_ask = Some(ask);
}

fn pw_pick_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.pw.picker {
        return;
    }
    let rows: Vec<(String, u32)> = if app.ui.demo_vault_empty {
        Vec::new()
    } else {
        app.pw.vault
            .entries
            .iter()
            .map(|e| (e.password.clone(), e.uses.max(1)))
            .collect()
    };
    let empty = rows.is_empty();
    // 最多露 5 行，超出的在卡内滚；高度不再随行数无限增长。
    const VIS: usize = 5;
    let list_h = rows.len().min(VIS) as f32 * 44.0;
    let size = if empty {
        Vec2::new(440.0, 176.0)
    } else {
        Vec2::new(440.0, 134.0 + list_h)
    };
    let mut chosen: Option<String> = None;
    let mut close = false;
    modal(ctx, p, "pw_pick", size, Some(app.ui.dlg_t0), |sk| {
        sk.text(0.0, 11.0, Align2::LEFT_CENTER, "选择常用密码", theme::semibold(16.0), p.text);
        if empty {
            sk.text(
                0.0,
                48.0,
                Align2::LEFT_CENTER,
                "密码库还是空的。勾选「记住密码」解压一次即可收录。",
                theme::ui(12.0),
                p.text3,
            );
            if sk
                .mbtn(sk.rect(324.0, 92.0, 76.0, 32.0), "取消", None, false)
                .clicked()
            {
                close = true;
            }
            return;
        }
        let list = sk.rect(0.0, 42.0, 400.0, list_h);
        for (i, r) in scroll_rows(sk, list, rows.len(), ROW_H, "pw-pick-rows") {
            let (pw, uses) = &rows[i];
            // scroll_rows 给的是屏幕坐标，换回设计坐标再交给 sk.text
            let ry = r.top() - sk.o.y;
            let resp = sk.ui.interact(r, egui::Id::new(("pwpick", i)), Sense::click());
            let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
            if hv > 0.001 {
                sk.fill(r, 4.0, theme::alpha(p.accent, (30.0 * hv) as u8));
            }
            sk.text(8.0, ry + 17.0, Align2::LEFT_CENTER, pw, theme::mono(12.5), p.text2);
            sk.text(
                392.0,
                ry + 17.0,
                Align2::RIGHT_CENTER,
                format!("用过 {} 次", uses),
                theme::ui(11.0),
                p.text3,
            );
            if resp.hovered() {
                sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                chosen = Some(pw.clone());
            }
        }
        // 只有一个按钮也靠右贴边（内容区宽 400）
        if sk
            .mbtn(sk.rect(324.0, 54.0 + list_h, 76.0, 32.0), "取消", None, false)
            .clicked()
        {
            close = true;
        }
    });

    if let Some(pw) = chosen {
        app.pw.password = pw.clone();
        app.pw.vault.touch(&pw);
        app.pw.picker = false;
        app.toast("已填入密码", false);
        return;
    }
    if close {
        app.pw.picker = false;
    }
}

/// 任务进行中关闭主窗口的确认框。
///
/// 「继续运行」是主键，贴右缘；「取消任务并退出」在它左边。Esc 等同继续运行。
fn close_confirm_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.ui.confirm_close {
        return;
    }
    let mut quit = false;
    modal(
        ctx,
        p,
        "close_confirm",
        Vec2::new(440.0, 192.0),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(
                0.0,
                11.0,
                Align2::LEFT_CENTER,
                "任务还在进行",
                theme::semibold(16.0),
                p.text,
            );
            sk.text(
                0.0,
                44.0,
                Align2::LEFT_CENTER,
                "现在关闭会中断任务，已经写出的文件会留在原处。",
                theme::ui(12.0),
                p.text3,
            );
            // 内容区宽 400：退出键 150 宽，继续键 116 宽贴右缘
            if sk
                .mbtn(
                    sk.rect(118.0, 100.0, 150.0, 32.0),
                    "取消任务并退出",
                    None,
                    false,
                )
                .clicked()
            {
                quit = true;
            }
            if sk
                .mbtn(
                    sk.rect(284.0, 100.0, 116.0, 32.0),
                    "继续运行",
                    Some(Ic::Play),
                    true,
                )
                .clicked()
            {
                app.ui.confirm_close = false;
            }
        },
    );
    if quit {
        app.ui.confirm_close = false;
        app.task.quit_confirmed = true;
    }
}

fn conflict_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(req) = app.task.conflict.clone() else {
        return;
    };
    let mut act: Option<engine::ConflictAct> = None;
    let mut apply = app.task.conflict_apply;
    modal(
        ctx,
        p,
        "conflict",
        Vec2::new(470.0, 268.0),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(0.0, 11.0, Align2::LEFT_CENTER, "同名文件冲突", theme::semibold(16.0), p.text);
            let ct = if req.compress { "压缩输出" } else { "解压输出" };
            let cw = sk.measure(ct, &theme::ui(11.0)) + 18.0;
            let cr = sk.rect(430.0 - cw, 1.0, cw, 20.0);
            sk.fill(cr, 10.0, theme::alpha(p.warn, 30));
            sk.painter().text(
                cr.center(),
                Align2::CENTER_CENTER,
                ct,
                theme::ui(11.0),
                p.warn,
            );

            // 压缩撞的是「自己的输出文件」，解压撞的是「对方包里的文件」，说法分开
            let ask = if req.compress {
                "目标目录里已经有同名的归档，要覆盖它吗？"
            } else {
                "目标目录里已经有同名的文件，要覆盖它吗？"
            };
            sk.text(0.0, 44.0, Align2::LEFT_CENTER, ask, theme::ui(12.0), p.text3);

            let fr = sk.rect(0.0, 74.0, 430.0, 52.0);
            sk.fill(fr, 8.0, p.card_alt);
            let name = req
                .path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let dir = req
                .path
                .parent()
                .map(|s| s.display().to_string())
                .unwrap_or_default();
            sk.text(10.0, 94.0, Align2::LEFT_CENTER, name, theme::semibold(13.0), p.text);
            sk.text(10.0, 112.0, Align2::LEFT_CENTER, dir, theme::ui(11.0), p.text3);

            if sk.check(0.0, 146.0, apply).clicked() {
                apply = !apply;
            }
            let apply_label = if req.compress {
                "剩余同名归档按同样方式处理"
            } else {
                "剩余同名文件按同样方式处理"
            };
            sk.text(
                26.0,
                146.0,
                Align2::LEFT_CENTER,
                apply_label,
                theme::ui(13.0),
                p.text2,
            );

            // 底栏按钮统一靠右（内容区宽 430）：取消 · 跳过 · 覆盖（主键贴右缘）
            if sk
                .mbtn(sk.rect(110.0, 196.0, 86.0, 32.0), "取消", Some(Ic::Close), false)
                .clicked()
            {
                act = Some(engine::ConflictAct::Cancel);
            }
            if sk
                .mbtn(sk.rect(212.0, 196.0, 86.0, 32.0), "跳过", Some(Ic::ChevronRight), false)
                .clicked()
            {
                act = Some(engine::ConflictAct::Skip);
            }
            if sk
                .mbtn(sk.rect(314.0, 196.0, 116.0, 32.0), "覆盖", Some(Ic::Check), true)
                .clicked()
            {
                act = Some(engine::ConflictAct::Overwrite);
            }
        },
    );
    app.task.conflict_apply = apply;
    if let Some(a) = act {
        app.answer_conflict(a);
    }
}
