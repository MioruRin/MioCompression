//! 自解压文件由独立 Windows 解压器、归档和固定长度的校验尾部组成。
use super::{archive, fsutil::TempFile, job::JobOptions, Progress};
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

pub(super) fn create(
    opts: &JobOptions,
    pool: &rayon::ThreadPool,
    dst: &Path,
    level: i32,
    prog: &Progress,
) -> Result<u64> {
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
    std::fs::write(
        out.path(),
        include_bytes!("../../sfx/target/release/mio-sfx.exe"),
    )?;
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

#[cfg(test)]
// 引擎回环测试只使用独立解压核心，不接收窗口的状态消息。
#[allow(dead_code)]
#[path = "../../sfx/src/unpack.rs"]
mod unpack;
#[test]
fn standalone_roundtrip() -> Result<()> {
    use super::{algo::Algo, Format, Mode};
    use std::fs;
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let custom = root.join("蓝色测试图标.png");
    image::RgbaImage::from_pixel(256, 256, image::Rgba([12, 88, 225, 255])).save(&custom)?;
    let src = root.join("样本.txt");
    let data = "中文 data".repeat(2500);
    fs::write(&src, &data)?;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build()?;
    for (codec, level) in [(0, 0), (0, 5), (1, 5), (2, 5)] {
        for encrypted in [false, true] {
            let dst = root.join(format!("sample-{codec}-{level}.exe"));
            let opts = JobOptions {
                mode: Mode::Compress,
                format: Format::Sfx,
                algo: Algo::Deflate,
                level,
                codec,
                block_mb: 4,
                sfx_icon: if encrypted {
                    custom.to_string_lossy().into_owned()
                } else {
                    String::new()
                },
                sfx_title: "测试".into(),
                sfx_desktop: true,
                volume_mb: 0,
                head_encrypt: encrypted,
                solid: true,
                dict_mb: 16,
                threads: 2,
                verify: false,
                inputs: vec![src.clone()],
                out_dir: root.into(),
                out_name: None,
                password: encrypted.then(|| "hello".into()),
                entries: None,
            };
            create(&opts, &pool, &dst, level, &Progress::new())?;
            if codec == 2 && level > 0 {
                if let Some(dir) = std::env::var_os("MIO_SFX_TEST_OUT") {
                    std::fs::copy(
                        &dst,
                        std::path::PathBuf::from(dir).join(format!("example-{encrypted}.exe")),
                    )?;
                }
            }
            let pkg = unpack::Package::open(&dst)?;
            assert_eq!(pkg.icon.len(), 16384);
            if encrypted {
                assert!(pkg
                    .icon
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|px| *px == [12, 88, 225, 255]));
            }
            assert_eq!(pkg.title, "测试");
            assert!(pkg.desktop);
            assert_eq!(pkg.encrypted, encrypted);
            let work = || -> Result<_> {
                let tmp = tempfile::tempdir_in(root)?;
                let w = unpack::Work {
                    root: tmp.path().into(),
                    stop: Default::default(),
                    tx: std::sync::mpsc::channel().0,
                };
                Ok((tmp, w))
            };
            let dest = dst.with_extension(if encrypted { "protected" } else { "plain" });
            if encrypted {
                let (_tmp, w) = work()?;
                assert!(w
                    .unpack(unpack::Package::open(&dst)?, "bad", &dest, |_, _| {
                        unpack::Choice::Cancel
                    })
                    .is_err());
                assert!(!dest.exists());
            }
            let (_tmp, w) = work()?;
            w.unpack(
                pkg,
                opts.password.as_deref().unwrap_or(""),
                &dest,
                |_, _| unpack::Choice::Cancel,
            )?;
            assert_eq!(fs::read_to_string(dest.join("样本.txt"))?, data);
            let mut bytes = fs::read(&dst)?;
            if encrypted {
                // Verify a real PNG resource in the PE, independently of the window data.
                let mut encoded = std::io::Cursor::new(Vec::new());
                crate::engine::sfx_icon::load(&opts.sfx_icon)?
                    .thumbnail_exact(32, 32)
                    .write_to(&mut encoded, image::ImageFormat::Png)?;
                let png = encoded.into_inner();
                assert!(bytes.windows(png.len()).any(|window| window == png));
            }
            assert_eq!(&bytes[..2], b"MZ");
            let i = bytes.len() - 292;
            bytes[i] ^= 1;
            fs::write(&dst, bytes)?;
            let (_tmp, w) = work()?;
            assert!(w
                .unpack(
                    unpack::Package::open(&dst)?,
                    "",
                    &root.join("broken"),
                    |_, _| unpack::Choice::Cancel
                )
                .is_err());
        }
    }
    Ok(())
}
