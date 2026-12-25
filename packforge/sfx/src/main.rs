#![windows_subsystem = "windows"]
use eframe::egui;
use std::{fs, path::PathBuf};
#[path = "../../shared/controls.rs"]
mod controls;
mod fields;
mod job;
mod unpack;
mod view;
use job::Job;
use unpack::{Choice, Package, Work};

struct App {
    logo: egui::TextureHandle,
    caption: String,
    path: PathBuf,
    dest: String,
    pw: String,
    encrypted: bool,
    reveal: bool,
    mode: Option<Choice>,
    job: Job,
}

fn main() -> eframe::Result<()> {
    let path = std::env::current_exe().unwrap();
    #[cfg(feature = "shot")]
    let path = std::env::var_os("MIO_SFX_SAMPLE")
        .map(PathBuf::from)
        .unwrap_or(path);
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
    let height = if pkg.encrypted { 414. } else { 346. };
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
                .with_inner_size([520., height]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;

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
                path,
                dest,
                pw: String::new(),
                encrypted: pkg.encrypted,
                mode: None,
                reveal: false,
                job: Job::default(),
            }))
        }),
    )
}
