//! Product file contracts and no-replace filesystem primitives. No window dependency.
use std::{
    io,
    path::{Path, PathBuf},
};
/// Shell work is product integration. It does not belong in the UI library.
pub trait FileManager: Send + Sync {
    fn open(&self, path: &Path) -> io::Result<()>;
    fn locate(&self, path: &Path) -> io::Result<()>;
    fn choose_destination(&self) -> Option<PathBuf>;
    fn reveal_dir(&self, path: &Path) -> io::Result<()> {
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        self.open(folder)
    }
}
pub fn is_redirect(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}
// MoveFileW fails if another process creates the target after conflict resolution.
pub fn move_new(src: &Path, dest: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(src: *const u16, dst: *const u16) -> i32;
    }
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let (src, dst) = (wide(src), wide(dest));
    // SAFETY: both terminated UTF-16 buffers live until MoveFileW returns.
    if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[test]
fn move_never_overwrites_a_late_target() {
    use std::fs;
    let root = std::env::temp_dir().join(format!(
        "mio-move-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let source = root.join("源.txt");
    let dest = root.join("已有文件.txt");
    fs::write(&source, "new").unwrap();
    fs::write(&dest, "old").unwrap();
    assert!(move_new(&source, &dest).is_err());
    assert_eq!(fs::read(&dest).unwrap(), b"old");
    assert!(!is_redirect(&fs::metadata(&source).unwrap()));
    let out = root.join("目标文件.txt");
    move_new(&source, &out).unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"new");
    fs::remove_file(out).unwrap();
    fs::remove_file(dest).unwrap();
    fs::remove_dir(root).unwrap();
}
