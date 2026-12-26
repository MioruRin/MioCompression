//! 自解压文件由独立 Windows 解压器、归档和固定长度的校验尾部组成。
use super::{archive, fsutil::TempFile, job::JobOptions, Progress};
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

static STUB: std::sync::OnceLock<&'static [u8]> = std::sync::OnceLock::new();

/// Supply the host's standalone extractor before accepting SFX jobs.
pub fn install(image: &'static [u8]) {
    STUB.get_or_init(|| image);
}

pub fn create(
    opts: &JobOptions,
    pool: &rayon::ThreadPool,
    dst: &Path,
    level: i32,
    prog: &Progress,
) -> Result<u64> {
    let stub = STUB
        .get()
        .ok_or_else(|| anyhow::anyhow!("当前宿主没有提供自解压模块"))?;
    ensure!(opts.volume_mb == 0, "自解压程序不支持分卷");
    ensure!(opts.codec <= 2, "无效的自解压算法");
    let password = opts.password.as_deref().filter(|p| !p.is_empty());
    let seven = opts.codec == 2 && level > 0;
    let icon = super::sfx_icon::load(&opts.sfx_icon)?;
    let archive = TempFile::beside(dst);
    if seven {
        archive::create_7z(
            &opts.inputs,
            archive.path(),
            super::native::SevenZOptions {
                level,
                threads: opts.threads,
                password,
                header_encrypt: opts.head_encrypt,
                solid: opts.solid,
                dict_mb: opts.dict_mb,
            },
            prog,
        )?;
    } else {
        archive::create_zip_method(
            pool,
            &opts.inputs,
            archive.path(),
            level,
            prog,
            password,
            opts.codec.min(1),
        )?;
    }
    let out = TempFile::beside(dst);
    std::fs::write(out.path(), stub)?;
    super::sfx_icon::embed(out.path(), &icon)?;
    let mut file = File::options().append(true).open(out.path())?;
    file.write_all(icon.thumbnail_exact(64, 64).to_rgba8().as_raw())?;
    let mut input = File::open(archive.path())?;
    let len = input.metadata()?.len();
    prog.set_phase("生成自解压程序…");
    prog.add_total(len);
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    let mut written = 0;
    loop {
        super::error::check(prog)?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        prog.add_done(n as u64);
        written += n as u64;
    }
    ensure!(written == len, "归档长度不一致");
    file.write_all(&len.to_le_bytes())?;
    file.write_all(&hash.finalize())?;
    file.write_all(&[seven as u8, password.is_some() as u8])?;
    file.write_all(&[opts.sfx_desktop as u8])?;
    let mut title = [0u8; 240];
    let text = opts.sfx_title.trim().as_bytes();
    ensure!(text.len() <= title.len(), "窗口标题过长");
    title[..text.len()].copy_from_slice(text);
    file.write_all(&title)?;
    file.write_all(b"MIOSFX02")?;
    file.flush()?;
    drop(file);
    super::error::check(prog)?;
    let size = out.commit(dst)?;
    super::sfx_icon::refresh(dst);
    Ok(size)
}
