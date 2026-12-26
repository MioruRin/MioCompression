use super::*;
use crate::engine::verify::hash_file;

pub(super) const LIST_NAME: &str = "SHA256SUMS.txt";
fn digest(s: &str) -> Result<&str> {
    ensure!(
        s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "请输入 64 位十六进制哈希值"
    );
    Ok(s)
}
pub(super) fn compute(
    paths: &[PathBuf],
    expected: &str,
    save: bool,
    p: &Progress,
) -> Result<Report> {
    let mut report = Report::default();
    ensure!(!paths.is_empty(), "请先选择文件");
    if save {
        let base = paths[0].parent();
        ensure!(
            paths.iter().all(|p| p.parent() == base),
            "生成清单请选择同一目录下的文件"
        );
    }
    let expected = expected.trim();
    if !expected.is_empty() {
        digest(expected)?;
        ensure!(paths.len() == 1, "粘贴比对请只选择一个文件")
    }
    for path in paths {
        check(p)?;
        let (sha, b3) = hash_file(path, p)?;
        let (status, issue) = if expected.is_empty() {
            ("", false)
        } else if sha.eq_ignore_ascii_case(expected) {
            ("SHA-256 一致", false)
        } else if b3.eq_ignore_ascii_case(expected) {
            ("BLAKE3 一致", false)
        } else {
            ("不匹配", true)
        };
        report.rows.push(Record {
            path: path.clone(),
            status,
            issue,
            hashes: Some([sha, b3]),
        });
    }
    if save {
        save_manifest(&mut report, p)?;
    } else {
        report.summary = if expected.is_empty() {
            format!("已计算 {} 个文件", paths.len())
        } else {
            "比对结果".into()
        };
    }
    Ok(report)
}
/// Export the displayed snapshot. Do not reread files or silently replace an earlier manifest.
pub(super) fn save_manifest(report: &mut Report, p: &Progress) -> Result<()> {
    let base = report
        .rows
        .first()
        .and_then(|r| r.path.parent())
        .context("找不到文件所在目录")?;
    let dst = base.join(LIST_NAME);
    let mut tmp = tempfile::NamedTempFile::new_in(base)?;
    for row in &report.rows {
        check(p)?;
        let name = row
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .context("文件名无法写入清单")?;
        ensure!(
            row.path.parent() == Some(base) && !name.contains(['\r', '\n']),
            "生成清单请选择同一目录下的文件"
        );
        let [sha, _] = row.hashes.as_ref().context("缺少文件摘要")?;
        writeln!(tmp, "{sha}  {name}")?;
    }
    check(p)?;
    tmp.persist_noclobber(&dst)
        .context("无法保存清单，请检查是否已存在同名文件")?;
    report.summary = format!("已保存  {}", dst.display());
    report.output = Some(dst);
    Ok(())
}

pub(super) fn verify_list(path: &Path, p: &Progress) -> Result<Report> {
    use std::io::BufRead;
    let base = path.parent().context("缺少目录")?.canonicalize()?;
    let mut report = Report::default();
    let mut count = 0;
    let mut bad = 0;
    for line in std::io::BufReader::new(fs::File::open(path)?).lines() {
        check(p)?;
        let line = line?;
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (value, name) = line.split_once(' ').context("清单行缺少文件名")?;
        let value = digest(value)?;
        let name = name.strip_prefix([' ', '*']).unwrap_or(name);
        ensure!(
            !name.is_empty()
                && !name.contains(':')
                && Path::new(name).components().all(|c| matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )),
            "清单路径无效 {name}"
        );
        let src = base.join(name);
        let status = match src.canonicalize() {
            Ok(real) if real.starts_with(&base) && real.is_file() => match hash_file(&real, p) {
                Ok((sha, _)) if sha.eq_ignore_ascii_case(value) => "一致",
                Ok(_) => "不匹配",
                Err(_) => "读取失败",
            },
            _ => "缺失或路径不可用",
        };
        check(p)?;
        count += 1;
        if status != "一致" {
            bad += 1
        }
        report.rows.push(Record {
            path: name.into(),
            status,
            issue: status != "一致",
            hashes: None,
        });
    }
    ensure!(count > 0, "未找到哈希记录");
    report.summary = format!("共 {count} 项，异常 {bad} 项");
    Ok(report)
}
#[test]
fn manifest_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let p = Progress::new();
    let paths = [dir.path().join("a b.txt"), dir.path().join("文档")];
    for src in &paths {
        fs::write(src, b"abc").unwrap();
    }
    let sha = hash_file(&paths[0], &p).unwrap().0;
    assert!(compute(&paths[..1], &sha.to_uppercase(), false, &p)
        .unwrap()
        .copy_text()
        .contains("一致"));
    let results = compute(&paths, "", true, &p).unwrap();
    assert_eq!(results.rows.len(), 2);
    assert!(results.copy_text().contains(&sha));
    assert_eq!(results.rows[0].hashes.as_ref().unwrap()[0], sha);
    let mismatch = compute(&paths[..1], &"0".repeat(64), false, &p).unwrap();
    assert!(mismatch.rows[0].issue);
    assert!(!mismatch.failed);
    let list = dir.path().join("SHA256SUMS.txt");
    assert!(compute(&paths, "", true, &p).is_err());
    assert!(verify_list(&list, &p)
        .unwrap()
        .copy_text()
        .contains("异常 0"));
    fs::write(&paths[0], b"x").unwrap();
    fs::remove_file(&paths[1]).unwrap();
    assert!(verify_list(&list, &p)
        .unwrap()
        .copy_text()
        .contains("异常 2"));
    fs::write(&list, format!("{sha} *../outside")).unwrap();
    assert!(verify_list(&list, &p).is_err());
}

#[test]
fn structured_hashes_keep_rows_and_algorithm_labels() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [
        dir.path().join("SHA-256  demo.bin"),
        dir.path().join("清单.txt"),
    ];
    for file in &inputs {
        fs::write(file, b"payload").unwrap();
    }
    let p = Progress::new();
    let (_, blake) = hash_file(&inputs[0], &p).unwrap();
    let compare = compute(&inputs[..1], &blake, false, &p).unwrap();
    assert_eq!(compare.rows[0].status, "BLAKE3 一致");
    assert_eq!(compare.rows[0].path, inputs[0]);
    assert!(!compare.rows[0].issue);
    assert!(compute(&inputs, &blake, false, &p).is_err());
    compute(&inputs, "", true, &p).unwrap();
    fs::write(&inputs[1], b"different").unwrap();
    let list = verify_list(&dir.path().join("SHA256SUMS.txt"), &p).unwrap();
    assert_eq!(list.rows.len(), 2);
    assert!(!list.rows[0].issue && list.rows[1].issue);
    assert!(list.copy_text().contains("清单.txt · 不匹配"));
}

#[test]
fn export_snapshot_without_reading_source() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("蓝 图.zip");
    fs::write(&path, b"original").unwrap();
    let p = Progress::new();
    let mut report = compute(std::slice::from_ref(&path), "", false, &p).unwrap();
    fs::write(&path, b"changed").unwrap();
    save_manifest(&mut report, &p).unwrap();
    assert!(
        verify_list(report.output.as_ref().unwrap(), &p)
            .unwrap()
            .rows[0]
            .issue
    );
    assert!(save_manifest(&mut report, &p).is_err());
}
