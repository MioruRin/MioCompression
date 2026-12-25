//! 主导航与设置分页。
use super::*;
pub(in crate::app::view) fn nav(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let can_expand = ctx.screen_rect().width() >= 1000.;
    let wide = can_expand && !app.ui.nav_collapsed;
    let phase = widgets::panel_motion(ctx, "main-nav-width", wide);
    let opacity = egui::remap_clamp(phase, 0.6..=1., 0.0..=1.);
    let rail = p.sidebar_palette();
    egui::SidePanel::left("rail")
        .resizable(false)
        .exact_width(64. + 102. * phase)
        .show_separator_line(false)
        .frame(Frame::new().fill(rail.surface).inner_margin(10))
        .show(ctx, |ui| {
            let p = &rail;
            let page = app.ui.page;
            let marker = ui.painter().add(egui::Shape::Noop);
            ui.spacing_mut().item_spacing.y = 4.;
            if can_expand {
                ui.horizontal(|ui| {
                    if opacity > 0. {
                        ui.add_space(12.);
                        ui.label(
                            T::new("工作区")
                                .font(theme::ui(12.))
                                .color(widgets::fade(p.text2, opacity)),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.);
                        let label = if wide { "收起侧栏" } else { "展开侧栏" };
                        if widgets::toolbar_action(ui, p, Ic::PanelLeft, label, true).clicked() {
                            app.ui.nav_collapsed = !app.ui.nav_collapsed;
                            ctx.request_repaint();
                        }
                    });
                });
            }
            ui.add_space(4.);
            let tasks = app.desk.queue.waiting.len() + usize::from(app.desk.current.is_some());
            for (pg, title, ic, count) in [
                (
                    Page::Compress,
                    "压缩",
                    Ic::Archive,
                    app.files.comp_inputs.len(),
                ),
                (
                    Page::Extract,
                    "解压",
                    Ic::Extract,
                    app.files.ext_inputs.len(),
                ),
                (Page::History, "任务中心", Ic::List, tasks),
                (
                    Page::Tools,
                    "文件工具",
                    Ic::Layers,
                    usize::from(app.tools.busy()),
                ),
                (Page::Vault, "密码库", Ic::Key, 0),
            ] {
                if pg == Page::History {
                    if widgets::nav_item(ui, p, "打开归档", Ic::Zip, None, opacity, 0) {
                        app.dispatch(ctx, Command::OpenArchive);
                    }
                    ui.add_space(8.);
                    ui.separator();
                    ui.add_space(8.);
                }
                if widgets::nav_item(
                    ui,
                    p,
                    title,
                    ic,
                    (page == pg).then_some(marker),
                    opacity,
                    count,
                ) {
                    app.ui.page = pg;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let setting = !matches!(
                    page,
                    Page::Compress | Page::Extract | Page::History | Page::Tools | Page::Vault
                );
                if widgets::nav_item(
                    ui,
                    p,
                    "设置",
                    Ic::Gear,
                    setting.then_some(marker),
                    opacity,
                    0,
                ) {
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
                    0,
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
pub(super) fn general(app: &mut App, ui: &mut Ui, p: &Pal) {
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
        for (action, keys) in Command::shortcuts() {
            ui.horizontal(|ui| {
                ui.label(action);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::keycap(ui, p, keys);
                });
            });
        }
    });
}
