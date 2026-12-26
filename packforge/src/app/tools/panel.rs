//! 文件工具界面，任务和后台统计由 Tools 处理。
use super::*;
use crate::{
    theme::{self, Pal},
    widgets::{self, Ic},
};
use mioui::{vec2, RichText as T, Sense, Ui};
const RUN_LABELS: [&str; 5] = ["计算并比对", "生成清单", "验证清单", "开始转换", "合并分卷"];
fn source(ui: &mut Ui, p: &Pal, t: &mut Tools) -> bool {
    let manifest = t.mode == 2;
    if t.paths.is_empty() {
        use widgets::Paper;
        let (art, action, title, hint) = match t.mode {
            0 => (
                Paper::Digest,
                "选择文件",
                "拖入要校验的文件",
                "支持批量计算，也可以粘贴摘要比对",
            ),
            1 => (
                Paper::Manifest,
                "选择文件",
                "拖入同一目录的文件",
                "为所选文件生成 SHA-256 校验清单",
            ),
            2 => (
                Paper::Checklist,
                "选择清单",
                "拖入校验清单",
                "使用清单里的 SHA-256 核对本地文件",
            ),
            3 => (
                Paper::Archive,
                "选择归档",
                "拖入要转换的归档",
                "一次转换一个归档，保留源文件",
            ),
            _ => (
                Paper::Volumes,
                "选择分卷",
                "拖入第一个分卷",
                "同组分卷需放在一起，支持 .001 和 .z01",
            ),
        };
        return widgets::empty_action(ui, p, art, action, title, hint).clicked();
    }
    let mut pick = false;
    ui.horizontal(|ui| {
        ui.label(
            T::new(if t.paths.len() > 1 {
                format!("已选 {} 项", t.paths.len())
            } else {
                match t.mode {
                    2 => "校验清单",
                    3 => "源归档",
                    4 => "起始分卷",
                    _ => "源文件",
                }
                .into()
            })
            .font(theme::ui(13.))
            .color(p.text2),
        );
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if widgets::quiet_action(ui, p, "清空", false).clicked() {
                t.set_paths(Vec::new(), ui.ctx().clone());
                t.report.clear();
            }
            pick = widgets::toolbar_action(
                ui,
                p,
                Ic::Folder,
                if manifest {
                    "更换清单"
                } else {
                    "重新选择"
                },
                false,
            )
            .on_hover_text(super::super::Command::AddFiles.keys())
            .clicked();
        });
    });
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        widgets::hairline(ui, p);
        mioui::ScrollArea::vertical()
            .id_salt("tool-inputs")
            .max_height(3. * widgets::SOURCE_H)
            .show_rows(ui, widgets::SOURCE_H, t.paths.len(), |ui, rows| {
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
                    let kind = if t.mode == 4 {
                        match convert::volume_kind(path) {
                            Some(convert::VolumeKind::Numbered) => "数字分卷".into(),
                            Some(convert::VolumeKind::WinZip) => "WinZip 分卷".into(),
                            None => "无法识别的分卷格式".into(),
                        }
                    } else {
                        widgets::file_kind(&name, false)
                    };
                    let icon = if t.mode >= 3 {
                        Ic::Zip
                    } else {
                        widgets::file_icon(&name, false)
                    };
                    let (r, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), widgets::SOURCE_H),
                        Sense::hover(),
                    );
                    widgets::file_row_bg(ui, p, r);
                    widgets::input_item(
                        ui,
                        p,
                        r,
                        widgets::FileEntry {
                            icon,
                            name: &name,
                            kind: &kind,
                            size: &size,
                        },
                        path,
                    );
                    resp.on_hover_text(path.display().to_string());
                }
            });
    });
    pick
}

fn password(ui: &mut Ui, p: &Pal, t: &mut Tools) {
    let edited = widgets::form_field(ui, p, "源归档密码", "", |ui| {
        widgets::password_field(
            ui,
            p,
            &mut t.password,
            &mut t.reveal_password,
            "未加密时留空",
        )
    });
    if edited.changed() {
        t.report.clear();
    }
}

fn options(ui: &mut Ui, p: &Pal, t: &mut Tools) {
    match t.mode {
        0 => {
            let edited = widgets::form_field(ui, p, "期望摘要", "", |ui| {
                widgets::sized_edit(
                    ui,
                    p,
                    ui.available_width(),
                    mioui::TextEdit::singleline(&mut t.expected)
                        .hint_text("粘贴 SHA-256 或 BLAKE3，留空仅计算"),
                )
            });
            if edited.changed() {
                t.report.clear();
            }
            if !t.expected.trim().is_empty() && t.paths.len() > 1 {
                widgets::warning(ui, p, "比对摘要时只需选择一个文件。");
            }
        }
        1 | 2 => (),
        3 => {
            let mut fmt = t.format;
            widgets::field_pair(
                ui,
                widgets::FieldPair::FormatPassword,
                |ui| {
                    widgets::form_field(ui, p, "目标格式", "", |ui| {
                        widgets::choice(
                            ui,
                            p,
                            "tool-format",
                            &mut fmt,
                            &[(0, "ZIP"), (1, "7z"), (2, "tar.zst"), (3, "CSA")],
                        );
                    })
                },
                |ui| password(ui, p, t),
            );
            if fmt != t.format {
                t.format = fmt;
                t.report.clear();
            }
        }
        4 if matches!(
            t.paths.first().and_then(|path| convert::volume_kind(path)),
            Some(convert::VolumeKind::Numbered)
        ) => {}
        _ => {
            password(ui, p, t);
        }
    }
}
fn output_line(ui: &mut Ui, p: &Pal, target: &Path) {
    let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::hover());
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let parent = target
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .display()
        .to_string()
        .replace('/', "\\");
    let icon = widgets::file_icon(&name, false);
    if widgets::source_location(ui, p, r, icon, &name, "输出到", &parent) {
        hit.on_hover_text(target.display().to_string());
    }
}

fn run_row(ui: &mut Ui, p: &Pal, t: &Tools) -> bool {
    let compare = t.mode == 0 && !t.expected.trim().is_empty();
    let kind = t.paths.first().and_then(|path| convert::volume_kind(path));
    let ready =
        (t.mode != 4 || kind.is_some()) && !t.paths.is_empty() && (!compare || t.paths.len() == 1);
    let label = if t.mode == 0 && !compare {
        "计算哈希"
    } else {
        RUN_LABELS[t.mode]
    };
    let (detail, note) = match t.mode {
        0 if compare => ("仅比对一个文件", ""),
        0 => ("计算 SHA-256 和 BLAKE3 摘要", ""),
        1 | 3 if !t.paths.is_empty() => (
            "同名文件不会被覆盖",
            if t.mode == 3 {
                "不保留原加密和注释"
            } else {
                ""
            },
        ),
        1 => ("在源目录生成 SHA256SUMS.txt", ""),
        2 => ("按清单所在目录逐项验证", ""),
        3 => ("转换后保存至源目录", "不保留原加密和注释"),
        4 if kind == Some(convert::VolumeKind::Numbered) => (
            "按编号顺序拼接到源目录",
            "请确认分卷完整，无法自动检测缺失的末卷",
        ),
        4 if kind == Some(convert::VolumeKind::WinZip) => {
            ("在源目录重建 ZIP 归档", "新归档不保留原加密和注释")
        }
        4 if !t.paths.is_empty() => ("无法使用此文件合并分卷", "请选择 .001 或 .z01 分卷"),
        _ => (
            "数字分卷按序拼接，WinZip 分卷重建为 ZIP",
            "请确认末卷齐全，重建的 ZIP 不保留加密和注释",
        ),
    };
    ui.allocate_ui_with_layout(
        mioui::vec2(ui.available_width(), 40.),
        mioui::Layout::right_to_left(mioui::Align::Center),
        |ui| {
            let go = widgets::button(ui, p, label, None, true, ready, 36.).clicked();
            widgets::action_summary(ui, p, detail, note);
            go && ready
        },
    )
    .inner
}

fn tab_index(mode: usize) -> usize {
    match mode {
        3 => 1,
        4 => 2,
        _ => 0,
    }
}
pub(in crate::app) fn tabs(app: &mut crate::app::App, ui: &mut Ui, p: &Pal) -> usize {
    let t = &mut app.tools;
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("MIO_TOOL_MODE") {
        t.mode = v.parse::<usize>().unwrap_or(0).min(RUN_LABELS.len() - 1);
    }
    ui.horizontal(|ui| {
        widgets::heading(ui, "文件工具");
        ui.add_space(16.);
        ui.add_enabled_ui(!t.busy(), |ui| {
            let active = tab_index(t.mode);
            if let Some(i) = widgets::page_tabs(
                ui,
                p,
                "tools",
                &["文件校验", "格式转换", "合并分卷"],
                active,
                Some(108.),
            ) {
                if i != active {
                    t.switch([0, 3, 4][i], ui.ctx());
                }
            }
        });
    });
    tab_index(t.mode)
}

pub(in crate::app) fn panel(app: &mut crate::app::App, ui: &mut Ui, p: &Pal) {
    let t = &mut app.tools;
    #[cfg(feature = "shot")]
    {
        if std::env::var_os("MIO_TOOL_DEMO").is_some() && t.paths.is_empty() {
            let first = std::env::var("MIO_INPUTS")
                .ok()
                .and_then(|v| v.split(';').next().map(str::to_owned))
                .unwrap_or_default();
            if !first.is_empty() {
                t.paths = vec![PathBuf::from(first)];
                if t.mode < 2 {
                    t.paths.push(PathBuf::from("README.md"));
                }
                t.sizes = t
                    .paths
                    .iter()
                    .map(|p| fs::metadata(p).ok().map(|m| m.len()))
                    .collect();
            }
        }
        if std::env::var_os("MIO_TOOL_REPORT").is_some() {
            t.report = Report {
                summary: "已计算 2 个文件".into(),
                output: None,
                rows: t
                    .paths
                    .iter()
                    .map(|path| Record {
                        path: path.clone(),
                        status: "",
                        issue: false,
                        hashes: Some(["9f2c41d0b7a6e5c8".repeat(4), "41ab90e2c7f1d3a5".repeat(4)]),
                    })
                    .collect(),
                failed: false,
            };
        }
    }
    if t.mode <= 2 {
        ui.add_enabled_ui(!t.busy(), |ui| {
            if let Some(mode) = widgets::segmented_choice(
                ui,
                p,
                "verification",
                &["哈希比对", "生成清单", "验证清单"],
                t.mode,
                Some(106.),
            ) {
                t.switch(mode, ui.ctx());
            }
        });
        if !t.paths.is_empty() {
            ui.add_space(6.);
        }
    }
    let mut pick = false;
    let mut stage = if t.mode <= 2 {
        widgets::scroll_stage(ui, "verification-mode", t.mode)
    } else {
        ui.new_child(mioui::UiBuilder::new().id_salt("tool-form"))
    };
    stage.scope(|ui| {
        widgets::controls::form_spacing(ui);
        widgets::work_area(
            ui.ctx(),
            ui.clip_rect()
                .with_min_x(ui.max_rect().left())
                .with_max_x(ui.max_rect().right()),
        );

        widgets::refresh_content(ui, "tool-input", t.paths.is_empty());
        ui.add_enabled_ui(!t.busy(), |ui| {
            let available = ui.available_rect_before_wrap();
            let mut input = ui.new_child(
                mioui::UiBuilder::new()
                    .id_salt("tool-source")
                    .max_rect(available),
            );
            let state = (t.mode, t.paths.len().min(3));
            pick = source(&mut input, p, t);
            let natural = input.min_rect().height();
            let height = widgets::transition_height(ui, "tool-source-height", state, natural);
            ui.advance_cursor_after_rect(
                input
                    .min_rect()
                    .with_max_y(available.top() + height.max(natural)),
            );

            let numeric_join = t.mode == 4
                && matches!(
                    t.paths.first().and_then(|path| convert::volume_kind(path)),
                    Some(convert::VolumeKind::Numbered)
                );
            if !matches!(t.mode, 1 | 2) && !numeric_join {
                ui.add_space(theme::GAP_1);
            }
            options(ui, p, t);
            if let Some(path) = t.destination() {
                ui.scope(|ui| {
                    widgets::refresh_content(ui, "tool-destination", &path);
                    output_line(ui, p, &path);
                });
            }
        });
        ui.add_space(4.);
        widgets::hairline(ui, p);
        widgets::refresh_content(ui, "tool-run", (t.running.is_some(), t.report.is_empty()));
        if let Some((prog, _)) = &t.running {
            ui.horizontal(|ui| {
                ui.add(mioui::Label::new(T::new(prog.phase()).size(13.).color(p.text2)).truncate());
                ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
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
        } else if run_row(ui, p, t) {
            t.start(ui.ctx().clone());
        }
        if !t.report.is_empty() {
            if std::mem::take(&mut t.reveal_result) {
                let start = ui.next_widget_position();
                let first = mioui::Rect::from_min_size(
                    start,
                    vec2(1., if t.report.rows.is_empty() { 106. } else { 176. }),
                );
                if first.bottom() > ui.clip_rect().bottom() {
                    ui.scroll_to_rect(first, None);
                }
            }
            let mut export = false;
            report(
                ui,
                p,
                &t.report,
                t.mode == 0 && t.report.output.is_none(),
                &mut export,
            );
            if export {
                t.export_snapshot(ui.ctx().clone());
            }
        }
    });
    ui.advance_cursor_after_rect(stage.min_rect());
    if pick {
        app.dispatch(ui.ctx(), super::super::Command::AddFiles);
        ui.ctx().request_repaint();
    }
}

fn report(ui: &mut Ui, p: &Pal, report: &Report, can_export: bool, export: &mut bool) {
    widgets::refresh_content(ui, "tool-report-in", report.rows.len());
    ui.add_space(6.);
    let key = ui.id().with("copy-results");
    ui.horizontal(|ui| {
        ui.label(
            T::new(if report.failed {
                "处理失败"
            } else {
                "处理结果"
            })
            .font(theme::semibold(15.))
            .color(if report.failed { p.err } else { p.text }),
        );
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            let copied = widgets::acknowledged(ui, key, false);
            if widgets::toolbar_action(
                ui,
                p,
                if copied { Ic::Check } else { Ic::Copy },
                if copied { "已复制" } else { "复制全部" },
                false,
            )
            .clicked()
            {
                ui.ctx().copy_text(report.copy_text());
                widgets::acknowledged(ui, key, true);
            }
            if can_export && report.rows.first().is_some_and(|r| r.hashes.is_some()) {
                *export = widgets::toolbar_action(ui, p, Ic::Doc, "导出校验清单", false).clicked();
            }
            if let Some(file) = &report.output {
                if widgets::toolbar_action(ui, p, Ic::Folder, "打开文件夹", false).clicked() {
                    crate::sysdlg::reveal_dir(file);
                }
            }
            if report.rows.is_empty() || report.summary.chars().count() > 24 {
                return;
            }
            widgets::description(ui, p, &report.summary);
        });
    });
    if report.rows.is_empty() || report.summary.chars().count() > 24 {
        ui.add(
            mioui::Label::new(T::new(&report.summary).font(theme::ui(13.)).color(p.text2))
                .selectable(true)
                .wrap(),
        );
    }
    let hashes = report.rows.first().is_some_and(|row| row.hashes.is_some());
    let row_h = if hashes {
        44. + widgets::digest_layout(ui.available_width()).0 * 2.
    } else {
        38.
    };
    ui.spacing_mut().item_spacing.y = 0.;
    // Use the page scrollbar for the entire result, including very large manifests.
    let count = report.rows.len();
    if count == 0 {
        return;
    }
    let area = ui
        .allocate_exact_size(
            vec2(ui.available_width(), count as f32 * row_h),
            Sense::hover(),
        )
        .0;
    let visible = area.intersect(ui.clip_rect());
    if !visible.is_positive() {
        return;
    }
    let first = ((visible.top() - area.top()) / row_h).floor() as usize;
    let last = (((visible.bottom() - area.top()) / row_h).ceil() as usize).min(count);
    for (i, row) in report.rows.iter().enumerate().take(last).skip(first) {
        let rect = mioui::Rect::from_min_size(
            area.min + vec2(0., i as f32 * row_h),
            vec2(area.width(), row_h),
        );
        let mut slot = widgets::pane(ui, ("report-row", i), rect);
        let ui = &mut slot;
        ui.push_id(i, |ui| {
            let (r, resp) = ui.allocate_exact_size(
                vec2(ui.available_width(), if hashes { 40. } else { 38. }),
                Sense::hover(),
            );
            widgets::rule(ui, p, r.left(), r.right(), r.top());
            let name = row.path.file_name().unwrap_or_default().to_string_lossy();
            let name = if hashes {
                name
            } else {
                row.path.to_string_lossy()
            };
            let text =
                widgets::compact_filename(ui, &name, &theme::semibold(13.), r.width() - 154.);
            widgets::entry_glyph(
                ui.painter(),
                p,
                r.left_center() + vec2(11., 0.),
                widgets::file_icon(&name, false),
            );
            ui.painter().text(
                r.left_center() + vec2(30., 0.),
                mioui::Align2::LEFT_CENTER,
                text,
                theme::semibold(13.),
                p.text,
            );
            ui.painter().text(
                r.right_center() - vec2(6., 0.),
                mioui::Align2::RIGHT_CENTER,
                row.status,
                theme::ui(12.5),
                if row.issue { p.err } else { p.ok },
            );
            resp.on_hover_text(row.path.display().to_string());
            if let Some([sha, b3]) = &row.hashes {
                widgets::digest_row(ui, p, "SHA-256", sha);
                widgets::digest_row(ui, p, "BLAKE3", b3);
                ui.add_space(4.);
            }
        });
    }
}
