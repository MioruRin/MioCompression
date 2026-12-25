use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};

struct Payload {
    file: File,
    start: u64,
    len: u64,
    pos: u64,
}
impl Read for Payload {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.len.saturating_sub(self.pos).min(b.len() as u64) as usize;
        let got = self.file.read(&mut b[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}
impl Seek for Payload {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        self.file.seek(SeekFrom::Start(
            self.start
                .checked_add(pos)
                .ok_or(io::ErrorKind::InvalidInput)?,
        ))?;
        self.pos = pos;
        Ok(pos)
    }
}
pub struct Package {
    payload: Payload,
    hash: [u8; 32],
    seven: bool,
    pub icon: Vec<u8>,
    pub title: String,
    pub desktop: bool,
    pub encrypted: bool,
}
impl Package {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let end = file.seek(SeekFrom::End(-291))?;
        let mut footer = [0; 291];
        file.read_exact(&mut footer)?;
        ensure!(&footer[283..] == b"MIOSFX02", "归档标记无效");
        let len = u64::from_le_bytes(footer[..8].try_into()?);
        ensure!(len <= end, "归档不完整");
        let start = end - len;
        ensure!(start >= 16384, "缺少图标");
        file.seek(SeekFrom::Start(start - 16384))?;
        let mut icon = vec![0; 16384];
        file.read_exact(&mut icon)?;
        Ok(Self {
            icon,
            payload: Payload {
                file,
                start,
                len,
                pos: 0,
            },
            hash: footer[8..40].try_into()?,
            seven: footer[40] != 0,
            title: std::str::from_utf8(&footer[43..283])?
                .trim_end_matches(char::from(0))
                .to_owned(),
            desktop: footer[42] != 0,
            encrypted: footer[41] != 0,
        })
    }
}
pub enum Report {
    Progress(String, f32),
    Finished(Outcome),
}
#[derive(Default, Debug, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Ready,
    Completed(usize),
    Cancelled,
    Failed(String),
}
pub struct Work {
    pub stop: Arc<AtomicBool>,
    pub tx: mpsc::Sender<Report>,
    pub root: PathBuf,
}
impl Work {
    fn progress(&self, i: usize, total: usize) {
        if i == 1 || i == total || i.is_multiple_of((total / 500).max(1)) {
            let _ = self.tx.send(Report::Progress(
                format!("正在解压  {i} / {total}"),
                (i - 1) as f32 / total as f32 * 0.96,
            ));
        }
    }
    fn check(&self) -> io::Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("已取消"));
        }
        Ok(())
    }
    fn entry(&self, name: &str, dir: bool, r: &mut dyn Read) -> io::Result<()> {
        self.check()?;
        let mut p = self.root.clone();
        for part in name.replace('\\', "/").trim_end_matches('/').split('/') {
            if part.is_empty()
                || part == "."
                || part == ".."
                || part.contains(':')
                || part.ends_with([' ', '.'])
            {
                return Err(io::Error::other("无效的文件路径"));
            }
            p.push(part);
        }
        if dir {
            return fs::create_dir_all(p);
        }
        fs::create_dir_all(p.parent().unwrap())?;
        let mut file = File::create_new(&p)?;
        let mut buf = vec![0; 256 * 1024];
        loop {
            self.check()?;
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
        }
        file.flush()
    }
    pub fn unpack(
        &self,
        mut pkg: Package,
        pw: &str,
        dest: &Path,
        resolve: impl FnMut(&Path, bool) -> Choice,
    ) -> Result<usize> {
        let mut sha = Sha256::new();
        let mut buf = vec![0; 1 << 20];
        loop {
            self.check()?;
            let n = pkg.payload.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
        }
        ensure!(
            sha.finalize()[..] == pkg.hash,
            "归档校验失败，请重新获取文件"
        );
        pkg.payload.rewind()?;
        if pkg.seven {
            let mut ar =
                sevenz_rust2::ArchiveReader::new(pkg.payload, sevenz_rust2::Password::from(pw))?;
            let total = ar.archive().files.len();
            let mut i = 0;
            ar.for_each_entries_with_decision(|e, r| {
                i += 1;
                self.progress(i, total);
                self.entry(&e.name, e.is_directory(), r)?;
                Ok(sevenz_rust2::EntryDecision::Continue)
            })?;
        } else {
            let mut ar = zip::ZipArchive::new(pkg.payload)?;
            for i in 0..ar.len() {
                self.progress(i + 1, ar.len());
                let mut e = ar.by_index_decrypt(i, pw.as_bytes())?;
                let name = e.name().to_owned();
                self.entry(&name, e.is_dir(), &mut e)?;
            }
        }
        self.check()?;

        self.merge(dest, resolve)
    }

    fn merge(&self, dest: &Path, mut resolve: impl FnMut(&Path, bool) -> Choice) -> Result<usize> {
        let mut pending = vec![(self.root.clone(), dest.to_owned())];
        let mut moves = Vec::new();
        let mut skipped = 0;
        let mut reserved = std::collections::HashSet::new();
        while let Some((src, mut dst)) = pending.pop() {
            self.check()?;
            let mut replace = false;
            if let Some(meta) = existing(&dst)? {
                if src.is_dir() && meta.is_dir() {
                    for entry in fs::read_dir(src)? {
                        let entry = entry?;
                        pending.push((entry.path(), dst.join(entry.file_name())));
                    }
                    continue;
                }
                ensure!(src != self.root, "目标位置不是文件夹");
                let can_replace = src.is_file() && meta.is_file();
                match resolve(&dst, can_replace) {
                    Choice::Skip => {
                        skipped += 1;
                        continue;
                    }
                    Choice::Cancel => {
                        self.stop.store(true, Ordering::Relaxed);
                        anyhow::bail!("已取消")
                    }
                    Choice::Overwrite => {
                        ensure!(can_replace, "无法用文件覆盖目录");
                        replace = true
                    }
                    Choice::Both => {
                        let mut i = 2u64;
                        loop {
                            self.check()?;
                            let mut name = if src.is_dir() {
                                src.file_name()
                            } else {
                                src.file_stem()
                            }
                            .unwrap()
                            .to_owned();
                            name.push(format!(" ({i})"));
                            if src.is_file() {
                                if let Some(ext) = src.extension() {
                                    name.push(".");
                                    name.push(ext);
                                }
                            }
                            let candidate = dst.with_file_name(&name);
                            if !candidate.try_exists()?
                                && !src.with_file_name(name).try_exists()?
                                && reserved.insert(candidate.to_string_lossy().to_lowercase())
                            {
                                dst = candidate;
                                break;
                            }
                            i += 1;
                        }
                    }
                }
            }
            moves.push((src, dst, replace));
        }
        self.check()?;
        let _ = self.tx.send(Report::Progress("正在保存文件…".into(), 0.98));
        for (src, dst, replace) in moves {
            check_parents(&dst)?;
            if replace {
                ensure!(
                    existing(&dst)?.is_some_and(|m| m.is_file()),
                    "目标文件已更改"
                );
                fs::rename(src, dst)?;
            } else {
                move_new(&src, &dst)?;
            }
        }
        Ok(skipped)
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Choice {
    Overwrite,
    Skip,
    Both,
    Cancel,
}
fn existing(path: &Path) -> Result<Option<fs::Metadata>> {
    use std::os::windows::fs::MetadataExt;
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(
                m.file_attributes() & 0x400 == 0,
                "不支持链接或重解析点：{}",
                path.display()
            );
            Ok(Some(m))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub fn check_parents(path: &Path) -> Result<()> {
    for p in path.ancestors().skip(1) {
        existing(p)?;
    }
    Ok(())
}
// MoveFileW fails if another process creates the target after conflict resolution.
fn move_new(src: &Path, dest: &Path) -> io::Result<()> {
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
#[cfg(test)]
#[test]
fn merge_conflicts() -> Result<()> {
    for choice in [
        Choice::Overwrite,
        Choice::Skip,
        Choice::Both,
        Choice::Cancel,
    ] {
        let temp = tempfile::tempdir()?;
        let dest = temp.path().join("out");
        let root = temp.path().join("stage");
        for d in [&root, &dest] {
            fs::create_dir_all(d.join("sub"))?;
        }
        fs::write(root.join("sub/a.txt"), "new")?;
        fs::write(root.join("other"), "ok")?;
        fs::write(dest.join("sub/a.txt"), "old")?;
        let work = Work {
            root,
            stop: Arc::default(),
            tx: mpsc::channel().0,
        };
        let result = work.merge(&dest, |_, can| {
            assert!(can);
            choice
        });
        assert_eq!(dest.join("other").exists(), choice != Choice::Cancel);
        if choice == Choice::Cancel {
            assert!(result.is_err())
        } else {
            assert_eq!(result?, usize::from(choice == Choice::Skip))
        }
        assert_eq!(
            fs::read_to_string(dest.join("sub/a.txt"))?,
            if choice == Choice::Overwrite {
                "new"
            } else {
                "old"
            }
        );
        if choice == Choice::Both {
            assert_eq!(fs::read_to_string(dest.join("sub/a (2).txt"))?, "new");
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn merge_type_collision_and_failed_replace() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dest = temp.path().join("out");
    let root = temp.path().join("stage");
    fs::create_dir_all(dest.join("item"))?;
    fs::create_dir_all(&root)?;
    fs::write(dest.join("item/old"), "safe")?;
    fs::write(root.join("item"), "new")?;
    let work = Work {
        root,
        stop: Arc::default(),
        tx: mpsc::channel().0,
    };
    assert!(work
        .merge(&dest, |_, can| {
            assert!(!can);
            Choice::Overwrite
        })
        .is_err());
    work.merge(&dest, |_, _| Choice::Both)?;
    assert_eq!(fs::read_to_string(dest.join("item/old"))?, "safe");
    assert_eq!(fs::read_to_string(dest.join("item (2)"))?, "new");
    use std::os::windows::fs::OpenOptionsExt;
    let path = dest.join("item (2)");
    let lock = File::options().read(true).share_mode(1).open(&path)?;
    fs::write(work.root.join("item (2)"), "changed")?;
    assert!(work.merge(&dest, |_, _| Choice::Overwrite).is_err());
    drop(lock);
    assert_eq!(fs::read_to_string(path)?, "new");
    Ok(())
}
