//! Responsive shared workspace for the main and Explorer windows.
use super::*;
use crate::app::{previewwin, Command};
use crate::engine::{algo::Algo, conflicts::Route, ConflictAct};
use egui::{vec2, Frame, RichText as T, ScrollArea, TextEdit, Ui};
use std::path::PathBuf;
use widgets::human_bytes as bytes;

mod archive;
mod navigation;
mod output;
use navigation::general;
pub(super) use navigation::nav;
use output::{output_status, start_action};
mod files;
mod history;
mod parameters;
use files::{files, rows, ROW_ACTIONS_W};
use parameters::{clear_pw, options, switch_format};
pub(in crate::app) mod volume;

#[derive(Default)]
pub(crate) struct Desk {
    pub single: Option<(PathBuf, String)>,
    pub encrypt: bool,
    pub extraction: Route,
    per_source: bool,
    pub conflict: Option<ConflictAct>,
    remember_overwrite: bool,
    pub details: bool,
    pub dropped: Vec<PathBuf>,
    pub history: Vec<Record>,
    confirm_clear: bool,
    confirm_disable_history: bool,
    history_query: String,
    history_failed: bool,
    pub(super) vault_query: String,
    pub(super) vault_delete: Option<vault::Delete>,
    pub queue: crate::app::queue::Queue,
    pub current: Option<Record>,
    pub failed: Option<FailedBatch>,
    pub output: Option<PathBuf>,
    pub close_prompt: bool,
    pub quit: bool,
    pub after_apply: bool,
    query: String,
    folder: String,
    source: PathBuf,
    pub(crate) directory_cache: Option<DirectoryCache>,
    pending: Option<Format>,
}
pub(crate) struct DirectoryCache {
    folder: String,
    query: String,
    nodes: Vec<((bool, String), u64)>,
}

pub(crate) use history::{FailedBatch, Record};
impl Desk {
    pub fn from_prefs(p: &crate::prefs::Prefs) -> Self {
        Self {
            extraction: p.route.with_source(false),
            per_source: p.route.per_source(),
            conflict: p.conflict,
            remember_overwrite: p.conflict == Some(ConflictAct::Overwrite),
            encrypt: p.encrypt && matches!(p.format.as_str(), "zip" | "7z"),
            ..Self::default()
        }
    }

    pub(in crate::app) fn modal_open(&self) -> bool {
        self.pending.is_some()
            || !self.dropped.is_empty()
            || self.confirm_disable_history
            || self.confirm_clear
            || self.vault_delete.is_some()
            || self.close_prompt
    }

    pub fn route(&self, batch: bool) -> Route {
        self.extraction.with_source(batch && self.per_source)
    }

    pub fn saved_conflict(&self) -> Option<ConflictAct> {
        self.conflict
            .filter(|act| *act != ConflictAct::Overwrite || self.remember_overwrite)
    }
}
#[test]
fn batch_location_is_independent_of_folder_choice() {
    let mut desk = Desk::from_prefs(&crate::prefs::Prefs {
        route: Route::Sources,
        ..Default::default()
    });
    assert_eq!(desk.route(false), Route::Direct);
    assert_eq!(desk.route(true), Route::Sources);
    desk.extraction = Route::Folders;
    assert_eq!(desk.route(false), Route::Folders);
    assert_eq!(desk.route(true), Route::SourceFolders);
}

#[test]
fn overwrite_requires_explicit_opt_in() {
    let mut desk = Desk {
        conflict: Some(ConflictAct::Overwrite),
        ..Desk::default()
    };
    assert_eq!(desk.saved_conflict(), None);
    desk.remember_overwrite = true;
    let prefs = crate::prefs::Prefs {
        conflict: desk.saved_conflict(),
        route: Route::Direct,
        encrypt: true,
        ..Default::default()
    };
    let restored = Desk::from_prefs(&prefs);
    assert_eq!(restored.saved_conflict(), Some(ConflictAct::Overwrite));
    assert_eq!(restored.route(false), Route::Direct);
    assert!(restored.encrypt);
    desk.conflict = Some(ConflictAct::Skip);
    desk.remember_overwrite = false;
    assert_eq!(desk.saved_conflict(), Some(ConflictAct::Skip));
}

fn caption(ui: &mut Ui, p: &Pal, s: impl Into<String>) {
    widgets::description(ui, p, s);
}
/// 表单字段标签：比正文小一档、降为次要色，让右边的当前值成为视觉主体。
fn field_label(ui: &mut Ui, p: &Pal, s: &str) {
    widgets::field_label(ui, p, s);
}
/// 表单分组之间的额外留白：控件间距已是 GAP_2，再补一段凑到 GAP_4。
fn group_gap(ui: &mut Ui) {
    ui.add_space(theme::GROUP_GAP - theme::GAP_2);
}
fn heading(ui: &mut Ui, s: &str) {
    ui.label(T::new(s).font(theme::semibold(21.)));
}
const SCROLL_GUTTER: f32 = 14.;
const ACTION_H: f32 = 44.;
const FOOT_H: f32 = 80.;

fn options_action(panel: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(panel.left(), panel.bottom() - ACTION_H),
        panel.max - vec2(SCROLL_GUTTER, 0.),
    )
}

#[test]
fn options_action_matches_form_insets() {
    for width in [346., 403., 490.] {
        let panel = Rect::from_min_max(Pos2::new(22., 20.), Pos2::new(width - 22., 600.));
        let action = options_action(panel);
        assert_eq!(action.left(), panel.left());
        assert_eq!(action.right(), width - 36.);
        assert_eq!(action.height(), ACTION_H);
    }
}

pub(super) fn workspace(
    app: &mut App,
    ctx: &egui::Context,
    p: &Pal,
    transition: PageTransition,
) -> bool {
    if matches!(
        app.ui.page,
        Page::History
            | Page::Tools
            | Page::Vault
            | Page::Settings
            | Page::Integrate
            | Page::Engine
            | Page::About
    ) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
                left: theme::GAP_6 as i8,
                right: 10,
                top: widgets::PAGE_TOP,
                bottom: widgets::PAGE_TOP,
            }))
            .show(ctx, |ui| {
                let ui = &mut transition.content(ui);
                let page = app.page_key();
                ui.spacing_mut().scroll.floating_allocated_width = 0.;
                ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .id_salt(page)
                    .show(ui, |ui| {
                        ui.set_max_width((ui.available_width() - SCROLL_GUTTER).max(1.));
                        ui.spacing_mut().item_spacing.y = 8.;
                        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
                        widgets::page_column(ui, |ui| match app.ui.page {
                            Page::History => history::show(app, ui, p),
                            Page::Tools => crate::app::tools::panel(app, ui, p),
                            Page::Vault => vault(app, ui, p),
                            Page::About => about(app, ui, p),
                            Page::Engine => engine_page(app, ui, p),
                            Page::Integrate => integrate(app, ui, p),
                            _ => general(app, ui, p),
                        });
                    });
            });
        return true;
    }
    if !matches!(app.ui.page, Page::Compress | Page::Extract) {
        return false;
    }
    let ext = app.ui.page == Page::Extract;
    if ext {
        app.ensure_preview(ctx);
    }
    // 最小宽度下仍让清单与设置独立滚动，底部的落点和开始按钮始终可见。
    let width = ctx.screen_rect().width();
    let inset = if width < 900. { 16 } else { 24 };
    let panel_bg = p.panel();
    let mut start = false;
    let splitter = widgets::RightSplitter::new(
        ctx,
        "desk-options-resize",
        &mut app.ui.prefs.options_width,
        (width * 0.32).clamp(326., 420.),
        326. ..=600.,
        360.,
    );
    egui::SidePanel::right("options")
        .resizable(false)
        .exact_width(splitter.width)
        .show_separator_line(false)
        .frame(Frame::new().fill(panel_bg).inner_margin(egui::Margin {
            left: 20,
            right: 6,
            top: 18,
            bottom: 18,
        }))
        .show(ctx, |ui| {
            splitter.show(ui, p);
            let ui = &mut transition.content(ui);
            let panel = ui.available_rect_before_wrap();
            let action = options_action(panel);
            let divider = action.top() - 18.;
            ui.painter()
                .hline(action.x_range(), divider, Stroke::new(1., p.divider));
            let form = Rect::from_min_max(panel.min, Pos2::new(panel.right(), divider - 8.));
            let mut body = ui.new_child(egui::UiBuilder::new().max_rect(form));
            body.set_clip_rect(ui.clip_rect().intersect(form));
            body.spacing_mut().scroll.floating_allocated_width = 0.;
            ScrollArea::vertical()
                .auto_shrink([false, true])
                .id_salt(("options-scroll", ext))
                .show(&mut body, |ui| {
                    ui.set_width(ui.available_width() - SCROLL_GUTTER);
                    ui.scope_builder(parameters::main_form().id_salt(ext), |ui| {
                        options(app, ui, p)
                    });
                });
            start = start_action(app, ui, p, action, ext);
        });
    egui::TopBottomPanel::bottom("run")
        .exact_height(FOOT_H)
        .show_separator_line(false)
        .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
            left: inset,
            right: inset,
            top: 18,
            bottom: 18,
        }))
        .show(ctx, |ui| {
            let ui = &mut transition.content(ui);
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), ACTION_H), Sense::hover());
            ui.painter()
                .hline(r.x_range(), r.top() - 18., Stroke::new(1., p.divider));
            output_status(app, ui, p, r, ext);
        });
    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
            left: inset,
            right: inset,
            top: 18,
            bottom: 16,
        }))
        .show(ctx, |ui| {
            let ui = &mut transition.content(ui);
            ui.spacing_mut().item_spacing.y = theme::GAP_2;
            ui.push_id(ext, |ui| files(app, ui, p, ext));
        });
    if start && app.start_blocker().is_none() {
        app.dispatch(ctx, Command::Start);
    }
    dialogs(app, ctx, p);
    true
}
use super::extract::destination;
pub(crate) fn dialogs(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if let Some(next) = app.desk.pending {
        let response = widgets::dialog(ctx, p, "clear-pw", "切换格式并清空密码？", |ui| {
            ui.label(format!(
                "{} 不支持加密。切换后将清除本次密码。",
                next.label()
            ));
            widgets::dialog_actions(ui, |ui| {
                if widgets::button(ui, p, "清空并切换", None, true, true, 34.).clicked() {
                    clear_pw(app);
                    switch_format(app, next);
                    app.desk.pending = None;
                }
                if widgets::button(ui, p, "保留原格式", None, false, true, 34.).clicked() {
                    app.desk.pending = None;
                }
            });
        });
        if response.should_close() {
            app.desk.pending = None;
        }
    }
    if !app.desk.dropped.is_empty() {
        let response = widgets::dialog(ctx, p, "choose-archive", "检测到压缩包", |ui| {
            let single = app.desk.dropped.len() == 1;
            let subtitle = if single {
                app.desk.dropped[0]
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else {
                format!("已拖入 {} 个文件", app.desk.dropped.len())
            };
            ui.add(egui::Label::new(T::new(&subtitle).font(theme::ui(13.))).truncate())
                .on_hover_text(&subtitle);
            if single
                && widgets::dialog_option(ui, p, Ic::Zip, "浏览归档", "查看压缩包内的文件和目录")
                    .clicked()
            {
                let path = app.desk.dropped.remove(0);
                previewwin::open(app, path);
            }
            for (page, ic, label, detail) in [
                (Page::Extract, Ic::Extract, "解压", "选择保存位置和解压方式"),
                (
                    Page::Compress,
                    Ic::Archive,
                    "再次压缩",
                    "将压缩包作为文件打包",
                ),
            ] {
                if widgets::dialog_option(ui, p, ic, label, detail).clicked() {
                    app.ui.page = page;
                    let list = std::mem::take(&mut app.desk.dropped);
                    app.add_inputs(list);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, p, "取消", None, false, true, 34.).clicked() {
                    app.desk.dropped.clear();
                }
            });
        });
        if response.should_close() {
            app.desk.dropped.clear();
        }
    }
}
pub(crate) fn quick(app: &mut App, ui: &mut Ui, p: &Pal) {
    ui.spacing_mut().item_spacing.y = 8.;
    ui.spacing_mut().scroll.floating_allocated_width = 0.;
    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 14.);
            let n = app.list().len();
            let name = app
                .list()
                .first()
                .map(|x| app.input_label(x).0)
                .unwrap_or_default();
            ui.horizontal(|ui| {
                let text = if n > 1 {
                    format!("{name} 等 {n} 项")
                } else {
                    name.clone()
                };
                let shown = widgets::ellipsize(
                    ui,
                    &text,
                    &theme::semibold(18.),
                    (ui.available_width() - 110.).max(60.),
                );
                ui.label(T::new(shown).font(theme::semibold(18.)))
                    .on_hover_text(text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    caption(ui, p, app.input_total_label());
                });
            });
            if n == 1
                && app.ui.page == Page::Extract
                && widgets::inline_link(ui, p, "浏览归档").clicked()
            {
                previewwin::open(app, app.list()[0].clone());
            }
            if n > 1 {
                widgets::collapsible(ui, p, "文件清单", |ui| {
                    widgets::file_head(ui, p, ROW_ACTIONS_W);
                    ui.allocate_ui(vec2(ui.available_width(), 164.), |ui| rows(app, ui, p));
                });
            }
            options(app, ui, p);
        });
}
