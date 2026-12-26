//! 系统集成页

use super::*;

pub(super) fn integrate(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    poll_assoc(app, ui.ctx());
    #[cfg(feature = "shot")]
    if app.ui.assoc_cache.is_none() {
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            poll_assoc(app, ui.ctx());
            if app.ui.assoc_cache.is_some() {
                break;
            }
        }
    }
    let kinds = crate::assoc::KINDS;
    let n = kinds.len();
    let (mut reg, mut def) = match &app.ui.assoc_cache {
        Some((_, _, r, d, _)) => (r.clone(), d.clone()),
        None => (vec![false; n], vec![false; n]),
    };
    // 注册表在后台线程里读：第一帧还没结果时报「读取中」，别当成「未启用」
    let loaded = app.ui.assoc_cache.is_some();
    let menu_ok = crate::menu::installed();
    let menu_ready = crate::menu::available();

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
    let assoc_busy = app.ui.assoc_job.is_some() || !app.ui.assoc_queue.is_empty();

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
                    if def[i] {
                        reg[i] = true;
                    }
                    toggle_def.push(i);
                } else {
                    if !reg[i] {
                        def[i] = false;
                    }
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
                    widgets::check(ui, p, &mut app.ui.paint_icons, "同时更新图标");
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
    if do_register {
        // 一个都没勾时按全部处理（首次启用 / 图标丢失后的修复），否则只应用勾选
        if !reg.iter().any(|&b| b) {
            reg.iter_mut().for_each(|b| *b = true);
        }
        app.queue_assoc(crate::assoc::Op::Register(reg.clone()));
    }
    if do_unregister {
        reg.iter_mut().for_each(|b| *b = false);
        def.iter_mut().for_each(|b| *b = false);
        app.queue_assoc(crate::assoc::Op::Unregister);
    }
    if !toggle_reg.is_empty() {
        app.queue_assoc(crate::assoc::Op::Register(reg.clone()));
    }
    if !toggle_def.is_empty() {
        app.queue_assoc(crate::assoc::Op::SetDefault(
            toggle_def
                .iter()
                .map(|&i| (kinds[i].ext.to_string(), def[i]))
                .collect(),
        ));
    }
    if set_all_default {
        def.iter_mut().for_each(|b| *b = true);
        reg.iter_mut().for_each(|b| *b = true);
        app.queue_assoc(crate::assoc::Op::SetDefault(
            kinds.iter().map(|k| (k.ext.to_string(), true)).collect(),
        ));
    }
    if clear_all_default {
        def.iter_mut().for_each(|b| *b = false);
        app.queue_assoc(crate::assoc::Op::ClearDefaults);
    }
    // 记下这次设为默认的格式：后台写完后核对系统有没有把 UserChoice 改回去
    let mut expect_on: Vec<String> = Vec::new();
    for &i in &toggle_def {
        if def[i] {
            expect_on.push(kinds[i].ext.to_string());
        }
    }
    if set_all_default {
        expect_on.extend(kinds.iter().map(|k| k.ext.to_string()));
    }
    for ext in expect_on {
        app.ui.assoc_expect.retain(|(x, _)| x != &ext);
        app.ui.assoc_expect.push((ext, Instant::now()));
    }

    if do_register
        || do_unregister
        || !toggle_reg.is_empty()
        || !toggle_def.is_empty()
        || set_all_default
        || clear_all_default
    {
        if let Some(c) = app.ui.assoc_cache.as_mut() {
            c.2 = reg;
            c.3 = def;
            // 写盘要持续一会儿：这段时间别让后台快照把勾选框刷回旧状态
            c.4 = Instant::now();
        }
        ui.ctx().request_repaint();
    }
    if open_settings {
        crate::assoc::open_default_apps();
    }
    // 注册稀疏包要起 PowerShell，几秒到十几秒；同步调用会让窗口被系统判「未响应」，
    // 所以统一扔给后台线程，结果由 App::poll_menu 回收。
    if menu_install {
        app.start_menu_job(ui.ctx(), true);
    }
    if menu_uninstall {
        app.start_menu_job(ui.ctx(), false);
    }
}

pub(super) fn assoc_state() -> crate::assoc::State {
    crate::assoc::state()
}

pub(super) fn assoc_count() -> usize {
    crate::assoc::registered_count()
}

pub(super) fn assoc_exts() -> (Vec<bool>, Vec<bool>) {
    (
        crate::assoc::registered_exts(),
        crate::assoc::default_exts(),
    )
}

/// 集成页的注册状态在后台线程里查（要开十几个注册表键，放 UI 线程会卡一拍），
/// 结果缓存 [`ASSOC_TTL`]；过期后后台刷新，刷新期间继续显示上一次的结果。
pub(crate) const ASSOC_TTL: std::time::Duration = std::time::Duration::from_secs(2);

pub(super) static ASSOC_BUSY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

type AssocSnap = (crate::assoc::State, usize, Vec<bool>, Vec<bool>);

pub(super) static ASSOC_RESULT: std::sync::Mutex<Option<AssocSnap>> = std::sync::Mutex::new(None);

pub(super) fn poll_assoc(app: &mut App, ctx: &mioui::Context) {
    use std::sync::atomic::Ordering;
    // 后台线程查完了：收下结果
    if let Some(r) = ASSOC_RESULT.lock().ok().and_then(|mut g| g.take()) {
        app.ui.assoc_cache = Some((r.0, r.1, r.2, r.3, Instant::now()));
        ASSOC_BUSY.store(false, Ordering::Release);
        // 核对刚设置过的默认打开方式：系统会在 1–2 秒内用 Hash 校验，
        // 不通过就把 UserChoice 删回去。这里给用户一句明确原因，而不是静默掉勾。
        let mut refused: Vec<String> = Vec::new();
        if let Some((_, _, _, def, _)) = &app.ui.assoc_cache {
            app.ui.assoc_expect.retain(|(ext, t0)| {
                let Some(i) = crate::assoc::KINDS.iter().position(|k| k.ext == ext) else {
                    return false;
                };
                if def.get(i).copied().unwrap_or(false) {
                    // 3 秒后仍然成立才算真的写住了
                    return t0.elapsed() < std::time::Duration::from_secs(3);
                }
                // 刚写完就读，Explorer 还没来得及校验；给它 1.2 秒
                if t0.elapsed() < std::time::Duration::from_millis(1200) {
                    return true;
                }
                refused.push(format!(".{ext}"));
                false
            });
        }
        if !refused.is_empty() {
            app.toast(
                format!(
                    "Windows 拒绝了 {} 的默认打开方式，请在「设置 → 默认应用」里手动选择",
                    refused.join("、")
                ),
                true,
            );
        }
    }
    let fresh = app
        .ui
        .assoc_cache
        .as_ref()
        .is_some_and(|(_, _, _, _, t)| t.elapsed() < ASSOC_TTL);
    if fresh || ASSOC_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let (reg, def) = assoc_exts();
        let r = (assoc_state(), assoc_count(), reg, def);
        if let Ok(mut g) = ASSOC_RESULT.lock() {
            *g = Some(r);
        }
        ctx.request_repaint();
    });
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
        let entries: Vec<_> = crate::assoc::KINDS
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
        let count = crate::assoc::KINDS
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
    use crate::assoc::KINDS;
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
