//! 共享外壳、侧栏与覆盖层。主任务工作区由 desk 按可用空间排版。

use mioui::{Align2, Pos2, Rect, Sense, Stroke, Vec2};

use crate::engine::{self, Format};
use crate::layout::{Sk, DW, PAD_X, TAIL_DY};
use crate::preview;
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{paint_logo, Page, PendingPick, Screen};

mod about;
mod appearance;
mod chrome;
pub(crate) mod desk;
mod engine_page;

pub(super) mod integrate;
mod memory;
mod modals;
mod overlay;
mod queue_panel;
mod vault;

// 各页面 / 弹窗里的函数并回本模块的命名空间：页面之间共用列表件、弹窗件与几个常量，
// 拆开后照常直呼其名。
#[allow(unused_imports)]
use chrome::*;

use about::*;
use appearance::*;
use engine_page::*;
use integrate::*;
use modals::*;
use overlay::*;
use vault::*;

pub(super) const TITLE_H: f32 = 48.0;

/// 记下主窗口的位置与大小（逻辑像素）：关闭后下次还在原地、同样大。
/// 位置取外框（含系统看不见的边），大小取内框（和 `with_inner_size` 同一口径）。
fn remember_geom(app: &mut Screen, ctx: &mioui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else {
        return;
    };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    // 只有真的变了才写：偏好落盘靠「快照变了」触发，别每帧都标脏
    if app.ui().main_geom.is_none_or(|o| o != g) {
        app.ui_mut().main_geom = Some(g);
    }
}

use widgets::PageTransition;
fn begin_page(app: &mut Screen, ctx: &mioui::Context) -> PageTransition {
    // 导航在绘制时处理点击，必须在它之后检测换页，避免新页先闪现一帧。
    if app.ui().shown_page != app.ui().page {
        app.pw_mut().vault_reveal = None;
        app.pw_mut().comp_show_pw = false;
        app.pw_mut().show_pw = false;
        app.mask_tool_password();
        app.ui_mut().page_labels.clear();
        app.ui_mut().shown_page = app.ui().page;
    }
    let order = match app.ui().page {
        Page::Compress => 0,
        Page::Extract => 1,
        Page::Queue => 4,
        Page::Tools => 2,
        Page::Vault => 3,
        // 设置子页共用同一个侧栏位置，方向只由横向标签决定。
        Page::Settings | Page::Appearance | Page::Engine | Page::Integrate | Page::About => 5,
    };
    PageTransition::new(ctx, order)
}
pub(super) fn navigation(app: &mut Screen, ctx: &mioui::Context) -> Pal {
    // 主窗口的位置与大小每帧记下来（变了才写），下次启动按这里恢复
    remember_geom(app, ctx);
    let pal = app.pal();
    titlebar(app, ctx, &pal);
    desk::nav(app, ctx, &pal);
    pal
}
pub(super) fn shell(app: &mut Screen, ctx: &mioui::Context, pal: Pal) {
    let transition = begin_page(app, ctx);
    desk::workspace(app, ctx, &pal, transition);

    pw_add_modal(app, ctx, &pal);
    pw_pick_modal(app, ctx, &pal);
    close_confirm_modal(app, ctx, &pal);
    // 兜底：任务窗口被关掉而决策还挂着时，仍然要有人来问，
    // 否则后台线程在闸门上永远等不到回答。
    if !app.taskwin().open {
        pw_ask_modal(app, ctx, &pal);
        conflict_modal(app, ctx, &pal);
    }
    if !app.ui().toast_task || !app.taskwin().open {
        app.ui_mut().toast.show(ctx, &pal);
    }
    widgets::fade_scrim(ctx, &pal);
    drop_overlay(app, ctx, &pal);
}

/// 任务窗口的覆盖层：只放「任务卡住、等用户拍板」的那几件。
///
/// 这些弹窗先前画在主窗口，而用户眼睛盯着任务窗口：任务卡在「等待确认同名文件 0%」，
/// 该点的按钮却在另一个窗口背后。归属改到任务窗口后，遮罩也只盖任务窗口，
/// 主窗口仍然可以操作。
pub(crate) fn task_modals(app: &mut Screen, ctx: &mioui::Context, p: &Pal) {
    pw_ask_modal(app, ctx, p);
    // 准备页的密码框带「密码库」：选常用密码的弹窗也落在这扇窗上
    if app.quick() {
        desk::dialogs(app, ctx, p);
        pw_pick_modal(app, ctx, p);
    }
    conflict_modal(app, ctx, p);
    // 快捷模式没有主窗口：关闭确认框只能画在这扇窗上
    if app.quick() {
        close_confirm_modal(app, ctx, p);
    }
    widgets::fade_scrim(ctx, p);
    if app.ui().toast_task || app.quick() {
        app.ui_mut().toast.show(ctx, p);
    }
}
