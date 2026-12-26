//! 系统集成页

use super::*;

pub(super) fn integrate(app: &mut Screen, ui: &mut mioui::Ui, p: &Pal) {
    let kinds = crate::app::integrate::KINDS;
    let n = kinds.len();
    let (mut reg, mut def) = match app.association() {
        Some((_, _, r, d, _)) => (r.clone(), d.clone()),
        None => (vec![false; n], vec![false; n]),
    };
    // 注册表在后台线程里读：第一帧还没结果时报「读取中」，别当成「未启用」
    let loaded = app.association().is_some();
    let (menu_ok, menu_ready) = app.menu();

    let mut do_register = false;
    let mut do_unregister = false;
    let mut open_settings = false;
    let mut menu_install = false;
    let mut menu_uninstall = false;
    let mut toggle_reg: Vec<usize> = Vec::new();
    let mut toggle_def: Vec<usize> = Vec::new();
    let mut set_all_default = false;
    let mut clear_all_default = false;
    // 写注册表的动作在后台一件一件做：没做完之前按钮按住，免得重复排队
    let assoc_busy = app.integrating();

    let defaults = ui
        .data(|d| d.get_temp::<bool>(mioui::Id::new("assoc-tab")))
        .unwrap_or(false);
    #[cfg(feature = "shot")]
    let defaults = defaults || std::env::var_os("MIO_ASSOC_TAB").is_some();
    let mut tab = defaults;
    // 二级导航与页面标题左对齐，计数靠右。
    ui.allocate_ui_with_layout(
        mioui::vec2(ui.available_width(), 34.),
        mioui::Layout::left_to_right(mioui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            if let Some(i) = widgets::segmented_choice(
                ui,
                p,
                "assoc-tab",
                &["文件关联与图标", "默认打开方式"],
                tab as usize,
                Some(116.),
            ) {
                tab = i == 1;
            }
            ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                let count = if tab { &def } else { &reg }.iter().filter(|x| **x).count();
                ui.colored_label(
                    p.text2,
                    if assoc_busy {
                        "正在应用…".into()
                    } else if loaded {
                        format!("已选 {count} / {n}")
                    } else {
                        "读取中…".into()
                    },
                );
            });
        },
    );
    ui.data_mut(|d| d.insert_temp(mioui::Id::new("assoc-tab"), tab));
    let mut formats = widgets::scroll_stage(ui, "association-group", tab as usize);
    formats.scope(|ui| {
        widgets::description(
            ui,
            p,
            if tab {
                "双击所选格式时使用 MioCompression 打开。还原默认方式会保留文件关联。"
            } else {
                "勾选后加入 Windows「打开方式」。取消关联时会一并移除默认设置。"
            },
        );
        ui.add_enabled_ui(loaded && !assoc_busy, |ui| {
            let selected = if tab { &mut def } else { &mut reg };
            for i in format_groups(ui, p, tab, selected) {
                if tab {
                    toggle_def.push(i);
                } else {
                    toggle_reg.push(i);
                }
            }
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 16.;
                if tab {
                    open_settings =
                        widgets::quiet_action(ui, p, "Windows 默认应用", false).clicked();
                    ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                        clear_all_default =
                            widgets::quiet_action(ui, p, "全部还原", false).clicked();
                        set_all_default =
                            widgets::quiet_action(ui, p, "全部设为默认", false).clicked();
                    });
                } else {
                    widgets::check(ui, p, &mut app.ui_mut().paint_icons, "同时更新图标");
                    let label = if reg.iter().any(|b| *b) {
                        "修复已选关联"
                    } else {
                        "关联所有格式"
                    };
                    ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                        do_unregister =
                            widgets::quiet_action(ui, p, "移除全部关联", true).clicked();
                        do_register = widgets::quiet_action(ui, p, label, false).clicked();
                    });
                }
            });
        });
    });
    ui.advance_cursor_after_rect(formats.min_rect());
    ui.add_space(6.);
    widgets::hairline(ui, p);
    ui.add_space(6.);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = mioui::vec2(16., 2.);
        ui.horizontal(|ui| {
            ui.label(
                mioui::RichText::new("资源管理器右键菜单")
                    .font(theme::semibold(13.))
                    .color(p.text),
            );
            ui.label(
                mioui::RichText::new(if menu_ok {
                    "已安装"
                } else if menu_ready {
                    "未安装"
                } else {
                    "组件缺失"
                })
                .font(theme::ui(12.))
                .color(if menu_ok { p.ok } else { p.text3 }),
            );
            ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                if menu_ok {
                    menu_uninstall = widgets::quiet_action(ui, p, "卸载", true).clicked();
                }
                menu_install = ui
                    .add_enabled_ui(menu_ready, |ui| {
                        widgets::quiet_action(
                            ui,
                            p,
                            if menu_ok {
                                "修复菜单"
                            } else {
                                "安装菜单"
                            },
                            false,
                        )
                    })
                    .inner
                    .clicked();
            });
        });
        widgets::description(
            ui,
            p,
            "在文件和文件夹的右键菜单中添加压缩和解压入口，仅对当前用户生效。",
        );
    });
    ui.add_space(6.);
    widgets::hairline(ui, p);
    widgets::collapsible(ui, p, "命令行用法", |ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.add_space(4.);
        for line in [
            "MioCompression.exe --extract <归档> [-o 目标目录] [-p 密码]",
            "MioCompression.exe --list <归档> [-p 密码]",
        ] {
            ui.label(
                mioui::RichText::new(line)
                    .font(theme::mono(12.5))
                    .color(p.text2),
            );
        }
    });
    app.integration_intent(
        ui.ctx(),
        crate::app::integrate::Changes {
            reg,
            def,
            toggle_reg,
            toggle_def,
            do_register,
            do_unregister,
            clear_all_default,
            set_all_default,
            open_settings,
            menu_install,
            menu_uninstall,
        },
    );
}

/// 所有格式组沿用相同的列起点。窄窗口先将组名移到上方，再减少列数。
struct AssociationGrid {
    header: f32,
    columns: usize,
    cell: f32,
}

impl AssociationGrid {
    const HEADER: f32 = 152.;
    const GAP: f32 = 8.;
    const MIN_CELL: f32 = 68.;
    const COLUMNS: usize = 8;

    fn new(width: f32) -> Self {
        let step = Self::MIN_CELL + Self::GAP;
        let header = if width + Self::GAP >= Self::HEADER + step * Self::COLUMNS as f32 {
            Self::HEADER
        } else {
            0.
        };
        let room = width - header + Self::GAP;
        let columns = match (room / step) as usize {
            8.. => Self::COLUMNS,
            6.. => 6,
            4.. => 4,
            n => n.max(1),
        };
        Self {
            header,
            columns,
            cell: room / columns as f32 - Self::GAP,
        }
    }
    fn heading(&self, ui: &mut mioui::Ui, p: &Pal, title: &str, count: &str) {
        let height = if self.header > 0. { 26. } else { 20. };
        let (r, _) = ui.allocate_exact_size(
            mioui::vec2(Self::HEADER - Self::GAP, height),
            Sense::hover(),
        );
        ui.painter().text(
            r.left_center(),
            Align2::LEFT_CENTER,
            title,
            theme::semibold(13.),
            p.text,
        );
        ui.painter().text(
            r.right_center() - mioui::vec2(16., 0.),
            Align2::RIGHT_CENTER,
            count,
            theme::ui(12.),
            p.text3,
        );
    }
}

fn format_groups(ui: &mut mioui::Ui, p: &Pal, defaults: bool, selected: &mut [bool]) -> Vec<usize> {
    let grid = AssociationGrid::new(ui.available_width());
    ui.spacing_mut().item_spacing = mioui::vec2(AssociationGrid::GAP, 4.);
    let mut changed = Vec::new();
    for (g, title) in ["常用格式", "压缩格式", "镜像与软件包"].iter().enumerate() {
        ui.add_space(8.);
        let entries: Vec<_> = crate::app::integrate::KINDS
            .iter()
            .enumerate()
            .filter(|(_, k)| group(k.ext) == g)
            .collect();
        let checked = entries.iter().filter(|(i, _)| selected[*i]).count();
        let count = format!("{checked} / {}", entries.len());
        if grid.header == 0. {
            grid.heading(ui, p, title, &count);
        }
        for (line, row) in entries.chunks(grid.columns).enumerate() {
            ui.horizontal(|ui| {
                if grid.header > 0. {
                    if line == 0 {
                        grid.heading(ui, p, title, &count);
                    } else {
                        ui.add_space(grid.header);
                    }
                }
                for &(i, kind) in row {
                    let label = kind.ext.to_ascii_uppercase();
                    let response = ui
                        .push_id((defaults, kind.ext), |ui| {
                            widgets::format_check(ui, p, &mut selected[i], &label, grid.cell)
                        })
                        .inner;
                    if response.changed() {
                        changed.push(i);
                    }
                }
            });
        }
        ui.add_space(8.);
        widgets::hairline(ui, p);
    }
    changed
}

#[test]
fn format_groups_share_columns_across_window_sizes() {
    let wide = AssociationGrid::new(widgets::CONTENT_WIDTH);
    assert!(wide.header > 0.);
    for g in 0..3 {
        let count = crate::app::integrate::KINDS
            .iter()
            .filter(|k| group(k.ext) == g)
            .count();
        assert!(count > 0 && count <= wide.columns);
    }
    for width in 300..=820 {
        let grid = AssociationGrid::new(width as f32);
        let used = grid.header + (grid.cell + AssociationGrid::GAP) * grid.columns as f32
            - AssociationGrid::GAP;
        assert!((used - width as f32).abs() < 0.001);
        assert!(grid.cell >= AssociationGrid::MIN_CELL);
        assert!(grid.columns == 8 || grid.header == 0.);
    }
}

#[test]
fn format_labels_align_and_stay_inside_their_cells() {
    use crate::app::integrate::KINDS;
    let ctx = mioui::Context::default();
    theme::install_fonts(&ctx);
    for (scale, width) in [
        (1., 820.),
        (1.25, 752.),
        (1.5, 820.),
        (1.75, 649.),
        (2., 600.),
        (1.5, 448.),
    ] {
        ctx.set_pixels_per_point(scale);
        let grid = AssociationGrid::new(width);
        for defaults in [false, true] {
            let mut selected: Vec<_> = (0..KINDS.len()).map(|i| defaults && i % 2 == 0).collect();
            let output = ctx.run(Default::default(), |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 600.));
                    ui.scope_builder(mioui::UiBuilder::new().max_rect(rect), |ui| {
                        assert!((ui.available_width() - width).abs() < 0.01);
                        assert!(
                            format_groups(ui, &theme::pal(defaults), defaults, &mut selected)
                                .is_empty()
                        );
                    });
                });
            });
            let mut columns = vec![None::<f32>; grid.columns];
            let mut seen = [0; 3];
            for item in output.shapes {
                let mioui::Shape::Text(text) = item.shape else {
                    continue;
                };
                let Some(k) = KINDS
                    .iter()
                    .find(|k| k.ext.eq_ignore_ascii_case(text.galley.text()))
                else {
                    continue;
                };
                let row = group(k.ext);
                let col = seen[row] % grid.columns;
                let x = *columns[col].get_or_insert(text.pos.x);
                assert!(
                    (text.pos.x - x).abs() <= 1.,
                    "{} at {width} / {scale}, col {col}, expected x {x}, actual {}",
                    k.ext,
                    text.pos.x
                );
                assert!(
                    text.pos.x + text.galley.size().x <= item.clip_rect.right() + 1.,
                    "{} at {width} / {scale}",
                    k.ext
                );
                seen[row] += 1;
            }
            assert_eq!(seen.iter().sum::<usize>(), KINDS.len());
        }
    }
}

fn group(ext: &str) -> usize {
    match ext {
        "csa" | "zip" | "7z" | "rar" | "tar" => 0,
        "iso" | "cab" | "cpio" | "deb" | "rpm" | "wim" => 2,
        _ => 1,
    }
}
