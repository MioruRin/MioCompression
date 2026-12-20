//! Responsive shared workspace for the main and Explorer windows.
use super::*;
use crate::app::previewwin;
use crate::engine::{algo::Algo, conflicts::Route, ConflictAct};
use egui::{vec2, Frame, RichText as T, ScrollArea, TextEdit, Ui};
use std::path::PathBuf;
use widgets::human_bytes as bytes;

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
    ui.add_space(theme::GAP_4 - theme::GAP_2);
}
fn heading(ui: &mut Ui, s: &str) {
    ui.label(T::new(s).font(theme::semibold(21.)));
}
pub(super) fn nav(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let wide = ctx.screen_rect().width() >= 1070. && !app.ui.nav_collapsed;
    let phase = widgets::sidebar_motion(ctx, "main-nav-width", wide);
    let opacity = egui::remap_clamp(phase, 0.57..=1., 0.0..=1.);
    let rail = p.sidebar_palette();
    egui::SidePanel::left("rail")
        .resizable(false)
        .exact_width(68. + 114. * phase)
        .show_separator_line(false)
        .frame(Frame::new().fill(rail.surface).inner_margin(12))
        .show(ctx, |ui| {
            let p = &rail;
            let page = app.ui.page;
            let marker = ui.painter().add(egui::Shape::Noop);
            ui.spacing_mut().item_spacing.y = 5.;
            let (r, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), 44. + 28. * phase),
                Sense::hover(),
            );
            let painter = ui.painter().with_clip_rect(r);
            // Keep a single wordmark and limit the font atlas to integral sizes.
            painter.text(
                r.left_top() + vec2(22. + 21. * phase, 22.),
                Align2::CENTER_CENTER,
                "MIO",
                theme::semibold((17. + 16. * phase).round()),
                p.text,
            );
            if phase > 0.84 {
                painter.text(
                    r.left_top() + vec2(12., 43.),
                    Align2::LEFT_TOP,
                    "C O M P R E S S I O N",
                    theme::mono(10.),
                    widgets::fade(p.text2, (phase - 0.84) / 0.16),
                );
            }
            if ctx.screen_rect().width() >= 1070.
                && widgets::nav_item(
                    ui,
                    p,
                    if wide { "收起侧栏" } else { "展开侧栏" },
                    Ic::PanelLeft,
                    None,
                    opacity,
                )
            {
                app.ui.nav_collapsed = !app.ui.nav_collapsed;
                ctx.request_repaint();
            }
            for (pg, title, ic) in [
                (Page::Compress, "压缩", Ic::Archive),
                (Page::Extract, "解压", Ic::Extract),
                (Page::History, "任务中心", Ic::List),
                (Page::Vault, "密码库", Ic::Key),
            ] {
                if pg == Page::History {
                    ui.add_space(10.);
                    ui.separator();
                    ui.add_space(10.);
                }
                if widgets::nav_item(ui, p, title, ic, (page == pg).then_some(marker), opacity) {
                    app.ui.page = pg;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let setting = matches!(
                    page,
                    Page::Settings
                        | Page::Appearance
                        | Page::About
                        | Page::Engine
                        | Page::Integrate
                );
                if widgets::nav_item(ui, p, "设置", Ic::Gear, setting.then_some(marker), opacity)
                {
                    app.ui.page = Page::Settings;
                }
                if widgets::nav_item(
                    ui,
                    p,
                    if p.dark {
                        "浅色模式"
                    } else {
                        "深色模式"
                    },
                    if p.dark { Ic::Sun } else { Ic::Moon },
                    None,
                    opacity,
                ) {
                    app.ui.prefs.follow_dark = false;
                    app.fade_to(!p.dark, ctx);
                }
            });
        });
    if matches!(
        app.ui.page,
        Page::Settings | Page::Appearance | Page::About | Page::Engine | Page::Integrate
    ) {
        egui::TopBottomPanel::top("settings-tabs")
            .show_separator_line(false)
            .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
                left: 24,
                right: 24,
                top: 10,
                bottom: 4,
            }))
            .show(ctx, |ui| {
                widgets::page_column(ui, |ui| {
                    // 设置页导航与其余选择控件统一为分段选择器：定宽格子左对齐，与下方正文左缘对齐
                    let tabs = [
                        (Page::Settings, "常规与归档"),
                        (Page::Appearance, "外观"),
                        (Page::Engine, "性能与引擎"),
                        (Page::Integrate, "系统集成"),
                        (Page::About, "关于"),
                    ];
                    let opts: Vec<&str> = tabs.iter().map(|(_, n)| *n).collect();
                    let cur = tabs
                        .iter()
                        .position(|(pg, _)| *pg == app.ui.page)
                        .unwrap_or(0);
                    if let Some(i) =
                        widgets::segmented_ex(ui, p, "settings-tab", &opts, cur, Some(132.))
                    {
                        app.ui.page = tabs[i].0;
                        app.ui.assoc_cache = None;
                    }
                });
            });
    }
}
fn general(app: &mut App, ui: &mut Ui, p: &Pal) {
    heading(ui, "常规与归档");
    ui.add_space(8.);
    widgets::section(ui, p, |ui| {
        widgets::switch_row(ui, p, &mut app.opt.open_after, "任务完成后打开输出文件夹");
        ui.separator();
        widgets::switch_row(
            ui,
            p,
            &mut app.ui.prefs.apply_backup,
            "写回归档前保留 .bak 备份",
        );
        ui.separator();
        widgets::switch_row(ui, p, &mut app.pw.save_pw, "默认记住解压密码");
        widgets::warning(ui, p, "密码库仅做混淆，共用电脑请勿保存敏感密码。");
    });
    ui.add_space(20.);
    widgets::section_title(ui, p, "快捷键");
    ui.add_space(8.);
    widgets::section(ui, p, |ui| {
        for (action, keys) in [
            ("添加文件", "Ctrl + O"),
            ("添加文件夹", "Ctrl + Shift + O"),
            ("取消任务", "Esc"),
        ] {
            ui.horizontal(|ui| {
                ui.label(action);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(T::new(keys).font(theme::mono(13.)).color(p.text2));
                });
            });
        }
    });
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
        Page::History | Page::Settings | Page::Integrate | Page::Engine | Page::About
    ) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
                left: 24,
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
                        if app.ui.page == Page::History {
                            history::show(app, ui, p);
                        } else {
                            widgets::page_column(ui, |ui| match app.ui.page {
                                Page::About => about(app, ui, p),
                                Page::Engine => engine_page(app, ui, p),
                                Page::Integrate => integrate(app, ui, p),
                                _ => general(app, ui, p),
                            });
                        }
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
    let compact = ctx.screen_rect().width() < 850.;
    // Keep the file area, stacked settings and footer on the same two edges.
    let inset = if compact { 54 } else { 30 };
    let panel_bg = p.panel();
    let mut start = false;
    let mut draw_action = |app: &App, ui: &mut Ui, action: Rect| {
        let hit = ui.interact(action, ui.id().with("start"), Sense::click());
        let reason = app.start_blocker();
        let active = reason.is_none();
        let c = if active {
            theme::mix(
                p.primary,
                p.primary_ink,
                0.055 * widgets::action_motion(&hit) + 0.075 * widgets::press_motion(&hit),
            )
        } else {
            theme::mix(panel_bg, p.text, 0.13)
        };
        let ink = if active { p.primary_ink } else { p.text2 };
        ui.painter().rect_filled(action, theme::RADIUS, c);
        ui.painter().text(
            action.left_center() + vec2(18., 0.),
            Align2::LEFT_CENTER,
            if app.enqueueing() {
                "加入队列"
            } else if ext {
                "开始解压"
            } else {
                "开始压缩"
            },
            theme::semibold(15.),
            ink,
        );
        widgets::icon(
            ui.painter(),
            action.right_center() - vec2(22., 0.),
            19.,
            Ic::ChevronRight,
            ink,
            1.6,
            c,
        );
        if active {
            start = hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
        } else if let Some(reason) = reason {
            hit.on_hover_text(reason);
        }
    };

    // 先分配整高的设置栏，底部的状态区只占文件列表宽度。
    if !compact {
        egui::SidePanel::right("options")
            .resizable(false)
            .exact_width((ctx.screen_rect().width() * 0.32).clamp(346., 420.))
            .show_separator_line(false)
            .frame(Frame::new().fill(panel_bg).inner_margin(egui::Margin {
                left: 22,
                right: 22,
                top: 20,
                bottom: 18,
            }))
            .show(ctx, |ui| {
                let ui = &mut transition.content(ui);
                let panel = ui.available_rect_before_wrap();
                let action = options_action(panel);
                let divider = action.top() - 18.;
                ui.painter()
                    .hline(action.x_range(), divider, Stroke::new(1., p.divider));
                draw_action(app, ui, action);
                let form = Rect::from_min_max(panel.min, Pos2::new(panel.right(), divider - 8.));
                let mut body = ui.new_child(egui::UiBuilder::new().max_rect(form));
                body.set_clip_rect(ui.clip_rect().intersect(form));
                // 表单已固定预留滚动区，滚动条出现时不再压缩内容。
                body.spacing_mut().scroll.floating_allocated_width = 0.;
                ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .id_salt("options-scroll")
                    .show(&mut body, |ui| {
                        ui.set_width(ui.available_width() - SCROLL_GUTTER);
                        ui.scope_builder(parameters::main_form().id_salt(ext), |ui| {
                            options(app, ui, p)
                        });
                    });
            });
    }
    egui::TopBottomPanel::bottom("run")
        .exact_height(FOOT_H)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(if compact { panel_bg } else { p.bg })
                .inner_margin(egui::Margin {
                    left: inset,
                    right: if compact { inset } else { 16 },
                    top: 18,
                    bottom: 18,
                }),
        )
        .show(ctx, |ui| {
            let ui = &mut transition.content(ui);
            let (mut r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), ACTION_H), Sense::hover());
            if compact {
                let width = (r.width() * 0.38).clamp(156., 228.).min(r.width());
                let action =
                    Rect::from_min_size(r.right_top() - vec2(width, 0.), vec2(width, ACTION_H));
                draw_action(app, ui, action);
                r.max.x = (action.left() - 12.).max(r.left());
            }
            let why = app.start_blocker();
            let active = why.is_none();
            let line = if let Some(msg) = why {
                msg.to_string()
            } else {
                format!(
                    "{} 项   ·   {}    →    {}",
                    app.list().len(),
                    bytes(app.total_input()),
                    destination(app)
                )
            };
            let fit = if active {
                widgets::compact_destination
            } else {
                widgets::ellipsize
            };
            let short = fit(ui, &line, &theme::ui(13.), (r.width() - 24.).max(10.));
            ui.painter().rect_filled(
                Rect::from_center_size(r.left_center() + vec2(4., 0.), Vec2::splat(6.)),
                0,
                if active { p.ok } else { p.text3 },
            );
            ui.painter().text(
                r.left_center() + vec2(18., 0.),
                Align2::LEFT_CENTER,
                short,
                theme::ui(13.),
                if !active && !app.list().is_empty() {
                    p.warn
                } else {
                    p.text2
                },
            );
            ui.interact(r, ui.id().with("result"), Sense::hover())
                .on_hover_text(line);
        });
    if start && app.start_blocker().is_none() {
        app.start(ctx);
    }
    egui::CentralPanel::default()
        .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
            left: inset,
            right: inset - SCROLL_GUTTER as i8,
            top: 14,
            bottom: 12,
        }))
        .show(ctx, |ui| {
            let ui = &mut transition.content(ui);
            Frame::new().fill(p.bg).inner_margin(0).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if compact {
                    ui.spacing_mut().scroll.floating_allocated_width = 0.;
                    ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - SCROLL_GUTTER).max(1.));
                            let height = if app.list().is_empty() {
                                232.
                            } else if ext && app.list().len() == 1 {
                                412.
                            } else {
                                300.
                            };
                            ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
                                files(app, ui, p, ext)
                            });
                            ui.separator();
                            egui::CollapsingHeader::new("任务设置")
                                .default_open(true)
                                .show_unindented(ui, |ui| {
                                    ui.scope_builder(parameters::main_form(), |ui| {
                                        options(app, ui, p)
                                    });
                                });
                        });
                } else {
                    files(app, ui, p, ext);
                }
            });
        });
    dialogs(app, ctx, p);
    true
}
use super::extract::destination;
pub(crate) fn dialogs(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if let Some(next) = app.desk.pending {
        widgets::dialog(ctx, p, "clear-pw", "切换格式并清空密码？", |ui| {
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
                    caption(ui, p, bytes(app.total_input()));
                });
            });
            if n == 1
                && app.ui.page == Page::Extract
                && widgets::inline_link(ui, p, "浏览归档").clicked()
            {
                previewwin::open(app, app.list()[0].clone());
            }
            if n > 1 {
                ui.collapsing("文件清单", |ui| {
                    widgets::file_head(ui, p, ROW_ACTIONS_W);
                    ui.allocate_ui(vec2(ui.available_width(), 164.), |ui| rows(app, ui, p));
                });
            }
            options(app, ui, p);
        });
}
