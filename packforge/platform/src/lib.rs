//! Product composition root shared by the desktop app and standalone extractor.
//! Only this package selects the native UI backend and installs desktop providers.
use mioui::{desktop, extensions::Extensions, render::Options, ViewportBuilder};
use std::{
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, OnceLock},
};
mod windows;

pub use mio_file_ports::FileManager;
#[derive(Clone)]
pub struct Services {
    pub files: Arc<dyn FileManager>,
}
impl Services {
    pub fn from_host(host: &Extensions) -> Self {
        host.get::<Self>().cloned().unwrap_or_else(|| Self {
            files: Arc::new(Unavailable),
        })
    }
}
struct Unavailable;
impl FileManager for Unavailable {
    fn open(&self, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn locate(&self, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn choose_destination(&self) -> Option<PathBuf> {
        None
    }
}
pub fn extensions() -> Extensions {
    let mut set = mioui_windows::extensions();
    set.install(Rc::new(Services {
        files: Arc::new(windows::Explorer),
    }));
    set
}
pub fn run(
    title: &str,
    viewport: ViewportBuilder,
    options: Options,
    extensions: Extensions,
    create: impl FnOnce(&desktop::CreationContext<'_>) -> desktop::Result<Box<dyn desktop::App>>
        + 'static,
) -> desktop::Result<()> {
    desktop::run_native(
        title,
        desktop::NativeOptions {
            viewport,
            extensions,
            ..Default::default()
        },
        mioui::raster::direct2d(options),
        Box::new(create),
    )
}
pub fn motion(ctx: &mioui::Context, frame: &desktop::Frame, enabled: bool) {
    static FORCED: OnceLock<bool> = OnceLock::new();
    let disabled = *FORCED.get_or_init(|| std::env::var_os("MIO_NOANIM").is_some());
    mioui::motion::configure(ctx, enabled && !frame.appearance.reduce_motion && !disabled);
}
#[test]
fn missing_shell_never_launches_a_process() {
    let services = Services::from_host(&Extensions::default());
    assert_eq!(
        services
            .files
            .locate(Path::new("missing"))
            .unwrap_err()
            .kind(),
        io::ErrorKind::Unsupported
    );
    assert!(services.files.choose_destination().is_none());
}

pub trait HostFiles: Sync {
    fn desktop_dir(&self) -> Option<PathBuf>;
    fn output_dir(&self) -> PathBuf;
    fn report(&self, title: &str, description: &str);
}
pub fn host_files() -> &'static dyn HostFiles {
    &windows::Explorer
}

#[test]
fn no_replace_keeps_both_files_when_a_target_appears() -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "mio-platform-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir)?;
    let src = dir.join("input");
    let dst = dir.join("target");
    std::fs::write(&src, b"new")?;
    std::fs::write(&dst, b"old")?;
    assert!(mio_file_ports::move_new(&src, &dst).is_err());
    assert_eq!(std::fs::read(&src)?, b"new");
    assert_eq!(std::fs::read(&dst)?, b"old");
    std::fs::remove_file(&dst)?;
    mio_file_ports::move_new(&src, &dst)?;
    assert_eq!(std::fs::read(&dst)?, b"new");
    std::fs::remove_file(dst)?;
    std::fs::remove_dir(dir)
}
