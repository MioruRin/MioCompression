//! 系统集成页

use super::*;

pub(super) fn integrate(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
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
    ui.horizontal(|ui| {
        ui.heading("系统集成");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("INTEGRATION")
                    .font(theme::mono(11.))
                    .color(p.text3),
            );
        });
    });
    ui.add_space(8.);
    let defaults = ui
        .data(|d| d.get_temp::<bool>(egui::Id::new("assoc-tab")))
        .unwrap_or(false);
    #[cfg(feature = "shot")]
    let defaults = defaults || std::env::var_os("MIO_ASSOC_TAB").is_some();
    let mut tab = defaults;
    // 二级导航与页面标题左对齐，计数靠右。
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 34.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            if let Some(i) = widgets::segmented_ex(
                ui,
                p,
                "assoc-tab",
                &["文件关联与图标", "默认打开方式"],
                tab as usize,
                Some(116.),
            ) {
                tab = i == 1;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let count = if tab { &def } else { &reg }.iter().filter(|x| **x).count();
                ui.colored_label(
                    p.text2,
                    if assoc_busy {
                        "正在应用…".into()
                    } else if loaded {
                        format!("{count} / {n}")
                    } else {
                        "读取中…".into()
                    },
                );
            });
        },
    );
    ui.data_mut(|d| d.insert_temp(egui::Id::new("assoc-tab"), tab));
    ui.add_space(8.);
    ui.label(
        egui::RichText::new(if tab {
            "双击所选格式时，用 MioCompression 打开。"
        } else {
            "勾选后立即加入 Windows「打开方式」。取消关联也会移除相应的默认设置。"
        })
        .size(13.5)
        .color(p.text2),
    );
    ui.add_enabled_ui(loaded && !assoc_busy, |ui| {
        let wide = ui.available_width() >= 530.;
        let indent = if wide { 128. } else { 0. };
        let cols = (((ui.available_width() - indent) / 80.) as usize).clamp(1, 6);
        ui.spacing_mut().item_spacing.y = 4.;
        for (g, title) in ["常用格式", "压缩格式", "镜像与软件包"].iter().enumerate()
        {
            ui.add_space(10.);
            if wide {
                ui.painter().text(
                    ui.next_widget_position() + egui::vec2(0., 15.),
                    egui::Align2::LEFT_CENTER,
                    *title,
                    theme::semibold(13.),
                    p.text,
                );
            } else {
                ui.strong(*title);
            }
            let entries: Vec<_> = kinds
                .iter()
                .enumerate()
                .filter(|(_, k)| group(k.ext) == g)
                .collect();
            for row in entries.chunks(cols) {
                ui.horizontal(|ui| {
                    if wide {
                        ui.add_space(indent - ui.spacing().item_spacing.x);
                    }
                    let gap = ui.spacing().item_spacing.x;
                    let width = ((ui.available_width() + gap) / cols as f32 - gap).min(120.);
                    for &(i, k) in row {
                        let value = if tab { &mut def[i] } else { &mut reg[i] };
                        let changed = ui
                            .push_id((tab, k.ext), |ui| {
                                widgets::check_cell(ui, p, value, &k.ext.to_uppercase(), width)
                            })
                            .inner
                            .changed();
                        if changed {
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
                    }
                });
            }
            if g < 2 {
                ui.add_space(6.);
                ui.separator();
            }
        }
        ui.add_space(10.);
        ui.separator();
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            if tab {
                set_all_default = widgets::quiet_action(ui, p, "全部设为默认", false).clicked();
                clear_all_default = widgets::quiet_action(ui, p, "全部还原", false).clicked();
                open_settings = widgets::quiet_action(ui, p, "Windows 默认应用", false).clicked();
            } else {
                widgets::check(ui, p, &mut app.ui.paint_icons, "同时更新图标");
                let label = if reg.iter().any(|b| *b) {
                    "修复已选关联"
                } else {
                    "关联所有格式"
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    do_unregister = widgets::quiet_action(ui, p, "移除全部关联", true).clicked();
                    do_register = widgets::quiet_action(ui, p, label, false).clicked();
                });
            }
        });
    });
    ui.add_space(theme::GAP_4);
    ui.separator();
    ui.add_space(theme::GAP_3);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("资源管理器右键菜单")
                .font(theme::semibold(16.))
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(if menu_ok {
                    "已安装"
                } else if menu_ready {
                    "未安装"
                } else {
                    "组件缺失"
                })
                .size(13.)
                .color(if menu_ok { p.ok } else { p.text2 }),
            );
            ui.label(egui::RichText::new("▪").size(13.).color(if menu_ok {
                p.ok
            } else {
                p.text3
            }));
        });
    });
    ui.add_space(theme::GAP_1);
    ui.label(
        egui::RichText::new("在文件或文件夹的右键菜单中添加压缩和解压入口，仅对当前用户生效。")
            .size(13.)
            .color(p.text2),
    );
    ui.add_space(theme::GAP_3);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::GAP_2;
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
        if menu_ok {
            menu_uninstall = widgets::quiet_action(ui, p, "卸载", true).clicked();
        }
    });
    ui.add_space(theme::GAP_4);
    ui.separator();
    ui.add_space(theme::GAP_2);
    egui::CollapsingHeader::new(
        egui::RichText::new("命令行用法")
            .font(theme::semibold(14.))
            .color(p.text),
    )
    .show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.add_space(4.);
        for line in [
            "MioCompression.exe --extract <归档> [-o 目标目录] [-p 密码]",
            "MioCompression.exe --list <归档> [-p 密码]",
        ] {
            ui.label(
                egui::RichText::new(line)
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

pub(super) fn poll_assoc(app: &mut App, ctx: &egui::Context) {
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

fn group(ext: &str) -> usize {
    match ext {
        "csa" | "zip" | "7z" | "rar" | "tar" => 0,
        "iso" | "cab" | "cpio" | "deb" | "rpm" | "wim" => 2,
        _ => 1,
    }
}
