//! 文件工具界面，任务和后台统计由 Tools 处理。
use super::*;
use crate::{
    theme::{self, Pal},
    widgets::{self, Ic},
};
use egui::{vec2, RichText as T, Sense, Ui};
const TOOL_LIST: [(Ic, &str, &str, &str); 5] = [
    (Ic::Check, "哈希比对", "SHA-256 / BLAKE3", "计算并比对"),
    (Ic::FilePlus, "生成清单", "SHA256SUMS.txt", "生成清单"),
    (Ic::List, "验证清单", "检查文件完整性", "验证清单"),
    (Ic::Archive, "格式转换", "重新打包归档", "开始转换"),
    (Ic::Layers, "合并分卷", "数字分卷 / ZIP", "合并分卷"),
];
/// 工具详情卡顶部的一句说明（卡片上只放短标签，这里写清用法）。
const TOOL_HINTS: [&str; 5] = [
    "可批量计算哈希。粘贴摘要时只需选择一个文件。",
    "选择同一目录中的文件，在原目录生成 SHA256SUMS.txt。",
    "选择 SHA256SUMS.txt，按清单所在目录逐项验证。",
    "新归档保存在源目录，不保留原加密和注释。",
    "数字分卷按序拼接，普通数据无法判断末卷是否缺失。WinZip 分卷会在源目录重建为未加密 ZIP。",
];

pub(in crate::app) fn panel(app: &mut crate::app::App, ui: &mut Ui, p: &Pal) {
    let t = &mut app.tools;
    ui.label(T::new("文件工具").font(theme::semibold(21.)));
    ui.add_space(theme::GAP_2);
    #[cfg(feature = "shot")]
    {
        if let Some(n) = std::env::var("MIO_TOOL_MODE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            t.mode = n.min(TOOL_LIST.len() - 1);
        }
        if std::env::var_os("MIO_TOOL_DEMO").is_some() && t.paths.is_empty() {
            let first = std::env::var("MIO_INPUTS")
                .ok()
                .and_then(|v| v.split(';').next().map(str::to_owned))
                .unwrap_or_default();
            if !first.is_empty() {
                t.paths = vec![PathBuf::from(first), PathBuf::from("README.md")];
                t.sizes = t
                    .paths
                    .iter()
                    .map(|p| fs::metadata(p).ok().map(|m| m.len()))
                    .collect();
            }
        }
        if std::env::var_os("MIO_TOOL_REPORT").is_some() {
            t.report = "SHA-256   demo.zip\n9f2c41d0b7a6e5c8   docs/手册.txt\n41ab90e2c7f1d3a5   images/banner.png\n已计算 12 个文件的哈希 · 耗时 0.21 秒".into();
        }
    }
    egui::Frame::new()
        .fill(p.surface)
        .corner_radius(theme::PANEL_RADIUS)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.add_enabled_ui(!t.busy(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    let width = ((ui.available_width() - 40.) / 5.).floor();
                    for (i, &(ic, title, detail, _)) in TOOL_LIST.iter().enumerate() {
                        if widgets::tool_tab(ui, p, i, t.mode == i, width, (ic, title, detail))
                            && i != t.mode
                        {
                            t.set_paths(Vec::new(), ui.ctx().clone());
                            t.report.clear();
                            t.password.clear();
                            t.expected.clear();
                            t.mode = i;
                        }
                    }
                });
            });
        });
    ui.add_space(theme::GAP_3);
    let mut pick = false;
    widgets::section(ui, p, |ui| {
        let p = &p.section_controls();
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = theme::GAP_2;
        let action = TOOL_LIST[t.mode].3;
        let hint = TOOL_HINTS[t.mode];
        if t.mode >= 3 {
            widgets::warning(ui, p, hint);
        } else {
            widgets::description(ui, p, hint);
        }
        ui.add_space(theme::GAP_1);

        ui.add_enabled_ui(!t.busy(), |ui| {
            let format_row = |ui: &mut Ui, t: &mut Tools| {
                ui.horizontal(|ui| {
                    widgets::column_label(ui, p, "转换为");
                    if let Some(i) = widgets::segmented_ex(
                        ui,
                        p,
                        "tool-format",
                        &["ZIP", "7z", "tar.zst", "CSA"],
                        t.format,
                        None,
                    ) {
                        t.format = i;
                    }
                });
            };
            let input_row = |ui: &mut Ui, t: &mut Tools| {
                ui.horizontal(|ui| {
                    let hash = t.mode == 0;
                    widgets::column_label(
                        ui,
                        p,
                        if hash {
                            "期望摘要"
                        } else {
                            "源归档密码"
                        },
                    );
                    let field = if hash {
                        egui::TextEdit::singleline(&mut t.expected)
                            .hint_text("粘贴 SHA-256 或 BLAKE3，留空仅计算")
                    } else {
                        egui::TextEdit::singleline(&mut t.password)
                            .hint_text("未加密时留空")
                            .password(true)
                    };
                    let width = ui.available_width();
                    widgets::line_edit(
                        ui,
                        p,
                        field
                            .margin(theme::FIELD_PAD)
                            .desired_width((width - 20.).max(50.)),
                    );
                });
            };
            if t.mode == 3 && ui.available_width() >= 720. {
                ui.columns(2, |cols| {
                    format_row(&mut cols[0], t);
                    input_row(&mut cols[1], t);
                });
            } else if matches!(t.mode, 0 | 3 | 4) {
                if t.mode == 3 {
                    format_row(ui, t);
                }
                input_row(ui, t);
            }
            ui.horizontal(|ui| {
                let manifest = t.mode == 2;
                widgets::column_label(
                    ui,
                    p,
                    if manifest {
                        "校验清单"
                    } else {
                        "输入文件"
                    },
                );
                let label = match (manifest, t.paths.is_empty()) {
                    (true, true) => "选择清单",
                    (true, false) => "更换清单",
                    (false, true) => "选择文件",
                    (false, false) => "重新选择",
                };
                pick = widgets::toolbar_action(ui, p, Ic::Folder, label, false)
                    .on_hover_text(super::super::Command::AddFiles.keys())
                    .clicked();
                if t.paths.is_empty() {
                    widgets::description(
                        ui,
                        p,
                        if t.mode >= 2 {
                            "或拖入一个文件"
                        } else {
                            "或拖入文件，支持多选"
                        },
                    );
                } else {
                    if widgets::quiet_action(ui, p, "清空", false).clicked() {
                        t.set_paths(Vec::new(), ui.ctx().clone());
                        t.report.clear();
                    }
                    ui.label(
                        T::new(format!("已选 {} 项", t.paths.len()))
                            .size(12.)
                            .color(p.text3),
                    );
                }
            });
            if !t.paths.is_empty() {
                ui.spacing_mut().item_spacing.y = 0.;
                widgets::file_head(ui, p, 16.);
                egui::ScrollArea::vertical()
                    .id_salt("tool-inputs")
                    .max_height(3. * widgets::FILE_ROW_H)
                    .show_rows(ui, widgets::FILE_ROW_H, t.paths.len(), |ui, rows| {
                        for i in rows {
                            let path = &t.paths[i];
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let size = t
                                .sizes
                                .get(i)
                                .copied()
                                .flatten()
                                .map(widgets::human_bytes)
                                .unwrap_or_else(|| "—".into());
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), widgets::FILE_ROW_H),
                                Sense::hover(),
                            );
                            widgets::file_row_bg(ui, p, rect);
                            widgets::file_cells(
                                ui,
                                p,
                                rect,
                                16.,
                                widgets::FileEntry {
                                    icon: widgets::file_icon(&name, false),
                                    name: &name,
                                    kind: &widgets::file_kind(&name, false),
                                    size: &size,
                                },
                            );
                            resp.on_hover_text(path.display().to_string());
                        }
                    });
            }
        });

        if let Some((prog, _)) = &t.running {
            ui.add_space(theme::GAP_3);
            widgets::hairline(ui, p);
            ui.add_space(theme::GAP_3);
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(T::new(prog.phase()).size(13.).color(p.text2)).truncate());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button_ex(ui, p, "取消", None, widgets::BtnKind::Ghost, true, 30.)
                        .clicked()
                    {
                        prog.cancel();
                    }
                    ui.label(
                        T::new(format!("{:.0}%", prog.ratio().clamp(0., 1.) * 100.))
                            .font(theme::mono(12.))
                            .color(p.text3),
                    );
                });
            });
            widgets::progress_bar_ex(ui, p, prog.ratio(), 5., true);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        } else {
            ui.add_space(theme::GAP_3);
            widgets::hairline(ui, p);
            ui.add_space(theme::GAP_2);
            let ready = !t.paths.is_empty();
            let action_label = if t.mode == 0 && t.expected.trim().is_empty() {
                "计算哈希"
            } else {
                action
            };
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(ui, p, action_label, None, true, ready, 34.).clicked()
                        && ready
                    {
                        t.start(ui.ctx().clone());
                    }
                });
            });
        }

        if !t.report.is_empty() {
            ui.add_space(theme::GAP_3);
            widgets::hairline(ui, p);
            ui.add_space(theme::GAP_3);
            let failed = t.report.starts_with("失败");
            ui.horizontal(|ui| {
                ui.label(T::new("处理结果").font(theme::semibold(14.)).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::link_action(ui, p, "复制结果", true).clicked() {
                        ui.ctx().copy_text(t.report.clone());
                    }
                });
            });
            ui.add_space(theme::GAP_2);
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(0, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::ScrollArea::both()
                        .id_salt("tool-report")
                        .max_height(200.)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    T::new(&t.report).font(theme::mono(12.5)).color(if failed {
                                        p.err
                                    } else {
                                        p.text2
                                    }),
                                )
                                .selectable(true)
                                .extend(),
                            );
                        });
                });
        }
    });

    if pick {
        app.dispatch(ui.ctx(), super::super::Command::AddFiles);
        ui.ctx().request_repaint();
    }
}
