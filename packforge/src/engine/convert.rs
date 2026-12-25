use super::{
    algo::Algo, archive, error::check, job, space, ConflictAct, Conflicts, Format, JobOptions,
    Mode, Progress,
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

fn conversion_spec(path: &Path, format: Format) -> (Algo, String) {
    let algo = match format {
        Format::Zip => Algo::Deflate,
        Format::SevenZ => Algo::Xz,
        _ => Algo::Zstd,
    };
    let name = format!(
        "{}.converted.{}",
        archive::base_stem(path),
        format.ext(algo)
    );
    (algo, name)
}

pub(crate) fn conversion_target(path: &Path, format: Format) -> PathBuf {
    path.with_file_name(conversion_spec(path, format).1)
}

pub(crate) fn merge_target(path: &Path) -> Option<PathBuf> {
    match volume_kind(path)? {
        VolumeKind::WinZip => Some(conversion_target(&path.with_extension("zip"), Format::Zip)),
        VolumeKind::Numbered => Some(path.with_extension("")),
    }
}

pub fn convert(path: &Path, format: Format, password: &str, p: &Arc<Progress>) -> Result<PathBuf> {
    let base = path.parent().context("无输出目录")?;
    let (algo, name) = conversion_spec(path, format);
    let dst = base.join(&name);
    ensure!(!dst.exists(), "目标已存在 {}", dst.display());
    let work = tempfile::tempdir_in(base)?;
    let data = work.path().join("data");
    let gate = Conflicts::with_policy(ConflictAct::Cancel);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    archive::extract(
        &pool,
        path,
        &data,
        p,
        (!password.is_empty()).then_some(password),
        &gate,
        &mut PathBuf::new(),
    )?;
    check(p)?;
    let inputs = fs::read_dir(&data)?
        .map(|e| e.map(|v| v.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    ensure!(!inputs.is_empty(), "没有可转换的内容");
    let opts = JobOptions {
        mode: Mode::Compress,
        format,
        algo,
        level: 3,
        threads: 4,
        block_mb: 4,
        sfx_icon: String::new(),
        sfx_title: String::new(),
        sfx_desktop: false,
        codec: 0,
        volume_mb: 0,
        solid: true,
        head_encrypt: false,
        dict_mb: 16,
        verify: true,
        inputs,
        out_dir: work.path().to_path_buf(),
        out_name: Some(name.clone()),
        password: None,
        entries: None,
    };
    let (tx, _rx) = std::sync::mpsc::channel();
    job::run_job(&opts, p, &tx, &gate, true)?;
    check(p)?;
    tempfile::TempPath::try_from_path(work.path().join(name))?.persist_noclobber(&dst)?;
    Ok(dst)
}

fn parts(path: &Path, prefix: &str, width: usize) -> Result<Vec<PathBuf>> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .context("无效的分卷名称")?;
    let mut found = std::collections::BTreeMap::new();
    for entry in fs::read_dir(path.parent().context("找不到分卷目录")?)? {
        let file = entry?.path();
        if !file
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(stem))
        {
            continue;
        }
        let ext = file
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let Some(s) = ext.strip_prefix(prefix) else {
            continue;
        };
        if s.len() < width || !s.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let n = s.parse::<usize>()?;
        if n == 0 || s != format!("{n:0width$}") {
            continue;
        }
        ensure!(file.is_file(), "不是文件 {}", file.display());
        found.insert(n, file);
    }
    let mut out = Vec::new();
    for (i, (n, file)) in found.into_iter().enumerate() {
        let want = i + 1;
        ensure!(want == n, "缺少分卷 {stem}.{prefix}{want:0width$}");
        out.push(file);
    }
    ensure!(!out.is_empty(), "找不到首卷 {stem}.{prefix}{:0width$}", 1);
    Ok(out)
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub(crate) enum VolumeKind {
    WinZip,
    Numbered,
}

pub(crate) fn volume_kind(path: &Path) -> Option<VolumeKind> {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if ext == "zip"
        || ext
            .strip_prefix('z')
            .is_some_and(|x| x.len() >= 2 && x.bytes().all(|v| v.is_ascii_digit()))
    {
        Some(VolumeKind::WinZip)
    } else if ext.len() >= 3 && ext.bytes().all(|v| v.is_ascii_digit()) {
        Some(VolumeKind::Numbered)
    } else {
        None
    }
}

pub fn merge(path: &Path, password: &str, p: &Arc<Progress>) -> Result<PathBuf> {
    let kind = volume_kind(path);
    if kind == Some(VolumeKind::WinZip) {
        let last = path.with_extension("zip");
        ensure!(last.is_file(), "缺少末卷 {}", last.display());
        parts(path, "z", 2)?;
        return convert(&last, Format::Zip, password, p);
    }
    ensure!(
        kind == Some(VolumeKind::Numbered),
        "请选择 .001 数字分卷或 .z01 分卷，RAR 请使用解压或转换"
    );
    let list = parts(path, "", 3)?;
    let dst = merge_target(path).context("无效分卷名")?;
    ensure!(!dst.exists(), "目标已存在 {}", dst.display());
    let dir = path.parent().context("缺少输出目录")?;
    let total = list
        .iter()
        .try_fold(0u64, |n, v| v.metadata().map(|m| n + m.len()))?;
    space::ensure(dir, total, "分卷合并")?;
    p.set_total(total);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut buf = vec![0u8; 1 << 20];
    for file in &list {
        p.set_phase(&format!("合并 {}", file.display()));
        let mut f = fs::File::open(file)?;
        loop {
            check(p)?;
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            tmp.write_all(&buf[..n])?;
            p.add_done(n as u64);
        }
    }
    tmp.flush()?;
    ensure!(
        tmp.as_file().metadata()?.len() == total,
        "合并期间分卷发生变化"
    );
    let suffix = dst
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if suffix == "7z" {
        use std::io::Seek;
        let mut header = [0; 32];
        tmp.rewind()?;
        tmp.read_exact(&mut header).context("7z 首卷不完整")?;
        let off = u64::from_le_bytes(header[12..20].try_into()?);
        let len = u64::from_le_bytes(header[20..28].try_into()?);
        ensure!(
            header.starts_with(b"7z\xbc\xaf\x27\x1c")
                && crc32fast::hash(&header[12..]) == u32::from_le_bytes(header[8..12].try_into()?)
                && off.checked_add(len).and_then(|n| n.checked_add(32)) == Some(total),
            "7z 长度或头部异常，请检查末卷是否齐全"
        );
    } else if suffix == "zip" {
        zip::ZipArchive::new(fs::File::open(tmp.path())?)
            .context("ZIP 目录异常，请检查末卷是否齐全")?;
    } else if list.len() < 2 {
        bail!("仅找到首卷，请检查 .002 是否缺失")
    }
    check(p)?;
    tmp.persist_noclobber(&dst)?;
    Ok(dst)
}

#[test]
fn numbered_merge() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let p = Progress::new();
    let path = dir.join("a.bin.003");
    fs::write(&path, b"3").unwrap();
    assert!(merge(&path, "", &p)
        .unwrap_err()
        .to_string()
        .contains(".001"));
    fs::write(dir.join("a.bin.001"), b"1").unwrap();
    assert!(merge(&path, "", &p)
        .unwrap_err()
        .to_string()
        .contains(".002"));
    fs::write(dir.join("a.bin.002"), b"2").unwrap();
    assert_eq!(fs::read(merge(&path, "", &p).unwrap()).unwrap(), b"123");
    assert!(merge(&path, "", &p).is_err());
}
#[test]
fn convert_roundtrip() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let src = dir.join("sample.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(&src).unwrap());
    z.start_file("demo.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"abc").unwrap();
    z.finish().unwrap();
    for format in [Format::Csa, Format::Tar, Format::Zip, Format::SevenZ] {
        if format == Format::SevenZ && !super::native::available() {
            continue;
        }
        let converted = convert(&src, format, "", &Progress::new()).unwrap();
        assert_eq!(conversion_target(&src, format), converted);
        if format == Format::SevenZ {
            let data = fs::read(&converted).unwrap();
            let n = data.len() / 2;
            let path = dir.join("check.7z.001");
            fs::write(&path, &data[..n]).unwrap();
            assert!(merge(&path, "", &Progress::new()).is_err());
            fs::write(dir.join("check.7z.002"), &data[n..]).unwrap();
            assert_eq!(
                fs::read(merge(&path, "", &Progress::new()).unwrap()).unwrap(),
                data
            );
        }
        let out = dir.join(format.code());
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        archive::extract(
            &pool,
            &converted,
            &out,
            &Progress::new(),
            None,
            &Conflicts::with_policy(ConflictAct::Cancel),
            &mut PathBuf::new(),
        )
        .unwrap();
        assert_eq!(fs::read(out.join("demo.txt")).unwrap(), b"abc");
    }
}

#[test]
fn merge_input_identification() {
    assert_eq!(
        merge_target(Path::new("文件.zip.001")),
        Some("文件.zip".into())
    );
    assert_eq!(
        merge_target(Path::new("附件.z01")),
        Some("附件.converted.zip".into())
    );
    for name in ["sample.Z01", "sample.zip", "sample.z101"] {
        assert!(matches!(
            volume_kind(Path::new(name)),
            Some(VolumeKind::WinZip)
        ));
    }
    for name in ["archive.001", "archive.7z.0002"] {
        assert!(matches!(
            volume_kind(Path::new(name)),
            Some(VolumeKind::Numbered)
        ));
    }
    for name in ["archive.7z", "archive.01", "a.z", "c.part1.rar", "a.zzz"] {
        assert!(volume_kind(Path::new(name)).is_none());
    }
}
