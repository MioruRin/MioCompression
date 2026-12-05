//! 标准归档格式的识别、创建与解压。
//!
//! 识别采用「魔数优先 + 扩展名兜底」，因此改错扩展名的文件也能正确处理。

use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

use super::algo::{wrap_decoder, Algo};
use super::csa;
use super::{ask_dst, ConflictAct, ConflictReq, Conflicts, Progress, RowState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Csa,
    Zip,
    /// RAR（RAR4 / RAR5），只支持解压
    Rar,
    Stream,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Detected {
    pub container: Container,
    /// 压缩算法（Stream 时使用；Csa/Zip 内部自带）
    pub algo: Option<Algo>,
    /// 载荷是否为 tar 流（多文件归档）
    pub is_tar: bool,
    /// 单层流压缩（.gz/.xz/.zst…）：解压后得到单个文件
    #[allow(dead_code)] // 探测结果字段，供后续「解压到文件名」提示使用
    pub single_stream: bool,
}

fn head(path: &Path, n: usize) -> Result<Vec<u8>> {
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; n];
    let read = f.read(&mut buf)?;
    buf.truncate(read);
    Ok(buf)
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn sniff(path: &Path) -> Result<Detected> {
    let b = head(path, 512)?;
    let starts = |m: &[u8]| b.len() >= m.len() && &b[..m.len()] == m;
    let is_tar = b.len() >= 262 && &b[257..262] == b"ustar";

    if starts(csa::MAGIC) {
        return Ok(Detected {
            container: Container::Csa,
            algo: None,
            is_tar: false,
            single_stream: false,
        });
    }
    if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") || starts(b"PK\x07\x08") {
        return Ok(Detected {
            container: Container::Zip,
            algo: None,
            is_tar: false,
            single_stream: false,
        });
    }
    // RAR5：52 61 72 21 1A 07 01 00；RAR4：52 61 72 21 1A 07 00
    if starts(b"Rar!\x1a\x07") {
        return Ok(Detected {
            container: Container::Rar,
            algo: None,
            is_tar: false,
            single_stream: false,
        });
    }

    let algo = if starts(&[0x1f, 0x8b]) {
        Some(Algo::Deflate)
    } else if starts(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Some(Algo::Xz)
    } else if starts(b"BZh") {
        Some(Algo::Bzip2)
    } else if starts(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Some(Algo::Zstd)
    } else if starts(&[0x04, 0x22, 0x4d, 0x18]) {
        Some(Algo::Lz4)
    } else if starts(&[0xff, 0x06, 0x00, 0x00, b's', b'N', b'a', b'P', b'p']) {
        Some(Algo::Snappy)
    } else if starts(&[0xce, 0xb2, 0xcf, 0x81]) {
        Some(Algo::Brotli)
    } else {
        None
    };

    if let Some(a) = algo {
        return Ok(Detected {
            container: Container::Stream,
            algo: Some(a),
            is_tar: false,
            single_stream: true,
        });
    }

    if is_tar {
        return Ok(Detected {
            container: Container::Stream,
            algo: None,
            is_tar: true,
            single_stream: false,
        });
    }

    // 扩展名兜底：Brotli 无标准魔数，只能看后缀
    let e = ext_lower(path);
    if e == "br" {
        return Ok(Detected {
            container: Container::Stream,
            algo: Some(Algo::Brotli),
            is_tar: false,
            single_stream: true,
        });
    }

    Ok(Detected {
        container: Container::Unknown,
        algo: None,
        is_tar: false,
        single_stream: false,
    })
}

/// 去掉所有已知归档后缀，得到基础名
pub fn base_stem(path: &Path) -> String {
    let mut name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".into());

    let suffixes = [
        ".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tar.lz4", ".tar.br", ".tgz", ".tbz2",
        ".txz", ".tzst", ".csa", ".zip", ".rar", ".cbr", ".gz", ".xz", ".bz2", ".zst", ".lz4",
        ".br", ".sz", ".deflate",
    ];
    let lower = name.to_ascii_lowercase();
    for s in suffixes {
        if lower.ends_with(s) {
            name.truncate(name.len() - s.len());
            break;
        }
    }
    if name.is_empty() {
        "output".into()
    } else {
        name
    }
}

pub fn unique_path(p: PathBuf) -> PathBuf {
    if !p.exists() {
        return p;
    }
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let ext = p.extension().map(|s| s.to_string_lossy().to_string());
    let parent = p.parent().map(|x| x.to_path_buf()).unwrap_or_default();
    for i in 1..10_000 {
        let name = match &ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let c = parent.join(name);
        if !c.exists() {
            return c;
        }
    }
    p
}

fn temp_file(tag: &str) -> PathBuf {
    let pid = std::process::id();
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("miocompression-{tag}-{pid}-{n}.tmp"))
}

/// 递归统计目录内文件总字节数（目录不存在返回 0）
pub fn dir_size(dir: &Path) -> u64 {
    let mut n = 0u64;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            match e.metadata() {
                Ok(m) if m.is_dir() => n += dir_size(&p),
                Ok(m) => n += m.len(),
                Err(_) => {}
            }
        }
    }
    n
}

fn count_files(dir: &Path) -> usize {
    let mut n = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                n += count_files(&p);
            } else {
                n += 1;
            }
        }
    }
    n
}

/// 状态栏一行放得下的条目名
fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

/// 路径是否已存在（含断链的符号链接：`Path::exists` 会跟随链接而漏掉它们）
fn exists_any(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// 逐条目解包 tar：自己遍历而不是 `Archive::unpack`，
/// 因为只有逐条目才能对同名文件询问覆盖 / 跳过，并顺带报进度。
fn unpack_tar(
    tar_path: &Path,
    out_dir: &Path,
    prog: &Progress,
    conflicts: &Conflicts,
) -> Result<usize> {
    prog.set_phase("解包 tar 归档…");
    // tar 的体积就是解出来的体积：把总量抬到「已处理 + 本文件大小」，
    // .tar.gz 这类先解压再展开的两段式任务才不会在第一段就冲到 100%。
    prog.set_total_floor(prog.done() + fs::metadata(tar_path).map(|m| m.len()).unwrap_or(0));
    let f = File::open(tar_path)?;
    let mut ar = tar::Archive::new(BufReader::with_capacity(1 << 20, f));
    ar.set_preserve_permissions(true);

    let mut files = 0usize;
    for ent in ar.entries().context("读取 tar 条目失败")? {
        if prog.cancelled() {
            bail!("已取消");
        }
        let mut ent = ent?;
        let rel = match ent.path() {
            Ok(p) => p.into_owned(),
            Err(_) => continue,
        };
        // 拒绝绝对路径、`..` 与盘符：防止归档把文件写到目标目录之外
        if rel.as_os_str().is_empty()
            || !rel
                .components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        {
            continue;
        }
        let out = out_dir.join(&rel);
        if ent.header().entry_type().is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }

        prog.set_phase(&format!("展开 {}…", shorten(&rel.to_string_lossy(), 42)));
        if exists_any(&out) {
            match conflicts.ask(
                ConflictReq {
                    path: out.clone(),
                    compress: false,
                },
                prog,
            ) {
                ConflictAct::Skip => continue,
                ConflictAct::Cancel => bail!("已取消"),
                ConflictAct::Overwrite => {
                    // 同名的是个目录时先清掉，否则 unpack 会失败
                    if out.is_dir() {
                        let _ = fs::remove_dir_all(&out);
                    }
                }
            }
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let size = ent.header().size().unwrap_or(0);
        let id = prog.push_row(rel.to_string_lossy().to_string(), size);
        prog.touch_row(id);
        match ent.unpack(&out) {
            Ok(_) => {
                prog.add_done(size);
                prog.set_row(id, RowState::Done, "");
                files += 1;
            }
            Err(e) => {
                let msg = format!("{e}");
                prog.set_row(id, RowState::Failed, &msg);
                return Err(anyhow::anyhow!(e))
                    .with_context(|| format!("解包失败：{}", out.display()));
            }
        }
    }
    prog.clear_current();
    Ok(files)
}

#[derive(PartialEq, Eq, Clone, Debug)]
pub(crate) enum Layout {
    /// 归档内已含统一顶级目录（如 input/a.txt），携带该目录的名字
    Root(String),
    /// 只有一个顶层文件（如 a.txt）
    Single,
    /// 多个平铺条目（a.txt + b.txt），需要建子目录避免污染
    Loose,
}

/// 统一的内部结构判定：tar / zip / rar 共用同一套规则。
///
/// 入参为 `(路径字符串, 是否目录)`，目录条目会被忽略。
/// 只考察前 1024 个文件条目——足以判定结构，又不会为超大归档付出全量扫描代价。
pub(crate) fn layout_of<I>(entries: I) -> Layout
where
    I: IntoIterator<Item = (String, bool)>,
{
    let mut root: Option<String> = None;
    let mut has_child = false;
    let mut files = 0usize;

    for (name, is_dir) in entries {
        if is_dir {
            continue;
        }
        files += 1;
        if files > 1024 {
            break;
        }
        // 归档内可能混用 / 与 \ 作为分隔符
        let comps: Vec<&str> = name
            .split(['/', '\\'])
            .filter(|s| !s.is_empty() && *s != ".")
            .collect();
        if comps.is_empty() {
            return Layout::Loose;
        }
        match &root {
            None => root = Some(comps[0].to_string()),
            Some(r) if r == comps[0] => {}
            _ => return Layout::Loose,
        }
        if comps.len() >= 2 {
            has_child = true;
        }
    }

    if let Some(root) = root {
        if has_child {
            return Layout::Root(root);
        }
    }
    if files == 1 {
        Layout::Single
    } else {
        Layout::Loose
    }
}

fn tar_layout(p: &Path) -> Layout {
    let f = match File::open(p) {
        Ok(f) => f,
        Err(_) => return Layout::Loose,
    };
    let mut ar = tar::Archive::new(BufReader::new(f));
    let mut items: Vec<(String, bool)> = Vec::new();
    if let Ok(entries) = ar.entries() {
        for e in entries.flatten().take(1024) {
            let is_dir = e.header().entry_type().is_dir();
            let name = e
                .path()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            items.push((name, is_dir));
        }
    }
    layout_of(items)
}

fn zip_layout<R: Read + Seek>(ar: &mut zip::ZipArchive<R>) -> Layout {
    let items: Vec<(String, bool)> = ar
        .file_names()
        .map(|n| (n.to_string(), n.ends_with('/')))
        .collect();
    layout_of(items)
}

fn is_tar_file(p: &Path) -> bool {
    head(p, 512)
        .map(|b| b.len() >= 262 && &b[257..262] == b"ustar")
        .unwrap_or(false)
}

/// 依归档内部结构决定展开目录：
/// 已含顶级目录或只有一个文件 → 直接展开到 out_dir；
/// 多个平铺条目 → 新建同名子目录，避免污染目标目录。
pub(crate) fn target_for(out_dir: &Path, layout: &Layout, archive: &Path) -> PathBuf {
    let target = match layout {
        Layout::Root(_) | Layout::Single => out_dir.to_path_buf(),
        Layout::Loose => unique_path(out_dir.join(base_stem(archive))),
    };
    let _ = fs::create_dir_all(&target);
    target
}

/// 解压完后「应该打开」的目录，即解压结果的顶级目录。
///
/// 和 [`target_for`] 用同一个 `layout` 判定，所以落盘位置与打开位置永远一致：
/// - 自带顶级目录：`out_dir/目录名`
/// - 平铺或混合条目：就是新建的 `包名` 目录（`target`，重名时为 `包名 (2)`）
/// - 单个顶层文件：没有目录可言，退回 `out_dir`
pub(crate) fn top_dir(out_dir: &Path, layout: &Layout, target: &Path) -> PathBuf {
    match layout {
        Layout::Root(name) => out_dir.join(name),
        Layout::Loose => target.to_path_buf(),
        Layout::Single => out_dir.to_path_buf(),
    }
}

/// 逐条目解 ZIP，支持传统 ZipCrypto 与 WinZip AES 两种加密。
///
/// 不用 `ZipArchive::extract`，因为它遇到加密条目只会直接报错；
/// 这里走 `by_index_decrypt` 自己流式落盘，顺带能做进度与取消。
fn unzip<R: Read + Seek>(
    ar: &mut zip::ZipArchive<R>,
    target: &Path,
    password: Option<&str>,
    prog: &Progress,
    conflicts: &Conflicts,
) -> Result<usize> {
    use zip::result::ZipError;

    let pw = password.filter(|s| !s.is_empty());
    let bytes = pw.map(|s| s.as_bytes()).unwrap_or(b"");
    let mut files = 0usize;
    let mut need_pw: Option<String> = None;

    // 中央目录里已有每个条目的原始大小：先扫一遍拿到真实总量，
    // 比拿「压缩包自身字节数」当分母准得多。
    let mut plain = 0u64;
    for i in 0..ar.len() {
        if let Ok(e) = ar.by_index_raw(i) {
            if !e.is_dir() {
                plain += e.size();
            }
        }
    }
    prog.set_total_floor(prog.done() + plain);

    for i in 0..ar.len() {
        if prog.cancelled() {
            bail!("已取消");
        }
        // 名字要在借用 ar 之前取：by_index_decrypt 会把它独占借走
        let entry = ar.name_for_index(i).unwrap_or("?").to_string();
        let mut f = match ar.by_index_decrypt(i, bytes) {
            Ok(f) => f,
            Err(ZipError::InvalidPassword) => {
                return Err(match pw {
                    Some(_) => anyhow::anyhow!("密码不正确：ZIP 内条目解密失败（请核对密码后重试）"),
                    None => anyhow::anyhow!("ZIP 内含加密条目，请填写密码后重试"),
                });
            }
            Err(ZipError::UnsupportedArchive(m)) if m.contains("Password") => {
                need_pw = Some(m.to_string());
                break;
            }
            Err(e) => {
                return Err(anyhow::anyhow!("{e}")).with_context(|| format!("解出失败：{entry}"));
            }
        };

        // 跳过 ../ 与绝对路径这类越界条目
        let name = match f.enclosed_name() {
            Some(n) => n,
            None => continue,
        };
        let out = target.join(&name);
        if f.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        let size = f.size();
        let id = prog.push_row(entry.clone(), size);
        prog.touch_row(id);
        // 同名文件：问一次（或沿用「剩余同样处理」的决定）
        if exists_any(&out) {
            match conflicts.ask(
                ConflictReq {
                    path: out.clone(),
                    compress: false,
                },
                prog,
            ) {
                ConflictAct::Skip => {
                    // 跳过也计入进度，否则进度条会卡在 99%
                    prog.add_done(f.size());
                    prog.set_row(id, RowState::Skipped, "同名，已跳过");
                    continue;
                }
                ConflictAct::Cancel => bail!("已取消"),
                ConflictAct::Overwrite => {}
            }
        }
        if let Some(par) = out.parent() {
            fs::create_dir_all(par)?;
        }
        let w = File::create(&out);
        let mut w = match w {
            Ok(w) => BufWriter::with_capacity(1 << 20, w),
            Err(e) => {
                prog.set_row(id, RowState::Failed, &format!("无法创建文件：{e}"));
                return Err(anyhow::anyhow!(e))
                    .with_context(|| format!("创建失败：{}", out.display()));
            }
        };
        let n = match std::io::copy(&mut f, &mut w).and_then(|n| w.flush().map(|()| n)) {
            Ok(n) => n,
            Err(e) => {
                prog.set_row(id, RowState::Failed, &format!("写入失败：{e}"));
                return Err(anyhow::anyhow!(e))
                    .with_context(|| format!("写入失败：{}", out.display()));
            }
        };
        prog.add_done(n);
        prog.set_row(id, RowState::Done, "");
        files += 1;
    }
    prog.clear_current();

    if let Some(m) = need_pw {
        bail!("ZIP 内含加密条目，需要密码才能解压（{m}）");
    }
    Ok(files)
}

/// 解压任意支持的归档到 out_dir（调用方负责创建目录）
///
/// `top` 是出参：回传**解压完后应该打开的目录**（见 [`top_dir`]）。
/// 归档内含统一顶级目录时它是 `out_dir/目录名`，平铺或混合条目时是新建的
/// 同名子目录（重名还会变 `x (2)`），单个文件时是 `out_dir` 本身。
/// 前端要「打开解压出来的文件夹」只能靠这个值，猜 `out_dir/{stem}` 会错。
pub fn extract(
    pool: &rayon::ThreadPool,
    path: &Path,
    out_dir: &Path,
    prog: &Progress,
    password: Option<&str>,
    conflicts: &Conflicts,
    top: &mut PathBuf,
) -> Result<usize> {
    fs::create_dir_all(out_dir)?;
    let det = sniff(path)?;
    if det.container == Container::Unknown {
        bail!("无法识别的归档格式：{}", path.display());
    }
    // 兜底：任何分支没显式写 top 时，至少指向 out_dir 本身
    *top = out_dir.to_path_buf();

    match det.container {
        Container::Csa => {
            let (info, _) = csa::peek(path)?;
            if info.is_tar() {
                let tmp = temp_file("untar");
                csa::decompress(pool, path, &tmp, prog)?;
                let layout = tar_layout(&tmp);
                let target = target_for(out_dir, &layout, path);
                *top = top_dir(out_dir, &layout, &target);
                let n = unpack_tar(&tmp, &target, prog, conflicts)?;
                let _ = fs::remove_file(&tmp);
                Ok(n)
            } else {
                let Some(dst) = ask_dst(conflicts, prog, out_dir.join(base_stem(path)), false)?
                else {
                    return Ok(0);
                };
                csa::decompress(pool, path, &dst, prog)?;
                Ok(1)
            }
        }
        Container::Zip => {
            prog.set_phase("展开 ZIP…");
            let f = File::open(path)?;
            let mut ar =
                zip::ZipArchive::new(BufReader::with_capacity(1 << 20, f)).context("ZIP 归档损坏")?;
            let layout = zip_layout(&mut ar);
            let target = target_for(out_dir, &layout, path);
            *top = top_dir(out_dir, &layout, &target);
            let _ = unzip(&mut ar, &target, password, prog, conflicts)?;
            prog.add_done(fs::metadata(path).map(|m| m.len()).unwrap_or(0));
            Ok(count_files(&target))
        }
        Container::Stream => match det.algo {
            None if det.is_tar => {
                let layout = tar_layout(path);
                let target = target_for(out_dir, &layout, path);
                *top = top_dir(out_dir, &layout, &target);
                unpack_tar(path, &target, prog, conflicts)
            }
            Some(algo) => {
                let f = File::open(path)?;
                let mut dec = wrap_decoder(algo, BufReader::with_capacity(1 << 20, f))?;
                let tmp = temp_file("stream");
                let mut w = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
                copy_progress(&mut dec, &mut w, prog)?;
                w.flush()?;
                drop(w);
                if is_tar_file(&tmp) {
                    let layout = tar_layout(&tmp);
                    let target = target_for(out_dir, &layout, path);
                    *top = top_dir(out_dir, &layout, &target);
                    let n = unpack_tar(&tmp, &target, prog, conflicts)?;
                    let _ = fs::remove_file(&tmp);
                    Ok(n)
                } else {
                    let Some(dst) = ask_dst(conflicts, prog, out_dir.join(base_stem(path)), false)?
                    else {
                        let _ = fs::remove_file(&tmp);
                        return Ok(0);
                    };
                    fs::rename(&tmp, &dst).or_else(|_| {
                        fs::copy(&tmp, &dst)?;
                        fs::remove_file(&tmp)
                    })?;
                    Ok(1)
                }
            }
            None => bail!("不支持的流压缩格式"),
        },
        Container::Rar => super::rar::extract(path, out_dir, prog, password, conflicts, top),
        Container::Unknown => unreachable!(),
    }
}

fn copy_progress<R: Read, W: Write>(r: &mut R, w: &mut W, prog: &Progress) -> Result<()> {
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if prog.cancelled() {
            bail!("已取消");
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
        prog.add_done(n as u64);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 创建归档
// ---------------------------------------------------------------------------

/// 把多个输入（文件/目录）打包成 tar 临时文件，返回路径
///
/// 自己递归而不是 `Builder::append_dir_all`：只有逐文件走一遍，任务窗口才能
/// 显示「现在压到哪个文件」，打包阶段的字节数也才计得进总进度。
pub fn build_tar(inputs: &[PathBuf], prog: &Progress) -> Result<PathBuf> {
    prog.set_phase("打包 tar…");
    let tmp = temp_file("tar");
    {
        let f = File::create(&tmp)?;
        let mut b = tar::Builder::new(BufWriter::with_capacity(1 << 20, f));
        b.follow_symlinks(false);
        for p in inputs {
            if prog.cancelled() {
                bail!("已取消");
            }
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "data".into());
            if p.is_dir() {
                pack_dir(&mut b, &name, p, prog)?;
            } else {
                let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                let id = prog.push_row(&name, size);
                prog.touch_row(id);
                b.append_path_with_name(p, &name)
                    .with_context(|| format!("打包文件失败：{}", p.display()))?;
                prog.add_done(size);
                prog.set_row(id, RowState::Done, "");
            }
        }
        b.finish()?;
    }
    prog.clear_current();
    Ok(tmp)
}

/// 递归打包一个目录：目录项本身也写进去，空目录才不会在解包时消失。
fn pack_dir<W: std::io::Write>(
    b: &mut tar::Builder<W>,
    name: &str,
    dir: &Path,
    prog: &Progress,
) -> Result<()> {
    b.append_dir(name, dir)
        .with_context(|| format!("打包目录失败：{}", dir.display()))?;
    for entry in fs::read_dir(dir)? {
        if prog.cancelled() {
            bail!("已取消");
        }
        let e = entry?;
        let p = e.path();
        let child = format!("{name}/{}", e.file_name().to_string_lossy());
        let md = fs::symlink_metadata(&p)?;
        if md.is_dir() {
            pack_dir(b, &child, &p, prog)?;
        } else {
            let id = prog.push_row(&child, md.len());
            prog.touch_row(id);
            b.append_path_with_name(&p, &child)
                .with_context(|| format!("打包文件失败：{}", p.display()))?;
            prog.add_done(md.len());
            prog.set_row(id, RowState::Done, "");
        }
    }
    Ok(())
}

/// 用指定算法流式压缩 src -> dst（用于 .tar.*）
pub fn compress_stream_to(
    algo: Algo,
    level: i32,
    threads: usize,
    src: &Path,
    dst: &Path,
    prog: &Progress,
) -> Result<u64> {
    prog.set_phase(&format!("{} 流式编码…", algo.label()));
    let f = File::open(src)?;
    let r = BufReader::with_capacity(1 << 20, f);
    let out = BufWriter::with_capacity(1 << 20, File::create(dst)?);
    let mut enc = super::algo::wrap_encoder(algo, level, threads, out)?;
    let mut r = r;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if prog.cancelled() {
            bail!("已取消");
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        enc.write_all(&buf[..n])?;
        prog.add_done(n as u64);
    }
    enc.flush()?;
    drop(enc);
    Ok(fs::metadata(dst)?.len())
}

/// 创建 ZIP（Deflate，单线程流式；跨平台兼容性最好）。
///
/// `password` 非空时逐条目按 WinZip AES-256 加密；留空则不加密。
/// 选 AES 而不是老的 ZipCrypto：后者已知可被攻破，而且这个库的实现要把整个文件
/// 读进内存才能算头部的校验值。解压侧 `unzip()` 两种都认，自己压的自己能开。
pub fn create_zip(
    inputs: &[PathBuf],
    dst: &Path,
    level: i32,
    prog: &Progress,
    password: Option<&str>,
) -> Result<u64> {
    let pw = password.filter(|s| !s.is_empty());
    prog.set_phase(if pw.is_some() {
        "写入加密 ZIP…"
    } else {
        "写入 ZIP…"
    });
    let f = File::create(dst)?;
    let mut zw = zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, f));
    let base: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(level as i64))
        .large_file(true);

    // 加密与否是两种具体类型（加密选项借用了密码字符串的生命周期），
    // 所以在这里分叉，后面的递归共用同一套函数。
    if let Some(pw) = pw {
        let opt = base.with_aes_encryption(zip::AesMode::Aes256, pw);
        zip_all(&mut zw, inputs, opt, prog)?;
    } else {
        zip_all(&mut zw, inputs, base, prog)?;
    }
    zw.finish()?;
    Ok(fs::metadata(dst)?.len())
}

fn zip_all<W: Write + Seek>(
    zw: &mut zip::ZipWriter<W>,
    inputs: &[PathBuf],
    opt: zip::write::FileOptions<'_, ()>,
    prog: &Progress,
) -> Result<()> {
    for p in inputs {
        if p.is_dir() {
            add_zip_dir(zw, p, p, opt, prog)?;
        } else {
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            add_zip_file(zw, p, &name, opt, prog)?;
        }
    }
    Ok(())
}

fn add_zip_dir<W: Write + Seek>(
    zw: &mut zip::ZipWriter<W>,
    root: &Path,
    dir: &Path,
    opt: zip::write::FileOptions<'_, ()>,
    prog: &Progress,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let e = entry?;
        let p = e.path();
        if p.is_dir() {
            add_zip_dir(zw, root, &p, opt, prog)?;
        } else {
            let rel = p
                .strip_prefix(root.parent().unwrap_or(root))
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            add_zip_file(zw, &p, &rel, opt, prog)?;
        }
    }
    Ok(())
}

fn add_zip_file<W: Write + Seek>(
    zw: &mut zip::ZipWriter<W>,
    path: &Path,
    name: &str,
    opt: zip::write::FileOptions<'_, ()>,
    prog: &Progress,
) -> Result<()> {
    if prog.cancelled() {
        bail!("已取消");
    }
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let id = prog.push_row(name, size);
    prog.touch_row(id);
    let r = (|| -> Result<()> {
        zw.start_file(name, opt)?;
        let mut f = File::open(path)?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n])?;
            prog.add_done(n as u64);
        }
        Ok(())
    })();
    match &r {
        Ok(()) => prog.set_row(id, RowState::Done, ""),
        Err(e) => prog.set_row(id, RowState::Failed, &format!("{e:#}")),
    }
    r
}
