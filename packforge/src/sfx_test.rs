use crate::engine::{job::JobOptions, sfx::create, Progress};
use anyhow::Result;
use mio_sfx_service::unpack;
#[test]
fn standalone_roundtrip() -> Result<()> {
    use crate::engine::{algo::Algo, Format, Mode};
    crate::install_extractor();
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
            if codec == 2 && encrypted {
                exercise_workflow(&dst, &dest, &data)?;
            }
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

fn exercise_workflow(path: &std::path::Path, dest: &std::path::Path, data: &str) -> Result<()> {
    use mio_sfx_service::{
        unpack::{Choice, Outcome},
        workflow::{Exit, Intent, Workflow},
    };
    use std::{
        io,
        path::{Path, PathBuf},
        sync::Arc,
        time::{Duration, Instant},
    };
    struct NoShell;
    impl mio_platform::FileManager for NoShell {
        fn open(&self, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn locate(&self, _: &Path) -> io::Result<()> {
            unreachable!()
        }
        fn choose_destination(&self) -> Option<PathBuf> {
            unreachable!()
        }
    }
    let output = dest.join("样本.txt");
    std::fs::write(&output, "unchanged")?;
    let mut w = Workflow::new(
        Arc::new(NoShell),
        path.into(),
        dest.display().to_string(),
        true,
    );
    for (pw, decision) in [
        ("wrong", None),
        ("hello", Some(Choice::Cancel)),
        ("hello", Some(Choice::Overwrite)),
    ] {
        *w.panel().pw = pw.to_owned();
        assert_eq!(w.submit(Intent::Start), Exit::Stay);
        assert!(w.panel().pw.is_empty());
        let start = Instant::now();
        let mut answered = false;
        while w.tick() {
            assert!(start.elapsed() < Duration::from_secs(10));
            if w.panel().state.prompt.is_some() {
                assert!(!answered);
                w.submit(Intent::Answer(decision.unwrap()));
                answered = true;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        assert_eq!(answered, decision.is_some());
        let state = w.panel().state;
        let expected = match decision {
            None => {
                assert!(matches!(state.outcome, Outcome::Failed(_)));
                "unchanged"
            }
            Some(Choice::Cancel) => {
                assert_eq!(state.outcome, &Outcome::Cancelled);
                "unchanged"
            }
            _ => {
                assert!(matches!(state.outcome, Outcome::Completed(_)));
                data
            }
        };
        assert_eq!(std::fs::read_to_string(&output)?, expected);
    }
    Ok(())
}
