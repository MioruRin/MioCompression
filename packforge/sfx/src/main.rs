#![windows_subsystem = "windows"]
use anyhow::{ensure, Result};
use eframe::egui::{self, Color32, RichText};
mod unpack;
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
        .rect_filled(rect, 0, Color32::from_rgb(255, 254, 252));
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
    let stroke = if response.has_focus() {
        (2., Color32::from_rgb(55, 92, 79))
    } else {
        (1., Color32::from_rgb(174, 191, 182))
    };
    ui.painter()
        .line_segment([rect.left_bottom(), rect.right_bottom()], stroke);
}

struct App {
    path: PathBuf,
    dest: String,
    pw: String,
    encrypted: bool,
    status: String,
    stop: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<String>>,
    done: bool,
}
impl App {
    fn start(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        self.status = "正在校验归档…".into();
        let stop = self.stop.clone();
        let path = self.path.clone();
        let dest = PathBuf::from(self.dest.trim());
        let pw = std::mem::take(&mut self.pw);
        std::thread::spawn(move || {
            let result = (|| -> Result<()> {
                ensure!(
                    dest.is_absolute() && !dest.exists(),
                    "请选择尚不存在的目标文件夹"
                );
                let parent = dest
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("请选择有效路径"))?;
                fs::create_dir_all(parent)?;
                let tmp = tempfile::tempdir_in(parent)?;
                let work = Work {
                    stop: stop.clone(),
                    tx: tx.clone(),
                    root: tmp.path().to_owned(),
                };
                work.unpack(Package::open(&path)?, &pw, &dest)
            })();
            let _ = tx.send(match result {
                Ok(()) => "解压完成".into(),
                Err(_) if stop.load(Ordering::Relaxed) => "已取消".into(),
                Err(e) => format!("解压失败，请检查密码和目标位置。{e}"),
            });
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
            loop {
                match rx.try_recv() {
                    Ok(msg) => self.status = msg,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        self.rx = None;
                        self.done = self.status == "解压完成";
                        break;
                    }
                }
            }
            if self.rx.is_some() && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.stop.store(true, Ordering::Relaxed);
            }
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(248, 247, 243))
                    .inner_margin(24),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10., 12.);
                ui.label(RichText::new("MioCompression    /    自解压").size(14.));
                ui.add(
                    egui::Label::new(
                        RichText::new(self.path.file_name().unwrap_or_default().to_string_lossy())
                            .strong()
                            .size(20.),
                    )
                    .truncate(),
                );
                ui.separator();
                ui.add_enabled_ui(self.rx.is_none() && !self.done, |ui| {
                    ui.label("解压到新文件夹");
                    ui.horizontal(|ui| {
                        field(ui, &mut self.dest, false, ui.available_width() - 68.);
                        if ui.button("浏览…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.dest = dir
                                    .join(self.path.file_stem().unwrap())
                                    .to_string_lossy()
                                    .into_owned();
                            }
                        }
                    });
                    if self.encrypted {
                        field(ui, &mut self.pw, true, ui.available_width());
                    }
                });
                ui.add(egui::Label::new(&self.status).truncate())
                    .on_hover_text(&self.status);
                if self.done {
                    if ui.button("完成").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                } else if self.rx.is_some() {
                    if ui.button("取消解压").clicked() {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                } else if ui
                    .add_sized(
                        [ui.available_width(), 38.],
                        egui::Button::new(RichText::new("开始解压").color(Color32::WHITE))
                            .fill(Color32::from_rgb(43, 47, 39))
                            .corner_radius(0),
                    )
                    .clicked()
                {
                    self.start();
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
                .with_inner_size([510., 380.])
                .with_min_inner_size([460., 370.]),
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
                status: "已存在的文件夹不会被覆盖".into(),
                stop: Arc::default(),
                rx: None,
                done: false,
            }))
        }),
    )
}
