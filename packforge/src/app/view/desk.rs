//! Responsive shared workspace for the main and Explorer windows.
use super::*;
use crate::app::previewwin;
use crate::engine::{algo::Algo, conflicts::Route, ConflictAct};
use egui::{vec2, Frame, RichText as T, ScrollArea, TextEdit, Ui};
use std::path::PathBuf;
use widgets::human_bytes as bytes;

mod history;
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

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Record {
    pub opts: engine::JobOptions,
    pub route: Route,
    pub policy: Option<ConflictAct>,
    #[serde(skip)]
    pub elevated: bool,
    pub encrypted: bool,
    #[serde(skip)]
    pub open_after: bool,
    #[serde(skip)]
    pub save_note: Option<String>,
    pub same_dir: bool,
    pub result: String,
    pub name: String,
}

pub(crate) struct FailedBatch {
    pub record: Record,
    pub items: Vec<(usize, engine::Fail)>,
}

impl FailedBatch {
    pub fn retry(&self, only: Option<usize>) -> Option<Record> {
        let mut opts = self.record.opts.clone();
        opts.inputs = self
            .items
            .iter()
            .filter(|(i, _)| only.is_none_or(|index| *i == index))
            .filter_map(|(i, _)| self.record.opts.inputs.get(*i).cloned())
            .collect();
        if opts.inputs.is_empty() {
            return None;
        }
        if self.record.route.per_source() {
            opts.out_dir = opts.inputs[0].parent()?.to_path_buf();
        }
        let mut record = Record::new(opts, self.record.route, self.record.policy);
        record.elevated = self.record.elevated;
        record.open_after = self.record.open_after;
        record.save_note = self.record.save_note.clone();
        Some(record)
    }

    pub fn resolve(&mut self, inputs: &[PathBuf]) {
        self.items
            .retain(|(i, _)| !inputs.contains(&self.record.opts.inputs[*i]));
    }
}

impl Record {
    pub fn new(opts: engine::JobOptions, route: Route, policy: Option<ConflictAct>) -> Self {
        let name = opts
            .out_name
            .clone()
            .unwrap_or_else(|| match opts.inputs.as_slice() {
                [src] => src
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                inputs => format!("{} 个归档", inputs.len()),
            });
        let encrypted = opts.password.is_some();
        Self {
            opts,
            route,
            policy,
            open_after: false,
            save_note: None,
            elevated: false,
            encrypted,
            same_dir: false,
            result: String::new(),
            name,
        }
    }

    pub(crate) fn restore_compression(&self, open_after: bool) -> crate::app::Opt {
        let o = &self.opts;
        crate::app::Opt {
            format: o.format,
            algo: o.algo,
            level: o.level,
            block_mb: o.block_mb,
            vol_mb: o.volume_mb,
            head_encrypt: o.head_encrypt,
            solid: o.solid,
            dict_mb: o.dict_mb,
            threads: o.threads,
            verify: o.verify,
            same_dir: self.same_dir,
            out_dir: o.out_dir.display().to_string(),
            out_name: o.out_name.clone().unwrap_or_default(),
            open_after,
        }
    }

    pub(crate) fn restore_extraction(&self, desk: &mut Desk) {
        desk.extraction = self.route.with_source(false);
        desk.per_source = self.route.per_source();
        desk.conflict = self
            .policy
            .filter(|act| *act != ConflictAct::Overwrite || desk.remember_overwrite);
        desk.remember_overwrite &= desk.conflict == Some(ConflictAct::Overwrite);
    }

    pub fn with_password(mut self, password: String) -> Self {
        self.opts.password = Some(password);
        self.encrypted = true;
        self
    }
}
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

    pub fn finish(&mut self, status: String) {
        if let Some(mut rec) = self.current.take() {
            rec.opts.password = None;
            rec.save_note = None;
            rec.result = status;
            self.history.insert(0, rec);
            self.history.truncate(50);
        }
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
    ui.label(T::new(s.into()).size(12.5).color(p.text2));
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
fn overline(ui: &mut Ui, p: &Pal, s: &str) {
    ui.label(T::new(s).font(theme::mono(11.)).color(p.text3));
}
pub(super) fn nav(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let wide = ctx.screen_rect().width() >= 1070. && !app.ui.nav_collapsed;
    let phase = widgets::sidebar_motion(ctx, "main-nav-width", wide);
    let opacity = egui::remap_clamp(phase, 0.57..=1., 0.0..=1.);
    egui::SidePanel::left("rail")
        .resizable(false)
        .exact_width(68. + 114. * phase)
        .show_separator_line(false)
        .frame(Frame::new().fill(p.surface).inner_margin(12))
        .show(ctx, |ui| {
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
                    false,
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
                if widgets::nav_item(ui, p, title, ic, app.ui.page == pg, opacity) {
                    app.ui.page = pg;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let setting = matches!(
                    app.ui.page,
                    Page::Settings
                        | Page::Appearance
                        | Page::About
                        | Page::Engine
                        | Page::Integrate
                );
                if widgets::nav_item(ui, p, "设置", Ic::Gear, setting, opacity) {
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
                    false,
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
                left: 30,
                right: 30,
                top: 10,
                bottom: 4,
            }))
            .show(ctx, |ui| {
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
    }
}
fn general(app: &mut App, ui: &mut Ui, p: &Pal) {
    heading(ui, "常规与归档");
    ui.add_space(8.);
    widgets::section_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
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
        caption(ui, p, "密码库仅做混淆，共用电脑请勿保存敏感密码。");
    });
    ui.add_space(20.);
    ui.label(T::new("快捷键").font(theme::semibold(16.)));
    ui.add_space(8.);
    widgets::section_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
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
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(30, 22)),
            )
            .show(ctx, |ui| {
                let ui = &mut transition.content(ui);
                let page = app.page_key();
                ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .id_salt(page)
                    .show(ui, |ui| {
                        // 为浮动滚动条留出独立的交互空间。
                        ui.set_max_width((ui.available_width() - 14.).max(1.));
                        ui.spacing_mut().item_spacing.y = 10.;
                        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
                        if app.ui.page == Page::About {
                            return about(app, ui, p);
                        }
                        if app.ui.page == Page::Engine {
                            return engine_page(app, ui, p);
                        }
                        if app.ui.page == Page::Integrate {
                            return integrate(app, ui, p);
                        }
                        if app.ui.page == Page::Settings {
                            general(app, ui, p)
                        } else {
                            history::show(app, ui, p)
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
    let panel_bg = theme::mix(p.bg, p.surface, 0.58);
    let mut start = false;
    let mut draw_action = |app: &App, ui: &mut Ui, action: Rect| {
        let hit = ui.interact(action, ui.id().with("start"), Sense::click());
        let reason = app.start_blocker();
        let active = reason.is_none();
        let c = if active {
            if hit.hovered() || hit.has_focus() {
                p.accent_hover
            } else {
                p.accent
            }
        } else {
            theme::mix(panel_bg, p.text, 0.13)
        };
        let ink = if active { p.on_accent } else { p.text2 };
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
            .exact_width((ctx.screen_rect().width() * 0.36).clamp(346., 490.))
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
                        ui.push_id(ext, |ui| options(app, ui, p));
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
                    left: 30,
                    right: if compact { 30 } else { 16 },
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
            let short = widgets::ellipsize(ui, &line, &theme::ui(13.), (r.width() - 24.).max(10.));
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
            left: 30,
            right: 16,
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
                                .show(ui, |ui| options(app, ui, p));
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
fn hero(app: &mut App, ui: &mut Ui, p: &Pal, ext: bool) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter();
    let compact = rect.height() < 350.;
    let top = rect.top() + if compact { 0. } else { 7. };
    painter.text(
        Pos2::new(rect.left(), top),
        Align2::LEFT_TOP,
        if ext {
            "02   /   ARCHIVE INDEX"
        } else {
            "01   /   FILE INDEX"
        },
        theme::mono(11.),
        p.text2,
    );
    painter.text(
        Pos2::new(rect.right(), top),
        Align2::RIGHT_TOP,
        "000   ITEMS",
        theme::mono(11.),
        p.text3,
    );
    let area = Rect::from_min_max(
        rect.min + vec2(0., if compact { 32. } else { 47. }),
        rect.max - vec2(0., if compact { 49. } else { 64. }),
    );
    let resp = ui
        .interact(area, ui.id().with("drop-area"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        app.pick(PendingPick::AddInputs);
    }
    let t = widgets::motion(ui.ctx(), resp.id, resp.hovered(), 0.16);
    let grid = theme::mix(p.bg, theme::dash(p), 0.65 + 0.2 * t);
    painter.rect_filled(
        area,
        theme::RADIUS,
        theme::mix(p.bg, p.card, 0.19 + 0.48 * t),
    );
    let cx = area.center().x;
    let cy = area.center().y;
    let nx = (area.width() / 48.) as i32;
    let ny = (area.height() / 48.) as i32;
    for x in -nx..=nx {
        for y in -ny..=ny {
            if x.abs() < 6 && y.abs() < 3 {
                continue;
            }
            painter.circle_filled(
                Pos2::new(cx + 24. * x as f32, cy + 24. * y as f32),
                0.82,
                grid,
            );
        }
    }
    for (pt, x, y) in [
        (area.left_top(), 1., 1.),
        (area.left_bottom(), 1., -1.),
        (area.right_top(), -1., 1.),
        (area.right_bottom(), -1., -1.),
    ] {
        for delta in [vec2(x, 0.), vec2(0., y)] {
            painter.line_segment([pt, pt + delta * (14. + 7. * t)], Stroke::new(1.3, p.text2));
        }
    }
    let c = area.center();
    widgets::icon(
        painter,
        c - vec2(0., 44. + 3. * t),
        28.,
        if ext { Ic::Extract } else { Ic::FolderPlus },
        p.accent,
        1.6,
        p.bg,
    );
    painter.text(
        c,
        Align2::CENTER_CENTER,
        if ext {
            "将压缩包拖到这里"
        } else {
            "将文件或文件夹拖到这里"
        },
        theme::semibold(if compact { 19. } else { 23. }),
        p.text,
    );
    painter.text(
        c + vec2(0., 34.),
        Align2::CENTER_CENTER,
        if ext {
            "点击选择归档，预览文件内容"
        } else {
            "点击选择文件，支持多选"
        },
        theme::ui(13.),
        p.text3,
    );
    let bottom = area.bottom() + 9.;
    for (i, title) in (if ext {
        vec!["选择压缩包"]
    } else {
        vec!["选择文件", "选择文件夹"]
    })
    .iter()
    .enumerate()
    {
        let r = Rect::from_min_size(
            Pos2::new(rect.left() + 125. * i as f32, bottom),
            vec2(116., 36.),
        );
        let hit = ui
            .interact(r, ui.id().with(("add", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if hit.hovered() {
            p.accent_hover
        } else {
            p.text
        };
        widgets::icon(
            painter,
            r.left_center() + vec2(8., 0.),
            15.,
            Ic::Plus,
            color,
            1.5,
            p.bg,
        );
        painter.text(
            r.left_center() + vec2(23., 0.),
            Align2::LEFT_CENTER,
            title,
            theme::semibold(14.),
            color,
        );
        if hit.clicked() {
            app.pick(if i == 0 {
                PendingPick::AddInputs
            } else {
                PendingPick::AddFolders
            });
        }
    }
    if rect.width() > 400. {
        painter.text(
            Pos2::new(rect.right(), bottom + 18.),
            Align2::RIGHT_CENTER,
            "CTRL + O",
            theme::mono(11.),
            p.text3,
        );
    }
    ui.advance_cursor_after_rect(rect);
}
fn files(app: &mut App, ui: &mut Ui, p: &Pal, ext: bool) {
    let n = app.list().len();
    if n == 0 {
        hero(app, ui, p, ext);
        return;
    }
    let title = match (ext, n) {
        (false, _) => "压缩文件",
        (true, 1) => "解压文件",
        _ => "批量解压",
    };
    let compact = ui.available_width() < if ext { 270. } else { 390. };
    ui.horizontal(|ui| {
        heading(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if widgets::toolbar_action(ui, p, Ic::Trash, "清空", compact).clicked() {
                app.clear_inputs();
            }
            let (divider, _) = ui.allocate_exact_size(vec2(1., 14.), Sense::hover());
            ui.painter().rect_filled(divider, 0, p.border);
            if !ext
                && widgets::toolbar_action(ui, p, Ic::FolderPlus, "添加文件夹", compact).clicked()
            {
                app.pick(PendingPick::AddFolders);
            }
            if widgets::toolbar_action(ui, p, Ic::Plus, "添加", compact).clicked() {
                app.pick(PendingPick::AddInputs);
            }
        });
    });
    if app.list().is_empty() {
        return;
    }
    caption(
        ui,
        p,
        format!(
            "{} 项    ·    {}",
            app.list().len(),
            bytes(app.total_input())
        ),
    );
    // 表头与行共用归档管理列表的列位：名称 / 类型 / 大小
    widgets::file_head(ui, p, ROW_ACTIONS_W);
    if ext && app.list().len() == 1 {
        row(app, ui, p, 0);
        if !app.list().is_empty() {
            archive(app, ui, p);
        }
    } else {
        rows(app, ui, p);
    }
}
/// 行尾动作区宽度：三枚 30px 图标按钮（打开位置 / 更多操作 / 移出列表）加间距。
const ROW_ACTIONS_W: f32 = 102.;
fn rows(app: &mut App, ui: &mut Ui, p: &Pal) {
    let n = app.list().len();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("files").show_rows(
            ui,
            widgets::FILE_ROW_H,
            n,
            |ui, range| {
                for i in range {
                    if i < app.list().len() {
                        row(app, ui, p, i);
                    }
                }
            },
        );
    });
}
fn row(app: &mut App, ui: &mut Ui, p: &Pal, i: usize) {
    let path = app.list()[i].clone();
    let (name, kind) = app.input_label(&path);
    let kind = if kind.is_empty() {
        "文件".to_string()
    } else {
        kind
    };
    let folder = path.is_dir();
    let arc = !folder
        && (app.ui.page == Page::Extract
            || matches!(preview::kind_of(&name, false), preview::Kind::Archive));

    ui.push_id(i, |ui| {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, widgets::FILE_ROW_H), Sense::hover());
        let hot = widgets::file_row_bg(ui, p, rect);
        let (kind_x, _) = widgets::file_cols(rect.right(), ROW_ACTIONS_W);
        let ic = if arc {
            Ic::Zip
        } else {
            widgets::file_icon(&name, folder)
        };
        let size = widgets::human_bytes(app.size_of(&path));
        widgets::file_cells(
            ui,
            p,
            rect,
            ROW_ACTIONS_W,
            widgets::FileEntry {
                icon: ic,
                name: &name,
                kind: &kind,
                size: &size,
            },
        );

        // 名称热区：归档点击打开归档管理，其余在资源管理器中定位
        let hit = Rect::from_min_max(
            Pos2::new(rect.left() + 36., rect.top()),
            Pos2::new(kind_x - 8., rect.bottom()),
        );
        let r = ui
            .interact(hit, ui.id().with("name"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(path.display().to_string());
        if r.clicked() {
            if arc {
                previewwin::open(app, path.clone());
            } else {
                locate(&path);
            }
        }

        // 行尾动作区：固定在右侧，表头与各行的列线因此保持对齐
        let ar = Rect::from_min_max(
            Pos2::new(rect.right() - ROW_ACTIONS_W + 4., rect.top()),
            Pos2::new(rect.right() - 4., rect.bottom()),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ar)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.;
        if widgets::file_action(&mut child, p, Some(Ic::Close), "移出列表", hot, false).clicked()
        {
            app.remove_input(i);
            return;
        }
        if arc {
            let id = child.make_persistent_id(("actions", &path));
            let open = child.memory(|m| m.is_popup_open(id));
            let button = widgets::file_action(&mut child, p, None, "更多操作", hot, open);
            if button.clicked() {
                child.memory_mut(|m| m.toggle_popup(id));
            }
            let side = if child.ctx().screen_rect().bottom() - button.rect.bottom() < 170. {
                egui::AboveOrBelow::Above
            } else {
                egui::AboveOrBelow::Below
            };
            let mut anchor = button.clone();
            anchor.rect = anchor.rect.expand2(vec2(0., 4.));
            egui::popup::popup_above_or_below_widget(
                &child,
                id,
                &anchor,
                side,
                egui::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_width(180.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    if widgets::menu_item(ui, p, "在文件夹中显示", Some(Ic::Folder), false)
                        .clicked()
                    {
                        locate(&path);
                    }
                    if widgets::menu_item(ui, p, "浏览归档", Some(Ic::Zip), false).clicked() {
                        previewwin::open(app, path.clone());
                    }
                    widgets::menu_separator(ui, p);
                    ui.add_enabled_ui(!app.busy(), |ui| {
                        if widgets::menu_item(ui, p, "校验归档", Some(Ic::Check), false).clicked()
                        {
                            app.start_verify(path.clone());
                        }
                        if widgets::menu_item(ui, p, "解压到此处", Some(Ic::Extract), false)
                            .clicked()
                        {
                            app.extract_archive_here(path.clone());
                        }
                        if widgets::menu_item(ui, p, "再次压缩", Some(Ic::Archive), false).clicked()
                        {
                            app.compress_now(ui.ctx(), vec![path.clone()]);
                        }
                    });
                },
            );
        } else if widgets::file_action(
            &mut child,
            p,
            Some(Ic::Folder),
            if folder {
                "打开文件夹"
            } else {
                "在文件夹中显示"
            },
            hot,
            false,
        )
        .clicked()
        {
            locate(&path);
        }
    });
}
fn locate(path: &std::path::Path) {
    if path.is_dir() {
        crate::sysdlg::reveal_dir(path);
    } else {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
}
fn archive(app: &mut App, ui: &mut Ui, p: &Pal) {
    if app.desk.source != app.list()[0] {
        app.desk.source = app.list()[0].clone();
        app.desk.folder.clear();
        app.desk.query.clear();
    }
    // 文件表行底已有发丝线，不再叠第二条分隔线
    ui.add_space(theme::GAP_2);
    match &app.files.preview {
        Some((
            _,
            preview::Preview::List {
                items,
                files,
                bytes: total,
                more,
            },
        )) => {
            if items.is_empty() && app.files.preview_rx.is_some() {
                reading(ui, p);
                return;
            }
            caption(
                ui,
                p,
                format!(
                    "{} 项   ·   展开后 {}{}",
                    files,
                    bytes(*total),
                    if *more {
                        "   ·   仅显示前 5000 项"
                    } else {
                        ""
                    }
                ),
            );
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.desk.query)
                    .hint_text("搜索归档内容")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );
            let dir = &mut app.desk.folder;
            let q = app.desk.query.trim().to_lowercase();
            if q.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let mut jump = None;
                    if widgets::inline_link(ui, p, "根目录").clicked() {
                        jump = Some(String::new());
                    }
                    let mut part = String::new();
                    for seg in dir.split('/').filter(|s| !s.is_empty()) {
                        part.push_str(seg);
                        part.push('/');
                        ui.label("/");
                        if widgets::inline_link(ui, p, seg).clicked() {
                            jump = Some(part.clone());
                        }
                    }
                    if let Some(s) = jump {
                        *dir = s;
                    }
                });
            }
            let cache = &mut app.desk.directory_cache;
            if cache
                .as_ref()
                .is_some_and(|v| v.folder != *dir || v.query != q)
            {
                *cache = None;
            }
            let nodes = &cache
                .get_or_insert_with(|| {
                    let mut map = std::collections::BTreeMap::new();
                    for item in items {
                        let name = item.name.replace('\\', "/");
                        let (s, folder) = if q.is_empty() {
                            let Some(tail) = name.strip_prefix(dir.as_str()) else {
                                continue;
                            };
                            let s = tail.split('/').next().unwrap_or("");
                            (s, item.is_dir || tail.contains('/'))
                        } else {
                            if !name.to_lowercase().contains(&q) {
                                continue;
                            }
                            (name.trim_end_matches('/'), item.is_dir)
                        };
                        if !s.is_empty() {
                            map.insert((!folder, s.to_owned()), item.size);
                        }
                    }
                    DirectoryCache {
                        folder: dir.clone(),
                        query: q.clone(),
                        nodes: map.into_iter().collect(),
                    }
                })
                .nodes;
            let mut selected = None;
            let mut extract = None;
            if nodes.is_empty() {
                caption(
                    ui,
                    p,
                    if q.is_empty() {
                        "目录为空"
                    } else {
                        "未找到匹配项"
                    },
                );
            }
            if !nodes.is_empty() {
                widgets::file_head(ui, p, ROW_ACTIONS_W);
            }
            ui.spacing_mut().item_spacing.y = 0.;
            ScrollArea::vertical()
                .id_salt(("tree", dir.clone(), &q))
                .show_rows(ui, widgets::FILE_ROW_H, nodes.len(), |ui, range| {
                    for i in range {
                        let ((file, name), size) = &nodes[i];
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), widgets::FILE_ROW_H),
                            Sense::hover(),
                        );
                        let hot = widgets::file_row_bg(ui, p, rect);
                        let size = if *file { bytes(*size) } else { "—".into() };
                        widgets::file_cells(
                            ui,
                            p,
                            rect,
                            ROW_ACTIONS_W,
                            widgets::FileEntry {
                                icon: widgets::file_icon(name, !file),
                                name,
                                kind: &widgets::file_kind(name, !file),
                                size: &size,
                            },
                        );
                        let path = if q.is_empty() {
                            format!("{dir}{name}")
                        } else {
                            name.clone()
                        };
                        let hit = rect.with_max_x(rect.right() - ROW_ACTIONS_W);
                        let open = ui
                            .interact(hit, ui.id().with(("entry", i)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(&path)
                            .clicked();
                        if *file {
                            let mut actions = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(
                                        rect.with_min_x(rect.right() - ROW_ACTIONS_W)
                                            .with_max_x(rect.right() - 4.),
                                    )
                                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                            );
                            if widgets::file_action(
                                &mut actions,
                                p,
                                Some(Ic::FolderOutput),
                                "解压到…",
                                hot,
                                false,
                            )
                            .clicked()
                            {
                                extract = Some(path);
                            } else if open {
                                selected = Some(path);
                            }
                        } else if open {
                            app.desk.query.clear();
                            *dir = format!("{path}/");
                        }
                    }
                });
            if let Some(name) = extract {
                if !app.busy() && app.ui.pick_job.is_none() {
                    app.desk.single = Some((app.desk.source.clone(), name));
                    app.pick(PendingPick::SingleExtract);
                } else {
                    app.toast("请先完成当前操作", true);
                }
            }
            if let Some(name) = selected {
                previewwin::open_entry(app, app.desk.source.clone(), name);
            }
        }
        Some((_, preview::Preview::Locked { wrong })) => {
            caption(
                ui,
                p,
                if *wrong {
                    "密码不正确，请重新输入"
                } else {
                    "目录已加密，请填写解压密码"
                },
            );
            if widgets::button_ex(
                ui,
                p,
                "解锁目录",
                None,
                widgets::BtnKind::Secondary,
                !app.pw.password.is_empty(),
                30.,
            )
            .clicked()
            {
                app.desk.directory_cache = None;
                app.files.preview = None;
                app.files.preview_rx = None;
            }
        }
        Some((_, preview::Preview::Info { lines, note })) => {
            for (a, b) in lines {
                caption(ui, p, format!("{a}   {b}"));
            }
            caption(ui, p, note);
        }
        Some((_, preview::Preview::Failed(e))) => {
            ui.colored_label(p.err, e);
        }
        None => reading(ui, p),
    }
}
/// 归档目录读取中的占位：14 号转圈与说明同一行、垂直居中，左对齐到内容左缘。
fn reading(ui: &mut Ui, p: &Pal) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.add(egui::Spinner::new().size(14.));
        caption(ui, p, "正在读取目录…");
    });
}
fn profile(f: Format, n: usize) -> (Algo, i32) {
    match f {
        Format::Zip => (Algo::Deflate, [1, 5, 9][n]),
        Format::SevenZ => (Algo::Xz, [1, 5, 9][n]),
        _ => [(Algo::Lz4, 0), (Algo::Zstd, 3), (Algo::Xz, 9)][n],
    }
}
fn preset(app: &mut App, n: usize) {
    let (a, l) = profile(app.opt.format, n);
    if !matches!(app.opt.format, Format::Zip | Format::SevenZ) {
        app.set_algo(a);
    }
    app.opt.level = l;
}
fn parameters(o: &crate::app::Opt) -> String {
    format!(
        "{},{},{},{},{},{},{},{}",
        o.algo.id(),
        o.level,
        o.threads,
        o.block_mb,
        o.verify as u8,
        o.vol_mb,
        o.solid as u8,
        o.dict_mb
    )
}

fn apply_parameters(app: &mut App, data: &str) -> bool {
    let Ok(values) = data
        .split(',')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    let [id, l, t, b, v, vol, s, d] = values[..] else {
        return false;
    };
    let Some(a) = u8::try_from(id).ok().and_then(Algo::from_id) else {
        return false;
    };
    let o = &mut app.opt;
    let f = o.format;
    o.algo = a;
    o.level = l.min(i32::MAX as u32) as i32;
    o.threads = (t as usize).clamp(1, app.sys.hw.logical.max(1));
    o.block_mb = b.clamp(1, 16);
    o.verify = v == 1;
    o.vol_mb = vol.min(f.vol_max_mb());
    o.solid = s == 1;
    o.dict_mb = d.clamp(1, 1536);
    app.set_format(f);
    true
}

fn switch_format(app: &mut App, f: Format) {
    // 当前格式随主配置保存，离开时另存一份，避免覆盖手动预设。
    app.ui
        .prefs
        .last_options
        .insert(app.opt.format.code().into(), parameters(&app.opt));
    app.set_format(f);
    if let Some(data) = app.ui.prefs.last_options.get(f.code()).cloned() {
        if apply_parameters(app, &data) {
            return;
        }
    }
    preset(app, 1);
}

fn preference_row(ui: &mut Ui, p: &Pal, active: Option<usize>) -> Option<usize> {
    let labels = ["快速", "平衡", "极限"];
    let width = ui.available_width();
    let choices = |ui: &mut Ui| {
        widgets::segmented_ex(
            ui,
            p,
            "level",
            &labels,
            active.unwrap_or(usize::MAX),
            Some(68.),
        )
    };
    // 自定义提示与档位共用固定行高，滑杆跨过预设值时不改变布局。
    if width < 276. {
        ui.horizontal(|ui| {
            field_label(ui, p, "压缩偏好");
            if active.is_none() {
                caption(ui, p, "自定义参数");
            }
        });
        return choices(ui);
    }
    ui.horizontal(|ui| {
        let title = match active {
            None if width >= 350. => "压缩偏好  ·  自定义",
            None => "自定义参数",
            Some(_) => "压缩偏好",
        };
        field_label(ui, p, title);
        ui.add_space((ui.available_width() - 204.).max(0.));
        choices(ui)
    })
    .inner
}

fn formats(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut f = app.opt.format;
    ui.horizontal(|ui| {
        field_label(ui, p, "输出格式");
        let gap = (ui.available_width() - 204.).max(0.);
        ui.add_space(gap);
        widgets::choice(
            ui,
            p,
            "format",
            &mut f,
            &[
                (Format::Zip, "ZIP   ·   通用兼容"),
                (Format::SevenZ, "7z   ·   高压缩率"),
                (Format::Csa, "CSA   ·   高速多核"),
                (Format::Tar, "TAR   ·   打包归档"),
                (Format::Raw, "单文件流   ·   仅一个文件"),
            ],
        );
    });
    if f != app.opt.format {
        if !matches!(f, Format::Zip | Format::SevenZ)
            && (app.desk.encrypt || !app.pw.comp_pw.is_empty() || !app.pw.comp_pw2.is_empty())
        {
            app.desk.pending = Some(f);
        } else {
            switch_format(app, f);
        }
    }
    let f = app.opt.format;
    if f == Format::Csa {
        caption(ui, p, "适合本地备份。接收方需使用支持 CSA 的工具。");
    }
    if f == Format::Raw
        && (app.list().len() > 1 || app.list().first().is_some_and(|v| v.is_dir()))
        && ui.link("多项或文件夹建议使用 ZIP，点击切换").clicked()
    {
        switch_format(app, Format::Zip);
    }
    if !app.list().is_empty()
        && app.list().iter().take(40).all(|v| {
            v.extension().is_some_and(|e| {
                matches!(
                    e.to_string_lossy().to_ascii_lowercase().as_str(),
                    "mp4" | "jpeg" | "jpg" | "7z" | "zip" | "png" | "webp" | "mkv" | "mp3"
                )
            })
        })
        && !(f == Format::Tar && app.opt.algo == Algo::Store)
    {
        caption(ui, p, "这些文件通常已压缩，建议快速打包。");
        if ui.link("使用快速模式").clicked() {
            preset(app, 0);
        }
    }
    let fixed = matches!(f, Format::Zip | Format::SevenZ);
    let active = (0..3).find(|&i| {
        let (algo, level) = profile(f, i);
        level == app.opt.level && (fixed || algo == app.opt.algo)
    });
    if let Some(i) = preference_row(ui, p, active) {
        preset(app, i);
    }
    if fixed {
        let mut en = app.desk.encrypt
            || !app.pw.comp_pw.is_empty()
            || !app.pw.comp_pw2.is_empty()
            || (f == Format::SevenZ && app.opt.head_encrypt);
        if widgets::switch_row(ui, p, &mut en, "文件加密   ·   AES-256") && !en {
            clear_pw(app);
        }
        app.desk.encrypt = en;
        if en {
            let show = app.pw.comp_show_pw;
            let field = widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.comp_pw)
                    .password(!show)
                    .hint_text("输入密码")
                    .margin(egui::Margin {
                        left: 10,
                        right: 34,
                        top: 8,
                        bottom: 8,
                    })
                    .desired_width(f32::INFINITY),
            );
            widgets::reveal(
                ui,
                p,
                field.rect.with_max_x(field.rect.right() + 34.),
                &mut app.pw.comp_show_pw,
            );
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.comp_pw2)
                    .password(!show)
                    .hint_text("确认密码")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );

            if f == Format::SevenZ {
                widgets::check(ui, p, &mut app.opt.head_encrypt, "同时加密文件名");
            }
            if app.pw.comp_pw != app.pw.comp_pw2 {
                ui.add(
                    egui::Label::new(T::new("两次输入的密码不一致").size(12.5).color(p.err))
                        .truncate(),
                );
            }
        }
    }
    let id = ui.make_persistent_id("advanced-options");
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        app.ui.prefs.advanced
            || cfg!(feature = "shot") && std::env::var_os("MIO_ADVANCED").is_some(),
    );
    let mut toggle = false;
    let mut header = state.show_header(ui, |ui| {
        toggle = ui
            .add(
                egui::Label::new(T::new("高级设置").font(theme::semibold(13.)).color(p.text))
                    .sense(Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            preset_trigger(app, ui, p);
        });
    });
    if toggle {
        header.toggle();
    }
    app.ui.prefs.advanced = header.is_open();
    header.body(|ui| advanced(app, ui, p));
}

fn clear_pw(app: &mut App) {
    app.pw.comp_pw.clear();
    app.pw.comp_pw2.clear();
    app.pw.comp_show_pw = false;
    app.opt.head_encrypt = false;
    app.desk.encrypt = false;
}
const RAIL_VALUE_WIDTH: f32 = 32.;

fn rail<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    title: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
) -> Rect {
    ui.horizontal(|ui| {
        ui.label(title).on_hover_text(if title == "压缩等级" {
            "等级越高通常压得越小，耗时和内存占用也可能增加。"
        } else {
            "提高并行度可加快处理，也会增加处理器负载和内存占用。"
        });
        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
        let track_width = ui.available_width() - RAIL_VALUE_WIDTH - ui.spacing().item_spacing.x;
        let (r, hit) =
            ui.allocate_exact_size(vec2(track_width.max(22.), theme::CONTROL_H), Sense::click_and_drag());
        let a = r.left() + 7.;
        let b = r.right() - 7.;
        let y = r.center().y;
        let lo = range.start().to_f64();
        let span = range.end().to_f64() - lo;
        if hit.clicked() || hit.drag_started() {
            hit.request_focus();
        }
        if hit.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    hit.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                )
            });
            let step = ui.input(|i| {
                i.num_presses(egui::Key::ArrowRight) as f64
                    - i.num_presses(egui::Key::ArrowLeft) as f64
            });
            *value = N::from_f64((value.to_f64() + step).clamp(lo, lo + span));
        }
        if hit.double_clicked() {
            *value = N::from_f64(recommended.to_f64().clamp(lo, lo + span));
        } else if let Some(pos) = hit.interact_pointer_pos() {
            *value = N::from_f64(
                (lo + span * egui::remap_clamp(pos.x, a..=b, 0.0..=1.0) as f64).round(),
            );
        }
        let t = ((value.to_f64() - lo) / span.max(1.)).clamp(0., 1.) as f32;
        let c = Pos2::new(a + t * (b - a), y);
        let painter = ui.painter();
        painter.line_segment(
            [Pos2::new(a, y), Pos2::new(b, y)],
            Stroke::new(2., p.border),
        );
        painter.line_segment([Pos2::new(a, y), c], Stroke::new(2., p.accent));
        let size = if hit.hovered() || hit.dragged() {
            12.
        } else {
            10.
        };
        painter.rect_filled(
            Rect::from_center_size(c, Vec2::splat(size)),
            theme::RADIUS,
            p.accent,
        );
        if hit.has_focus() {
            painter.rect_stroke(
                r,
                theme::RADIUS as f32,
                Stroke::new(1., p.accent),
                egui::StrokeKind::Inside,
            );
        }
        hit.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "左右方向键微调，双击恢复推荐值 {}",
                recommended.to_f64()
            ));
        let (readout, _) = ui.allocate_exact_size(
            vec2(RAIL_VALUE_WIDTH, theme::CONTROL_H),
            Sense::hover(),
        );
        ui.painter().text(
            readout.right_center(),
            Align2::RIGHT_CENTER,
            format!("{:.0}", value.to_f64()),
            theme::semibold(13.),
            p.text,
        );
        r
    })
    .inner
}
#[test]
fn rail_keeps_position_across_presets_and_accepts_keyboard_and_double_click() {
    use egui::{Event, Key, PointerButton, RawInput};
    for (width, scale, dark) in [
        (200., 1., false),
        (220., 1.25, true),
        (300., 1.5, true),
        (420., 2., false),
    ] {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx.set_pixels_per_point(scale);
        let p = theme::pal(dark);
        let mut level = 3;
        let mut frame = |events| {
            let mut bounds = Rect::NOTHING;
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(width);
                        let _ = preference_row(ui, &p, (level == 3).then_some(1));
                        let right = ui.max_rect().right();
                        bounds = rail(ui, &p, "压缩等级", &mut level, 1..=22, 3);
                        assert!(bounds.right() + RAIL_VALUE_WIDTH <= right + 1.);
                    });
                },
            );
            (bounds, level)
        };
        let (rect, _) = frame(vec![]);
        let point = |v: f32| {
            Pos2::new(
                rect.left() + 7. + (rect.width() - 14.) * (v - 1.) / 21.,
                rect.center().y,
            )
        };
        let click = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(point(3.)), click(point(3.), true)]);
        for n in [8, 4, 3, 4] {
            assert_eq!(frame(vec![Event::PointerMoved(point(n as f32))]), (rect, n));
        }
        frame(vec![click(point(4.), false)]);
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        assert_eq!(frame(vec![key(Key::ArrowRight)]), (rect, 5));
        assert_eq!(frame(vec![key(Key::ArrowLeft)]), (rect, 4));
        for _ in 0..2 {
            frame(vec![
                Event::PointerMoved(point(10.)),
                click(point(10.), true),
            ]);
            frame(vec![click(point(10.), false)]);
        }
        assert_eq!(frame(vec![]), (rect, 3));
    }
}

fn parameter_row(ui: &mut Ui, p: &Pal, label: &str, hint: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(T::new(label).size(13.).color(p.text2))
            .on_hover_text(hint);
        let space = ui.available_width();
        ui.add_space((space - 138.).max(0.));
        control(ui);
    });
}

fn advanced(app: &mut App, ui: &mut Ui, p: &Pal) {
    let f = app.opt.format;
    if matches!(f, Format::Zip | Format::SevenZ) {
        ui.horizontal(|ui| {
            field_label(ui, p, "压缩算法");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                caption(ui, p, if f == Format::Zip { "Deflate" } else { "LZMA2" });
            });
        });
        if f == Format::SevenZ {
            widgets::switch_row(ui, p, &mut app.opt.solid, "固实压缩");
            parameter_row(
                ui,
                p,
                "字典大小",
                "较大的字典能利用间隔更远的重复内容，也需要更多压缩和解压内存。",
                |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "dict",
                        &mut app.opt.dict_mb,
                        &[
                            (16, "16 MB"),
                            (32, "32 MB"),
                            (64, "64 MB"),
                            (128, "128 MB"),
                            (256, "256 MB"),
                        ],
                    );
                },
            );
        }
    } else {
        let mut a = app.opt.algo;
        let all = (if f == Format::Raw {
            &Algo::STREAM[..]
        } else {
            &Algo::ALL[..]
        })
        .iter()
        .copied()
        .map(|x| (x, x.label()))
        .collect::<Vec<_>>();
        parameter_row(
            ui,
            p,
            "压缩算法",
            "选择当前格式使用的编码算法。",
            |ui| {
                widgets::choice(ui, p, "algo", &mut a, &all);
            },
        );
        if a != app.opt.algo {
            app.set_algo(a);
        }
        if f == Format::Csa {
            parameter_row(
                ui,
                p,
                "分块大小",
                "较大的块可保留更多重复内容，每个工作线程需要更多缓冲空间。",
                |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "block",
                        &mut app.opt.block_mb,
                        &[
                            (1, "1 MB"),
                            (2, "2 MB"),
                            (4, "4 MB"),
                            (8, "8 MB"),
                            (16, "16 MB"),
                        ],
                    );
                },
            );
            widgets::switch_row(ui, p, &mut app.opt.verify, "BLAKE3 完整性校验");
        }
    }

    let (lo, hi) = f.level_range(app.opt.algo);
    if f.has_level(app.opt.algo) {
        let recommended = match f {
            Format::Zip | Format::SevenZ => profile(f, 1).1,
            _ => app.opt.algo.default_level(),
        };
        rail(ui, p, "压缩等级", &mut app.opt.level, lo..=hi, recommended);
    }
    if f.uses_threads(app.opt.algo) {
        rail(
            ui,
            p,
            "工作线程",
            &mut app.opt.threads,
            1..=app.sys.hw.logical.max(1),
            app.sys.hw.physical.clamp(1, app.sys.hw.logical.max(1)),
        );
    }
    super::memory::show(app, ui, p);
    if matches!(f, Format::Zip | Format::SevenZ) {
        ui.separator();
        volume::row(ui, p, f, &mut app.vol_text, &mut app.opt.vol_mb);
    }
}

fn preset_trigger(app: &mut App, ui: &mut Ui, p: &Pal) {
    let id = ui.make_persistent_id("preset-menu");
    #[cfg(feature = "shot")]
    if std::env::var("MIO_OPEN").is_ok_and(|v| v.split(',').any(|x| x.trim() == "preset")) {
        ui.memory_mut(|m| m.open_popup(id));
    }
    let trigger = widgets::menu_trigger(
        ui,
        p,
        "预设",
        !app.busy(),
        ui.memory(|m| m.is_popup_open(id)),
    );
    if trigger.clicked() && !app.busy() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let side = if ui.ctx().screen_rect().bottom() - trigger.rect.bottom() < 150. {
        egui::AboveOrBelow::Above
    } else {
        egui::AboveOrBelow::Below
    };
    let mut anchor = trigger.clone();
    anchor.rect.min.x = anchor.rect.right() - 186.;
    anchor.rect = anchor.rect.expand2(vec2(0., 4.));
    egui::popup::popup_above_or_below_widget(
        ui,
        id,
        &anchor,
        side,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| preset_menu(app, ui, p, app.opt.format),
    );
}

fn preset_menu(app: &mut App, ui: &mut Ui, p: &Pal, f: Format) {
    ui.set_width(176.);
    ui.spacing_mut().item_spacing.y = 0.;
    if widgets::menu_item(ui, p, "恢复推荐值", Some(Ic::Bolt), false).clicked() {
        preset(app, 1);
        app.opt.block_mb = 4;
        app.opt.verify = true;
        app.opt.vol_mb = 0;
        app.sync_volume();
        app.opt.solid = true;
        app.opt.dict_mb = 16;
        app.opt.threads = engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
    }
    let key = f.code();
    let can_save = !app.invalid_volume();
    let saved = app.ui.prefs.profiles.get(key).cloned();
    if saved.is_some() {
        widgets::menu_separator(ui, p);
    }
    let save = ui
        .add_enabled_ui(can_save, |ui| {
            widgets::menu_item(ui, p, "保存预设", Some(Ic::Doc), false)
        })
        .inner
        .on_hover_text("保存当前格式的参数，不包含密码和路径");
    if save.clicked() && can_save {
        app.ui
            .prefs
            .profiles
            .insert(key.into(), parameters(&app.opt));
        app.toast(format!("已保存 {} 预设", f.label()), false);
    }
    if let Some(data) = saved {
        if widgets::menu_item(ui, p, "套用预设", Some(Ic::Play), false).clicked()
            && !apply_parameters(app, &data)
        {
            app.toast("预设无效，请重新保存", true);
        }
    }
}
fn options(app: &mut App, ui: &mut Ui, p: &Pal) {
    let ext = app.ui.page == Page::Extract;
    // 表单节奏：标签→控件、控件→说明都 8，分组之间另补 group_gap() 到 16。
    ui.spacing_mut().item_spacing = egui::vec2(theme::FIELD_GAP.x, theme::GAP_2);
    ui.spacing_mut().button_padding = vec2(10., 6.);
    ui.spacing_mut().interact_size.y = theme::CONTROL_H;
    if !app.quick && ui.ctx().screen_rect().width() >= 850. {
        ui.horizontal(|ui| {
            heading(ui, if ext { "解压设置" } else { "压缩设置" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                overline(ui, p, if ext { "02   EXTRACT" } else { "01   COMPRESS" })
            });
        });
        ui.add_space(12.);
    }
    if !ext {
        formats(app, ui, p);
        ui.add_space(theme::GAP_3);
        field_label(ui, p, "文件名");
        let name = app.out_file_name();
        widgets::line_edit(
            ui,
            p,
            TextEdit::singleline(&mut app.opt.out_name)
                .hint_text(name)
                .margin(theme::FIELD_PAD)
                .desired_width(f32::INFINITY),
        );
    } else {
        ui.horizontal(|ui| {
            field_label(ui, p, "解压方式");
            let gap = (ui.available_width() - 204.).max(0.);
            ui.add_space(gap);
            widgets::choice(
                ui,
                p,
                "route",
                &mut app.desk.extraction,
                &[
                    (Route::Direct, "按原目录结构解压"),
                    (Route::Folders, "创建同名文件夹解压"),
                    (Route::Smart, "智能解压"),
                ],
            );
        });
        caption(
            ui,
            p,
            if app.desk.extraction.smart() {
                "只有一个顶层文件或目录时直接解压，多项时创建同名文件夹。"
            } else if app.desk.extraction.creates_folder() {
                "每个压缩包单独放入同名文件夹，重名时追加编号。"
            } else {
                "保留包内目录结构，不额外创建包名文件夹。"
            },
        );
    }
    group_gap(ui);
    field_label(ui, p, "保存到");
    let batch = ext && app.list().len() > 1;
    if batch {
        widgets::switch_row(ui, p, &mut app.desk.per_source, "使用各压缩包所在目录");
    }
    if !batch || !app.desk.per_source {
        let mut value = if app.quick {
            app.taskwin.qout.clone()
        } else if app.opt.same_dir {
            app.resolve_out().display().to_string()
        } else {
            app.opt.out_dir.clone()
        };
        let original = value.clone();
        let hint = app.resolve_out().display().to_string();
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        response.on_hover_text(if value.is_empty() { &hint } else { &value });
        let mut sk = Sk::new(ui, p, r.min, 1.);
        if sk
            .addr_field(0., 0., r.width(), 36., &mut value, &hint, false, &["浏览"])
            .is_some()
        {
            app.pick(PendingPick::BrowseOut);
        }
        if value != original {
            if app.quick {
                app.taskwin.qout = value;
            } else {
                app.opt.out_dir = value;
                app.opt.same_dir = false;
            }
        }
        if !app.quick {
            let multi = app.list().len() > 1;
            widgets::switch_row(
                ui,
                p,
                &mut app.opt.same_dir,
                if multi {
                    "使用第一项所在目录"
                } else {
                    "使用源文件所在目录"
                },
            );
        }
    }
    if ext {
        group_gap(ui);
        parameter_row(
            ui,
            p,
            "同名文件",
            "选择解压遇到同名文件时的处理方式。",
            |ui| {
                widgets::choice(
                    ui,
                    p,
                    "conflict",
                    &mut app.desk.conflict,
                    &[
                        (None, "询问我"),
                        (Some(ConflictAct::Skip), "跳过"),
                        (Some(ConflictAct::Overwrite), "覆盖已有文件"),
                    ],
                )
            },
        );
        if app.desk.conflict == Some(ConflictAct::Overwrite) {
            widgets::check(
                ui,
                p,
                &mut app.desk.remember_overwrite,
                "以后也直接覆盖同名文件",
            );
            ui.colored_label(
                p.warn,
                if app.desk.remember_overwrite {
                    "后续解压将直接覆盖同名文件，不再询问。"
                } else {
                    "仅本次任务直接覆盖同名文件。"
                },
            );
        } else {
            app.desk.remember_overwrite = false;
        }
        group_gap(ui);
        ui.horizontal_wrapped(|ui| {
            field_label(ui, p, "解压密码");
            if let [src] = app.list().as_slice() {
                if let Some(entry) = app.pw.vault.matching_archive(src) {
                    if widgets::inline_link(ui, p, "填入匹配密码")
                        .on_hover_text(&entry.note)
                        .clicked()
                    {
                        let pw = entry.password.clone();
                        app.pw.save_note = entry.note.clone();
                        app.pw.vault.touch(&pw);
                        app.pw.password = pw;
                    }
                }
            }
            if widgets::inline_link(ui, p, "从密码库选择").clicked() {
                app.pw.picker = true;
                app.ui.dlg_t0 = Instant::now();
            }
        });
        let field = widgets::line_edit(
            ui,
            p,
            TextEdit::singleline(&mut app.pw.password)
                .password(!app.pw.show_pw)
                .hint_text("未加密可留空")
                .margin(egui::Margin {
                    left: 10,
                    right: 34,
                    top: 8,
                    bottom: 8,
                })
                .desired_width(f32::INFINITY),
        );
        widgets::reveal(
            ui,
            p,
            field.rect.with_max_x(field.rect.right() + 34.),
            &mut app.pw.show_pw,
        );
        ui.horizontal_wrapped(|ui| {
            if widgets::check(ui, p, &mut app.pw.save_pw, "记住密码").changed()
                && app.pw.save_pw
                && app.pw.save_note.is_empty()
            {
                app.pw.save_note = app
                    .list()
                    .first()
                    .map(|v| engine::archive::base_stem(v))
                    .unwrap_or_default();
            }
        });
        if app.pw.save_pw {
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.save_note)
                    .hint_text("保存备注（必填）")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );
            caption(ui, p, "密码仅做混淆，勿在共用电脑上保存。");
        }
    }
    group_gap(ui);
    widgets::switch_row(ui, p, &mut app.opt.open_after, "完成后打开文件夹");
    if let Some(why) = app.start_blocker() {
        if !(app.list().is_empty()
            || app.ui.page == Page::Compress && app.invalid_volume() && app.ui.prefs.advanced)
        {
            ui.colored_label(p.warn, why);
        }
    }
    ui.add_space(4.);
}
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
