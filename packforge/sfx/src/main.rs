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
fn field(ui: &mut egui::Ui, value: &mut String, password: bool, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, controls::RADIUS, Color32::from_rgb(255, 254, 252));
    let response = ui.put(
        rect.shrink2(egui::vec2(9., 4.)),
        egui::TextEdit::singleline(value)
            .frame(false)
            .margin(0.)
            .password(password)
            .hint_text(if password {
                "归档密码"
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
                let mut saved = None;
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
        egui::TopBottomPanel::bottom("actions")
            .exact_height(controls::FOOTER)
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(240, 239, 234)))
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(20.);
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
                        if primary(ui, "开始解压") {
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
            .frame(egui::Frame::NONE.fill(paper).inner_margin(22))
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
                    ui.label("解压到");
                    ui.horizontal(|ui| {
                        field(ui, &mut self.dest, false, ui.available_width() - 54.);
                        if link(ui, "浏览") {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.dest = dir.to_string_lossy().into_owned();
                            }
                        }
                    });
                    if self.encrypted {
                        field(ui, &mut self.pw, true, ui.available_width());
                    }
                });
                ui.add(
                    egui::Label::new(RichText::new(&self.status).size(12.).color(
                        if self.status.starts_with("解压失败") {
                            Color32::from_rgb(162, 51, 41)
                        } else {
                            Color32::from_gray(95)
                        },
                    ))
                    .truncate(),
                )
                .on_hover_text(&self.status);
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
    let title = format!(
        "自解压 · {}",
        if pkg.title.is_empty() {
            path.file_stem().unwrap().to_string_lossy().into_owned()
        } else {
            pkg.title.clone()
        }
    );
    eframe::run_native(
        &title,
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(egui::IconData {
                    rgba: pkg.icon.clone(),
                    width: 64,
                    height: 64,
                })
                .with_inner_size([510., if pkg.encrypted { 312. } else { 270. }])
                .with_min_inner_size([425., if pkg.encrypted { 312. } else { 270. }]),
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
            Ok(Box::new(App {
                path,
                dest,
                pw: String::new(),
                encrypted: pkg.encrypted,
                status: "已有文件夹会合并，同名文件将逐项确认。".into(),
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
