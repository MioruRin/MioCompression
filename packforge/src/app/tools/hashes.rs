use super::*;
use crate::engine::verify::hash_file;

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
) -> Result<String> {
    let mut report = String::new();
    let mut sums = String::new();
    let base = paths[0].parent().context("找不到文件所在目录")?;
    let dst = base.join("SHA256SUMS.txt");
    let expected = expected.trim();
    if !expected.is_empty() {
        digest(expected)?;
        ensure!(paths.len() == 1, "粘贴比对请只选择一个文件")
    }
    for path in paths {
        check(p)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("无效文件名")?;
        if save {
            ensure!(
                path.parent() == Some(base) && !name.contains(['\r', '\n']),
                "生成清单请选择同一目录下的文件"
            )
        }
        let (sha, b3) = hash_file(path, p)?;
        let status = if expected.is_empty() {
            ""
        } else if sha.eq_ignore_ascii_case(expected) {
            " · SHA-256 一致"
        } else if b3.eq_ignore_ascii_case(expected) {
            " · BLAKE3 一致"
        } else {
            " · 不匹配"
        };
        report.push_str(&format!(
            "{}{status}\nSHA-256  {sha}\nBLAKE3  {b3}\n",
            path.display()
        ));
        sums.push_str(&format!("{sha}  {name}\n"));
    }
    if save {
        let mut tmp = tempfile::NamedTempFile::new_in(base)?;
        tmp.write_all(sums.as_bytes())?;
        check(p)?;
        tmp.persist_noclobber(&dst)
            .context("无法保存清单，请检查是否已存在同名文件")?;
        report.insert_str(0, &format!("已保存 {}\n", dst.display()));
    }
    Ok(report)
}
pub(super) fn verify_list(path: &Path, p: &Progress) -> Result<String> {
    use std::io::BufRead;
    let base = path.parent().context("缺少目录")?.canonicalize()?;
    let mut report = String::new();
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
        report.push_str(&format!("{status}  {name}\n"));
    }
    ensure!(count > 0, "未找到哈希记录");
    Ok(format!("共 {count} 项，异常 {bad} 项\n{report}"))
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
        .contains("一致"));
    compute(&paths, "", true, &p).unwrap();
    let list = dir.path().join("SHA256SUMS.txt");
    assert!(compute(&paths, "", true, &p).is_err());
    assert!(verify_list(&list, &p).unwrap().contains("异常 0"));
    fs::write(&paths[0], b"x").unwrap();
    fs::remove_file(&paths[1]).unwrap();
    assert!(verify_list(&list, &p).unwrap().contains("异常 2"));
    fs::write(&list, format!("{sha} *../outside")).unwrap();
    assert!(verify_list(&list, &p).is_err());
}
