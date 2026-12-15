//! Responsive shared workspace for the main and Explorer windows.
use super::*;
use crate::app::previewwin;
use crate::engine::{algo::Algo, conflicts::Route, ConflictAct};
use egui::{vec2, ComboBox, Frame, RichText as T, ScrollArea, TextEdit, Ui};
use std::path::PathBuf;
use widgets::human_bytes as bytes;

#[derive(Default)]
pub(crate) struct Desk {
    pub single: Option<(PathBuf, String)>,
    pub encrypt: bool,
    pub create_folder: bool,
    per_source: bool,
    pub conflict: Option<ConflictAct>,
    remember_overwrite: bool,
    pub details: bool,
    pub dropped: Vec<PathBuf>,
    pub history: Vec<Record>,
    pub current: Option<Record>,
    pub output: Option<PathBuf>,
    pub close_prompt: bool,
    pub quit: bool,
    pub after_apply: bool,
    query: String,
    folder: String,
    source: PathBuf,
    pub(crate) directory_cache: Option<DirectoryCache>,
    pending: Option<Format>,
    compare: bool,
}
pub(crate) struct DirectoryCache {
    folder: String,
    query: String,
    nodes: Vec<((bool, String), u64)>,
}

pub(crate) struct Record {
    pub inputs: Vec<PathBuf>,
    pub dest: PathBuf,
    pub mode: engine::Mode,
    pub result: String,
    pub name: String,
    pub partial: bool,
}
impl Desk {
    pub fn from_prefs(p: &crate::prefs::Prefs) -> Self {
        Self {
            create_folder: p.route.creates_folder(),
            per_source: p.route.per_source(),
            conflict: p.conflict,
            remember_overwrite: p.conflict == Some(ConflictAct::Overwrite),
            encrypt: p.encrypt && matches!(p.format.as_str(), "zip" | "7z"),
            ..Self::default()
        }
    }

    pub fn route(&self, batch: bool) -> Route {
        match (self.create_folder, batch && self.per_source) {
            (false, false) => Route::Direct,
            (true, false) => Route::Folders,
            (false, true) => Route::Sources,
            (true, true) => Route::SourceFolders,
        }
    }

    pub fn saved_conflict(&self) -> Option<ConflictAct> {
        self.conflict.filter(|act| *act != ConflictAct::Overwrite || self.remember_overwrite)
    }

    pub fn finish(&mut self, status: String) {
        if let Some(mut rec) = self.current.take() {
            rec.result = status;
            self.history.insert(0, rec);
            self.history.truncate(50);
        }
    }
}
#[test]
fn batch_location_is_independent_of_folder_choice() {
    let mut desk = Desk::from_prefs(&crate::prefs::Prefs {
        route: Route::Sources, ..Default::default()
    });
    assert_eq!(desk.route(false), Route::Direct);
    assert_eq!(desk.route(true), Route::Sources);
    desk.create_folder = true;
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
    ui.label(T::new(s.into()).size(13.).color(p.text2));
}
fn heading(ui: &mut Ui, s: &str) {
    ui.label(T::new(s).font(theme::semibold(21.)));
}
fn icon(ui: &mut Ui, p: &Pal, ic: Ic) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
    widgets::icon(ui.painter(), r.center(), 19., ic, p.accent, 1.6, p.card);
}
fn overline(ui: &mut Ui, p: &Pal, s: &str) {
    ui.label(T::new(s).font(theme::mono(11.)).color(p.text3));
}
pub(super) fn tab(ui: &mut Ui, p: &Pal, s: &str, on: bool, w: f32) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(w, 38.), Sense::click());
    let hover = widgets::motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    let selected = widgets::motion(ui.ctx(), res.id.with("selected"), on, 0.16);
    let c = theme::mix(p.text2, p.text, hover.max(selected));
    ui.painter().rect_filled(
        r.shrink(2.),
        6,
        widgets::fade(p.hover, hover * (1. - selected)),
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        s,
        if on {
            theme::semibold(14.)
        } else {
            theme::ui(14.)
        },
        c,
    );
    if selected > 0. {
        let mark =
            Rect::from_center_size(r.center_bottom() - vec2(0., 2.), vec2(24. * selected, 3.));
        ui.painter()
            .rect_filled(mark, theme::RADIUS, widgets::fade(p.accent, selected));
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
fn nav_item(ui: &mut Ui, p: &Pal, label: &str, ic: Ic, on: bool, opacity: f32) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    let hover = widgets::motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    let selected = widgets::motion(ui.ctx(), res.id.with("selected"), on, 0.16);
    ui.painter()
        .rect_filled(r, 6, widgets::fade(p.hover, hover * (1. - selected)));
    ui.painter()
        .rect_filled(r, 6, widgets::fade(p.card, selected));
    ui.painter().rect_filled(
        Rect::from_center_size(
            Pos2::new(r.left() + 2., r.center().y),
            vec2(3., 18. * selected),
        ),
        theme::RADIUS,
        widgets::fade(p.accent, selected),
    );
    let c = theme::mix(p.text2, p.accent, selected);
    widgets::icon(
        ui.painter(),
        Pos2::new(r.left() + 22., r.center().y),
        18.,
        ic,
        c,
        1.6,
        p.bg,
    );
    if opacity > 0. {
        ui.painter().with_clip_rect(r).text(
            Pos2::new(r.left() + 44., r.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::semibold(14.),
            widgets::fade(theme::mix(p.text2, p.text, selected), opacity),
        );
    }
    res.on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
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
                && nav_item(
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
                (Page::History, "任务记录", Ic::List),
                (Page::Vault, "密码库", Ic::Key),
            ] {
                if pg == Page::History {
                    ui.add_space(10.);
                    ui.separator();
                    ui.add_space(10.);
                }
                if nav_item(ui, p, title, ic, app.ui.page == pg, opacity) {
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
                if nav_item(ui, p, "设置", Ic::Gear, setting, opacity) {
                    app.ui.page = Page::Settings;
                }
                if nav_item(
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
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(24, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (pg, name) in [
                        (Page::Settings, "常规与归档"),
                        (Page::Appearance, "外观"),
                        (Page::Engine, "性能与引擎"),
                        (Page::Integrate, "系统集成"),
                        (Page::About, "关于"),
                    ] {
                        if tab(
                            ui,
                            p,
                            name,
                            app.ui.page == pg,
                            if name.chars().count() > 3 { 116. } else { 80. },
                        ) {
                            app.ui.page = pg;
                            app.ui.assoc_cache = None;
                        }
                    }
                });
            });
    }
}
fn general(app: &mut App, ui: &mut Ui, p: &Pal) {
    heading(ui, "常规与归档");
    ui.add_space(12.);
    toggle(ui, p, &mut app.opt.open_after, "任务完成后打开输出文件夹");
    widgets::check(
        ui,
        p,
        &mut app.ui.prefs.apply_backup,
        "写回归档前保留 .bak 备份",
    );
    widgets::check(ui, p, &mut app.pw.save_pw, "默认记住解压密码");
    caption(ui, p, "密码库仅做混淆。共用电脑请勿保存敏感密码。");
    ui.separator();
    ui.label("快捷键");
    caption(ui,p,"Ctrl + O    添加文件      ·      Ctrl + Shift + O    添加文件夹      ·      Esc    取消任务");
}
fn history(app: &mut App, ui: &mut Ui, p: &Pal) {
    ui.horizontal(|ui| {
        heading(ui, "任务记录");
        if ui.button("清空记录").clicked() {
            app.desk.history.clear();
        }
    });
    caption(
        ui,
        p,
        "仅保留本窗口最近 50 条记录，关闭后清除。重新载入会替换对应文件列表，使用当前参数。",
    );
    let mut reload = None;
    for (i, r) in app.desk.history.iter().enumerate() {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let kind = match r.mode {
                engine::Mode::Compress => "压缩",
                engine::Mode::Verify => "校验",
                _ => "解压",
            };
            ui.label(T::new(format!("{kind}   {}", r.name)).strong());
            ui.label(&r.result);
            if ui.button("打开目录").clicked() {
                crate::sysdlg::reveal_dir(&r.dest);
            }
            if !r.partial
                && ui
                    .add_enabled(!app.busy(), egui::Button::new("重新载入"))
                    .clicked()
            {
                reload = Some(i);
            }
        });
        caption(ui, p, r.dest.display().to_string());
    }
    if app.desk.history.is_empty() {
        ui.add_space(40.);
        ui.vertical_centered(|ui| caption(ui, p, "完成的任务会显示在这里"));
    }
    if let Some(i) = reload {
        let r = &app.desk.history[i];
        let paths = r.inputs.clone();
        if paths.iter().any(|x| !x.exists()) {
            app.toast("部分源文件已移动或删除", true);
            return;
        }
        if r.mode == engine::Mode::Verify {
            app.start_verify(paths[0].clone());
            return;
        }
        app.ui.page = if r.mode == engine::Mode::Compress {
            Page::Compress
        } else {
            Page::Extract
        };
        app.clear_inputs();
        app.add_inputs(paths);
    }
}
pub(super) fn workspace(app: &mut App, ctx: &egui::Context, p: &Pal, transition: PageTransition) -> bool {
    if matches!(
        app.ui.page,
        Page::History | Page::Settings | Page::Integrate | Page::Engine | Page::About
    ) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(24))
            .show(ctx, |ui| {
                let ui = &mut transition.content(ui);
                let page = app.page_key();
                ScrollArea::vertical().id_salt(page).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.;
                    ui.spacing_mut().interact_size.y = 30.;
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
                        history(app, ui, p)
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
    egui::TopBottomPanel::bottom("run")
        .exact_height(76.)
        .show_separator_line(false)
        .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
            left: 34,
            right: 36,
            top: 10,
            bottom: 22,
        }))
        .show(ctx, |ui| {
            let ui = &mut transition.content(ui);
            let why = app.start_blocker();
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
            let action = Rect::from_min_max(
                Pos2::new(
                    r.right() - (ctx.screen_rect().width() * 0.345).clamp(334., 490.) + 58.,
                    r.top(),
                ),
                r.max,
            );
            let hit = ui.interact(action, ui.id().with("start"), Sense::click());
            let active = why.is_none();
            let c = if active {
                if hit.hovered() {
                    p.accent_hover
                } else {
                    p.accent
                }
            } else {
                theme::mix(p.bg, p.text, 0.14)
            };
            let ink = if active { p.on_accent } else { p.text2 };
            ui.painter().rect_filled(action, theme::RADIUS, c);
            ui.painter().text(
                action.left_center() + vec2(18., 0.),
                Align2::LEFT_CENTER,
                if ext { "开始解压" } else { "开始压缩" },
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
            let short = widgets::ellipsize(
                ui,
                &line,
                &theme::ui(13.),
                (action.left() - r.left() - 58.).max(10.),
            );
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
            ui.interact(
                Rect::from_min_max(r.min, action.left_bottom()),
                ui.id().with("result"),
                Sense::hover(),
            )
            .on_hover_text(line);
            if active
                && hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                app.start(ctx);
            }
        });
    if !compact {
        egui::SidePanel::right("options")
            .resizable(false)
            .exact_width((ctx.screen_rect().width() * 0.345).clamp(334., 490.))
            .show_separator_line(false)
            .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin {
                left: 22,
                right: 36,
                top: 12,
                bottom: 12,
            }))
            .show(ctx, |ui| {
                let ui = &mut transition.content(ui);
                ScrollArea::vertical()
                    .id_salt("options-scroll")
                    .show(ui, |ui| {
                        ui.push_id(ext, |ui| options(app, ui, p));
                    });
            });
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
                    ScrollArea::vertical().show(ui, |ui| {
                        ui.allocate_ui(vec2(ui.available_width(), 300.), |ui| {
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
fn toggle(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    let changed = res.clicked();
    if changed {
        *value = !*value;
    }
    let t = widgets::motion(ui.ctx(), res.id, *value, 0.16);
    let hover = widgets::motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    widgets::paint_switch(ui.painter(), r.right_center() - vec2(17., 0.), p, t);
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::ui(14.),
        theme::mix(p.text, p.accent_hover, hover),
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand);
    changed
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
    ui.separator();
    if ext && app.list().len() == 1 {
        row(app, ui, p, 0);
        if !app.list().is_empty() {
            archive(app, ui, p);
        }
    } else {
        rows(app, ui, p);
    }
}
fn rows(app: &mut App, ui: &mut Ui, p: &Pal) {
    let n = app.list().len();
    ScrollArea::vertical()
        .id_salt("files")
        .show_rows(ui, 44., n, |ui, range| {
            for i in range {
                if i < app.list().len() {
                    row(app, ui, p, i);
                }
            }
        });
}
fn row(app: &mut App, ui: &mut Ui, p: &Pal, i: usize) {
    let path = app.list()[i].clone();
    let (name, kind) = app.input_label(&path);
    let folder = path.is_dir();
    let arc = !folder
        && (app.ui.page == Page::Extract
            || matches!(preview::kind_of(&name, false), preview::Kind::Archive));

    ui.push_id(i, |ui| {
        ui.horizontal(|ui| {
            ui.set_height(44.);
            let hover = widgets::file_row_hover(ui, p, 44.);
            icon(
                ui,
                p,
                if folder {
                    Ic::Folder
                } else if arc {
                    Ic::Zip
                } else {
                    Ic::File
                },
            );
            let w = (ui.available_width() - if arc { 187. } else { 190. }).max(50.);
            let label = widgets::ellipsize(ui, &name, &theme::ui(14.), w);
            ui.allocate_ui_with_layout(
                vec2(w, 42.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    let r = ui
                        .add(
                            egui::Label::new(T::new(label).font(theme::ui(14.)))
                                .truncate()
                                .sense(Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(path.display().to_string());
                    if r.clicked() {
                        if arc {
                            previewwin::open(app, path.clone());
                        } else {
                            locate(&path);
                        }
                    }
                    caption(ui, p, kind);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                if widgets::file_action(ui, p, Some(Ic::Close), "移出列表", hover, false).clicked()
                {
                    app.remove_input(i);
                    return;
                }
                if arc {
                    let id = ui.make_persistent_id(("actions", &path));
                    let button = widgets::file_action(
                        ui,
                        p,
                        None,
                        "更多操作",
                        hover,
                        ui.memory(|m| m.is_popup_open(id)),
                    );
                    if button.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(id));
                    }
                    let side = if ui.ctx().screen_rect().bottom() - button.rect.bottom() < 170. {
                        egui::AboveOrBelow::Above
                    } else {
                        egui::AboveOrBelow::Below
                    };
                    egui::popup::popup_above_or_below_widget(
                        ui,
                        id,
                        &button,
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
                            if widgets::menu_item(ui, p, "浏览归档", Some(Ic::Zip), false).clicked()
                            {
                                previewwin::open(app, path.clone());
                            }
                            ui.separator();
                            ui.add_enabled_ui(!app.busy(), |ui| {
                                if widgets::menu_item(ui, p, "解压到此处", Some(Ic::Extract), false)
                                    .clicked()
                                {
                                    app.extract_archive_here(path.clone());
                                }
                                if widgets::menu_item(ui, p, "再次压缩", Some(Ic::Archive), false)
                                    .clicked()
                                {
                                    app.compress_now(ui.ctx(), vec![path.clone()]);
                                }
                            });
                        },
                    );
                } else if widgets::file_action(
                    ui,
                    p,
                    Some(Ic::Folder),
                    if folder {
                        "打开文件夹"
                    } else {
                        "在文件夹中显示"
                    },
                    hover,
                    false,
                )
                .clicked()
                {
                    locate(&path);
                }
                file_size(ui, p, app.size_of(&path));
            });
        })
    });
}
fn file_size(ui: &mut Ui, p: &Pal, size: u64) {
    ui.add_space(4.);
    ui.label(T::new(bytes(size)).font(theme::mono(12.)).color(p.text2));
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
    ui.separator();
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
                ui.spinner();
                caption(ui, p, "正在读取目录…");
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
            ui.add(
                TextEdit::singleline(&mut app.desk.query)
                    .hint_text("搜索归档内容")
                    .margin(egui::Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );
            let dir = &mut app.desk.folder;
            let q = app.desk.query.trim().to_lowercase();
            if q.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let mut jump = None;
                    if ui.link("根目录").clicked() {
                        jump = Some(String::new());
                    }
                    let mut part = String::new();
                    for seg in dir.split('/').filter(|s| !s.is_empty()) {
                        part.push_str(seg);
                        part.push('/');
                        ui.label("/");
                        if ui.link(seg).clicked() {
                            jump = Some(part.clone());
                        }
                    }
                    if let Some(s) = jump {
                        *dir = s;
                    }
                });
            }
            let cache = &mut app.desk.directory_cache;
            if cache.as_ref().is_some_and(|v| v.folder != *dir || v.query != q) {
                *cache = None;
            }
            let nodes = &cache.get_or_insert_with(|| {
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
            }).nodes;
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
            ui.spacing_mut().item_spacing.y = 0.;
            ScrollArea::vertical()
                .id_salt(("tree", dir.clone(), &q))
                .show_rows(ui, 38., nodes.len(), |ui, range| {
                    for i in range {
                        let ((file, s), size) = &nodes[i];
                        ui.horizontal(|ui| {
                            ui.set_height(38.);
                            let hover = widgets::file_row_hover(ui, p, 38.);
                            icon(ui, p, if *file { Ic::File } else { Ic::Folder });
                            let short = widgets::ellipsize(
                                ui,
                                s,
                                &theme::ui(14.),
                                (ui.available_width() - if *file { 155. } else { 15. }).max(40.),
                            );
                            if *file {
                                if ui
                                    .link(short)
                                    .on_hover_text(format!("查看内容   {s}"))
                                    .clicked()
                                {
                                    selected = Some(if q.is_empty() {
                                        format!("{dir}{s}")
                                    } else {
                                        s.clone()
                                    });
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.;
                                        if widgets::file_action(
                                            ui,
                                            p,
                                            Some(Ic::FolderOutput),
                                            "解压到…",
                                            hover,
                                            false,
                                        )
                                        .clicked()
                                        {
                                            extract = Some(if q.is_empty() {
                                                format!("{dir}{s}")
                                            } else {
                                                s.clone()
                                            });
                                        }
                                        file_size(ui, p, *size);
                                    },
                                );
                            } else if ui.link(short).on_hover_text(s).clicked() {
                                if !q.is_empty() {
                                    dir.clear();
                                    app.desk.query.clear();
                                }
                                dir.push_str(s);
                                dir.push('/');
                            }
                        });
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
            if ui
                .add_enabled(!app.pw.password.is_empty(), egui::Button::new("解锁目录"))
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
        None => caption(ui, p, "正在读取目录…"),
    }
}
fn choice<V: PartialEq + Copy>(ui: &mut Ui, p: &Pal, key: &str, v: &mut V, all: &[(V, &str)]) {
    let title = all
        .iter()
        .find(|a| a.0 == *v)
        .map(|a| a.1)
        .unwrap_or("自定义");
    ComboBox::from_id_salt(key)
        .width(ui.available_width())
        .selected_text(title)
        .show_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let widest = all
                .iter()
                .map(|(_, label)| {
                    ui.painter()
                        .layout_no_wrap((*label).to_owned(), theme::ui(13.), p.text)
                        .size()
                        .x
                })
                .fold(0.0, f32::max);
            ui.set_min_width((widest + 48.).min(ui.ctx().screen_rect().width() - 20.));
            for (a, b) in all {
                let selected = *v == *a;
                if widgets::menu_item(ui, p, b, selected.then_some(Ic::Check), selected).clicked() {
                    *v = *a;
                }
            }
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
    format!("{},{},{},{},{},{},{},{}", o.algo.id(), o.level, o.threads,
        o.block_mb, o.verify as u8, o.vol_mb, o.solid as u8, o.dict_mb)
}

fn apply_parameters(app: &mut App, data: &str) -> bool {
    let Ok(values) = data.split(',').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>() else {
        return false;
    };
    let [id, l, t, b, v, vol, s, d] = values[..] else { return false };
    let Some(a) = u8::try_from(id).ok().and_then(Algo::from_id) else { return false };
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
    app.vol_custom = false;
    app.set_format(f);
    true
}

fn switch_format(app: &mut App, f: Format) {
    // 当前格式随主配置保存，离开时另存一份，避免覆盖手动预设。
    app.ui.prefs.last_options.insert(app.opt.format.code().into(), parameters(&app.opt));
    app.set_format(f);
    if let Some(data) = app.ui.prefs.last_options.get(f.code()).cloned() {
        if apply_parameters(app, &data) {
            return;
        }
    }
    preset(app, 1);
}

fn formats(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut f = app.opt.format;
    ui.label("输出格式");
    choice(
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
    if f == Format::Raw && (app.list().len() > 1 || app.list().first().is_some_and(|v| v.is_dir()))
        && ui.link("多项或文件夹建议使用 ZIP，点击切换").clicked() {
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
    ui.horizontal(|ui| {
        ui.label("压缩偏好");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // 保留提示的布局空间，避免拖动滑杆经过预设值时控件移位。
            let hint = T::new("自定义参数").size(13.).color(p.text2);
            ui.add_visible(active.is_none(), egui::Label::new(hint).truncate());
        });
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        let w = ui.available_width() / 3.;
        for (i, label) in ["快速", "平衡", "极限"].iter().enumerate() {
            let on = active == Some(i);
            if tab(ui, p, &format!("0{}   {}", i + 1, label), on, w) {
                preset(app, i);
            }
        }
    });
    if fixed {
        let mut en = app.desk.encrypt
            || !app.pw.comp_pw.is_empty()
            || !app.pw.comp_pw2.is_empty()
            || (f == Format::SevenZ && app.opt.head_encrypt);
        if toggle(ui, p, &mut en, "文件加密   ·   AES-256") && !en {
            clear_pw(app);
        }
        app.desk.encrypt = en;
        if en {
            let show = app.pw.comp_show_pw;
            let field = ui.add(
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
            ui.add(
                TextEdit::singleline(&mut app.pw.comp_pw2)
                    .password(!show)
                    .hint_text("确认密码")
                    .margin(egui::Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );

            if f == Format::SevenZ {
                widgets::check(ui, p, &mut app.opt.head_encrypt, "同时加密文件名");
            }
            if app.pw.comp_pw != app.pw.comp_pw2 {
                ui.colored_label(p.err, "两次输入的密码不一致");
            }
        }
    }
    let header = egui::CollapsingHeader::new("高级设置")
        .default_open(app.ui.prefs.advanced || cfg!(feature = "shot") && std::env::var_os("MIO_ADVANCED").is_some())
        .show(ui, |ui| advanced(app, ui, p));
    if header.fully_open() || header.fully_closed() {
        app.ui.prefs.advanced = header.fully_open();
    }
}
fn clear_pw(app: &mut App) {
    app.pw.comp_pw.clear();
    app.pw.comp_pw2.clear();
    app.pw.comp_show_pw = false;
    app.opt.head_encrypt = false;
    app.desk.encrypt = false;
}
fn rail<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    title: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
) {
    ui.horizontal(|ui| {
        ui.label(title);
        ui.spacing_mut().interact_size.y = 24.;
        let (r, hit) = ui.allocate_exact_size(
            vec2((ui.available_width() - 58.).max(50.), 26.),
            Sense::click_and_drag(),
        );
        let a = r.left() + 7.;
        let b = r.right() - 7.;
        let y = r.center().y;
        let lo = range.start().to_f64();
        let span = range.end().to_f64() - lo;
        if let Some(pos) = hit.interact_pointer_pos() {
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
        hit.on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.add_sized([46., 24.], egui::DragValue::new(value).range(range));
    });
}
fn advanced(app: &mut App, ui: &mut Ui, p: &Pal) {
    let f = app.opt.format;
    if matches!(f, Format::Zip | Format::SevenZ) {
        caption(
            ui,
            p,
            if f == Format::Zip {
                "固定算法   Deflate"
            } else {
                "固定算法   LZMA2"
            },
        );
        ui.horizontal(|ui| {
            ui.label("分卷 MB");
            if ui
                .add(egui::DragValue::new(&mut app.opt.vol_mb).range(0..=f.vol_max_mb()))
                .changed()
            {
                app.vol_custom = false;
            }
            if app.opt.vol_mb == 0 {
                caption(ui, p, "不分卷");
            }
        });
        if f == Format::SevenZ {
            toggle(ui, p, &mut app.opt.solid, "固实压缩");
            ui.label("字典大小");
            choice(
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
        choice(ui, p, "algo", &mut a, &all);
        if a != app.opt.algo {
            app.set_algo(a);
        }
        if ui.link("比较算法").clicked() {
            app.desk.compare = true;
        }
        if f == Format::Csa {
            ui.label("分块大小");
            choice(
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
            toggle(ui, p, &mut app.opt.verify, "BLAKE3 完整性校验");
        }
    }
    let (lo, hi) = f.level_range(app.opt.algo);
    if f.has_level(app.opt.algo) {
        rail(ui, p, "压缩等级", &mut app.opt.level, lo..=hi);
    }
    if f.uses_threads(app.opt.algo) {
        rail(
            ui,
            p,
            "工作线程",
            &mut app.opt.threads,
            1..=app.sys.hw.logical.max(1),
        );
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("恢复推荐值").clicked() {
            preset(app, 1);
            app.opt.block_mb = 4;
            app.opt.verify = true;
            app.opt.vol_mb = 0;
            app.vol_custom = false;
            app.opt.solid = true;
            app.opt.dict_mb = 16;
            app.opt.threads = engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
        }
        let key = f.code();
        if ui
            .button("保存预设")
            .on_hover_text("保存当前格式的参数，不包含密码和路径")
            .clicked()
        {
            app.ui.prefs.profiles.insert(key.into(), parameters(&app.opt));
            app.toast(format!("已保存 {} 预设", f.label()), false);
        }
        if let Some(data) = app.ui.prefs.profiles.get(key).cloned() {
            if ui.button("套用预设").clicked() && !apply_parameters(app, &data) {
                app.toast("预设无效，请重新保存", true);
            }
        }
    });
}
fn options(app: &mut App, ui: &mut Ui, p: &Pal) {
    let ext = app.ui.page == Page::Extract;
    ui.spacing_mut().item_spacing = vec2(8., 8.);
    ui.spacing_mut().button_padding = vec2(10., 6.);
    ui.spacing_mut().interact_size.y = 33.;
    if !app.quick && ui.ctx().screen_rect().width() >= 850. {
        ui.horizontal(|ui| {
            heading(ui, if ext { "解压设置" } else { "压缩设置" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                overline(ui, p, if ext { "02   EXTRACT" } else { "01   COMPRESS" })
            });
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.), Sense::hover());
        ui.painter().rect_filled(r, 0, p.text);
        ui.add_space(5.);
    }
    if !ext {
        formats(app, ui, p);
        ui.separator();
        ui.label("文件名");
        let name = app.out_file_name();
        ui.add(
            TextEdit::singleline(&mut app.opt.out_name)
                .hint_text(name)
                .margin(egui::Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY),
        );
    } else {
        ui.label("解压方式");
        choice(
            ui,
            p,
            "route",
            &mut app.desk.create_folder,
            &[
                (false, "按原目录结构解压"),
                (true, "创建同名文件夹解压"),
            ],
        );
        caption(ui, p, if app.desk.create_folder {
            "每个压缩包单独放入同名文件夹，重名时追加编号。"
        } else {
            "保留包内目录结构，不额外创建包名文件夹。"
        });
    }
    ui.label("保存到");
    let batch = ext && app.list().len() > 1;
    if batch {
        toggle(ui, p, &mut app.desk.per_source, "使用各压缩包所在目录");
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
            toggle(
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
        ui.label("同名文件");
        choice(
            ui,
            p,
            "conflict",
            &mut app.desk.conflict,
            &[
                (None, "询问我"),
                (Some(ConflictAct::Skip), "跳过"),
                (Some(ConflictAct::Overwrite), "覆盖已有文件"),
            ],
        );
        if app.desk.conflict == Some(ConflictAct::Overwrite) {
            widgets::check(ui, p, &mut app.desk.remember_overwrite, "以后也直接覆盖同名文件");
            ui.colored_label(p.warn, if app.desk.remember_overwrite {
                "后续解压将直接覆盖同名文件，不再询问。"
            } else {
                "仅本次任务直接覆盖同名文件。"
            });
        } else {
            app.desk.remember_overwrite = false;
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("解压密码");
            if ui.link("从密码库选择").clicked() {
                app.pw.picker = true;
                app.ui.dlg_t0 = Instant::now();
            }
        });
        let field = ui.add(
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
            ui.add(
                TextEdit::singleline(&mut app.pw.save_note)
                    .hint_text("保存备注（必填）")
                    .margin(egui::Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );
            caption(ui, p, "密码仅做混淆，勿在共用电脑上保存。");
        }
    }
    toggle(ui, p, &mut app.opt.open_after, "完成后打开文件夹");
    if let Some(why) = app.start_blocker() {
        if !app.list().is_empty() {
            ui.colored_label(p.warn, why);
        }
    }
}
pub(crate) fn dialogs(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if let Some(next) = app.desk.pending {
        widgets::dialog(ctx, p, "clear-pw", "切换格式并清空密码？", |ui| {
            ui.label(format!(
                "{} 不支持加密。切换后将清除本次密码。",
                next.label()
            ));
            ui.horizontal(|ui| {
                if widgets::button(ui, p, "保留原格式", None, false, true, 34.).clicked() {
                    app.desk.pending = None;
                }
                if widgets::button(ui, p, "清空并切换", None, true, true, 34.).clicked() {
                    clear_pw(app);
                    switch_format(app, next);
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
    if app.desk.compare {
        egui::Window::new(T::new("算法对比").font(theme::semibold(16.)).color(p.text))
            .frame(widgets::dialog_frame(ctx, p))
            .collapsible(false)
            .resizable(false)
            .open(&mut app.desk.compare)
            .show(ctx, |ui| {
                caption(ui, p, "相对指标仅供参考，实际表现取决于文件内容。");
                egui::Grid::new("comparison").striped(true).show(ui, |ui| {
                    for s in ["算法", "速度", "压缩率"] {
                        ui.strong(s);
                    }
                    ui.end_row();
                    for a in Algo::ALL {
                        ui.label(format!("{}   {}", a.label(), a.cname()))
                            .on_hover_text(a.desc());
                        for v in [a.speed(), a.ratio()] {
                            ui.add(
                                egui::ProgressBar::new(v as f32 / 5.)
                                    .corner_radius(theme::RADIUS)
                                    .desired_width(100.)
                                    .fill(p.accent),
                            );
                        }
                        ui.end_row();
                    }
                });
            });
    }
}
pub(crate) fn quick(app: &mut App, ui: &mut Ui, p: &Pal) {
    ui.spacing_mut().item_spacing.y = 8.;
    ScrollArea::vertical().show(ui, |ui| {
        let n = app.list().len();
        let name = app
            .list()
            .first()
            .map(|x| app.input_label(x).0)
            .unwrap_or_default();
        ui.label(
            T::new(widgets::ellipsize(
                ui,
                &name,
                &theme::semibold(18.),
                ui.available_width(),
            ))
            .font(theme::semibold(18.)),
        )
        .on_hover_text(name);
        ui.horizontal_wrapped(|ui| {
            caption(ui, p, format!("{n} 项   ·   {}", bytes(app.total_input())));
            if n == 1 && app.ui.page == Page::Extract && ui.button("浏览归档").clicked() {
                previewwin::open(app, app.list()[0].clone());
            }
        });
        if n > 1 {
            ui.collapsing("文件清单", |ui| {
                ui.allocate_ui(vec2(ui.available_width(), 164.), |ui| rows(app, ui, p));
            });
        }
        ui.separator();
        options(app, ui, p);
        if !app.list().is_empty() {
            caption(ui, p, format!("输出  {}", destination(app)));
        }
    });
}
