#![windows_subsystem = "windows"]
#[cfg(feature = "shot")]
#[path = "../../shared/capture.rs"]
mod capture;
use mioui::design as controls;
use std::path::PathBuf;
mod fields;
mod job;
mod unpack;
mod view;
use job::Job;
use unpack::{Choice, Package, Work};

struct App {
    logo: mioui::TextureHandle,
    caption: String,
    path: PathBuf,
    dest: String,
    pw: String,
    encrypted: bool,
    reveal: bool,
    mode: Option<Choice>,
    job: Job,
}

fn main() -> mioui::desktop::Result<()> {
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
    let height = if pkg.encrypted { 430. } else { 366. };
    mioui::desktop::run_native(
        &title,
        mioui::desktop::NativeOptions {
            viewport: mioui::ViewportBuilder::default()
                .with_icon(mioui::IconData {
                    rgba: pkg.icon.clone(),
                    width: 64,
                    height: 64,
                })
                .with_decorations(false)
                .with_resizable(false)
                .with_inner_size([520., height]),
            ..Default::default()
        },
        mioui::raster::direct2d(mioui::render::Options::default()),
        Box::new(move |cc| {
            let ctx = &cc.context;

            let mut fonts = mioui::FontDefinitions::default();
            controls::system_body(&mut fonts);
            ctx.set_fonts(fonts);
            let logo = ctx.load_texture(
                "task-logo",
                mioui::ColorImage::from_rgba_unmultiplied([64, 64], &pkg.icon),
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
