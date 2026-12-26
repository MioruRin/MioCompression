//! Archive browsing, search, export and transactional writeback.
use crate::{
    background,
    engine::{
        archive, fsutil,
        rewrite::Change,
        transfer::{prepare, Transfer},
        ConflictAct, Conflicts, Progress,
    },
    preview, Wake,
};
use std::{
    path::{Path, PathBuf},
    sync::{mpsc::Receiver, Arc},
};
pub const SEARCH_CAP: usize = 2000;
const SEARCH_PAGES: usize = 20000;
type Nested = Result<(tempfile::TempDir, PathBuf), String>;
/// 在同一目录创建备份，复制成功后再替换旧备份。
fn backup_archive(path: &std::path::Path) -> anyhow::Result<()> {
    use crate::engine::{fsutil::TempFile, space};
    let mut bak = path.as_os_str().to_os_string();
    bak.push(".bak");
    let dest = PathBuf::from(bak);
    let dir = dest.parent().unwrap_or(std::path::Path::new("."));
    space::ensure(dir, std::fs::metadata(path)?.len(), "归档备份目录")?;
    let tmp = TempFile::beside(&dest);
    std::fs::copy(path, tmp.path())?;
    tmp.commit(&dest)?;
    Ok(())
}

#[test]
fn backup_failure_leaves_source_and_existing_destination_intact() {
    let dir = std::env::temp_dir().join(format!("mio-bak-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let src = dir.join("test.7z");
    let bak = dir.join("test.7z.bak");
    std::fs::write(&src, b"archive").unwrap();
    std::fs::create_dir(&bak).unwrap();
    assert!(backup_archive(&src).is_err());
    assert!(bak.is_dir());
    assert_eq!(std::fs::read(&src).unwrap(), b"archive");
    std::fs::remove_dir(&bak).unwrap();
    backup_archive(&src).unwrap();
    assert_eq!(std::fs::read(&bak).unwrap(), b"archive");
    std::fs::remove_dir_all(dir).unwrap();
}

pub fn rename_target(from: &str, text: &str) -> Option<String> {
    let name = text.trim();
    if name.is_empty()
        || name.ends_with('.')
        || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || name.chars().any(char::is_control)
    {
        return None;
    }
    let dir = from.rfind('/').map_or("", |i| &from[..=i]);
    Some(format!("{dir}{name}"))
}
#[test]
fn archive_rename_never_changes_parent_or_accepts_an_invalid_leaf() {
    let old = "folder/sub/old";
    for bad in ["", "..", "x/y", "x\\y", "file.", "c:file", "a\nb"] {
        assert_eq!(rename_target(old, bad), None);
    }
    assert_eq!(
        rename_target(old, "  你好.txt  ").as_deref(),
        Some("folder/sub/你好.txt")
    );
    assert_eq!(rename_target(old, "old").as_deref(), Some(old));
}

pub fn writable(path: &Path) -> Result<(), String> {
    if archive::volume_set(path).is_some() {
        return Err("分卷归档暂不支持应用改动，请先合并成一卷".into());
    }
    if !path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("zip") || s.eq_ignore_ascii_case("7z"))
    {
        return Err("这种格式暂不支持应用改动（当前支持 ZIP / 7z）".into());
    }
    if !path.metadata().is_ok_and(|m| !m.permissions().readonly()) {
        return Err("归档只读或无法访问".into());
    }
    Ok(())
}
pub fn apply(
    path: PathBuf,
    changes: Vec<Change>,
    password: Option<String>,
    backup: bool,
    wake: Wake,
) -> Receiver<Result<String, String>> {
    background(wake, move || {
        writable(&path)?;
        if changes.is_empty() {
            return Err("没有待应用的改动".into());
        }
        if backup {
            backup_archive(&path).map_err(|e| format!("未能创建备份，已停止写回：{e:#}"))?
        }
        crate::engine::rewrite::apply(&path, &changes, password.as_deref(), &Progress::new())
            .map_err(|e| format!("{e:#}"))
    })
}
pub fn open_file(
    path: PathBuf,
    name: String,
    pw: String,
    files: Arc<dyn mio_file_ports::FileManager>,
    wake: Wake,
) -> Receiver<Result<String, String>> {
    background(wake, move || {
        let rel = fsutil::safe_rel(Path::new(&name)).ok_or("无效的归档路径")?;
        let dest = std::env::temp_dir().join("MioCompression").join("preview");
        archive::extract_entries(
            &path,
            &dest,
            std::slice::from_ref(&name),
            (!pw.is_empty()).then_some(pw.as_str()),
            &Progress::new(),
            &Conflicts::with_policy(ConflictAct::Overwrite),
        )
        .map_err(|e| format!("{e:#}"))?;
        let target = dest.join(rel);
        if !target.is_file()
            || !target
                .canonicalize()
                .is_ok_and(|p| dest.canonicalize().is_ok_and(|root| p.starts_with(root)))
        {
            return Err("无法定位预览文件".into());
        }
        files
            .open(&target)
            .map(|_| format!("已用默认程序打开 {}", preview::base_of(&name)))
            .map_err(|e| format!("无法打开文件：{e}"))
    })
}
pub fn nested(path: PathBuf, name: String, pw: String, wake: Wake) -> Receiver<Nested> {
    background(wake, move || extract(path, name, pw))
}
fn extract(path: PathBuf, name: String, pw: String) -> Nested {
    let rel = fsutil::safe_rel(std::path::Path::new(&name)).ok_or("无效的归档路径")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    archive::extract_entries(
        &path,
        dir.path(),
        &[name],
        (!pw.is_empty()).then_some(pw.as_str()),
        &Progress::new(),
        &Conflicts::with_policy(ConflictAct::Skip),
    )
    .map_err(|e| format!("{e:#}"))?;
    let file = dir.path().join(rel);
    if !file.is_file()
        || !file.canonicalize().is_ok_and(|p| {
            dir.path()
                .canonicalize()
                .is_ok_and(|root| p.starts_with(root))
        })
    {
        return Err("无法定位内层归档".into());
    }
    Ok((dir, file))
}
#[test]
fn nested_zip() {
    use std::io::{Cursor, Write};
    fn zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
        z.finish().unwrap().into_inner()
    }
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("outer.zip");
    let inner = zip("data.txt", b"test");
    std::fs::write(&path, zip("sub/in.zip", &inner)).unwrap();
    let (dir, file) = extract(path, "sub/in.zip".into(), String::new()).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), inner);
    drop(dir);
    assert!(!file.exists());
}

pub fn page(
    path: PathBuf,
    dir: String,
    offset: usize,
    pw: Option<String>,
    wake: Wake,
) -> Receiver<preview::DirMsg> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _notify = crate::Notify(wake);
        preview::load_dir(path, dir, offset, pw, tx)
    });
    rx
}
pub fn listing(path: PathBuf, pw: Option<String>, wake: Wake) -> Receiver<preview::LoadMsg> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _notify = crate::Notify(wake);
        preview::load_stream(path, pw, tx)
    });
    rx
}
pub fn peek(
    path: Option<PathBuf>,
    pw: String,
    item: preview::Item,
    wake: Wake,
) -> Receiver<preview::Peek> {
    background(wake, move || match path {
        Some(path) => preview::peek::read(&path, &item, (!pw.is_empty()).then_some(pw.as_str())),
        None => preview::Peek::Meta,
    })
}
pub fn search(
    path: PathBuf,
    pw: Option<String>,
    query: String,
    token: std::sync::Weak<()>,
    filters: Filters,
    wake: Wake,
) -> Receiver<Vec<preview::Item>> {
    background(wake, move || {
        let mut hits = Vec::new();
        scan(path, pw, &query, token, |it| filters.push(&mut hits, it));
        filters.finish(&mut hits);
        hits
    })
}
pub fn extensions(
    path: PathBuf,
    pw: Option<String>,
    token: std::sync::Weak<()>,
    wake: Wake,
) -> Receiver<(Vec<String>, bool)> {
    background(wake, move || {
        let mut names = std::collections::BTreeSet::new();
        let complete = scan(path, pw, "", token, |item| {
            names.insert(suffix(&item.name).to_lowercase());
        });
        (names.into_iter().collect(), complete)
    })
}
pub fn scan(
    path: PathBuf,
    pw: Option<String>,
    q: &str,
    token: std::sync::Weak<()>,
    mut visit: impl FnMut(preview::Item),
) -> bool {
    if preview::visit_zip_if_supported(&path, (!q.is_empty()).then_some(q), |item| {
        if !item.is_dir {
            visit(item);
        }
        token.strong_count() > 0
    }) {
        return true;
    }
    let mut queue = vec![String::new()];
    let mut pages = 0;
    let mut complete = true;
    while let Some(dir) = queue.pop() {
        let mut offset = 0;
        loop {
            if pages >= SEARCH_PAGES || token.strong_count() == 0 {
                return false;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            preview::load_dir(path.clone(), dir.clone(), offset, pw.clone(), tx);
            let Ok(preview::DirMsg::Page {
                items,
                subdirs,
                more,
                ..
            }) = rx.recv()
            else {
                complete = false;
                break;
            };
            if offset == 0 {
                queue.extend(subdirs);
            }
            let n = items.len();
            for item in items {
                if !item.is_dir
                    && (q.is_empty() || preview::base_of(&item.name).to_lowercase().contains(q))
                {
                    visit(item);
                }
            }
            pages += 1;
            if !more || n == 0 {
                break;
            }
            offset += n;
        }
    }
    complete
}

#[derive(Clone, Default, PartialEq)]
pub struct Filters {
    pub min: u32,
    pub max: u32,
    pub days: u32,
    pub ext: String,
    pub order: usize,
    pub reverse: bool,
}
fn suffix(s: &str) -> &str {
    preview::base_of(s)
        .rsplit_once('.')
        .map_or("", |(_, ext)| ext)
}
impl Filters {
    pub fn sort_column(&mut self, column: usize) {
        self.reverse = if self.order == column {
            !self.reverse
        } else {
            matches!(column, 1 | 2)
        };
        self.order = column;
    }

    pub fn active(&self) -> bool {
        self.min + self.max + self.days > 0
            || !self.ext.is_empty()
            || self.order != 0
            || self.reverse
    }
}
impl Filters {
    pub fn push(&self, hits: &mut Vec<preview::Item>, it: preview::Item) {
        if it.is_dir
            || it.size < u64::from(self.min) << 20
            || (self.max != 0 && it.size > u64::from(self.max) << 20)
        {
            return;
        }
        let ext = self.ext.trim().trim_start_matches('.');
        if !self.ext.is_empty() && suffix(&it.name).to_lowercase() != ext.to_lowercase() {
            return;
        }
        if self.days != 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            if it
                .mtime
                .is_none_or(|t| t < now - i64::from(self.days) * 86400)
            {
                return;
            }
        }
        hits.push(it);
        if hits.len() >= SEARCH_CAP * 2 {
            self.finish(hits)
        }
    }
    pub fn finish(&self, hits: &mut Vec<preview::Item>) {
        hits.sort_by(|a, b| {
            let c = match self.order {
                1 => a.size.cmp(&b.size),
                2 => a.mtime.cmp(&b.mtime),
                3 => suffix(&a.name)
                    .to_lowercase()
                    .cmp(&suffix(&b.name).to_lowercase()),
                _ => a.name.cmp(&b.name),
            };
            (if self.reverse { c.reverse() } else { c }).then(a.name.cmp(&b.name))
        });
        hits.truncate(SEARCH_CAP)
    }
}
pub struct Pending {
    progress: std::sync::Arc<Progress>,
    rx: Receiver<Result<Transfer, String>>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

impl Pending {
    pub fn start(path: PathBuf, files: Vec<String>, pw: Option<String>, wake: Wake) -> Self {
        let progress = Progress::new();
        let worker = progress.clone();
        let rx = background(wake, move || {
            prepare(&path, &files, pw.as_deref(), &worker).map_err(|e| format!("拖出失败：{e:#}"))
        });
        Self { progress, rx }
    }
    pub fn poll(&self) -> Option<Result<Transfer, String>> {
        match self.rx.try_recv() {
            Ok(value) => Some(value),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("拖出失败：后台任务中断".into())),
        }
    }
}
#[test]
fn leaving_the_source_session_cancels_the_worker() {
    let (_, rx) = std::sync::mpsc::channel();
    let progress = Progress::new();
    let task = Pending {
        rx,
        progress: progress.clone(),
    };
    drop(task);
    assert!(progress.cancelled());
}

fn same_target(a: &Change, b: &Change) -> bool {
    match (a, b) {
        (Change::Delete(x), Change::Delete(y)) => x == y,
        (Change::Rename { from: x, .. }, Change::Rename { from: y, .. }) => x == y,
        (Change::Add { dest: x, .. }, Change::Add { dest: y, .. }) => x == y,
        _ => false,
    }
}

#[derive(Default)]
pub struct Staging(Vec<Change>);
impl Staging {
    pub fn items(&self) -> &[Change] {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn clear(&mut self) {
        self.0.clear()
    }
    pub fn stage(&mut self, c: Change) {
        self.0.retain(|x| !same_target(x, &c));
        self.0.push(c)
    }
    pub fn add(&mut self, dir: &str, files: Vec<PathBuf>) -> usize {
        let mut count = 0;
        for src in files {
            let Some(base) = src.file_name().map(|s| s.to_string_lossy().to_string()) else {
                continue;
            };
            if base.is_empty() {
                continue;
            }
            let dest = if dir.is_empty() {
                base
            } else {
                format!("{dir}/{base}")
            };
            count += 1;
            self.stage(Change::Add { src, dest });
        }

        count
    }
    pub fn mark(&self, name: &str) -> Option<&'static str> {
        for c in self.items() {
            match c {
                Change::Delete(n) if crate::engine::rewrite::hit(n, name) => return Some("待删除"),
                Change::Rename { from, .. } if crate::engine::rewrite::hit(from, name) => {
                    return Some("已改名")
                }
                _ => {}
            }
        }
        None
    }
}
#[test]
fn restaging_keeps_a_single_change_per_target() {
    let mut s = Staging::default();
    assert_eq!(
        s.add("folder", vec!["one/a.txt".into(), "two/a.txt".into()]),
        2
    );
    assert!(
        matches!(s.items(),[Change::Add{src,dest}]if dest=="folder/a.txt"&&src.ends_with("two/a.txt"))
    );
    s.stage(Change::Delete("sub".into()));
    assert!(s.mark("sub/file").is_some());
    s.clear();
    assert!(s.is_empty());
}

#[test]
fn writeback_uses_a_backup_and_respects_io_failure() {
    use std::{fs, io::Write, time::Duration};
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("test.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(&p).unwrap());
    z.start_file("old.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"sample").unwrap();
    drop(z.finish().unwrap());
    let original = fs::read(&p).unwrap();
    let change = Change::Rename {
        from: "old.txt".to_owned(),
        to: "new.txt".to_owned(),
    };
    let save = || {
        apply(p.clone(), vec![change.clone()], None, true, Arc::new(|| {}))
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
    };
    let bak = d.path().join("test.zip.bak");
    fs::create_dir(&bak).unwrap();
    assert!(save().is_err());
    assert_eq!(fs::read(&p).unwrap(), original);
    fs::remove_dir(&bak).unwrap();
    assert!(save().is_ok());
    assert_eq!(fs::read(bak).unwrap(), original);
    let mut archive = zip::ZipArchive::new(fs::File::open(p).unwrap()).unwrap();
    assert!(archive.by_name("old.txt").is_err());
    assert!(archive.by_name("new.txt").is_ok());
}
