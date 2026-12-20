use crate::engine::{error::check, Progress};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
};
mod hashes;
use crate::engine::{convert, Format};
#[derive(Default)]
pub(super) struct Tools {
    mode: usize,
    pub(super) expanded: bool,
    paths: Vec<PathBuf>,
    sizes: Vec<Option<u64>>,
    size_rx: Option<mpsc::Receiver<Vec<Option<u64>>>>,
    expected: String,
    password: String,
    format: usize,
    report: String,
    running: Option<(Arc<Progress>, mpsc::Receiver<String>)>,
}
impl Tools {
    pub(super) fn accept_selection(
        &mut self,
        mode: usize,
        paths: Vec<PathBuf>,
        ctx: &egui::Context,
    ) {
        if !paths.is_empty() && self.mode == mode && !self.busy() {
            self.set_paths(paths, ctx.clone());
            self.report.clear();
        }
    }

    fn set_paths(&mut self, paths: Vec<PathBuf>, ctx: egui::Context) {
        self.paths = paths;
        self.sizes.clear();
        self.size_rx = None;
        if self.paths.is_empty() {
            return;
        }
        let files = self.paths.clone();
        let (tx, rx) = mpsc::channel();
        self.size_rx = Some(rx);
        std::thread::spawn(move || {
            let sizes = files
                .iter()
                .map(|path| fs::metadata(path).ok().map(|m| m.len()))
                .collect();
            if tx.send(sizes).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.size_rx {
            match rx.try_recv() {
                Ok(sizes) => {
                    self.sizes = sizes;
                    self.size_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.size_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((_, rx)) = &self.running {
            self.report = match rx.try_recv() {
                Ok(s) => s,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => "工具任务异常结束".into(),
            };
            self.running = None;
        }
    }
    pub fn cancel(&self) {
        if let Some((p, _)) = &self.running {
            p.cancel()
        }
    }
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }
    fn start(&mut self, ctx: egui::Context) {
        let (tx, rx) = mpsc::channel();
        let p = Progress::new();
        self.running = Some((p.clone(), rx));
        self.report.clear();
        let paths = self.paths.clone();
        let mode = self.mode;
        let expected = self.expected.clone();
        let pw = self.password.clone();
        let format = [Format::Zip, Format::SevenZ, Format::Tar, Format::Csa][self.format];
        std::thread::spawn(move || {
            let result = match mode {
                0 => hashes::compute(&paths, &expected, false, &p),
                1 => hashes::compute(&paths, "", true, &p),
                2 => hashes::verify_list(&paths[0], &p),
                3 => convert::convert(&paths[0], format, &pw, &p)
                    .map(|dst| format!("已转换 {}", dst.display())),
                _ => convert::merge(&paths[0], &pw, &p)
                    .map(|dst| format!("已合并 {}", dst.display())),
            };
            let _ = tx.send(result.unwrap_or_else(|e| format!("失败 · {e:#}")));
            ctx.request_repaint();
        });
    }
}
use crate::{
    theme::{self, Pal},
    widgets::{self, Ic},
};
use egui::{vec2, Align2, RichText as T, Sense, Ui, Vec2};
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

fn tool_label(ui: &mut Ui, p: &Pal, label: &str) {
    ui.spacing_mut().item_spacing.x = 12.;
    let (r, _) = ui.allocate_exact_size(vec2(76., theme::CONTROL_H), Sense::hover());
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        p.text2,
    );
}

fn shortcut(ui: &mut Ui, p: &Pal, index: usize, selected: bool, width: f32) -> bool {
    let (ic, title, detail, _) = TOOL_LIST[index];
    let (r, res) = ui.allocate_exact_size(vec2(width, 38.), Sense::click());
    let paint = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let active = selected || res.hovered() || res.has_focus();
    let color = if active { p.accent } else { p.text2 };
    let x = r.center().x - 38.;
    widgets::icon(
        &paint,
        egui::pos2(x + 8., r.center().y),
        16.,
        ic,
        color,
        1.65,
        p.surface,
    );
    paint.text(
        egui::pos2(x + 23., r.center().y),
        Align2::LEFT_CENTER,
        title,
        if active {
            theme::semibold(13.)
        } else {
            theme::ui(13.)
        },
        color,
    );
    if selected {
        let line = egui::Rect::from_min_size(egui::pos2(x, r.bottom() - 2.), vec2(75., 2.));
        widgets::sliding_line(
            ui,
            ui.id().with("tools-line"),
            index,
            ui.min_rect().min,
            line,
            p.mark,
        );
    } else if active {
        paint.hline(x..=x + 75., r.bottom() - 1., egui::Stroke::new(1., color));
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(detail)
        .clicked()
}
/// 卡片内的一条发丝分隔线，撑满当前可用宽度。
fn hairline(ui: &mut Ui, p: &Pal) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.), Sense::hover());
    ui.painter().rect_filled(r, 0, p.divider);
}

pub(super) fn panel(app: &mut super::App, ui: &mut Ui, p: &Pal) {
    let t = &mut app.tools;
    #[cfg(feature = "shot")]
    {
        if let Some(n) = std::env::var("MIO_TOOL_MODE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            t.expanded = true;
            t.mode = n.min(TOOL_LIST.len() - 1);
        }
        if std::env::var_os("MIO_TOOL_DEMO").is_some() {
            t.expanded = true;
            if t.paths.is_empty() {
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
        }
        if std::env::var_os("MIO_TOOL_REPORT").is_some() {
            t.expanded = true;
            t.report = "SHA-256   demo.zip\n9f2c41d0b7a6e5c8   docs/手册.txt\n41ab90e2c7f1d3a5   images/banner.png\n已计算 12 个文件的哈希 · 耗时 0.21 秒".into();
        }
    }
    egui::Frame::new()
        .fill(p.surface)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.add_enabled_ui(!t.busy(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    let width = ((ui.available_width() - 40.) / 5.).floor();
                    let active = t.expanded.then_some(t.mode);
                    for i in 0..TOOL_LIST.len() {
                        if shortcut(ui, p, i, active == Some(i), width) {
                            if i != t.mode {
                                t.set_paths(Vec::new(), ui.ctx().clone());
                                t.report.clear();
                                t.expanded = true;
                                t.mode = i;
                            } else {
                                t.expanded = !t.expanded;
                            }
                        }
                    }
                });
            });
        });
    if !t.expanded {
        return;
    }
    ui.add_space(theme::GAP_3);
    let mut pick = false;
    widgets::section(ui, p, |ui| {
        let p = &p.section_controls();
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = theme::GAP_2;
        let action = TOOL_LIST[t.mode].3;
        let hint = TOOL_HINTS[t.mode];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::GAP_4;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let back = widgets::button_ex(
                    ui,
                    p,
                    "返回任务",
                    Some(Ic::ChevronLeft),
                    widgets::BtnKind::Ghost,
                    !t.busy(),
                    theme::CONTROL_H,
                );
                if back.clicked() && !t.busy() {
                    t.expanded = false;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if t.mode >= 3 {
                        widgets::warning(ui, p, hint);
                    } else {
                        widgets::description(ui, p, hint);
                    }
                });
            });
        });
        ui.add_space(theme::GAP_1);

        ui.add_enabled_ui(!t.busy(), |ui| {
            let format_row = |ui: &mut Ui, t: &mut Tools| {
                ui.horizontal(|ui| {
                    tool_label(ui, p, "转换为");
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
                    tool_label(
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
                tool_label(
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
                let (r, resp) = ui.allocate_exact_size(vec2(90., theme::CONTROL_H), Sense::click());
                let fg = theme::mix(p.accent, p.accent_hover, widgets::action_motion(&resp));
                widgets::icon(
                    ui.painter(),
                    r.left_center() + vec2(9., 0.),
                    16.,
                    Ic::Folder,
                    fg,
                    1.5,
                    p.bg,
                );
                widgets::action_label(
                    ui,
                    p,
                    &resp,
                    r.left_center() + vec2(24., 0.),
                    label,
                    theme::semibold(13.),
                );
                pick = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked();
                if !t.paths.is_empty() {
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
            hairline(ui, p);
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
            hairline(ui, p);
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
            hairline(ui, p);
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
        let request = super::PendingPick::ToolFiles(t.mode);
        app.pick(request);
        ui.ctx().request_repaint();
    }
}

#[test]
fn tool_file_sizes_follow_latest_selection() {
    let ctx = egui::Context::default();
    let mut tools = Tools::default();
    tools.set_paths(vec![PathBuf::from("Cargo.lock")], ctx.clone());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    tools.set_paths(vec![path.clone(), path.join("missing")], ctx.clone());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while tools.size_rx.is_some() && std::time::Instant::now() < end {
        tools.poll();
        std::thread::yield_now();
    }
    assert_eq!(
        tools.sizes,
        vec![Some(fs::metadata(path).unwrap().len()), None]
    );
    tools.set_paths(Vec::new(), ctx);
    assert!(tools.sizes.is_empty());
}
