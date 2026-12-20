//! 共享外壳、侧栏与覆盖层。主任务工作区由 desk 按可用空间排版。

use std::time::Instant;

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::{self, Format};
use crate::layout::{overlay_ui, scroll_begin, scroll_end, Sk, DW, PAD_X, TAIL_DY};
use crate::preview;
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{paint_logo, window_button, App, Page, PendingPick, PwEdit};

mod about;
mod appearance;
mod chrome;
mod compress;
pub(crate) mod desk;
mod engine_page;
pub(crate) mod extract;
pub(super) mod integrate;
mod list;
mod memory;
mod modals;
mod overlay;
mod vault;

// 各页面 / 弹窗里的函数并回本模块的命名空间：页面之间共用列表件、弹窗件与几个常量，
// 拆开后照常直呼其名。
#[allow(unused_imports)]
use chrome::*;
use list::*;

use about::*;
use appearance::*;
use engine_page::*;
use integrate::*;
use modals::*;
use overlay::*;
use vault::*;

/// 输出主文件名：任务窗口的准备页也要显示「将生成什么」。
pub(in crate::app) use compress::compress_stem;

pub(super) const TITLE_H: f32 = 44.0;

/// 页面内容顶端留白（页头与分割线之间）
const PAD_TOP: f32 = crate::widgets::PAGE_TOP as f32;
/// 滚到底时最后一张卡与状态行之间留的余量
const PAD_BOTTOM: f32 = 8.0;

pub(super) const TAB_H: f32 = 0.0;

/// 记下主窗口的位置与大小（逻辑像素）：关闭后下次还在原地、同样大。
/// 位置取外框（含系统看不见的边），大小取内框（和 `with_inner_size` 同一口径）。
fn remember_geom(app: &mut App, ctx: &egui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else {
        return;
    };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    // 只有真的变了才写：偏好落盘靠「快照变了」触发，别每帧都标脏
    if app.ui.main_geom.is_none_or(|o| o != g) {
        app.ui.main_geom = Some(g);
    }
}

/// 每帧只取一次进度，让列表、选项栏和底部操作区同步进场。
#[derive(Clone, Copy)]
pub(super) struct PageTransition(f32);

impl PageTransition {
    fn begin(app: &mut App, ctx: &egui::Context) -> Self {
        // 导航在绘制时处理点击，必须在它之后检测换页，避免新页先闪现一帧。
        if app.ui.shown_page != app.ui.page {
            app.ui.shown_page = app.ui.page;
            app.ui.page_t0 = Instant::now();
            app.ui.page_h = 0.0;
        }
        let t = app.page_anim();
        if t < 1.0 {
            ctx.request_repaint();
        }
        Self(t)
    }

    fn content(self, ui: &mut egui::Ui) -> egui::Ui {
        // 整体平移布局和点击区域，保持可用高度和滚动范围不变。
        let rect = ui
            .available_rect_before_wrap()
            .translate(Vec2::new(0., (1. - self.0) * 6.));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.multiply_opacity(self.0);
        child
    }
}

#[test]
fn page_transition_moves_content_without_resizing_the_panel() {
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let bounds = ui.available_rect_before_wrap();
            for (progress, offset) in [(0., 6.), (0.5, 3.), (1., 0.)] {
                let child = PageTransition(progress).content(ui);
                assert_eq!(child.opacity(), progress);
                assert_eq!(child.max_rect(), bounds.translate(Vec2::new(0., offset)));
                assert_eq!(ui.available_rect_before_wrap(), bounds);
                assert_eq!(ui.opacity(), 1.);
            }
        });
    });
}

pub fn shell(app: &mut App, ctx: &egui::Context) {
    // 主窗口的位置与大小每帧记下来（变了才写），下次启动按这里恢复
    remember_geom(app, ctx);
    let pal = app.pal();
    titlebar(app, ctx, &pal);
    desk::nav(app, ctx, &pal);
    let transition = PageTransition::begin(app, ctx);
    if !desk::workspace(app, ctx, &pal, transition) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.bg))
            .show(ctx, |ui| {
                let ui = &mut transition.content(ui);
                let avail = ui.available_width();
                let k = ((avail - 48.0) / DW).clamp(0.55, 1.0);
                let w = DW * k;
                let pad = ((avail - w) / 2.0).max(0.0);
                // 视口：页面可滚动的整个区域；底下留 8 给滚动条顶端
                let view = ui.available_rect_before_wrap();
                // 可滚范围 = 内容高度与可视高度取大。注意内容顶端有 PAD_TOP 的留白，
                // 这段必须算进去：以前只按页面高度算，滚到底时最后一张卡正好被推出
                // 视口 PAD_TOP，底边和卡里的最后一行都被裁掉。底端再留 PAD_BOTTOM，
                // 卡片贴边也不会顶到状态栏。
                let content = (app.ui.page_h + PAD_TOP + PAD_BOTTOM).max(view.height());
                // 条贴在内容列的右缘（卡片外侧）：卡片盖不到它，点起来也不会误触
                let bar_x = (view.left() + pad + w + 10.0).min(view.right() - 8.0);
                let sp = scroll_begin(ui, view, content, ("page", app.page_key()), bar_x);
                // 内容上下滚出视口的部分交给裁剪，不画到标签栏 / 状态行上去
                ui.set_clip_rect(ui.clip_rect().intersect(view));

                let mut sk = Sk::new(
                    ui,
                    &pal,
                    Pos2::new(view.left() + pad, view.top() + PAD_TOP - sp.off),
                    k,
                );
                sk.clip = sk.clip.intersect(view);
                page(app, &mut sk);
                scroll_end(ui, sp, &pal);
            });
    }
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
    widgets::fade_scrim(ctx, &pal);
    drop_overlay(app, ctx, &pal);
}

/// 任务窗口的覆盖层：只放「任务卡住、等用户拍板」的那几件。
///
/// 这些弹窗先前画在主窗口，而用户眼睛盯着任务窗口：任务卡在「等待确认同名文件 0%」，
/// 该点的按钮却在另一个窗口背后。归属改到任务窗口后，遮罩也只盖任务窗口，
/// 主窗口仍然可以操作。
pub(crate) fn task_modals(app: &mut App, ctx: &egui::Context, p: &Pal) {
    pw_ask_modal(app, ctx, p);
    // 准备页的密码框带「密码库」：选常用密码的弹窗也落在这扇窗上
    if app.quick {
        desk::dialogs(app, ctx, p);
        pw_pick_modal(app, ctx, p);
    }
    conflict_modal(app, ctx, p);
    // 快捷模式没有主窗口：关闭确认框只能画在这扇窗上
    if app.quick {
        close_confirm_modal(app, ctx, p);
    }
    widgets::fade_scrim(ctx, p);
    if let Some((msg, t0, err)) = app.ui.toast.clone() {
        if app.ui.toast_task || app.quick {
            toast(ctx, p, &msg, err, t0);
        }
    }
}

/// 各页返回自己用了多少高度，交给外壳的滚动（`layout::scroll_begin/end`）决定能滚多远。
///
/// 覆盖层 Ui（`overlay_ui`）与绝对定位滚动（`Sk::scroll_rows`）是各页与任务窗口
/// 共用的底件，放在 `layout.rs` 里。
pub(super) fn page(app: &mut App, sk: &mut Sk) {
    // 各页返回自己用了多少高度（静态页也是按末卡卡底算的），交给外壳的滚动
    // 决定能滚多远：内容没超过可视区就不滚。
    let h = match app.ui.page {
        Page::Compress | Page::Extract => unreachable!(),
        Page::History | Page::Settings => unreachable!(),
        Page::Vault => vault(app, sk),
        Page::Engine | Page::Integrate => unreachable!(),
        Page::Appearance => appearance(app, sk),
        Page::About => unreachable!(),
    };
    app.ui.page_h = h;
}
