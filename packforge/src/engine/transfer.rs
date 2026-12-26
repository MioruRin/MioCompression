//! Prepare real files for a shell handoff. The owner controls their lifetime.
use super::{archive, fsutil, rewrite, ConflictAct, Conflicts, Progress};
use std::path::{Path, PathBuf};

pub struct Transfer {
    pub directory: tempfile::TempDir,
    pub files: Vec<PathBuf>,
}
pub fn prepare(
    path: &Path,
    names: &[String],
    pw: Option<&str>,
    progress: &Progress,
) -> anyhow::Result<Transfer> {
    anyhow::ensure!(!progress.cancelled(), "已取消");
    let directory = tempfile::Builder::new()
        .prefix("miocompression-drag-")
        .tempdir()?;
    let root = directory.path().canonicalize()?;
    let wanted: Vec<_> = names
        .iter()
        .map(|n| {
            fsutil::safe_rel(Path::new(&rewrite::norm(n)))
                .ok_or_else(|| anyhow::anyhow!("无效的归档路径"))
        })
        .collect::<anyhow::Result<_>>()?;
    archive::extract_entries(
        path,
        directory.path(),
        names,
        pw,
        progress,
        &Conflicts::with_policy(ConflictAct::Overwrite),
    )?;
    let mut files = Vec::new();
    for relative in wanted {
        let file = directory.path().join(relative);
        anyhow::ensure!(!progress.cancelled(), "已取消");
        anyhow::ensure!(
            file.is_file() && file.canonicalize()?.starts_with(&root),
            "无法定位解出的文件"
        );
        files.push(file);
    }
    anyhow::ensure!(!files.is_empty(), "没有解出任何文件");
    Ok(Transfer { directory, files })
}
#[test]
fn drag_payload_is_scoped_and_handles_aborted_requests() -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("test.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&file)?);
    zip.start_file("notes/data.txt", zip::write::SimpleFileOptions::default())?;
    zip.write_all(b"data")?;
    zip.finish()?;
    let entries = ["notes/data.txt".to_string()];
    let p = Progress::new();
    let result = prepare(&file, &entries, None, &p)?;
    let extracted = result.files[0].clone();
    assert_eq!(std::fs::read(&extracted)?, b"data");
    drop(result);
    assert!(!extracted.exists());
    assert!(prepare(&file, &["../escape".into()], None, &p).is_err());
    p.cancel();
    assert!(prepare(&file, &entries, None, &p).is_err());
    Ok(())
}
