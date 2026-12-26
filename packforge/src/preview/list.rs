//! 各格式的目录读取。全部只读头部，不解压载荷。
//!
//! 目录按批流式返回：ZIP 中央目录、RAR / 7z 头部都是顺序结构，
//! 读一条发一条不会比读完再发慢，但界面能立刻开始显示。

use std::path::Path;
use std::sync::mpsc::Sender;

use super::{from_dos, from_filetime, DirMsg, Item, LoadMsg, CAP, PAGE};
use crate::engine::algo::Algo;
use crate::widgets;

/// 每批多少条。太小会刷屏，太大又变成「等半天才出现」。
pub const BATCH: usize = 2000;

/// 归档内名字统一成 `/` 分隔、目录去掉尾部斜杠。
/// 预览窗按目录分段（`parent_of` / `strip_prefix`）时，`sub/` 和 `sub`
/// 必须表现成同一个东西，否则双击进入的目录和面包屑永远对不上。
fn norm(n: &str) -> String {
    n.replace('\\', "/").trim_end_matches('/').to_string()
}

/// 攒批发送的小漏斗。
struct Emit<'a> {
    tx: &'a Sender<LoadMsg>,
    batch: Vec<Item>,
    files: usize,
    bytes: u64,
    kept: usize,
    truncated: bool,
    dead: bool,
}

impl<'a> Emit<'a> {
    fn new(tx: &'a Sender<LoadMsg>) -> Self {
        Self {
            tx,
            batch: Vec::with_capacity(BATCH),
            files: 0,
            bytes: 0,
            kept: 0,
            truncated: false,
            dead: false,
        }
    }

    fn add(&mut self, it: Item) {
        if !it.is_dir {
            self.files += 1;
            self.bytes += it.size;
        }
        if self.kept < CAP {
            self.batch.push(it);
            self.kept += 1;
        } else {
            self.truncated = true;
        }
        if self.batch.len() >= BATCH {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.batch.is_empty() || self.dead {
            return;
        }
        let items = std::mem::take(&mut self.batch);
        if self
            .tx
            .send(LoadMsg::Items {
                items,
                files: self.files,
                bytes: self.bytes,
            })
            .is_err()
        {
            self.dead = true;
        }
    }

    fn alive(&self) -> bool {
        !self.dead
    }

    fn finish(mut self) {
        self.flush();
        if !self.dead {
            let _ = self.tx.send(LoadMsg::Done {
                files: self.files,
                bytes: self.bytes,
                truncated: self.truncated,
            });
        }
    }
}

pub fn zip_stream(path: &Path, tx: &Sender<LoadMsg>) {
    let mut out = Emit::new(tx);
    match visit_zip(path, None, |item| {
        out.add(item);
        out.alive()
    }) {
        Ok(()) => out.finish(),
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("读取 ZIP 失败：{e}")));
        }
    }
}

/// Search only the central directory, opening local headers for matching files.
pub(super) fn visit_zip(
    path: &Path,
    query: Option<&str>,
    mut visit: impl FnMut(Item) -> bool,
) -> zip::result::ZipResult<()> {
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut ar = zip::ZipArchive::new(file)?;
    for i in 0..ar.len() {
        if let Some(q) = query {
            let name = ar.name_for_index(i).unwrap_or_default();
            let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
            if !base.to_lowercase().contains(q) {
                continue;
            }
        }
        let Ok(e) = ar.by_index_raw(i) else { continue };
        let is_dir = e.is_dir();
        let item = Item {
            index: i,
            name: norm(e.name()),
            is_dir,
            size: e.size(),
            // ZIP 存的是本地挂钟：按同一套「本地挂钟 → Unix」口径折算
            mtime: e.last_modified().map(|d| {
                super::from_wall(
                    d.year() as i64,
                    d.month() as i64,
                    d.day() as i64,
                    d.hour() as i64,
                    d.minute() as i64,
                    d.second() as i64,
                )
            }),
        };
        if !visit(item) {
            break;
        }
    }
    Ok(())
}

pub fn rar_stream(path: &Path, tx: &Sender<LoadMsg>) {
    let listing = match unrar::Archive::new(path).open_for_listing() {
        Ok(l) => l,
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("不是有效的 RAR：{e}")));
            return;
        }
    };
    let mut out = Emit::new(tx);
    for (i, e) in listing.flatten().enumerate() {
        if !out.alive() {
            return;
        }
        let is_dir = e.is_directory();
        out.add(Item {
            index: i,
            name: norm(&e.filename.to_string_lossy()),
            is_dir,
            size: e.unpacked_size,
            mtime: (e.file_time > 0)
                .then(|| from_dos((e.file_time >> 16) as u16, (e.file_time & 0xFFFF) as u16)),
        });
    }
    out.finish();
}

pub fn sevenz_stream(path: &Path, password: Option<&str>, tx: &Sender<LoadMsg>) {
    // 头部被加密时先尝试已有密码；没有密码或密码不对都回 Locked，让窗口给出输入框
    let reader = match crate::engine::sevenz::open(
        path,
        sevenz_rust2::Password::from(password.unwrap_or("")),
    ) {
        Ok(r) => r,
        Err(sevenz_rust2::Error::PasswordRequired) => {
            let _ = tx.send(LoadMsg::Locked { wrong: false });
            return;
        }
        Err(sevenz_rust2::Error::MaybeBadPassword(_)) => {
            let _ = tx.send(LoadMsg::Locked { wrong: true });
            return;
        }
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("不是有效的 7z：{e}")));
            return;
        }
    };
    let arc = reader.archive();
    let mut out = Emit::new(tx);
    for (i, f) in arc.files.iter().enumerate() {
        if !out.alive() {
            return;
        }
        let is_dir = f.is_directory();
        out.add(Item {
            index: i,
            name: norm(&f.name),
            is_dir,
            size: f.size(),
            mtime: f
                .has_last_modified_date
                .then(|| from_filetime(u64::from(f.last_modified_date))),
        });
    }
    out.finish();
}

pub fn csa_stream(path: &Path, tx: &Sender<LoadMsg>) {
    match crate::engine::csa::peek(path) {
        Ok((info, _blocks)) => {
            let mb = info.block_size as f64 / 1048576.0;
            let _ = tx.send(LoadMsg::Info {
                lines: vec![
                    ("算法".into(), info.algo.label().to_string()),
                    (
                        "结构".into(),
                        if info.is_tar() {
                            "tar 归档 + 分块压缩".to_string()
                        } else {
                            "单文件 + 分块压缩".to_string()
                        },
                    ),
                    (
                        "分块".into(),
                        format!("{} 块 · 每块 {:.0} MB", info.block_count, mb.max(1.0)),
                    ),
                    ("原始体积".into(), widgets::human_bytes(info.orig_size)),
                    (
                        "完整性校验".into(),
                        if info.hash.is_some() {
                            "BLAKE3 已启用".to_string()
                        } else {
                            "无".to_string()
                        },
                    ),
                ],
                note: "分块容器没有逐文件目录，条目会在解压时展开。".to_string(),
            });
        }
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("读不出容器信息：{e}")));
        }
    }
}

/// 单层压缩流（.tar.gz / .zst / .gz…）：没有独立目录，只能给格式说明。
pub fn stream_msg(path: &Path, algo: Option<Algo>, is_tar: bool, tx: &Sender<LoadMsg>) {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let fmt = match (is_tar, algo) {
        (true, Some(a)) => format!("tar 归档 · {} 流", a.label()),
        (true, None) => "tar 归档".to_string(),
        (false, Some(a)) => format!("{} 压缩流", a.label()),
        (false, None) => "单层压缩流".to_string(),
    };
    let _ = tx.send(LoadMsg::Info {
        lines: vec![("格式".into(), fmt), ("文件".into(), name)],
        note: if is_tar {
            "tar 是流格式：要先解一层才能列出条目，这里只给格式信息。".into()
        } else {
            "这类格式没有独立的文件目录：解压后得到单个文件。".into()
        },
    });
}

/// 原生引擎列目录（ISO / CAB / LZH 等）：一次拿全表再按批发。
/// 这些格式没有独立的头部读取接口，但条目数通常不大，整表读完成本可接受。
pub fn native_stream(path: &Path, tx: &Sender<LoadMsg>) {
    native_stream_pw(path, None, tx);
}

pub fn native_stream_pw(path: &Path, password: Option<&str>, tx: &Sender<LoadMsg>) {
    let entries = match crate::engine::native::list_entries(path, password) {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("读取归档失败：{e}")));
            return;
        }
    };
    let mut out = Emit::new(tx);
    for (i, e) in entries.iter().enumerate() {
        out.add(Item {
            index: i,
            name: norm(&e.path),
            is_dir: e.is_dir,
            size: e.size,
            mtime: None,
        });
    }
    out.finish();
}

pub fn native_dir(path: &Path, dir: &str, offset: usize, tx: &Sender<DirMsg>) {
    native_dir_pw(path, dir, offset, None, tx);
}

pub fn native_dir_pw(
    path: &Path,
    dir: &str,
    offset: usize,
    password: Option<&str>,
    tx: &Sender<DirMsg>,
) {
    match crate::engine::native::list_entries(path, password) {
        Ok(entries) => scan_dir(
            entries
                .into_iter()
                .enumerate()
                .map(|(i, e)| (i, norm(&e.path), e.is_dir, e.size, None)),
            dir,
            offset,
            tx,
        ),
        Err(e) => {
            let _ = tx.send(DirMsg::Failed(format!("读取归档失败：{e}")));
        }
    }
}

// ---------------------------------------------------------------------------
// 按目录分页：每次只带走当前目录的一页文件
// ---------------------------------------------------------------------------

/// 侧栏最多记住多少个目录名。极端归档（几十万个目录）下也不能把内存吃满。
const DIRS_CAP: usize = 20_000;

fn scan_dir<I>(entries: I, dir: &str, offset: usize, tx: &Sender<DirMsg>)
where
    I: IntoIterator<Item = (usize, String, bool, u64, Option<i64>)>,
{
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    let mut page: Vec<Item> = Vec::new();
    let mut subdirs: Vec<String> = Vec::new();
    let mut sub_seen = std::collections::HashSet::new();
    let mut all: Vec<String> = Vec::new();
    let mut all_seen = std::collections::HashSet::new();
    let (mut files, mut bytes) = (0usize, 0u64);

    for (index, name, is_dir, size, mtime) in entries {
        if name.is_empty() {
            continue;
        }
        // 侧栏要的是整棵目录树：每个条目的所有祖先都收进来（只存目录名，很便宜）
        if offset == 0 {
            let mut end = name.len();
            while let Some(i) = name[..end].rfind('/') {
                let d = &name[..i];
                if d.is_empty() {
                    break;
                }
                if all.len() < DIRS_CAP && all_seen.insert(d.to_string()) {
                    all.push(d.to_string());
                }
                end = i;
            }
            if is_dir && all.len() < DIRS_CAP && all_seen.insert(name.clone()) {
                all.push(name.clone());
            }
        }

        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        if let Some(j) = rest.find('/') {
            // 更深层的条目说明这里有一个子目录（归档常常不存显式目录项）
            let sd = format!("{prefix}{}", &rest[..j]);
            if sub_seen.insert(sd.clone()) {
                subdirs.push(sd);
            }
        } else if is_dir {
            if sub_seen.insert(name.clone()) {
                subdirs.push(name.clone());
            }
        } else {
            files += 1;
            bytes += size;
            if files > offset && page.len() < PAGE {
                page.push(Item {
                    index,
                    name: name.clone(),
                    is_dir: false,
                    size,
                    mtime,
                });
            }
        }
    }

    subdirs.sort_by_key(|s| s.to_lowercase());
    if offset == 0 {
        all.sort_by_key(|d| (d.matches('/').count(), d.to_lowercase()));
    }
    let more = files > offset + page.len();
    let _ = tx.send(DirMsg::Page {
        dir: dir.to_string(),
        offset,
        items: page,
        subdirs,
        all_dirs: if offset == 0 { all } else { Vec::new() },
        files,
        bytes,
        more,
    });
}

pub fn zip_dir(path: &Path, dir: &str, offset: usize, tx: &Sender<DirMsg>) {
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            let _ = tx.send(DirMsg::Failed(format!("打不开：{e}")));
            return;
        }
    };
    let mut ar = match zip::ZipArchive::new(std::io::BufReader::new(f)) {
        Ok(a) => a,
        Err(e) => {
            let detail = match e {
                zip::result::ZipError::InvalidArchive(_) => {
                    "未能读取 ZIP 目录，请检查文件是否完整或缺少分卷。".to_owned()
                }
                other => format!("读取 ZIP 失败：{other}"),
            };
            let _ = tx.send(DirMsg::Failed(detail));
            return;
        }
    };
    let len = ar.len();
    let entries = (0..len).filter_map(|i| {
        let e = ar.by_index_raw(i).ok()?;
        let is_dir = e.is_dir();
        let name = norm(e.name());
        let size = e.size();
        let mtime = e.last_modified().map(|d| {
            super::from_wall(
                d.year() as i64,
                d.month() as i64,
                d.day() as i64,
                d.hour() as i64,
                d.minute() as i64,
                d.second() as i64,
            )
        });
        Some((i, name, is_dir, size, mtime))
    });
    scan_dir(entries, dir, offset, tx);
}

pub fn rar_dir(path: &Path, dir: &str, offset: usize, tx: &Sender<DirMsg>) {
    let listing = match unrar::Archive::new(path).open_for_listing() {
        Ok(l) => l,
        Err(e) => {
            let _ = tx.send(DirMsg::Failed(format!("不是有效的 RAR：{e}")));
            return;
        }
    };
    let entries = listing.flatten().enumerate().map(|(i, e)| {
        let mtime = (e.file_time > 0)
            .then(|| from_dos((e.file_time >> 16) as u16, (e.file_time & 0xFFFF) as u16));
        (
            i,
            norm(&e.filename.to_string_lossy()),
            e.is_directory(),
            e.unpacked_size,
            mtime,
        )
    });
    scan_dir(entries, dir, offset, tx);
}

pub fn sevenz_dir(
    path: &Path,
    dir: &str,
    offset: usize,
    password: Option<&str>,
    tx: &Sender<DirMsg>,
) {
    let reader = match crate::engine::sevenz::open(
        path,
        sevenz_rust2::Password::from(password.unwrap_or("")),
    ) {
        Ok(r) => r,
        Err(sevenz_rust2::Error::PasswordRequired) => {
            let _ = tx.send(DirMsg::Locked { wrong: false });
            return;
        }
        Err(sevenz_rust2::Error::MaybeBadPassword(_)) => {
            let _ = tx.send(DirMsg::Locked { wrong: true });
            return;
        }
        Err(e) => {
            let _ = tx.send(DirMsg::Failed(format!("不是有效的 7z：{e}")));
            return;
        }
    };
    let arc = reader.archive();
    let entries = arc.files.iter().enumerate().map(|(i, f)| {
        (
            i,
            norm(&f.name),
            f.is_directory(),
            f.size(),
            f.has_last_modified_date
                .then(|| from_filetime(u64::from(f.last_modified_date))),
        )
    });
    scan_dir(entries, dir, offset, tx);
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// 超过一批的归档必须分多条 `Items` 送达，最后给准确的 Done。
    /// 摘要只保留 CAP 项，但 CLI 和搜索必须能读到末尾。
    #[test]
    fn zip_stream_batches_and_totals() {
        let n = CAP + 500;
        let path = std::env::temp_dir().join(format!("mio-pv-stream-{}.zip", std::process::id()));
        {
            let f = std::fs::File::create(&path).unwrap();
            let mut w = zip::ZipWriter::new(f);
            let opt = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for i in 0..n {
                w.start_file(format!("f{i}.bin"), opt).unwrap();
                w.write_all(&[0u8]).unwrap();
            }
            w.finish().unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        zip_stream(&path, &tx);
        drop(tx);

        let (mut batches, mut items, mut files, mut done) = (0usize, 0usize, 0usize, false);
        while let Ok(msg) = rx.try_recv() {
            match msg {
                LoadMsg::Items {
                    items: batch,
                    files: f,
                    ..
                } => {
                    batches += 1;
                    items += batch.len();
                    files = f;
                }
                LoadMsg::Done { files: f, .. } => {
                    done = true;
                    files = f;
                }
                _ => panic!("ZIP 目录不该出现 Info / Failed"),
            }
        }
        assert!(batches >= 2, "只收到 {batches} 批，流式分批没生效");
        assert_eq!(items, CAP);
        let mut count = 0;
        visit_zip(&path, None, |_| {
            count += 1;
            true
        })
        .unwrap();
        assert_eq!(count, n);
        let mut matches = Vec::new();
        visit_zip(&path, Some(&format!("f{}.bin", n - 1)), |item| {
            matches.push(item.index);
            true
        })
        .unwrap();
        assert_eq!(matches, [n - 1]);
        assert_eq!(files, n);
        assert!(done, "没有收到 Done");
        let _ = std::fs::remove_file(path);
    }

    fn make_zip(tag: &str, names: &[&str]) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("mio-pv-dir-{}-{tag}.zip", std::process::id()));
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for name in names {
            w.start_file(*name, opt).unwrap();
            w.write_all(&[7u8]).unwrap();
        }
        w.finish().unwrap();
        path
    }

    fn page(
        path: &std::path::Path,
        dir: &str,
        offset: usize,
    ) -> (Vec<Item>, Vec<String>, Vec<String>, usize, bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        zip_dir(path, dir, offset, &tx);
        drop(tx);
        match rx.try_recv().expect("没有收到目录页") {
            DirMsg::Page {
                items,
                subdirs,
                all_dirs,
                files,
                more,
                ..
            } => (items, subdirs, all_dirs, files, more),
            _ => panic!("目录页请求不该收到 Info / Failed"),
        }
    }

    /// 根目录文件超过一页时只回 PAGE 条，滚动再取下一页；子目录单独列出。
    #[test]
    fn zip_dir_pages_and_subdirs() {
        let names: Vec<String> = (0..PAGE + 500).map(|i| format!("f{i:04}.bin")).collect();
        let mut refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        refs.push("sub/a.txt");
        refs.push("sub/b.txt");
        refs.push("sub/deep/c.txt");
        let path = make_zip("pages", &refs);

        let (items, subdirs, all, files, more) = page(&path, "", 0);
        assert_eq!(items.len(), PAGE);
        assert_eq!(subdirs, vec!["sub".to_string()]);
        assert_eq!(files, PAGE + 500);
        assert!(more, "第一页之后应该还有");
        assert!(all.contains(&"sub".to_string()));
        assert!(all.contains(&"sub/deep".to_string()));

        let (items, _, _, _, more) = page(&path, "", PAGE);
        assert_eq!(items.len(), 500);
        assert!(!more, "最后一页不该再标 more");

        let (items, subdirs, _, files, more) = page(&path, "sub", 0);
        assert_eq!(items.len(), 2);
        assert_eq!(subdirs, vec!["sub/deep".to_string()]);
        assert_eq!(files, 2);
        assert!(!more);
        let _ = std::fs::remove_file(path);
    }
}
