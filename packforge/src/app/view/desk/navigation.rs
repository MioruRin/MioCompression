//! 主导航与设置分页。
use super::*;
pub(in crate::app::view) fn nav(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    let can_expand = ctx.screen_rect().width() >= theme::WIDE_WINDOW;
    let wide = can_expand && !app.ui.nav_collapsed;
    let phase = widgets::panel_motion(ctx, "main-nav-width", wide);
    let opacity = mioui::remap_clamp(phase, 0.6..=1., 0.0..=1.);
    let rail = p.sidebar_palette();
    mioui::SidePanel::left("rail")
        .exact_width(64. + (theme::NAV_WIDTH - 64.) * phase)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(app.shell_fill(p))
                .inner_margin(widgets::rail_margin(ctx.available_rect().height())),
        )
        .show(ctx, |ui| {
            ui.set_display_cache(Some(&app.ui.page_labels));
            let p = &rail;
            let page = app.ui.page;
            use widgets::RailRole;
            let group = |pg| match pg {
                Page::Compress | Page::Extract => RailRole::Work,
                Page::Queue | Page::Tools | Page::Vault => RailRole::Library,
                _ => RailRole::Settings,
            };
            let active = group(page);
            let nav = widgets::NavRail::new(ui, p, opacity, active);
            ui.spacing_mut().item_spacing.y = 4.;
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
                (
                    Page::Tools,
                    "文件工具",
                    Ic::Layers,
                    usize::from(app.tools.busy()),
                ),
                (Page::Vault, "密码库", Ic::Lock, 0),
                (Page::Queue, "任务队列", Ic::Queue, tasks),
            ] {
                if pg == Page::Tools {
                    ui.add_space(14.);
                }
                if pg == Page::Queue && tasks == 0 && page != pg {
                    continue;
                }
                if nav.item(ui, group(pg), title, ic, page == pg, count) {
                    app.ui.page = pg;
                }
            }
            ui.with_layout(mioui::Layout::bottom_up(mioui::Align::Min), |ui| {
                let (settings, toggle) = nav.footer(ui, active == RailRole::Settings);
                if settings {
                    app.ui.page = Page::Settings;
                }
                if toggle {
                    app.ui.prefs.follow_dark = false;
                    app.fade_to(!p.dark, ctx);
                }
            });
        });
}
pub(super) fn settings_tabs(app: &mut App, ui: &mut Ui, p: &Pal) -> usize {
    let tabs = [
        (Page::Settings, "常规与归档"),
        (Page::Appearance, "外观"),
        (Page::Engine, "性能与引擎"),
        (Page::Integrate, "系统集成"),
        (Page::About, "关于"),
    ];
    let opts: Vec<&str> = tabs.iter().map(|(_, n)| *n).collect();
    let mut cur = tabs
        .iter()
        .position(|(pg, _)| *pg == app.ui.page)
        .unwrap_or(0);
    ui.horizontal(|ui| {
        heading(ui, "设置");
        ui.add_space(16.);
        if let Some(i) = widgets::page_tabs(ui, p, "settings-tab", &opts, cur, Some(108.)) {
            cur = i;
            app.ui.page = tabs[i].0;
            app.ui.assoc_cache = None;
        }
    });
    cur
}
pub(super) fn general(app: &mut App, ui: &mut Ui, p: &Pal) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        let save = app.pw.save_pw;
        let (group, _) = ui.allocate_exact_size(vec2(ui.available_width(), 176.), Sense::hover());
        for (i, (ic, label, setting, note)) in [
            (
                Ic::FolderOutput,
                "任务完成后打开输出文件夹",
                &mut app.opt.open_after,
                None,
            ),
            (
                Ic::Copy,
                "写回归档前保留 .bak 备份",
                &mut app.ui.prefs.apply_backup,
                None,
            ),
            (
                Ic::Lock,
                "默认记住解压密码",
                &mut app.pw.save_pw,
                Some((
                    "密码仅做混淆，未加密。请勿在共用电脑上保存。",
                    if save { p.warn } else { p.text3 },
                )),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                group.min + vec2(0., i as f32 * 56.),
                vec2(group.width(), if note.is_some() { 64. } else { 56. }),
            );
            if i > 0 {
                widgets::preference_divider(ui, p, r);
            }
            if widgets::preference(
                ui,
                p,
                r,
                widgets::Preference {
                    icon: ic,
                    label,
                    note,
                    on: *setting,
                    swatch: None,
                },
            ) {
                *setting = !*setting;
            }
        }
    });
    ui.add_space(14.);
    widgets::section_title(ui, p, "快捷键");
    widgets::hairline(ui, p);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(48., 2.);
        let keys = Command::shortcuts().collect::<Vec<_>>();
        let n = if ui.available_width() >= 700. { 2 } else { 1 };
        ui.columns(n, |columns| {
            for (column, commands) in columns.iter_mut().zip(keys.chunks(keys.len().div_ceil(n))) {
                for (action, keys) in commands {
                    column.horizontal(|ui| {
                        ui.set_min_height(36.);
                        ui.label(
                            mioui::RichText::new(*action)
                                .font(theme::ui(13.))
                                .color(p.text2),
                        );
                        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                            widgets::keycap(ui, p, keys)
                        });
                    });
                }
            }
        });
    });
}
