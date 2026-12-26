//! Responsive shared workspace for the main and Explorer windows.
use super::*;
use crate::app::{previewwin, Command};
use crate::engine::{algo::Algo, conflicts::Route, ConflictAct};
use mioui::{vec2, Frame, RichText as T, ScrollArea, TextEdit, Ui};
use std::path::PathBuf;
use widgets::human_bytes as bytes;

mod archive;
mod navigation;
mod output;
use navigation::general;
pub(super) use navigation::nav;
use output::{output_status, start_action};
mod files;
mod parameters;
use files::{files, rows};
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
    pub(super) vault_query: String,
    pub(super) vault_delete: Option<vault::Delete>,
    pub queue: crate::app::queue::Queue,
    pub current: Option<PendingJob>,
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

use crate::app::queue::{FailedBatch, PendingJob};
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
use widgets::heading;
pub(super) fn workspace(app: &mut App, ctx: &mioui::Context, p: &Pal, transition: PageTransition) {
    let ext = app.ui.page == Page::Extract;
    let desk = ext || app.ui.page == Page::Compress;
    if ext {
        app.ensure_preview(ctx);
    }
    let width = ctx.available_rect().width();
    let splitter = desk.then(|| {
        widgets::RightSplitter::new(
            ctx,
            "desk-options-resize",
            &mut app.ui.prefs.options_width,
            (width * 0.382).clamp(337., 452.),
            337. ..=600.,
            360.,
        )
    });
    let mut start = false;
    widgets::sheet(ctx, p, app.shell_fill(p), |root| {
        let Some(splitter) = splitter else {
            settings_content(app, root, p, transition);
            return;
        };
        let parts = widgets::DeskLayout::new(root.max_rect(), splitter.width);
        parts.paint(root, p);
        splitter.within(parts.body).show(root, p);
        let mut left = widgets::pane(root, ("inputs", ext), parts.files);
        let ui = &mut transition.content(&mut left);
        ui.spacing_mut().item_spacing.y = theme::GAP_2;
        files(app, ui, p, ext);
        let mut right = widgets::pane(
            root,
            ("output", ext),
            parts.settings.with_max_x(parts.settings.right() + 13.),
        );
        let ui = &mut transition.content(&mut right);
        let header = parts
            .settings
            .translate(ui.max_rect().min - parts.settings.min);
        let head_height = widgets::inspector_header(parts.body.height());
        let mut top = widgets::pane(
            ui,
            "options-head",
            header.with_max_y(header.top() + head_height),
        );
        widgets::inspector_title(&mut top, p, if ext { "解压选项" } else { "压缩选项" });
        let form = ui.max_rect().with_min_y(header.top() + head_height);
        let mut body = widgets::pane(ui, "form", form);
        let scroll = ScrollArea::vertical()
            .auto_shrink([false, true])
            .id_salt(("options-scroll", ext));
        #[cfg(feature = "shot")]
        let scroll = match std::env::var("MIO_OPTIONS_SCROLL")
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
        {
            Some(y) if ctx.cumulative_pass_nr() < 3 => scroll.vertical_scroll_offset(y),
            _ => scroll,
        };
        let scrolled = scroll.show(&mut body, |ui| {
            ui.set_width(parts.settings.width());
            widgets::form_gutters(ui);
            ui.push_id(("parameters", ext), |ui| options(app, ui, p));
        });
        widgets::scroll_edges(
            ui,
            form.with_max_x(header.right())
                .expand2(vec2(widgets::FORM_BLEED, 0.)),
            p.panel(),
            scrolled.state.offset.y,
            scrolled.content_size.y,
        );
        let mut status = widgets::pane(root, "output-status", parts.status);
        output_status(app, &mut status, p, parts.status, ext);
        start = start_action(app, root, p, parts.start, ext);
    });
    if start && app.start_blocker().is_none() {
        app.dispatch(ctx, Command::Start);
    }
    dialogs(app, ctx, p);
}

fn settings_content(app: &mut App, root: &mut Ui, p: &Pal, transition: PageTransition) {
    let settings = matches!(
        app.ui.page,
        Page::Settings | Page::Appearance | Page::Integrate | Page::About | Page::Engine
    );
    if settings {
        root.set_display_cache(Some(&app.ui.page_labels));
    }
    let rect = root.max_rect();
    let inset = widgets::inset(rect.width());
    let mut body = rect.shrink2(vec2(inset, 0.));
    let tools = app.ui.page == Page::Tools;
    let limit = widgets::CONTENT_WIDTH;
    let top = widgets::top_inset(rect.height());
    let header = body
        .shrink2(vec2(((body.width() - limit) * 0.5).max(0.), 0.))
        .with_min_y(body.top() + top)
        .with_max_y(body.top() + top + theme::CONTROL_H);
    let mut tabs = widgets::pane(root, "tabs", header);
    let tab = if settings {
        Some(("settings", navigation::settings_tabs(app, &mut tabs, p)))
    } else if tools {
        Some(("tools", crate::app::tools::tabs(app, &mut tabs, p)))
    } else {
        if app.ui.page == Page::Vault {
            super::vault::vault_header(app, &mut tabs, p);
        } else {
            widgets::heading(&mut tabs, "任务队列");
        }
        None
    };
    body.min.y = header.bottom() + 16.;
    widgets::rule(root, p, rect.left(), rect.right(), body.min.y);
    let page = app.page_key();
    let mut frame = widgets::pane(root, "page", body.with_max_x(body.right() + 14.));
    frame.set_clip_rect(
        frame
            .clip_rect()
            .expand2(vec2(widgets::FORM_BLEED, 0.))
            .intersect(root.clip_rect()),
    );
    let ui = &mut transition.content(&mut frame);
    // 在各标签独立的 ScrollArea 之前采样同一动效，避免滚动 ID 隔断方向记录。
    let mut sliding;
    let ui = if let Some((key, index)) = tab {
        sliding = widgets::scroll_stage(ui, key, index);
        sliding.set_clip_rect(ui.clip_rect());
        &mut sliding
    } else {
        ui
    };
    let scroller = ScrollArea::vertical()
        .auto_shrink([false, true])
        .id_salt((page, tab));
    #[cfg(feature = "shot")]
    let scroller = match std::env::var("MIO_PAGE_SCROLL")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        Some(offset) if ui.ctx().cumulative_pass_nr() < 3 => {
            scroller.vertical_scroll_offset(offset)
        }
        _ => scroller,
    };
    scroller.show(ui, |ui| {
        ui.set_width(body.width());
        ui.spacing_mut().item_spacing.y = 10.;
        ui.add_space(widgets::PAGE_TOP as f32);
        widgets::page_column(ui, limit, |ui| match app.ui.page {
            Page::Queue => crate::app::queue::panel(app, ui),
            Page::Tools => crate::app::tools::panel(app, ui, p),
            Page::Vault => vault(app, ui, p),
            Page::About => about(app, ui, p),
            Page::Engine => engine_page(app, ui, p),
            Page::Integrate => integrate(app, ui, p),
            Page::Appearance => {
                let start = ui.next_widget_position();
                let k = ui.available_width() / DW;
                let h = appearance(app, &mut Sk::new(ui, p, start, k));
                ui.advance_cursor_after_rect(Rect::from_min_size(start, vec2(DW * k, h)));
            }
            _ => general(app, ui, p),
        });
        ui.add_space(24.);
    });
}
use super::extract::destination;
pub(crate) fn dialogs(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    if let Some(next) = app.desk.pending {
        let response = widgets::dialog(ctx, p, "clear-pw", "切换格式并清空密码？", |ui| {
            ui.label(format!(
                "{} 不支持加密。切换后将清除本次密码。",
                next.label()
            ));
            widgets::dialog_actions(ui, |ui| {
                if widgets::button(ui, p, "保留原格式", None, true, true, 34.).clicked() {
                    app.desk.pending = None;
                }
                if widgets::quiet_sized(ui, p, "清空并切换", true, 34.).clicked() {
                    clear_pw(app);
                    switch_format(app, next);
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
            ui.add(mioui::Label::new(T::new(&subtitle).font(theme::ui(13.))).truncate())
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
            ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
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
            ui.set_width(ui.available_width() - 8.);
            widgets::form_gutters(ui);
            let n = app.list().len();
            let name = app
                .list()
                .first()
                .map(|x| app.input_label(x).0)
                .unwrap_or_default();
            let browse = n == 1 && app.ui.page == Page::Extract;
            let title = if n > 1 {
                format!("{name} 等 {n} 项")
            } else {
                name.clone()
            };
            let (line, hover) = ui.allocate_exact_size(
                vec2(ui.available_width(), widgets::SOURCE_H),
                Sense::hover(),
            );
            let ic = if app.ui.page == Page::Extract {
                Ic::Zip
            } else if n > 1 {
                Ic::Folder
            } else {
                widgets::file_icon(&name, app.list().first().is_some_and(|path| path.is_dir()))
            };
            let slot = if browse {
                line.with_max_x(line.right() - 110.)
            } else {
                line
            };
            if widgets::source_label(ui, p, slot, ic, &title, &app.input_total_label()) {
                hover.on_hover_text(title);
            }
            if browse {
                let target = line
                    .with_min_x(slot.right())
                    .shrink2(vec2(0., (line.height() - theme::CONTROL_H) * 0.5));
                let mut actions = widgets::pane(ui, "browse-quick", target);
                if widgets::toolbar_action(&mut actions, p, Ic::OpenArchive, "浏览归档", false)
                    .clicked()
                {
                    previewwin::open(app, app.list()[0].clone());
                }
            }
            if n > 1 {
                widgets::collapsible(ui, p, "文件清单", |ui| {
                    widgets::file_head(ui, p, files::action_width(ui.available_width()));
                    ui.allocate_ui(vec2(ui.available_width(), 164.), |ui| rows(app, ui, p));
                });
            }
            options(app, ui, p);
        });
}
