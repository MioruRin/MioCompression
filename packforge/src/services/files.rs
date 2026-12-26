//! File and link intents. Paths are resolved by the client, execution uses injected ports.
use mio_file_ports::FileManager;
use std::path::PathBuf;
pub enum FileIntent {
    Project,
    Release,
    Locate(PathBuf),
    Output,
    TaskFolder,
    Report(PathBuf),
}

pub fn perform(
    intent: FileIntent,
    files: &dyn FileManager,
    update: &crate::update::State,
    output: impl FnOnce() -> PathBuf,
    task: impl FnOnce() -> Option<PathBuf>,
) -> Result<(), &'static str> {
    match intent {
        FileIntent::Project => {
            crate::web_client().open_url(crate::update::REPO_URL);
            return Ok(());
        }
        FileIntent::Release => {
            if let crate::update::State::Newer { url, .. } = update {
                crate::web_client().open_url(url)
            }
            return Ok(());
        }
        FileIntent::Locate(p) => files.locate(&p),
        FileIntent::Report(p) => files.reveal_dir(&p),
        FileIntent::TaskFolder => {
            if let Some(path) = task() {
                files.reveal_dir(&path)
            } else {
                return Ok(());
            }
        }
        FileIntent::Output => {
            let folder = output();
            if !folder.is_dir() {
                return Err("输出目录尚不存在或无法访问");
            }
            files.open(&folder)
        }
    }
    .map_err(|_| "无法打开文件夹")
}
