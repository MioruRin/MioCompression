#![windows_subsystem = "windows"]
#[cfg(feature = "shot")]
#[path = "../../shared/capture.rs"]
mod capture;
use mioui::design as controls;
#[cfg(feature = "shot")]
use std::path::PathBuf;
mod fields;
use mio_sfx_service::{unpack, workflow};
mod view;
use unpack::{Choice, Package};

struct App {
    logo: mioui::TextureHandle,
    caption: String,
    model: workflow::Workflow,
    reveal: bool,
}

fn main() -> mioui::desktop::Result<()> {
    let path = std::env::current_exe().unwrap();
    #[cfg(feature = "shot")]
    let path = std::env::var_os("MIO_SFX_SAMPLE")
        .map(PathBuf::from)
        .unwrap_or(path);
    let Ok(pkg) = Package::open(&path) else {
        mio_platform::host_files().report("MioCompression", "归档缺失或不完整");
        return Ok(());
    };
    let default = path.with_extension("");
    let desktop = if pkg.desktop {
        mio_platform::host_files().desktop_dir()
    } else {
        None
    };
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
    let extensions = mio_platform::extensions();
    #[cfg(feature = "shot")]
    let extensions = {
        let mut services = extensions;
        if capture::scripted() {
            services
                .install::<dyn mioui::extensions::InputPolicy>(std::rc::Rc::new(capture::Scripted));
        }
        services
    };
    mio_platform::run(
        &title,
        mioui::ViewportBuilder::default()
            .with_icon(mioui::IconData {
                rgba: pkg.icon.clone(),
                width: 64,
                height: 64,
            })
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size([520., height]),
        mioui::render::Options::default(),
        extensions,
        move |cc| {
            let ctx = &cc.context;

            let mut fonts = mioui::FontDefinitions::default();
            cc.extensions.install_fonts(&mut fonts);
            ctx.set_fonts(fonts);
            let logo = ctx.load_texture(
                "task-logo",
                mioui::ColorImage::from_rgba_unmultiplied([64, 64], &pkg.icon),
                Default::default(),
            );
            Ok(Box::new(App {
                logo,
                caption,
                reveal: false,
                model: workflow::Workflow::new(
                    mio_platform::Services::from_host(cc.extensions).files,
                    path,
                    dest,
                    pkg.encrypted,
                ),
            }))
        },
    )
}

impl mioui::desktop::App for App {
    #[cfg(feature = "shot")]
    fn raw_input_hook(&mut self, _: &mioui::Context, input: &mut mioui::RawInput) {
        crate::capture::isolate(input);
    }
    fn update(&mut self, ctx: &mioui::Context, frame: &mut mioui::desktop::Frame) {
        #[cfg(feature = "shot")]
        if crate::capture::capture(ctx) {
            return;
        }
        mio_platform::motion(ctx, frame, true);
        use mioui::ViewportCommand;
        use workflow::{Exit, Intent};
        if self.model.tick() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        let mut screen = view::Screen {
            model: self.model.panel(),
            caption: &self.caption,
            logo: &self.logo,
            reveal: &mut self.reveal,
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            screen.model.submit(Intent::Close);
        }
        screen.draw(ctx);
        if let Some(intent) = screen.model.finish() {
            match self.model.submit(intent) {
                Exit::Wait => ctx.send_viewport_cmd(ViewportCommand::CancelClose),
                Exit::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
                Exit::Stay => ctx.request_repaint(),
            }
        }
    }
}
