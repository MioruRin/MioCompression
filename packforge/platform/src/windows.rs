use super::*;
use std::process::Command;
pub(super) struct Explorer;
impl FileManager for Explorer {
    fn open(&self, path: &Path) -> io::Result<()> {
        Command::new("explorer.exe").arg(path).spawn().map(|_| ())
    }
    fn locate(&self, path: &Path) -> io::Result<()> {
        if path.is_dir() {
            return self.open(path);
        }
        let mut selection = std::ffi::OsString::from("/select,");
        selection.push(path);
        Command::new("explorer.exe")
            .arg(selection)
            .spawn()
            .map(|_| ())
    }
    fn choose_destination(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("选择解压位置")
            .pick_folder()
    }
}

impl HostFiles for Explorer {
    fn output_dir(&self) -> PathBuf {
        self.desktop_dir()
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    }
    fn desktop_dir(&self) -> Option<PathBuf> {
        std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Desktop"))
            .filter(|p| p.is_dir())
    }
    fn report(&self, title: &str, description: &str) {
        rfd::MessageDialog::new()
            .set_title(title)
            .set_description(description)
            .show();
    }
}
