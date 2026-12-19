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
        ensure!(&footer[283..] == b"MIOSFX01", "归档标记无效");
        let len = u64::from_le_bytes(footer[..8].try_into()?);
        ensure!(len <= end, "归档不完整");
        let start = end - len;
        file.seek(SeekFrom::Start(start))?;
        Ok(Self {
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
pub struct Work {
    pub stop: Arc<AtomicBool>,
    pub tx: mpsc::Sender<String>,
    pub root: PathBuf,
}
impl Work {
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
    pub fn unpack(&self, mut pkg: Package, pw: &str, dest: &Path) -> Result<()> {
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
                let _ = self.tx.send(format!("正在解压  {i} / {total}"));
                self.entry(&e.name, e.is_directory(), r)?;
                Ok(sevenz_rust2::EntryDecision::Continue)
            })?;
        } else {
            let mut ar = zip::ZipArchive::new(pkg.payload)?;
            for i in 0..ar.len() {
                let _ = self.tx.send(format!("正在解压  {} / {}", i + 1, ar.len()));
                let mut e = ar.by_index_decrypt(i, pw.as_bytes())?;
                let name = e.name().to_owned();
                self.entry(&name, e.is_dir(), &mut e)?;
            }
        }
        self.check()?;
        ensure!(!dest.exists(), "目标文件夹已存在，请更换位置");
        fs::rename(&self.root, dest)?;
        Ok(())
    }
}
