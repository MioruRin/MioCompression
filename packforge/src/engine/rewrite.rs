//! 归档内容重写：预览窗口「应用改动」的落地实现。
//!
//! ZIP 走原始字节复制：没动过的条目保留原来的压缩流和加密数据，
//! 删除 = 不写那一条，改名 = 写进新名字，新增 = 追加一条压缩流。
//! 7z 没有这种旁路（原生引擎的写入口只有「整包创建」），所以先整套解到临时目录，
//! 在磁盘上删 / 改名 / 拷入新文件，再按原密码与头加密重新打包。
//!
//! 两条路都先写**同目录临时文件**，成功后才替换原归档；中途失败或取消，
//! 原文件一个字节都不动。

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};

use super::archive::Container;
use super::error::bail_cancel;
use super::fsutil::{is_real_dir, safe_rel, TempFile};
use super::progress::Progress;

/// 暂存区里的一条改动。名字一律是归档内完整路径（`/` 分隔）。
#[derive(Clone, Debug)]
pub enum Change {
    Delete(String),
    Add { src: PathBuf, dest: String },
    Rename { from: String, to: String },
}

/// 归档内路径归一：统一 `/`、去掉空段与 `.`。
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for seg in s.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(seg);
    }
    out
}

/// `name` 是否落在 `target` 这棵子树里。目录按前缀整棵命中，
/// 和重写时的口径一致。
pub fn hit(target: &str, name: &str) -> bool {
    let t = norm(target);
    if t.is_empty() {
        return false;
    }
    let n = norm(name);
    n == t || n.strip_prefix(&t).is_some_and(|r| r.starts_with('/'))
}

/// 把一条原始条目名依次过一遍暂存改动；`None` = 已被删除。
fn plan_name(changes: &[Change], name: &str) -> Option<String> {
    let mut cur = norm(name);
    for c in changes {
        match c {
            Change::Delete(t) => {
                if hit(t, &cur) {
                    return None;
                }
            }
            Change::Rename { from, to } => {
                let f = norm(from);
                if f.is_empty() {
                    continue;
                }
                if cur == f {
                    cur = norm(to);
                } else if let Some(rest) = cur.strip_prefix(&f).and_then(|r| r.strip_prefix('/')) {
                    cur = format!("{}/{}", norm(to), rest);
                }
            }
            Change::Add { .. } => {}
        }
    }
    Some(cur)
}

/// 应用一批改动。返回给界面看的摘要。
pub fn apply(
    path: &Path,
    changes: &[Change],
    password: Option<&str>,
    prog: &Progress,
) -> Result<String> {
    if changes.is_empty() {
        bail!("没有要应用的改动");
    }
    // 分卷是「一组文件」，重写任何一卷都会让整组对不上；入口层已经挡过一次，这里兜底
    if super::archive::volume_set(path).is_some() {
        bail!("分卷归档暂不支持应用改动，请先合并成一卷");
    }
    let det = super::archive::sniff(path)?;
    let pw = password.filter(|s| !s.is_empty());
    match det.container {
        Container::Zip => apply_zip(path, changes, pw, prog),
        Container::SevenZ => apply_7z(path, changes, pw, prog),
        _ => bail!("这种格式暂不支持应用改动（当前支持 ZIP / 7z）"),
    }
}

// ---------------------------------------------------------------------------
// ZIP：原始字节复制
// ---------------------------------------------------------------------------

fn apply_zip(
    path: &Path,
    changes: &[Change],
    password: Option<&str>,
    prog: &Progress,
) -> Result<String> {
    let f = File::open(path)?;
    let mut ar =
        zip::ZipArchive::new(BufReader::with_capacity(1 << 20, f)).context("ZIP 归档损坏")?;

    // 归档里有加密条目时，新增的条目跟着用同一套密码（AES-256）；
    // 本来没加密的归档不因为用户填了密码就突然加密。
    let mut enc = false;
    for i in 0..ar.len() {
        if let Ok(e) = ar.by_index_raw(i) {
            if e.encrypted() {
                enc = true;
            }
        }
    }

    let mut opts: zip::write::FileOptions<'_, ()> = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    if enc {
        if let Some(pw) = password {
            opts = opts.with_aes_encryption(zip::AesMode::Aes256, pw);
        }
    }

    let tmp = TempFile::beside(path);
    let mut zw = zip::ZipWriter::new(BufWriter::with_capacity(
        1 << 20,
        File::create(tmp.path())?,
    ));
    prog.set_phase("重写 ZIP…");

    let (mut del, mut ren, mut added) = (0usize, 0usize, 0usize);
    for i in 0..ar.len() {
        if prog.cancelled() {
            return Err(bail_cancel());
        }
        let name = ar.name_for_index(i).unwrap_or("?").replace('\\', "/");
        let Some(mapped) = plan_name(changes, &name) else {
            del += 1;
            continue;
        };
        // ZIP 目录条目靠结尾 `/` 区分；改名后要把它补回去
        let shown = if name.ends_with('/') && !mapped.ends_with('/') {
            format!("{mapped}/")
        } else {
            mapped
        };
        let file = ar.by_index_raw(i)?;
        let size = file.size();
        if shown != name {
            ren += 1;
            zw.raw_copy_file_rename(file, shown)?;
        } else {
            zw.raw_copy_file(file)?;
        }
        prog.add_done(size);
    }

    for c in changes {
        if let Change::Add { src, dest } = c {
            if prog.cancelled() {
                return Err(bail_cancel());
            }
            let dest = norm(dest);
            if dest.is_empty() {
                bail!("新增条目的目标名不能为空");
            }
            add_zip_tree(&mut zw, src, &dest, opts, prog, &mut added)?;
        }
    }

    let mut w = zw.finish()?;
    w.flush()?;
    drop(w);
    prog.clear_current();
    tmp.commit(path)?;
    Ok(format!("已应用改动 · 删除 {del} · 改名 {ren} · 添加 {added}"))
}

fn add_zip_tree<'a>(
    zw: &mut zip::ZipWriter<BufWriter<File>>,
    src: &Path,
    dest: &str,
    opts: zip::write::FileOptions<'a, ()>,
    prog: &Progress,
    added: &mut usize,
) -> Result<()> {
    if is_real_dir(src) {
        let mut kids: Vec<PathBuf> = fs::read_dir(src)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        kids.sort();
        for kid in kids {
            let n = kid
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if n.is_empty() {
                continue;
            }
            add_zip_tree(zw, &kid, &format!("{dest}/{n}"), opts, prog, added)?;
        }
        return Ok(());
    }
    let mut f = File::open(src).with_context(|| format!("打不开：{}", src.display()))?;
    zw.start_file(dest.to_string(), opts)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if prog.cancelled() {
            return Err(bail_cancel());
        }
        let k = f.read(&mut buf)?;
        if k == 0 {
            break;
        }
        zw.write_all(&buf[..k])?;
        prog.add_done(k as u64);
    }
    *added += 1;
    Ok(())
}

// ---------------------------------------------------------------------------
// 7z：解出 → 改磁盘 → 重新打包
// ---------------------------------------------------------------------------

fn apply_7z(
    path: &Path,
    changes: &[Change],
    password: Option<&str>,
    prog: &Progress,
) -> Result<String> {
    if !super::native::available() {
        bail!("缺少原生引擎 7z.dll：重写 7z 需要它，请使用完整的安装版或便携包");
    }
    let empty = sevenz_rust2::Password::empty();
    let hdr = sevenz_rust2::Archive::open_with_password(path, &empty).is_err();
    if hdr && password.is_none() {
        bail!("这个 7z 开启了头加密，先在预览窗输入密码再应用改动");
    }
    let pw_obj = sevenz_rust2::Password::from(password.unwrap_or(""));
    let arc = sevenz_rust2::Archive::open_with_password(path, &pw_obj)
        .map_err(|e| anyhow!("读取 7z 失败：{e}"))?;
    let mut enc = false;
    let mut keep: Vec<String> = Vec::new();
    let mut needed = 0u64;
    let mut del = 0usize;
    for (i, f) in arc.files.iter().enumerate() {
        if arc.is_file_encrypted(i) {
            enc = true;
        }
        if f.is_directory() {
            continue;
        }
        let name = f.name.replace('\\', "/");
        match plan_name(changes, &name) {
            Some(_) => {
                needed = needed.saturating_add(f.size());
                keep.push(name);
            }
            None => del += 1,
        }
    }
    drop(arc);
    if enc && password.is_none() {
        bail!("这个 7z 的内容已加密，先在预览窗输入密码再应用改动");
    }
    let out_pw = (enc || hdr).then_some(password).flatten();

    for change in changes {
        if let Change::Add { src, .. } = change {
            super::error::check(prog)?;
            needed = needed.saturating_add(super::fsutil::tree_size(src));
        }
    }
    super::space::ensure(&std::env::temp_dir(), needed, "重建 7z 的临时目录")?;
    let work = WorkDir::new()?;
    let raw = work.path.join("raw");
    let out = work.path.join("out");
    fs::create_dir_all(&raw)?;
    fs::create_dir_all(&out)?;

    let conflicts = super::Conflicts::with_policy(super::ConflictAct::Overwrite);
    prog.set_phase("展开 7z 以便重写…");
    super::archive::extract_entries(path, &raw, &keep, password, prog, &conflicts)?;

    let mut ren = 0usize;
    let mut added = 0usize;
    for name in &keep {
        if prog.cancelled() {
            return Err(bail_cancel());
        }
        let mapped = plan_name(changes, name).unwrap_or_else(|| name.clone());
        if mapped != *name {
            ren += 1;
        }
        let src = raw
            .join(safe_rel(Path::new(name)).ok_or_else(|| anyhow!("非法条目名：{name}"))?);
        let dst = out
            .join(safe_rel(Path::new(&mapped)).ok_or_else(|| anyhow!("非法新名字：{mapped}"))?);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p)?;
        }
        fs::rename(&src, &dst).with_context(|| format!("改名失败：{name}"))?;
    }
    for c in changes {
        if let Change::Add { src, dest } = c {
            if prog.cancelled() {
                return Err(bail_cancel());
            }
            let dest = norm(dest);
            if dest.is_empty() {
                bail!("新增条目的目标名不能为空");
            }
            let rel = safe_rel(Path::new(&dest)).ok_or_else(|| anyhow!("非法目标名：{dest}"))?;
            copy_tree(src, &out.join(rel), prog, &mut added)?;
        }
    }

    // create_7z 用输入自身的名字作归档内顶层名，所以把 out 的每个顶层项分别交给它
    let mut inputs: Vec<PathBuf> = fs::read_dir(&out)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    inputs.sort();
    if inputs.is_empty() {
        bail!("删除后归档为空；7z 至少需要保留一个条目");
    }

    let tmp = TempFile::beside(path);
    // 临时文件已占用空间，此时再查输出卷。新包大小无法从原包准确推算。
    let dest = path.parent().unwrap_or(Path::new("."));
    if let Some(free) = super::space::available(dest) {
        let previous = fs::metadata(path)?.len();
        if free < previous {
            anyhow::bail!(
                "7z 重建输出空间可能不足：{}，可用 {} MiB。请至少预留原压缩包大小（{} MiB），实际大小取决于压缩率。",
                dest.display(), free >> 20, previous.div_ceil(1 << 20)
            );
        }
    }
    prog.set_phase("重新打包 7z（最终大小取决于压缩率）…");
    super::archive::create_7z(
        &inputs,
        tmp.path(),
        5,
        super::sys::recommended_threads().max(1),
        out_pw,
        hdr && out_pw.is_some(),
        true,
        16,
        prog,
    )?;
    prog.clear_current();
    tmp.commit(path)?;
    Ok(format!("已应用改动 · 删除 {del} · 改名 {ren} · 添加 {added}"))
}

/// 把文件 / 目录整棵拷到 `dst`（目录时建目录后递归）。
fn copy_tree(src: &Path, dst: &Path, prog: &Progress, added: &mut usize) -> Result<()> {
    if is_real_dir(src) {
        fs::create_dir_all(dst)?;
        let mut kids: Vec<PathBuf> = fs::read_dir(src)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        kids.sort();
        for kid in kids {
            let n = kid
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if n.is_empty() {
                continue;
            }
            copy_tree(&kid, &dst.join(n), prog, added)?;
        }
        return Ok(());
    }
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p)?;
    }
    let mut r = BufReader::with_capacity(1 << 20, File::open(src)?);
    let mut w = BufWriter::with_capacity(1 << 20, File::create(dst)?);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if prog.cancelled() {
            return Err(bail_cancel());
        }
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        w.write_all(&buf[..k])?;
        prog.add_done(k as u64);
    }
    w.flush()?;
    *added += 1;
    Ok(())
}

/// 重写 7z 用的临时目录：离开作用域整棵删掉。
struct WorkDir {
    path: PathBuf,
}

impl WorkDir {
    fn new() -> Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "miocompression-rewrite-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_flattens_separators() {
        assert_eq!(norm("/a\\b//c/./d"), "a/b/c/d");
        assert_eq!(norm(""), "");
    }

    #[test]
    fn hit_matches_tree() {
        assert!(hit("a/b", "a/b"));
        assert!(hit("a/b", "a/b/c/d.txt"));
        assert!(!hit("a/b", "a/bc"));
        assert!(!hit("", "anything"));
    }

    #[test]
    fn rename_prefix_keeps_children() {
        let ch = vec![Change::Rename {
            from: "dir/old".into(),
            to: "dir/new".into(),
        }];
        assert_eq!(plan_name(&ch, "dir/old/x.txt").as_deref(), Some("dir/new/x.txt"));
        assert_eq!(plan_name(&ch, "dir/older.txt").as_deref(), Some("dir/older.txt"));
    }

    #[test]
    fn delete_stops_later_changes() {
        // 暂存按操作顺序生效：先删掉的名字，后面的改名不再把它「救回来」
        let ch = vec![
            Change::Delete("a".into()),
            Change::Rename {
                from: "a".into(),
                to: "b".into(),
            },
        ];
        assert_eq!(plan_name(&ch, "a"), None);
    }

    #[test]
    fn zip_rewrite_applies_all_three() {
        let dir = std::env::temp_dir().join(format!(
            "miocompression-rw-test-{}-{}",
            std::process::id(),
            super::SystemTime::now()
                .duration_since(super::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&path).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            zw.start_file("a.txt", o).unwrap();
            zw.write_all(b"hello").unwrap();
            zw.start_file("dir/b.txt", o).unwrap();
            zw.write_all(b"world").unwrap();
            zw.finish().unwrap();
        }
        let add = dir.join("new.txt");
        fs::write(&add, b"new").unwrap();
        let ch = vec![
            Change::Delete("a.txt".into()),
            Change::Rename {
                from: "dir".into(),
                to: "d2".into(),
            },
            Change::Add {
                src: add,
                dest: "added.txt".into(),
            },
        ];
        let msg = apply(&path, &ch, None, &Progress::new()).unwrap();
        assert!(msg.contains("删除 1"), "{msg}");

        let mut ar = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut names: Vec<String> = (0..ar.len())
            .map(|i| ar.name_for_index(i).unwrap().to_string())
            .collect();
        names.sort();
        assert_eq!(names, vec!["added.txt", "d2/b.txt"]);
        let mut s = String::new();
        ar.by_name("d2/b.txt").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "world");
        drop(ar);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sevenz_rewrite_rebuilds_with_changes() {
        if !super::super::native::available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "miocompression-rw7-test-{}-{}",
            std::process::id(),
            super::SystemTime::now()
                .duration_since(super::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let src = dir.join("src");
        fs::create_dir_all(src.join("dir")).unwrap();
        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("dir/b.txt"), b"world").unwrap();
        let path = dir.join("t.7z");
        let prog = Progress::new();
        super::super::archive::create_7z(
            &[src.join("a.txt"), src.join("dir")],
            &path,
            5,
            2,
            None,
            false,
            true,
            16,
            &prog,
        )
        .unwrap();

        let add = dir.join("new.txt");
        fs::write(&add, b"new").unwrap();
        let ch = vec![
            Change::Delete("a.txt".into()),
            Change::Rename {
                from: "dir".into(),
                to: "d2".into(),
            },
            Change::Add {
                src: add,
                dest: "added.txt".into(),
            },
        ];
        apply(&path, &ch, None, &prog).unwrap();

        let arc = sevenz_rust2::Archive::open_with_password(
            &path,
            &sevenz_rust2::Password::empty(),
        )
        .unwrap();
        let mut names: Vec<String> = arc
            .files
            .iter()
            .filter(|f| !f.is_directory())
            .map(|f| f.name.replace('\\', "/"))
            .collect();
        names.sort();
        assert_eq!(names, vec!["added.txt", "d2/b.txt"]);

        let mut rd = sevenz_rust2::ArchiveReader::from_archive(
            arc,
            File::open(&path).unwrap(),
            sevenz_rust2::Password::empty(),
        );
        let mut pairs: Vec<(String, String)> = Vec::new();
        rd.for_each_entries(|e, r| {
            if e.is_directory() {
                return Ok(true);
            }
            let mut s = String::new();
            r.read_to_string(&mut s)?;
            pairs.push((e.name.replace('\\', "/"), s));
            Ok(true)
        })
        .unwrap();
        pairs.sort();
        assert_eq!(
            pairs,
            vec![
                ("added.txt".to_string(), "new".to_string()),
                ("d2/b.txt".to_string(), "world".to_string()),
            ]
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
