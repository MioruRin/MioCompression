//! Responsive shared workspace for the main and Explorer windows.
use super::*;
use crate::app::Command;
use crate::engine::{conflicts::Route, ConflictAct};
use mioui::{vec2, Frame, RichText as T, ScrollArea, TextEdit, Ui};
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
use parameters::options;
pub(in crate::app) mod volume;

fn caption(ui: &mut Ui, p: &Pal, s: impl Into<String>) {
    widgets::description(ui, p, s);
}
/// 表单字段标签：比正文小一档、降为次要色，让右边的当前值成为视觉主体。
use widgets::heading;
pub(super) fn workspace(
    app: &mut Screen,
    ctx: &mioui::Context,
    p: &Pal,
    transition: PageTransition,
) {
    let ext = app.ui().page == Page::Extract;
    let desk = ext || app.ui().page == Page::Compress;
    let width = ctx.available_rect().width();
    let splitter = desk.then(|| {
        widgets::RightSplitter::new(
            ctx,
            "desk-options-resize",
            &mut app.ui_mut().prefs.options_width,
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

fn settings_content(app: &mut Screen, root: &mut Ui, p: &Pal, transition: PageTransition) {
    let settings = matches!(
        app.ui().page,
        Page::Settings | Page::Appearance | Page::Integrate | Page::About | Page::Engine
    );
    if settings {
        root.set_display_cache(Some(&app.ui().page_labels));
    }
    let rect = root.max_rect();
    let inset = widgets::inset(rect.width());
    let mut body = rect.shrink2(vec2(inset, 0.));
    let tools = app.ui().page == Page::Tools;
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
        if app.ui().page == Page::Vault {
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
        widgets::page_column(ui, limit, |ui| match app.ui().page {
            Page::Queue => super::queue_panel::panel(app, ui),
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

pub(crate) fn dialogs(app: &mut Screen, ctx: &mioui::Context, p: &Pal) {
    if let Some(next) = app.pending_format() {
        let response = widgets::dialog(ctx, p, "clear-pw", "切换格式并清空密码？", |ui| {
            ui.label(format!(
                "{} 不支持加密。切换后将清除本次密码。",
                next.label()
            ));
            widgets::dialog_actions(ui, |ui| {
                if widgets::button(ui, p, "保留原格式", None, true, true, 34.).clicked() {
                    app.confirm_format(false);
                }
                if widgets::quiet_sized(ui, p, "清空并切换", true, 34.).clicked() {
                    app.confirm_format(true);
                }
            });
        });
        if response.should_close() {
            app.confirm_format(false);
        }
    }
    if !app.dropped().is_empty() {
        use crate::app::inputs::DropIntent;
        let response = widgets::dialog(ctx, p, "choose-archive", "检测到压缩包", |ui| {
            let single = app.dropped().len() == 1;
            let subtitle = if single {
                app.dropped()[0]
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else {
                format!("已拖入 {} 个文件", app.dropped().len())
            };
            ui.add(mioui::Label::new(T::new(&subtitle).font(theme::ui(13.))).truncate())
                .on_hover_text(&subtitle);
            if single
                && widgets::dialog_option(ui, p, Ic::Zip, "浏览归档", "查看压缩包内的文件和目录")
                    .clicked()
            {
                app.resolve_drop(DropIntent::Browse);
            }
            for (intent, ic, label, detail) in [
                (
                    DropIntent::Extract,
                    Ic::Extract,
                    "解压",
                    "选择保存位置和解压方式",
                ),
                (
                    DropIntent::Repack,
                    Ic::Archive,
                    "再次压缩",
                    "将压缩包作为文件打包",
                ),
            ] {
                if widgets::dialog_option(ui, p, ic, label, detail).clicked() {
                    app.resolve_drop(intent);
                }
            }
            ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                if widgets::button(ui, p, "取消", None, false, true, 34.).clicked() {
                    app.resolve_drop(DropIntent::Dismiss);
                }
            });
        });
        if response.should_close() {
            app.resolve_drop(DropIntent::Dismiss);
        }
    }
}
pub(crate) fn quick(app: &mut Screen, ui: &mut Ui, p: &Pal) {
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
            let browse = n == 1 && app.ui().page == Page::Extract;
            let title = if n > 1 {
                format!("{name} 等 {n} 项")
            } else {
                name.clone()
            };
            let (line, hover) = ui.allocate_exact_size(
                vec2(ui.available_width(), widgets::SOURCE_H),
                Sense::hover(),
            );
            let ic = if app.ui().page == Page::Extract {
                Ic::Zip
            } else if n > 1 {
                Ic::Folder
            } else {
                widgets::file_icon(&name, app.first_input_is_folder())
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
                    app.show_archive(app.list()[0].clone());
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
