#![windows_subsystem = "windows"]
use anyhow::{ensure, Result};
use eframe::egui::{self, Color32, RichText};
mod controls;
mod unpack;
use unpack::Choice;
type Question = (PathBuf, bool, mpsc::Sender<(Choice, bool)>);
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
use unpack::{Package, Work};
fn field(ui: &mut egui::Ui, value: &mut String, password: bool) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, controls::RADIUS, Color32::from_rgb(255, 254, 252));
    let mut right = rect.right() - 8.;
    if !password {
        let br = egui::Rect::from_center_size(
            rect.right_center() - egui::vec2(28., 0.),
            egui::vec2(44., 24.),
        );
        right = br.left() - 8.;
        let hit = ui
            .interact(br, ui.id().with("browse"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let text = ui.painter().text(
            br.center(),
            egui::Align2::CENTER_CENTER,
            "浏览",
            egui::FontId::proportional(11.),
            Color32::DARK_GRAY,
        );
        let h = ui
            .ctx()
            .animate_bool_with_time(hit.id, hit.hovered() || hit.has_focus(), 0.12);
        controls::underline(ui.painter(), text, Color32::DARK_GRAY, h);
        if hit.clicked() {
            if let Some(dir) = rfd::FileDialog::new().set_title("解压到").pick_folder() {
                *value = dir.to_string_lossy().into_owned();
            }
        }
    }
    let response = ui.put(
        controls::field_content(rect, 10., right),
        egui::TextEdit::singleline(value)
            .frame(false)
            .margin(0.)
            .vertical_align(egui::Align::Center)
            .password(password)
            .hint_text(if password {
                "输入解压密码"
            } else {
                "目标位置"
            })
            .desired_width(f32::INFINITY),
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("focus"), response.has_focus(), 0.16);
    controls::baseline(ui, rect, t, Color32::from_gray((185. - 135. * t) as u8));
}
fn conflict_picker(ui: &mut egui::Ui, mode: &mut Option<Choice>) {
    let rows = [
        (None, "询问我"),
        (Some(Choice::Skip), "跳过已有文件"),
        (Some(Choice::Both), "保留两份"),
        (Some(Choice::Overwrite), "覆盖已有文件"),
    ];
    let (rect, response) = ui.allocate_exact_size(egui::vec2(204., 32.), egui::Sense::click());
    let id = response.id.with("popup");
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    let phase = ui
        .ctx()
        .animate_bool_with_time(id.with("arrow"), open, 0.14);
    let current = *mode;
    let label = rows.iter().find(|row| row.0 == current).unwrap().1;
    let card = Color32::from_rgb(255, 254, 252);
    let ink = Color32::from_rgb(40, 43, 34);
    let header = |ui: &egui::Ui| {
        ui.painter().text(
            rect.left_center() + egui::vec2(12., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.),
            ink,
        );
        let c = rect.right_center() - egui::vec2(16., 0.);
        let y = 2. - 4. * phase;
        ui.painter().add(egui::Shape::line(
            vec![
                c + egui::vec2(-4., -y),
                c + egui::vec2(0., y),
                c + egui::vec2(4., -y),
            ],
            egui::Stroke::new(1.4_f32, ink),
        ));
    };
    ui.painter().rect_filled(rect, controls::RADIUS, card);
    controls::baseline(ui, rect, phase, Color32::from_gray(185));
    header(ui);
    controls::Popup {
        phase,
        id,
        height: 120.,
        search: false,
        card,
        border: Color32::from_gray(198),
    }
    .show(ui, &response, header, |ui| {
        for (choice, name) in rows {
            let (row, hit) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.), egui::Sense::click());
            let hot =
                ui.ctx()
                    .animate_bool_with_time(hit.id, hit.hovered() || hit.has_focus(), 0.12);
            if current == choice {
                ui.painter()
                    .rect_filled(row, controls::RADIUS, Color32::from_rgb(229, 229, 220));
                ui.painter().rect_filled(
                    row.shrink2(egui::vec2(0., 6.)).with_max_x(row.left() + 3.),
                    0,
                    ink,
                );
            } else {
                ui.painter().rect_filled(
                    row,
                    controls::RADIUS,
                    Color32::from_black_alpha((14. * hot) as u8),
                );
            }
            ui.painter().text(
                row.left_center() + egui::vec2(11., 0.),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(13.),
                ink,
            );
            if hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *mode = choice;
                ui.memory_mut(|m| m.close_popup());
            }
        }
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}
fn link(ui: &mut egui::Ui, label: &str) -> bool {
    let response = ui
        .add(egui::Label::new(RichText::new(label).size(14.)).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.has_focus(),
        0.12,
    );
    controls::underline(ui.painter(), response.rect, Color32::DARK_GRAY, h);
    response.clicked()
}
struct App {
    logo: egui::TextureHandle,
    caption: String,
    mode: Option<Choice>,
    questions: Option<mpsc::Receiver<Question>>,
    pending: Option<Question>,
    all: bool,
    path: PathBuf,
    dest: String,
    pw: String,
    encrypted: bool,
    status: String,
    stop: Arc<AtomicBool>,
    progress: f32,
    rx: Option<mpsc::Receiver<(String, f32)>>,
    done: bool,
}
impl App {
    fn start(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.progress = 0.;
        self.rx = Some(rx);
        let (ask, questions) = mpsc::channel();
        self.questions = Some(questions);
        self.all = false;

        self.stop = Arc::default();
        self.status = "正在校验归档…".into();
        let stop = self.stop.clone();
        let path = self.path.clone();
        let mode = self.mode;
        let dest = PathBuf::from(self.dest.trim());
        let pw = std::mem::take(&mut self.pw);
        std::thread::spawn(move || {
            let result = (|| -> Result<usize> {
                ensure!(
                    dest.is_absolute() && (!dest.exists() || dest.is_dir()),
                    "请选择有效的目标文件夹"
                );
                let parent = dest
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("请选择有效路径"))?;
                unpack::check_parents(&dest)?;
                fs::create_dir_all(parent)?;
                let tmp = tempfile::tempdir_in(parent)?;
                let work = Work {
                    stop: stop.clone(),
                    tx: tx.clone(),
                    root: tmp.path().to_owned(),
                };
                let mut saved = mode;
                work.unpack(Package::open(&path)?, &pw, &dest, |target, replace| {
                    if let Some(c) = saved {
                        if replace || c != Choice::Overwrite {
                            return c;
                        }
                    }
                    let (tx, rx) = mpsc::channel();
                    if ask.send((target.to_owned(), replace, tx)).is_err() {
                        return Choice::Cancel;
                    }
                    while !stop.load(Ordering::Relaxed) {
                        match rx.recv_timeout(std::time::Duration::from_millis(80)) {
                            Ok((c, all)) => {
                                if all {
                                    saved = Some(c);
                                }
                                return c;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            _ => {}
                        }
                    }
                    Choice::Cancel
                })
            })();
            let progress = if result.is_ok() { 1. } else { 0. };
            let _ = tx.send((
                match result {
                    Ok(0) => "解压完成".into(),
                    Ok(n) => format!("解压完成，跳过 {n} 项"),
                    Err(_) if stop.load(Ordering::Relaxed) => "已取消".into(),
                    Err(e) => format!("解压失败，请检查密码和目标位置。{e}"),
                },
                progress,
            ));
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
            loop {
                match rx.try_recv() {
                    Ok((msg, t)) => {
                        self.status = msg;
                        self.progress = t;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        self.rx = None;
                        self.done = self.status.starts_with("解压完成");
                        self.pending = None;
                        self.questions = None;
                        break;
                    }
                }
            }
            if self.rx.is_some() && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.stop.store(true, Ordering::Relaxed);
            }
        }

        if self.pending.is_none() {
            self.pending = self.questions.as_ref().and_then(|q| q.try_recv().ok());
        }
        let ink = Color32::from_rgb(43, 47, 39);
        let paper = Color32::from_rgb(248, 247, 243);
        let busy = self.rx.is_some();
        let mut answer = None;
        let sub = if self.pending.is_some() {
            "等待确认"
        } else if busy {
            "进行中"
        } else if self.done {
            "已完成"
        } else {
            "等待开始"
        };
        let title = format!("{} · {sub}", self.caption);
        let rule = Color32::from_rgb(221, 220, 213);
        if controls::task_header(
            ctx,
            self.logo.id(),
            &title,
            egui::FontId::proportional(12.5),
            [paper, ink, rule],
            |ui, r| {
                let hit = ui.interact(r, egui::Id::new("close"), egui::Sense::click());
                let h = ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.1);
                ui.painter()
                    .rect_filled(r, 0, Color32::from_rgb(196, 43, 28).gamma_multiply(h));
                for sign in [-1., 1.] {
                    let d = egui::vec2(4., 4. * sign);
                    ui.painter().line_segment(
                        [r.center() - d, r.center() + d],
                        egui::Stroke::new(1.2_f32, if h > 0.5 { Color32::WHITE } else { ink }),
                    );
                }
                hit.clicked()
            },
        ) {
            if busy {
                self.stop.store(true, Ordering::Relaxed);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        controls::task_footer(ctx, controls::FOOTER, true, paper, rule, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 20.;
                let primary = |ui: &mut egui::Ui, label: &str| {
                    ui.add_sized(
                        controls::START,
                        egui::Button::new(
                            RichText::new(label)
                                .size(14.)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(ink)
                        .corner_radius(controls::RADIUS),
                    )
                    .clicked()
                };
                if let Some((_, replace, _)) = &self.pending {
                    if primary(ui, "保留两份") {
                        answer = Some(Choice::Both)
                    }
                    if *replace && link(ui, "覆盖") {
                        answer = Some(Choice::Overwrite)
                    }
                    if link(ui, "跳过") {
                        answer = Some(Choice::Skip)
                    }
                    if link(ui, "取消") {
                        answer = Some(Choice::Cancel)
                    }
                } else if self.done {
                    if primary(ui, "完成") {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                } else if busy {
                    if self.progress < 0.98 && link(ui, "取消解压") {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                } else {
                    if controls::start_button(
                        ui,
                        !self.dest.trim().is_empty(),
                        ink,
                        Color32::WHITE,
                        egui::FontId::proportional(14.),
                    )
                    .clicked()
                    {
                        self.start();
                    }
                    if link(ui, "取消") {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
        });
        if let Some(c) = answer {
            if let Some((_, _, tx)) = self.pending.take() {
                let _ = tx.send((c, self.all));
                self.all = false;
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(paper).inner_margin(egui::Margin {
                left: 22,
                right: 36,
                top: 20,
                bottom: 6,
            }))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(12., 10.);
                let heading = |ui: &mut egui::Ui, title: &str| {
                    ui.add(
                        egui::Label::new(RichText::new(title).size(19.).strong().color(ink))
                            .truncate(),
                    )
                    .on_hover_text(title);
                };
                if let Some((path, replace, _)) = &self.pending {
                    heading(
                        ui,
                        if *replace {
                            "同名文件已存在"
                        } else {
                            "文件和文件夹重名"
                        },
                    );
                    ui.add(egui::Label::new(path.display().to_string()).truncate())
                        .on_hover_text(path.display().to_string());
                    ui.label("保留两份会给新项目自动编号。");
                    ui.checkbox(&mut self.all, "对后续冲突使用相同操作");
                    return;
                }
                heading(
                    ui,
                    &self.path.file_name().unwrap_or_default().to_string_lossy(),
                );
                ui.add_enabled_ui(!busy && !self.done, |ui| {
                    ui.label("保存到");
                    field(ui, &mut self.dest, false);
                    ui.horizontal(|ui| {
                        ui.add_sized([56., 32.], egui::Label::new("同名文件"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(204., 32.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| conflict_picker(ui, &mut self.mode),
                            );
                        });
                    });
                    if self.encrypted {
                        ui.label("解压密码");
                        field(ui, &mut self.pw, true);
                    }
                });
                let hint = if !busy && !self.done && self.status.is_empty() {
                    match self.mode {
                        Some(Choice::Overwrite) => "已有文件夹会合并，同名文件将直接覆盖。",
                        Some(Choice::Skip) => "已有文件夹会合并，同名文件将跳过。",
                        Some(Choice::Both) => "已有文件夹会合并，新文件将自动编号。",
                        _ => "已有文件夹会合并，同名文件将逐项确认。",
                    }
                } else {
                    &self.status
                };
                ui.add(
                    egui::Label::new(RichText::new(hint).size(12.).color(
                        if self.status.starts_with("解压失败")
                            || (!busy && !self.done && self.mode == Some(Choice::Overwrite))
                        {
                            Color32::from_rgb(162, 51, 41)
                        } else {
                            Color32::from_gray(95)
                        },
                    ))
                    .truncate(),
                )
                .on_hover_text(hint);
                if busy || self.done {
                    ui.add(
                        egui::ProgressBar::new(self.progress)
                            .desired_height(4.)
                            .corner_radius(controls::RADIUS)
                            .fill(if self.done {
                                Color32::from_rgb(56, 125, 87)
                            } else {
                                ink
                            }),
                    );
                }
            });
    }
}
fn main() -> eframe::Result<()> {
    let path = std::env::current_exe().unwrap();
    let Ok(pkg) = Package::open(&path) else {
        rfd::MessageDialog::new()
            .set_title("MioCompression")
            .set_description("归档缺失或不完整")
            .show();
        return Ok(());
    };
    let default = path.with_extension("");
    let desktop = std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Desktop"))
        .filter(|p| pkg.desktop && p.is_dir());
    let dest = desktop
        .map(|dir| dir.join(path.file_stem().unwrap()))
        .unwrap_or(default)
        .to_string_lossy()
        .into_owned();
    let caption = if pkg.title.is_empty() {
        "自解压任务".to_owned()
    } else {
        pkg.title.clone()
    };
    let title = caption.clone();
    let height = if pkg.encrypted { 396. } else { 322. };
    eframe::run_native(
        &title,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(egui::IconData {
                    rgba: pkg.icon.clone(),
                    width: 64,
                    height: 64,
                })
                .with_decorations(false)
                .with_resizable(false)
                .with_inner_size([510., height]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(egui::Visuals::light());
            let mut fonts = egui::FontDefinitions::default();
            if let Ok(data) = fs::read(r"C:\Windows\Fonts\msyh.ttc") {
                fonts
                    .font_data
                    .insert("zh".into(), egui::FontData::from_owned(data).into());
                fonts
                    .families
                    .get_mut(&egui::FontFamily::Proportional)
                    .unwrap()
                    .insert(0, "zh".into());
                ctx.set_fonts(fonts);
            }
            let logo = ctx.load_texture(
                "task-logo",
                egui::ColorImage::from_rgba_unmultiplied([64, 64], &pkg.icon),
                Default::default(),
            );
            Ok(Box::new(App {
                logo,
                caption,
                mode: None,
                path,
                dest,
                pw: String::new(),
                encrypted: pkg.encrypted,
                status: String::new(),
                stop: Arc::default(),
                progress: 0.,
                rx: None,
                done: false,
                questions: None,
                pending: None,
                all: false,
            }))
        }),
    )
}
