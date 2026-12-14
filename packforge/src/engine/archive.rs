//! 标准归档格式的识别、创建与解压。
//!
//! 识别采用「魔数优先 + 扩展名兜底」，因此改错扩展名的文件也能正确处理。

use anyhow::{Context, Result};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use super::algo::{wrap_decoder, Algo};
use super::csa;
use super::conflicts::{ask_dst, ConflictAct, ConflictReq, Conflicts};
use super::error::{bail_cancel, check, Fail};
use super::fsutil::{ensure_parent, exists_any, is_real_dir, shorten, TempFile};
use super::progress::{Progress, RowState};
use super::Outcome;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Csa,
    Zip,
    /// RAR（RAR4 / RAR5），只支持解压
    Rar,
    /// 7z，只支持解压
    SevenZ,
    /// 其它由 7z.dll 处理的归档：ISO / CAB / LZH
    Native,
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

/// WinZip 分卷 ZIP：`.z01`…`.zip`（以及 `.zx01`…`.zipx`）。
///
/// 输入任意一卷都返回最后那个带中央目录的卷；7z.dll 从这个文件打开，
/// 再通过 `IArchiveOpenVolumeCallback` 索要前面的卷。不是分卷时返回 `None`。
pub fn winzip_split_zip(path: &Path) -> Option<PathBuf> {
    let ext = ext_lower(path);
    let numbered = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (last_ext, first_ext) = if ext == "zip" {
        ("zip", "z01")
    } else if ext == "zipx" {
        ("zipx", "zx01")
    } else if let Some(rest) = ext.strip_prefix("zx") {
        if !numbered(rest) {
            return None;
        }
        ("zipx", "zx01")
    } else if let Some(rest) = ext.strip_prefix('z') {
        if !numbered(rest) {
            return None;
        }
        ("zip", "z01")
    } else {
        return None;
    };
    let last = if ext == last_ext {
        path.to_path_buf()
    } else {
        path.with_extension(last_ext)
    };
    let first = path.with_extension(first_ext);
    (last.is_file() && first.is_file()).then_some(last)
}

pub fn sniff(path: &Path) -> Result<Detected> {
    // ISO9660 的 "CD001" 在 0x8001，得读到第 32 KiB 才知道
    let b = head(path, 0x8006)?;
    let starts = |m: &[u8]| b.len() >= m.len() && &b[..m.len()] == m;
    let is_tar = b.len() >= 262 && &b[257..262] == b"ustar";

    // WinZip 分卷 ZIP 的字节流分布在多个卷里，标准 ZIP 读取器只能看到最后一卷；
    // 统一交给 7z.dll，由它的卷回调把前面的 `.z01` 接起来。
    if winzip_split_zip(path).is_some() {
        return Ok(Detected {
            container: Container::Native,
            algo: None,
            is_tar: false,
        });
    }

    if starts(csa::MAGIC) {
        return Ok(Detected {
            container: Container::Csa,
            algo: None,
            is_tar: false,
        });
    }
    // 跨卷标记：老 PKZIP / 部分 Windows 压缩文件夹工具会在最前面写 4 字节 `PK\0\0`，
    // 后面才是正常的本地头。标准 ZIP 读取器只认偏移 0，交给原生引擎处理。
    if starts(b"PK\x30\x30\x50\x4b\x03\x04") {
        return Ok(Detected {
            container: Container::Native,
            algo: None,
            is_tar: false,
        });
    }
    if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") || starts(b"PK\x07\x08") {
        return Ok(Detected {
            container: Container::Zip,
            algo: None,
            is_tar: false,
        });
    }
    // RAR5：52 61 72 21 1A 07 01 00；RAR4：52 61 72 21 1A 07 00
    if starts(b"Rar!\x1a\x07") {
        return Ok(Detected {
            container: Container::Rar,
            algo: None,
            is_tar: false,
        });
    }
    // 7z：37 7A BC AF 27 1C
    if starts(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c]) {
        return Ok(Detected {
            container: Container::SevenZ,
            algo: None,
            is_tar: false,
        });
    }
    // 交给原生引擎的其它归档，扩展名只作解释，不参与判定
    let native = || Detected {
        container: Container::Native,
        algo: None,
        is_tar: false,
    };
    // CAB：MSCF
    if starts(b"MSCF") {
        return Ok(native());
    }
    // LZH / LHA：头部从第 3 字节起是 "-lh5-" / "-lz5-" 之类的方法名
    if b.len() >= 5 && (&b[2..5] == b"-lh" || &b[2..5] == b"-lz") {
        return Ok(native());
    }
    // ISO9660：扇区 16 的卷描述符；UDF 是另一套标识，两者都交给原生引擎
    if b.len() >= 0x8006
        && (&b[0x8001..0x8006] == b"CD001"
            || &b[0x8000..0x8006] == b"\x00BEA01"
            || &b[0x8000..0x8006] == b"\x01CD001")
    {
        return Ok(native());
    }
    // CPIO：newc / crc / odc，以及老式二进制头（7-Zip 里写作 C7 71 / 71 C7）
    if starts(b"070701")
        || starts(b"070702")
        || starts(b"070707")
        || starts(&[0xC7, 0x71])
        || starts(&[0x71, 0xC7])
    {
        return Ok(native());
    }
    // RPM：ED AB EE DB
    if starts(&[0xED, 0xAB, 0xEE, 0xDB]) {
        return Ok(native());
    }
    // WIM：MSWIM 加三个 0；SWM / ESD 用同一套头
    if starts(b"MSWIM\0\0\0") {
        return Ok(native());
    }
    // DEB：ar 容器，且第一个成员固定是 debian-binary
    if starts(b"!<arch>\n") && b.len() >= 21 && &b[8..21] == b"debian-binary" {
        return Ok(native());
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
        });
    }

    if is_tar {
        return Ok(Detected {
            container: Container::Stream,
            algo: None,
            is_tar: true,
        });
    }

    // 扩展名兜底：Brotli 无标准魔数，只能看后缀
    let e = ext_lower(path);
    if e == "br" {
        return Ok(Detected {
            container: Container::Stream,
            algo: Some(Algo::Brotli),
            is_tar: false,
        });
    }
    // 字节切分分卷的后续卷（`.002` 起）没有魔数：只要同名的 `.001` 在，就按归档
    // 处理，真正的容器在合并后才知道。漏了这一条，双击 `.002` 会被当成普通文件去压缩。
    if split_set(path).is_some() {
        return Ok(Detected {
            container: Container::SevenZ,
            algo: None,
            is_tar: false,
        });
    }

    Ok(Detected {
        container: Container::Unknown,
        algo: None,
        is_tar: false,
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
        ".txz", ".tzst", ".csa", ".zip", ".rar", ".cbr", ".7z", ".cb7", ".gz", ".xz", ".bz2",
        ".zst", ".lz4", ".br", ".sz", ".deflate", ".iso", ".img", ".cab", ".lzh", ".lha", ".cpio",
        ".deb", ".udeb", ".rpm", ".wim", ".swm", ".esd",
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

/// `.7z.001` / `.001` 这类字节切分分卷合并后的临时文件。
///
/// 合并结果会进进程内缓存（见 [`join_volumes`]），所以 guard 本身不删文件：
/// 由缓存淘汰或退出时统一清理，预览翻页、双击预览才不会每次都重拼一遍。
pub struct VolumeJoin {
    path: PathBuf,
}

impl VolumeJoin {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// 判断是不是 `name.001` / `name.002` 形式的分卷，并按序收集现有卷。
fn split_parts(path: &Path) -> Option<Vec<PathBuf>> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.len() != 3 || !ext.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let dir = path.parent()?;
    let mut parts = Vec::new();
    for i in 1u32..=9999 {
        let p = dir.join(format!("{stem}.{i:03}"));
        if p.is_file() {
            parts.push(p);
        } else {
            break;
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

/// 字节切分分卷的整组卷：`.001` … `.NNN`。给任意一卷，返回从 `.001` 起的全部现有卷；
/// 不是分卷（或 `.001` 不在）返回 `None`。
pub fn split_set(path: &Path) -> Option<Vec<PathBuf>> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.len() != 3 || !ext.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let first = path.with_file_name(format!("{stem}.001"));
    first.is_file().then(|| split_parts(&first)).flatten()
}

/// 一个归档的所有分卷，给界面显示用：`name` 是归档本身的名字（`.zip` / `.001`），
/// `parts` 是整组卷，`format` 是短标签。
///
/// 分卷在磁盘上是好几个文件，但对用户来说就是一个归档——任务窗口只该列一行，
/// 体积也是整组合计。
#[derive(Debug, Clone)]
pub struct VolumeSet {
    pub main: PathBuf,
    pub parts: Vec<PathBuf>,
    pub format: &'static str,
}

impl VolumeSet {
    /// 归档本名（不带卷号），给界面当显示名：`照片.zip`、`备份.7z`
    pub fn label(&self) -> String {
        let name = self.main.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        name.strip_suffix(".001").unwrap_or(&name).to_string()
    }

    /// 类型说明：`ZIP · 分卷 4 卷`
    pub fn kind(&self) -> String {
        format!("{} · 分卷 {} 卷", self.format, self.parts.len())
    }
}

pub fn volume_set(path: &Path) -> Option<VolumeSet> {
    if let Some(last) = winzip_split_zip(path) {
        let mut parts = Vec::new();
        for i in 1..=99u32 {
            let p = last.with_extension(format!("z{i:02}"));
            if p.is_file() {
                parts.push(p);
            } else {
                break;
            }
        }
        parts.push(last.clone());
        return Some(VolumeSet { main: last, parts, format: "ZIP" });
    }
    let parts = split_set(path)?;
    Some(VolumeSet { main: parts[0].clone(), parts, format: "7Z" })
}

/// 把 `.001` / `.002`… 按字节顺序拼回一个临时文件；不是分卷时返回 `None`。
///
/// 7-Zip 的分卷就是归档字节流的顺序切分，拼回去就是一个完整归档，
/// 之后的 7z / ZIP 解析与普通文件完全一致。临时文件保留原基础名（`vol.7z`），
/// 这样解压后的顶层目录名不会变成临时文件名。
pub fn join_volumes(path: &Path, prog: Option<&Progress>) -> Result<Option<VolumeJoin>> {
    let Some(parts) = split_parts(path) else {
        return Ok(None);
    };
    let sig = volume_sig(&parts);
    if let Some(hit) = cache_lookup(&parts[0], &sig) {
        return Ok(Some(VolumeJoin { path: hit }));
    }
    let first_name = parts[0]
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = first_name.strip_suffix(".001").unwrap_or(&first_name);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = volume_cache_root();
    let dir = root.join(format!("{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let merged = dir.join(stem);
    let joined = VolumeJoin {
        path: merged.clone(),
    };

    let total: u64 = parts
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    if let Some(p) = prog {
        p.set_total_floor(p.done() + total);
        p.set_phase("合并分卷…");
    }
    let mut w = BufWriter::with_capacity(1 << 20, File::create(joined.path())?);
    let mut buf = vec![0u8; 1 << 20];
    for part in &parts {
        if let Some(p) = prog {
            check(p)?;
        }
        let mut r = BufReader::with_capacity(1 << 20, File::open(part)?);
        loop {
            if let Some(p) = prog {
                check(p)?;
            }
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            if let Some(p) = prog {
                p.add_done(n as u64);
            }
        }
    }
    w.flush()?;
    if let Some(p) = prog {
        p.clear_current();
    }
    cache_insert(parts[0].clone(), sig, dir, merged);
    Ok(Some(joined))
}

// ---------------------------------------------------------------------------
// 分卷合并缓存：同一组分卷只拼一次，预览翻页 / 双击 / 解压共用
// ---------------------------------------------------------------------------

/// 最多留几份合并结果。每份可能和原分卷一样大，所以不能无限增长。
const VOL_CACHE_MAX: usize = 2;

struct VolCacheEntry {
    first: PathBuf,
    /// 各卷的 (大小, 修改时间)；任何一卷变了就算另一份归档
    sig: Vec<(u64, u128)>,
    dir: PathBuf,
    path: PathBuf,
}

fn volume_cache_root() -> PathBuf {
    std::env::temp_dir().join("MioCompression-vol-cache")
}

fn volume_cache() -> &'static std::sync::Mutex<Vec<VolCacheEntry>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Vec<VolCacheEntry>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

fn volume_sig(parts: &[PathBuf]) -> Vec<(u64, u128)> {
    parts
        .iter()
        .map(|p| {
            let md = fs::metadata(p).ok();
            let len = md.as_ref().map(|m| m.len()).unwrap_or(0);
            let mt = md
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            (len, mt)
        })
        .collect()
}

fn cache_lookup(first: &Path, sig: &[(u64, u128)]) -> Option<PathBuf> {
    let mut q = volume_cache().lock().ok()?;
    let pos = q
        .iter()
        .position(|e| e.first == first && e.sig == sig && e.path.is_file())?;
    let hit = q.remove(pos);
    let path = hit.path.clone();
    q.push(hit); // 最近使用放末尾
    Some(path)
}

fn cache_insert(first: PathBuf, sig: Vec<(u64, u128)>, dir: PathBuf, path: PathBuf) {
    let Ok(mut q) = volume_cache().lock() else {
        return;
    };
    // 同一组卷换了内容：旧合并文件已经没人要，先删掉
    if let Some(pos) = q.iter().position(|e| e.first == first) {
        let old = q.remove(pos);
        let _ = fs::remove_dir_all(&old.dir);
    }
    while q.len() >= VOL_CACHE_MAX {
        let old = q.remove(0);
        let _ = fs::remove_dir_all(&old.dir);
    }
    q.push(VolCacheEntry {
        first,
        sig,
        dir,
        path,
    });
}

/// 退出时清掉本次进程留下的合并文件。
pub fn clear_volume_cache() {
    let Ok(mut q) = volume_cache().lock() else {
        return;
    };
    for e in q.drain(..) {
        let _ = fs::remove_dir_all(&e.dir);
    }
}

/// 启动时清掉异常退出留下的旧目录（超过 24 小时）。
pub fn clean_volume_cache() {
    let root = volume_cache_root();
    let Ok(rd) = fs::read_dir(&root) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for e in rd.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .map(|d| d.as_secs() > 24 * 3600)
            .unwrap_or(false);
        if old {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

pub fn unique_path(p: PathBuf) -> PathBuf {    if !p.exists() {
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

// ---------------------------------------------------------------------------
// 布局：解到哪个目录
// ---------------------------------------------------------------------------

#[derive(PartialEq, Eq, Clone, Debug)]
pub(crate) enum Layout {
    /// 归档内已含统一顶级目录（如 input/a.txt），携带该目录的名字
    Root(String),
    /// 只有一个顶层文件（如 a.txt）
    Single,
    /// 多个平铺条目（a.txt + b.txt），需要建子目录避免污染
    Loose,
}

/// 统一的内部结构判定：tar / zip / rar / 7z 共用同一套规则。
///
/// 入参为 `(路径字符串, 是否目录)`，目录条目会被忽略。
/// 只有「所有文件都在同一个顶层目录下」才算 [`Layout::Root`]；
/// 顶层名字既是文件又是目录的畸形归档按 [`Layout::Loose`] 处理。
pub(crate) fn layout_of<I>(entries: I) -> Layout
where
    I: IntoIterator<Item = (String, bool)>,
{
    let mut root: Option<String> = None;
    let mut has_child = false;
    let mut root_is_file = false;
    let mut files = 0usize;

    for (name, is_dir) in entries {
        if is_dir {
            continue;
        }
        files += 1;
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
            Some(_) => return Layout::Loose,
        }
        if comps.len() == 1 {
            root_is_file = true;
        } else {
            has_child = true;
        }
    }

    if let Some(root) = root {
        if has_child && !root_is_file {
            return Layout::Root(root);
        }
    }
    if files == 1 {
        Layout::Single
    } else {
        Layout::Loose
    }
}

/// tar 是流格式，判布局必须先解一遍头，所以只看前 1024 个条目——
/// 足以判定结构，又不为超大归档付出全量解压代价。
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

/// ZIP 的中央目录本身就是全量清单，直接全量扫描：前 N 个条目恰好都在
/// 同一目录、后面才冒出平铺文件的大归档，截断判定会把它误判成 Root。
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
pub(crate) fn target_for(out_dir: &Path, layout: &Layout, archive: &Path, route:super::conflicts::Route) -> PathBuf {
    if route!=super::conflicts::Route::Smart{return out_dir.to_path_buf();}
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

// ---------------------------------------------------------------------------
// 解压
// ---------------------------------------------------------------------------

/// 逐条目解包 tar：自己遍历而不是 `Archive::unpack`，
/// 因为只有逐条目才能对同名文件询问覆盖 / 跳过，并顺带报进度。
fn unpack_tar(
    tar_path: &Path,
    out_dir: &Path,
    prog: &Progress,
    conflicts: &Conflicts,
) -> Result<Outcome> {
    prog.set_phase("解包 tar 归档…");
    // tar 的体积就是解出来的体积：把总量抬到「已处理 + 本文件大小」，
    // .tar.gz 这类先解压再展开的两段式任务才不会在第一段就冲到 100%。
    prog.set_total_floor(prog.done() + fs::metadata(tar_path).map(|m| m.len()).unwrap_or(0));
    let f = File::open(tar_path)?;
    let mut ar = tar::Archive::new(BufReader::with_capacity(1 << 20, f));
    ar.set_preserve_permissions(true);

    let mut files = 0usize;
    let mut bytes = 0u64;
    for ent in ar.entries().context("读取 tar 条目失败")? {
        check(prog)?;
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
                ConflictAct::Cancel => return Err(bail_cancel()),
                ConflictAct::Overwrite => {
                    // 同名的是个目录时先清掉，否则 unpack 会失败
                    if out.is_dir() {
                        let _ = fs::remove_dir_all(&out);
                    }
                }
            }
        }
        ensure_parent(&out)?;
        let size = ent.header().size().unwrap_or(0);
        let id = prog.push_row(rel.to_string_lossy().to_string(), size);
        prog.touch_row(id);
        match ent.unpack(&out) {
            Ok(_) => {
                prog.add_done(size);
                prog.set_row(id, RowState::Done, "");
                files += 1;
                bytes += size;
            }
            Err(e) => {
                prog.set_row(id, RowState::Failed, &format!("{e}"));
                return Err(anyhow::anyhow!(e))
                    .with_context(|| format!("解包失败：{}", out.display()));
            }
        }
    }
    prog.clear_current();
    Ok(Outcome { files, bytes })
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
) -> Result<Outcome> {
    use zip::result::ZipError;

    let pw = password.filter(|s| !s.is_empty());
    let bytes_in = pw.map(|s| s.as_bytes()).unwrap_or(b"");
    let mut files = 0usize;
    let mut bytes = 0u64;

    // 中央目录里已有每个条目的原始大小：先扫一遍拿到真实总量，
    // 比拿「压缩包自身字节数」当分母准得多。
    // 同一趟顺带检查加密：有加密条目而没给密码，**一个字节都不写**就报错，
    // 否则前一半文件解出来后才失败，重跑时全是同名冲突。
    let mut plain = 0u64;
    let mut any_encrypted = false;
    for i in 0..ar.len() {
        if let Ok(e) = ar.by_index_raw(i) {
            if e.encrypted() {
                any_encrypted = true;
            }
            if !e.is_dir() {
                plain += e.size();
            }
        }
    }
    if any_encrypted && pw.is_none() {
        return Err(anyhow::Error::new(Fail::NeedPassword));
    }
    prog.set_total_floor(prog.done() + plain);

    for i in 0..ar.len() {
        check(prog)?;
        // 名字要在借用 ar 之前取：by_index_decrypt 会把它独占借走
        let entry = ar.name_for_index(i).unwrap_or("?").to_string();
        let mut f = match ar.by_index_decrypt(i, bytes_in) {
            Ok(f) => Ok(f),
            Err(ZipError::InvalidPassword) => Err(anyhow::Error::new(if pw.is_some() {
                Fail::WrongPassword
            } else {
                Fail::NeedPassword
            })),
            Err(ZipError::UnsupportedArchive(m)) if m.contains("Password") => {
                Err(anyhow::Error::new(Fail::NeedPassword))
            }
            Err(e) => Err(anyhow::anyhow!(e)).with_context(|| format!("解出失败：{entry}")),
        }?;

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
                    prog.add_done(size);
                    prog.set_row(id, RowState::Skipped, "同名，已跳过");
                    continue;
                }
                ConflictAct::Cancel => return Err(bail_cancel()),
                ConflictAct::Overwrite => {
                    if out.is_dir() {
                        let _ = fs::remove_dir_all(&out);
                    }
                }
            }
        }
        ensure_parent(&out)?;
        let mut w = match File::create(&out) {
            Ok(w) => BufWriter::with_capacity(1 << 20, w),
            Err(e) => {
                prog.set_row(id, RowState::Failed, &format!("无法创建文件：{e}"));
                return Err(anyhow::anyhow!(e))
                    .with_context(|| format!("创建失败：{}", out.display()));
            }
        };
        let n = match copy_prog(&mut f, &mut w, prog) {
            Ok(n) => n,
            Err(e) => {
                drop(w);
                let _ = fs::remove_file(&out);
                if prog.cancelled() {
                    prog.set_row(id, RowState::Failed, "已取消");
                    return Err(bail_cancel());
                }
                prog.set_row(id, RowState::Failed, &format!("写入失败：{e}"));
                return Err(anyhow::anyhow!(e))
                    .with_context(|| format!("写入失败：{}", out.display()));
            }
        };
        prog.set_row(id, RowState::Done, "");
        files += 1;
        bytes += n;
    }
    prog.clear_current();
    Ok(Outcome { files, bytes })
}

/// 带进度与取消的流拷贝（写入端含 flush）
fn copy_prog<R: Read, W: Write>(r: &mut R, w: &mut W, prog: &Progress) -> std::io::Result<u64> {
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        if prog.cancelled() {
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
        }
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        w.write_all(&buf[..k])?;
        n += k as u64;
        prog.add_done(k as u64);
    }
    w.flush()?;
    Ok(n)
}

/// 归档内名字 → 安全的相对路径。拒绝绝对路径、`..` 与盘符，
/// 和 tar 的越界防护同一套规则：解出来的东西不能跑到目标目录外面。
fn safe_rel(name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in name.split(['/', '\\']) {
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            return None;
        }
        out.push(c);
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// 只解**指定条目**（预览窗口的「解压到此处」与双击打开）。
///
/// 保留包内目录结构：只挑几个文件出来时，`01/03.jpg` 和 `02/03.jpg`
/// 才不会在目标目录里互相覆盖。支持 ZIP / 7z / RAR——预览窗口能列条目的就这三种。
pub fn extract_entries(
    path: &Path,
    dest: &Path,
    names: &[String],
    password: Option<&str>,
    prog: &Progress,
    conflicts: &Conflicts,
) -> Result<Outcome> {
    fs::create_dir_all(dest)?;
    // 分卷先合并，预览窗口的「解压选中项」也能直接用 `.001`
    let joined = join_volumes(path, Some(prog))?;
    let path = joined.as_ref().map(|j| j.path()).unwrap_or(path);
    let det = sniff(path)?;
    let want: std::collections::HashSet<String> =
        names.iter().map(|n| n.replace('\\', "/")).collect();
    let pw = password.filter(|s| !s.is_empty());
    let mut out = Outcome::default();

    // 同名处理：和整包解压一样，先问一次（或沿用「剩余同样处理」的决定）
    let place = |name: &str, size: u64| -> Result<Option<(PathBuf, u64)>> {
        let Some(rel) = safe_rel(name) else {
            return Ok(None);
        };
        let dst = dest.join(rel);
        ensure_parent(&dst)?;
        if exists_any(&dst) {
            match conflicts.ask(
                ConflictReq {
                    path: dst.clone(),
                    compress: false,
                },
                prog,
            ) {
                ConflictAct::Skip => {
                    prog.add_done(size);
                    return Ok(None);
                }
                ConflictAct::Cancel => return Err(bail_cancel()),
                ConflictAct::Overwrite => {
                    if dst.is_dir() {
                        let _ = fs::remove_dir_all(&dst);
                    }
                }
            }
        }
        Ok(Some((dst, size)))
    };

    match det.container {
        Container::Zip => {
            let f = File::open(path)?;
            let mut ar = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, f))
                .context("ZIP 归档损坏")?;
            // 先按中央目录算总量：进度条要有分母，而且不用边解边找
            let mut total = 0u64;
            for i in 0..ar.len() {
                if let Ok(e) = ar.by_index_raw(i) {
                    if !e.is_dir() && want.contains(&e.name().replace('\\', "/")) {
                        total += e.size();
                    }
                }
            }
            prog.set_total_floor(prog.done() + total);
            let pw = pw.unwrap_or("").as_bytes();
            for i in 0..ar.len() {
                check(prog)?;
                let name = ar.name_for_index(i).unwrap_or("?").replace('\\', "/");
                if !want.contains(&name) {
                    continue;
                }
                let mut e = ar.by_index_decrypt(i, pw).map_err(|err| {
                    anyhow::Error::new(if pw.is_empty() {
                        Fail::NeedPassword
                    } else {
                        Fail::WrongPassword
                    })
                    .context(format!("解出失败：{name}（{err}）"))
                })?;
                if e.is_dir() {
                    continue;
                }
                let size = e.size();
                let Some((dst, _)) = place(&name, size)? else { continue };
                let id = prog.push_row(name.clone(), size);
                prog.touch_row(id);
                let mut w = BufWriter::with_capacity(1 << 20, File::create(&dst)?);
                let n = copy_prog(&mut e, &mut w, prog)?;
                drop(w);
                prog.set_row(id, RowState::Done, "");
                out.files += 1;
                out.bytes += n;
            }
        }
        Container::SevenZ => {
            let mut rd =
                sevenz_rust2::ArchiveReader::open(path, sevenz_rust2::Password::from(pw.unwrap_or("")))
                    .map_err(|e| anyhow::anyhow!("读取 7z 失败：{e}"))?;
            for f in &rd.archive().files {
                if !f.is_directory() && want.contains(&f.name.replace('\\', "/")) {
                    prog.set_total_floor(prog.done() + f.size());
                }
            }
            let mut err: Option<anyhow::Error> = None;
            rd.for_each_entries(|entry, r| {
                let name = entry.name.replace('\\', "/");
                if entry.is_directory() || !want.contains(&name) {
                    return Ok(true);
                }
                let size = entry.size();
                let (dst, _) = match place(&name, size) {
                    Ok(Some(v)) => v,
                    Ok(None) => return Ok(true),
                    Err(e) => {
                        err = Some(e);
                        return Ok(false);
                    }
                };
                let mut w = match File::create(&dst) {
                    Ok(f) => f,
                    Err(e) => {
                        err = Some(anyhow::anyhow!(e).context(format!("创建失败：{}", dst.display())));
                        return Ok(false);
                    }
                };
                let mut buf = vec![0u8; 1 << 16];
                loop {
                    match r.read(&mut buf) {
                        Ok(0) => break,
                        Ok(k) => {
                            if let Err(e) = w.write_all(&buf[..k]) {
                                err = Some(anyhow::anyhow!(e));
                                return Ok(false);
                            }
                            prog.add_done(k as u64);
                        }
                        Err(e) => {
                            err = Some(anyhow::anyhow!(e));
                            return Ok(false);
                        }
                    }
                }
                out.files += 1;
                out.bytes += size;
                Ok(true)
            })
            .map_err(|e| anyhow::anyhow!("解出 7z 失败：{e}"))?;
            if let Some(e) = err {
                return Err(e);
            }
        }
        Container::Rar => {
            if super::rar::is_multipart(path) && super::native::available() {
                let src = super::rar::first_volume(path);
                let got = super::native::extract_selected(&src, dest, names, pw, prog, conflicts)?;
                out.files += got.files;
                out.bytes += got.bytes;
                return Ok(out);
            }
            let mut cursor = unrar::Archive::new(path)
                .open_for_processing()
                .map_err(|e| anyhow::anyhow!("读取 RAR 失败：{e}"))?;            loop {
                check(prog)?;
                let Some(entry) = cursor
                    .read_header()
                    .map_err(|e| anyhow::anyhow!("读取 RAR 条目失败：{e}"))?
                else {
                    break;
                };
                let h = entry.entry();
                let name = h.filename.to_string_lossy().replace('\\', "/");
                if h.is_directory() || !want.contains(&name) {
                    cursor = entry
                        .skip()
                        .map_err(|e| anyhow::anyhow!("跳过 RAR 条目失败：{e}"))?;
                    continue;
                }
                let size = h.unpacked_size;
                let (data, next) = entry
                    .read()
                    .map_err(|e| anyhow::anyhow!("解出 RAR 失败：{e}"))?;
                cursor = next;
                let Some((dst, _)) = place(&name, size)? else { continue };
                let mut w = BufWriter::with_capacity(1 << 20, File::create(&dst)?);
                w.write_all(&data)?;
                w.flush()?;
                prog.add_done(data.len() as u64);
                out.files += 1;
                out.bytes += data.len() as u64;
            }
        }
        Container::Native => {
            let got = super::native::extract_selected(path, dest, names, pw, prog, conflicts)?;
            out.files += got.files;
            out.bytes += got.bytes;
        }
        _ => {
            return Err(anyhow::anyhow!(
                "这种归档没有逐条目解压，请用「开始解压」整包展开"
            ))
        }
    }

    prog.clear_current();
    Ok(out)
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
) -> Result<Outcome> {
    fs::create_dir_all(out_dir)?;
    // `.7z.001` / `.001` 分卷先拼成临时完整文件，后面走普通归档路径
    let joined = join_volumes(path, Some(prog))?;
    let path = joined.as_ref().map(|j| j.path()).unwrap_or(path);
    let det = sniff(path)?;
    if det.container == Container::Unknown {
        return Err(anyhow::anyhow!("无法识别的归档格式：{}", path.display()));
    }
    // 兜底：任何分支没显式写 top 时，至少指向 out_dir 本身
    *top = out_dir.to_path_buf();

    match det.container {
        Container::Csa => {
            let (info, _) = csa::peek(path)?;
            if info.is_tar() {
                let tmp = TempFile::new("untar");
                csa::decompress(pool, path, tmp.path(), prog)?;
                let layout = tar_layout(tmp.path());
                let target = target_for(out_dir, &layout, path, conflicts.route);
                *top = top_dir(out_dir, &layout, &target);
                unpack_tar(tmp.path(), &target, prog, conflicts)
            } else {
                let Some(dst) = ask_dst(conflicts, prog, out_dir.join(base_stem(path)), false)?
                else {
                    return Ok(Outcome::default());
                };
                // 先解到临时文件再改名：中途取消不会在目标目录留半截文件
                let tmp = TempFile::beside(&dst);
                let (n, _) = csa::decompress(pool, path, tmp.path(), prog)?;
                tmp.commit(&dst)?;
                Ok(Outcome {
                    files: 1,
                    bytes: n,
                })
            }
        }
        Container::Zip => {
            prog.set_phase("展开 ZIP…");
            let f = File::open(path)?;
            let mut ar =
                zip::ZipArchive::new(BufReader::with_capacity(1 << 20, f)).context("ZIP 归档损坏")?;
            let layout = zip_layout(&mut ar);
            let target = target_for(out_dir, &layout, path, conflicts.route);
            *top = top_dir(out_dir, &layout, &target);
            unzip(&mut ar, &target, password, prog, conflicts)
        }
        Container::SevenZ => super::sevenz::extract(path, out_dir, prog, password, conflicts, top),
        Container::Stream => match det.algo {
            None if det.is_tar => {
                let layout = tar_layout(path);
                let target = target_for(out_dir, &layout, path, conflicts.route);
                *top = top_dir(out_dir, &layout, &target);
                unpack_tar(path, &target, prog, conflicts)
            }
            Some(algo) => {
                let f = File::open(path)?;
                let mut dec = wrap_decoder(algo, BufReader::with_capacity(1 << 20, f))?;
                let tmp = TempFile::new("stream");
                let mut w = BufWriter::with_capacity(1 << 20, File::create(tmp.path())?);
                let res = copy_prog(&mut dec, &mut w, prog);
                let flushed = res.and_then(|n| w.flush().map(|()| n));
                drop(w);
                let n = match flushed {
                    Ok(n) => n,
                    Err(e) => {
                        if prog.cancelled() {
                            return Err(bail_cancel());
                        }
                        return Err(anyhow::Error::new(e).context("解压失败"));
                    }
                };
                if is_tar_file(tmp.path()) {
                    let layout = tar_layout(tmp.path());
                    let target = target_for(out_dir, &layout, path, conflicts.route);
                    *top = top_dir(out_dir, &layout, &target);
                    unpack_tar(tmp.path(), &target, prog, conflicts)
                } else {
                    let Some(dst) = ask_dst(conflicts, prog, out_dir.join(base_stem(path)), false)?
                    else {
                        return Ok(Outcome::default());
                    };
                    tmp.commit(&dst)?;
                    Ok(Outcome {
                        files: 1,
                        bytes: n,
                    })
                }
            }
            None => Err(anyhow::anyhow!("不支持的流压缩格式")),
        },
        Container::Rar => super::rar::extract(path, out_dir, prog, password, conflicts, top),
        Container::Native => {
            super::native::extract_all(path, out_dir, password, prog, conflicts, top)
        }
        Container::Unknown => unreachable!(),
    }
}

// ---------------------------------------------------------------------------
// 创建归档
// ---------------------------------------------------------------------------

/// 把多个输入（文件/目录）打包成 tar 临时文件。
///
/// 自己递归而不是 `Builder::append_dir_all`：只有逐文件走一遍，任务窗口才能
/// 显示「现在压到哪个文件」，打包阶段的字节数也才计得进总进度。
/// 返回 [`TempFile`]：调用方用完即弃，出错路径也不会滞留临时目录。
pub fn build_tar(inputs: &[PathBuf], prog: &Progress) -> Result<TempFile> {
    prog.set_phase("打包 tar…");
    let tmp = TempFile::new("tar");
    {
        let f = File::create(tmp.path())?;
        let mut b = tar::Builder::new(BufWriter::with_capacity(1 << 20, f));
        b.follow_symlinks(false);
        for p in inputs {
            check(prog)?;
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "data".into());
            if is_real_dir(p) {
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
/// 符号链接与目录联接不跟随也不打包（与大小统计、ZIP 的口径一致）。
fn pack_dir<W: std::io::Write>(
    b: &mut tar::Builder<W>,
    name: &str,
    dir: &Path,
    prog: &Progress,
) -> Result<()> {
    b.append_dir(name, dir)
        .with_context(|| format!("打包目录失败：{}", dir.display()))?;
    for entry in fs::read_dir(dir)? {
        check(prog)?;
        let e = entry?;
        let p = e.path();
        let child = format!("{name}/{}", e.file_name().to_string_lossy());
        let md = fs::symlink_metadata(&p)?;
        if md.file_type().is_symlink() {
            let id = prog.push_row(&child, 0);
            prog.set_row(id, RowState::Skipped, "符号链接，已跳过");
            continue;
        }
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
    let mut r = BufReader::with_capacity(1 << 20, f);
    let out = BufWriter::with_capacity(1 << 20, File::create(dst)?);
    let mut enc = super::algo::wrap_encoder(algo, level, threads, out)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        check(prog)?;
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

/// 创建 7z：交给官方 7z.dll 的 LZMA2，Rust 侧只提供条目与输入流。
pub fn create_7z(
    inputs: &[PathBuf],
    dst: &Path,
    level: i32,
    threads: usize,
    password: Option<&str>,
    header_encrypt: bool,
    solid: bool,
    dict_mb: u32,
    prog: &Progress,
) -> Result<u64> {
    super::native::create_7z(
        inputs,
        dst,
        level,
        threads,
        password,
        header_encrypt,
        solid,
        dict_mb,
        prog,
    )
}

/// 把单文件归档按固定大小切成 `.001` / `.002` 分卷。
///
/// 7-Zip 的分卷就是对归档字节流的顺序切分，拼回去仍是一个完整文件；
/// 因此可以先写单文件再切，比在编码回调里维护多卷流简单得多，产物也完全等价。
pub fn split_volumes(
    src: &Path,
    first: &Path,
    volume_bytes: u64,
    prog: &Progress,
) -> Result<u64> {
    if volume_bytes == 0 {
        return Err(anyhow::anyhow!("分卷大小必须大于 0"));
    }
    let size = fs::metadata(src)?.len();
    // `first` 的目录与名字（含 `.7z`），去掉 `.001` 后作为其余卷的前缀
    let s = first.to_string_lossy();
    let base = s.strip_suffix(".001").unwrap_or(&s).to_string();
    let count = ((size + volume_bytes - 1) / volume_bytes).max(1);
    prog.set_total_floor(prog.done() + size);
    prog.set_phase(&format!("切分 {count} 卷…"));

    let mut r = BufReader::with_capacity(1 << 20, File::open(src)?);
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    for i in 0..count {
        check(prog)?;
        let want = (size - done).min(volume_bytes);
        let path = PathBuf::from(format!("{base}.{:03}", i + 1));
        let mut w = BufWriter::with_capacity(1 << 20, File::create(&path)?);
        let mut left = want;
        while left > 0 {
            check(prog)?;
            let cap = (buf.len() as u64).min(left) as usize;
            let n = r.read(&mut buf[..cap])?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            left -= n as u64;
            done += n as u64;
            prog.add_done(n as u64);
        }
        w.flush()?;
    }
    prog.clear_current();
    Ok(done)
}

/// 读小端整数：ZIP 的目录结构全部是小端。
fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn le64(b: &[u8], o: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(a)
}

/// 按固定大小把字节流分段写到 `.z01`…`.zip`。
struct VolWriter<'a> {
    base: PathBuf,
    last: PathBuf,
    seg: u64,
    n: u64,
    idx: u64,
    cur: Option<BufWriter<File>>,
    in_seg: u64,
    prog: &'a Progress,
}

impl<'a> VolWriter<'a> {
    fn new(dst: &Path, seg: u64, n: u64, prog: &'a Progress) -> Self {
        Self {
            base: dst.with_extension(""),
            last: dst.to_path_buf(),
            seg,
            n,
            idx: 0,
            cur: None,
            in_seg: 0,
            prog,
        }
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            check(self.prog)?;
            if self.cur.is_none() {
                let path = if self.idx + 1 == self.n {
                    self.last.clone()
                } else {
                    let mut name = self.base.as_os_str().to_os_string();
                    name.push(format!(".z{:02}", self.idx + 1));
                    PathBuf::from(name)
                };
                self.cur = Some(BufWriter::with_capacity(1 << 20, File::create(&path)?));
                self.in_seg = 0;
            }
            let take = (data.len() as u64).min(self.seg - self.in_seg) as usize;
            self.cur
                .as_mut()
                .expect("刚创建过当前卷")
                .write_all(&data[..take])?;
            self.in_seg += take as u64;
            self.prog.add_done(take as u64);
            data = &data[take..];
            if self.in_seg == self.seg {
                self.finish_seg()?;
            }
        }
        Ok(())
    }

    fn finish_seg(&mut self) -> Result<()> {
        if let Some(mut w) = self.cur.take() {
            w.flush()?;
        }
        self.idx += 1;
        self.in_seg = 0;
        Ok(())
    }

    fn close(mut self) -> Result<()> {
        if self.cur.is_some() {
            self.finish_seg()?;
        }
        Ok(())
    }
}

/// 把单文件 ZIP 切成 WinZip 分卷（`.z01`…`.zip`）。
///
/// 不能只按字节切开：WinZip 分卷要求每个条目的「磁盘号 / 卷内偏移」按卷改写，
/// 并在整个归档最前面插 4 字节标记 `PK\x07\x08`；否则 WinZip / WinRAR /
/// Bandizip 都打不开（只有 7-Zip 自己的 `.001` 约定认纯字节切分）。
/// 这里按 WinZip 的实际布局重写中央目录与结尾记录，产物与 Bandizip 一致。
pub fn split_zip_volumes(
    src: &Path,
    dst: &Path,
    volume_bytes: u64,
    prog: &Progress,
) -> Result<u64> {
    const SIG_EOCD: u32 = 0x0605_4b50;
    const SIG_CD: u32 = 0x0201_4b50;
    const SIG_Z64_EOCD: u32 = 0x0606_4b50;
    const SIG_Z64_LOC: u32 = 0x0706_4b50;
    const MARKER: [u8; 4] = [0x50, 0x4B, 0x07, 0x08];
    const Z64_TAIL: u64 = 56 + 20;

    if volume_bytes == 0 {
        return Err(anyhow::anyhow!("分卷大小必须大于 0"));
    }
    if volume_bytes > u32::MAX as u64 {
        return Err(anyhow::anyhow!("分卷大小不能超过 4 GiB"));
    }
    let mut f = File::open(src)?;
    let size = f.metadata()?.len();
    if size < 22 {
        return Err(anyhow::anyhow!("不是有效的 ZIP：文件过短"));
    }

    // EOCD 的注释可能很长，从尾部最多 64 KiB 里从后往前找
    let tail_len = size.min(65_557) as usize;
    let mut tail = vec![0u8; tail_len];
    f.seek(SeekFrom::Start(size - tail_len as u64))?;
    f.read_exact(&mut tail)?;
    let eocd_rel = (0..=tail_len - 22)
        .rev()
        .find(|&i| le32(&tail, i) == SIG_EOCD)
        .ok_or_else(|| anyhow::anyhow!("不是有效的 ZIP：找不到目录结尾记录"))?;
    let eocd_abs = size - tail_len as u64 + eocd_rel as u64;
    let comment_len = le16(&tail, eocd_rel + 20) as usize;
    if eocd_abs + 22 + comment_len as u64 > size {
        return Err(anyhow::anyhow!("ZIP 目录结尾记录损坏"));
    }

    let mut cd_size = le32(&tail, eocd_rel + 12) as u64;
    let mut cd_off = le32(&tail, eocd_rel + 16) as u64;
    let mut n_total = le16(&tail, eocd_rel + 10) as u64;
    let mut use64 = le16(&tail, eocd_rel + 4) == 0xFFFF
        || le16(&tail, eocd_rel + 6) == 0xFFFF
        || le16(&tail, eocd_rel + 8) == 0xFFFF
        || le16(&tail, eocd_rel + 10) == 0xFFFF
        || cd_size == 0xFFFF_FFFF
        || cd_off == 0xFFFF_FFFF;
    if use64 {
        // ZIP64 目录结尾与定位器紧挨在 EOCD 之前
        if eocd_abs < 20 {
            return Err(anyhow::anyhow!("ZIP64 目录定位器缺失"));
        }
        let mut loc = [0u8; 20];
        f.seek(SeekFrom::Start(eocd_abs - 20))?;
        f.read_exact(&mut loc)?;
        if le32(&loc, 0) != SIG_Z64_LOC {
            return Err(anyhow::anyhow!("ZIP64 目录定位器缺失"));
        }
        let z64_abs = le64(&loc, 8);
        let mut z = [0u8; 56];
        f.seek(SeekFrom::Start(z64_abs))?;
        f.read_exact(&mut z)?;
        if le32(&z, 0) != SIG_Z64_EOCD {
            return Err(anyhow::anyhow!("ZIP64 目录结尾损坏"));
        }
        n_total = le64(&z, 32);
        cd_size = le64(&z, 40);
        cd_off = le64(&z, 48);
    }
    if cd_off + cd_size > size {
        return Err(anyhow::anyhow!("ZIP 中央目录越界"));
    }

    // 先算总长与卷数：改写条目时需要知道哪一卷是最后一卷
    let comment_pos = eocd_abs + 22;
    let new_cd_start = cd_off + MARKER.len() as u64;
    let mut total = new_cd_start + cd_size + 22 + comment_len as u64;
    let need64 = n_total > 0xFFFE || cd_size >= 0xFFFF_FFFF || new_cd_start >= 0xFFFF_FFFF;
    if need64 {
        use64 = true;
    }
    if use64 {
        total += Z64_TAIL;
    }
    let mut n_segments = (total + volume_bytes - 1) / volume_bytes;
    if n_segments > 0x1_0000 && !use64 {
        use64 = true;
        total += Z64_TAIL;
        n_segments = (total + volume_bytes - 1) / volume_bytes;
    }
    // 单卷时没必要加标记/改写磁盘号：直接就是普通 ZIP
    if n_segments == 1 {
        fs::copy(src, dst)?;
        prog.add_done(size);
        prog.clear_current();
        return Ok(size);
    }

    let last_start = (n_segments - 1) * volume_bytes;
    let mut cd = vec![0u8; cd_size as usize];
    f.seek(SeekFrom::Start(cd_off))?;
    f.read_exact(&mut cd)?;

    let mut i = 0usize;
    let mut count = 0u64;
    let mut n_this = 0u64;
    while i + 46 <= cd.len() {
        if le32(&cd, i) != SIG_CD {
            return Err(anyhow::anyhow!("ZIP 中央目录损坏（条目签名不对）"));
        }
        let nl = le16(&cd, i + 28) as usize;
        let el = le16(&cd, i + 30) as usize;
        let cl = le16(&cd, i + 32) as usize;
        let rec = 46 + nl + el + cl;
        if i + rec > cd.len() {
            return Err(anyhow::anyhow!("ZIP 中央目录损坏（条目越界）"));
        }
        count += 1;
        if new_cd_start + i as u64 >= last_start {
            n_this += 1;
        }

        let disk_old = le16(&cd, i + 34);
        let off_old = le32(&cd, i + 42);
        let usz32 = le32(&cd, i + 24);
        let csz32 = le32(&cd, i + 20);
        let mut local = off_old as u64;
        let mut off_pos: Option<usize> = None;
        let mut disk_pos: Option<usize> = None;
        // ZIP64 扩展字段：只找 0x0001，按「原大小/压缩后大小/偏移/磁盘号」顺序跳过
        let extra = i + 46 + nl;
        let extra_end = extra + el;
        let mut e = extra;
        while e + 4 <= extra_end {
            let id = le16(&cd, e);
            let sz = le16(&cd, e + 2) as usize;
            let data = e + 4;
            if data + sz > extra_end {
                break;
            }
            if id == 0x0001 {
                let mut p = data;
                if usz32 == 0xFFFF_FFFF {
                    p += 8;
                }
                if csz32 == 0xFFFF_FFFF {
                    p += 8;
                }
                if off_old == 0xFFFF_FFFF && p + 8 <= data + sz {
                    local = le64(&cd, p);
                    off_pos = Some(p);
                    p += 8;
                }
                if disk_old == 0xFFFF && p + 4 <= data + sz {
                    disk_pos = Some(p);
                }
                break;
            }
            e = data + sz;
        }

        let abs = local + MARKER.len() as u64;
        let disk = abs / volume_bytes;
        let rel = abs - disk * volume_bytes;
        if disk > u32::MAX as u64 {
            return Err(anyhow::anyhow!("分卷数量超出 ZIP 上限"));
        }
        match off_pos {
            Some(p) => cd[p..p + 8].copy_from_slice(&rel.to_le_bytes()),
            None => {
                if rel > u32::MAX as u64 {
                    return Err(anyhow::anyhow!("卷内偏移超出 ZIP 上限"));
                }
                cd[i + 42..i + 46].copy_from_slice(&(rel as u32).to_le_bytes());
            }
        }
        match disk_pos {
            Some(p) => cd[p..p + 4].copy_from_slice(&(disk as u32).to_le_bytes()),
            None => {
                if disk > 0xFFFF {
                    return Err(anyhow::anyhow!("分卷数量过多（超过 65535 卷）"));
                }
                cd[i + 34..i + 36].copy_from_slice(&(disk as u16).to_le_bytes());
            }
        }
        i += rec;
    }
    // 目录条数与 EOCD 不一致时按实际条数重写，别把错误带进产物
    n_total = count;

    let cd_disk = new_cd_start / volume_bytes;
    let cd_off_new = new_cd_start - cd_disk * volume_bytes;
    let last_disk = n_segments - 1;
    let mut end = Vec::with_capacity((22 + comment_len) as usize + if use64 { 76 } else { 0 });
    if use64 {
        let z64_abs = new_cd_start + cd_size;
        end.extend_from_slice(&SIG_Z64_EOCD.to_le_bytes());
        end.extend_from_slice(&44u64.to_le_bytes());
        end.extend_from_slice(&0x032Du16.to_le_bytes());
        end.extend_from_slice(&45u16.to_le_bytes());
        end.extend_from_slice(&(last_disk as u32).to_le_bytes());
        end.extend_from_slice(&(cd_disk as u32).to_le_bytes());
        end.extend_from_slice(&n_this.to_le_bytes());
        end.extend_from_slice(&n_total.to_le_bytes());
        end.extend_from_slice(&cd_size.to_le_bytes());
        end.extend_from_slice(&cd_off_new.to_le_bytes());
        end.extend_from_slice(&SIG_Z64_LOC.to_le_bytes());
        end.extend_from_slice(&((z64_abs / volume_bytes) as u32).to_le_bytes());
        end.extend_from_slice(&(z64_abs % volume_bytes).to_le_bytes());
        end.extend_from_slice(&(n_segments as u32).to_le_bytes());
    }
    end.extend_from_slice(&SIG_EOCD.to_le_bytes());
    end.extend_from_slice(&(last_disk.min(0xFFFF) as u16).to_le_bytes());
    end.extend_from_slice(&(cd_disk.min(0xFFFF) as u16).to_le_bytes());
    end.extend_from_slice(&(n_this.min(0xFFFF) as u16).to_le_bytes());
    end.extend_from_slice(&(n_total.min(0xFFFF) as u16).to_le_bytes());
    end.extend_from_slice(&(cd_size.min(0xFFFF_FFFF) as u32).to_le_bytes());
    end.extend_from_slice(&(cd_off_new.min(0xFFFF_FFFF) as u32).to_le_bytes());
    end.extend_from_slice(&(comment_len as u16).to_le_bytes());
    if comment_len > 0 {
        let mut comment = vec![0u8; comment_len];
        f.seek(SeekFrom::Start(comment_pos))?;
        f.read_exact(&mut comment)?;
        end.extend_from_slice(&comment);
    }
    debug_assert_eq!(total, new_cd_start + cd_size + end.len() as u64);

    prog.set_total_floor(prog.done() + total);
    prog.set_phase(&format!("切分 {n_segments} 卷…"));

    let mut w = VolWriter::new(dst, volume_bytes, n_segments, prog);
    w.write_all(&MARKER)?;
    let mut r = BufReader::with_capacity(1 << 20, f);
    r.seek(SeekFrom::Start(0))?;
    let mut buf = vec![0u8; 1 << 20];
    let mut left = cd_off;
    while left > 0 {
        check(prog)?;
        let cap = (buf.len() as u64).min(left) as usize;
        let n = r.read(&mut buf[..cap])?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
        left -= n as u64;
    }
    w.write_all(&cd)?;
    w.write_all(&end)?;
    w.close()?;
    prog.clear_current();
    Ok(total)
}

/// 创建 ZIP（Deflate）。
///
/// * 不加密：走自写的 [`zipwrite`](super::zipwrite)——按块并行压缩，
///   文件够大时能吃满所有核，还带目录条目；
/// * `password` 非空：逐条目按 WinZip AES-256 加密，走 `zip` crate 的单线程路径。
///   选 AES 而不是老的 ZipCrypto：后者已知可被攻破，而且这个库的实现要把整个文件
///   读进内存才能算头部的校验值。解压侧 `unzip()` 两种都认，自己压的自己能开。
pub fn create_zip(
    pool: &rayon::ThreadPool,
    inputs: &[PathBuf],
    dst: &Path,
    level: i32,
    prog: &Progress,
    password: Option<&str>,
) -> Result<u64> {
    let pw = password.filter(|s| !s.is_empty());
    if pw.is_none() {
        return super::zipwrite::write_zip(pool, inputs, dst, level, prog);
    }
    let pw = pw.unwrap_or_default();
    prog.set_phase("写入加密 ZIP…");
    let f = File::create(dst)?;
    let mut zw = zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, f));
    let base: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(level as i64))
        .large_file(true);
    let opt = base.with_aes_encryption(zip::AesMode::Aes256, pw);
    zip_all(&mut zw, inputs, opt, prog)?;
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
        check(prog)?;
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        if is_real_dir(p) {
            add_zip_dir(zw, p, &name, opt, prog)?;
        } else {
            add_zip_file(zw, p, &name, opt, prog)?;
        }
    }
    Ok(())
}

fn add_zip_dir<W: Write + Seek>(
    zw: &mut zip::ZipWriter<W>,
    dir: &Path,
    name: &str,
    opt: zip::write::FileOptions<'_, ()>,
    prog: &Progress,
) -> Result<()> {
    check(prog)?;
    // 目录条目本身也写进去：空目录才不会在解压后消失
    zw.add_directory(name, opt)
        .with_context(|| format!("写入目录条目失败：{name}"))?;
    for entry in fs::read_dir(dir)? {
        check(prog)?;
        let e = entry?;
        let p = e.path();
        let child = format!("{name}/{}", e.file_name().to_string_lossy());
        if e.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            let id = prog.push_row(&child, 0);
            prog.set_row(id, RowState::Skipped, "符号链接，已跳过");
        } else if is_real_dir(&p) {
            add_zip_dir(zw, &p, &child, opt, prog)?;
        } else {
            add_zip_file(zw, &p, &child, opt, prog)?;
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
    check(prog)?;
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let id = prog.push_row(name, size);
    prog.touch_row(id);
    let r = (|| -> Result<()> {
        zw.start_file(name, opt)?;
        let mut f = File::open(path)?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            check(prog)?;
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

#[cfg(test)]
mod entry_tests {
    use super::*;

    /// 只解选中的条目时必须保留包内目录：两个 `03.jpg` 不能落到同一处。
    #[test]
    fn extract_selected_keeps_structure() {
        let root = std::env::temp_dir().join(format!("mio-entry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("out")).unwrap();
        let zip_path = root.join("t.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&zip_path).unwrap());
            let opt = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("a/03.jpg", b"AAA".as_slice()),
                ("b/03.jpg", b"BBB".as_slice()),
                ("skip.txt", b"CCC".as_slice()),
            ] {
                zw.start_file(name, opt).unwrap();
                zw.write_all(data).unwrap();
            }
            zw.finish().unwrap();
        }

        let prog = Progress::new();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let names = vec!["a/03.jpg".to_string(), "b/03.jpg".to_string()];
        let out = extract_entries(
            &zip_path,
            &root.join("out"),
            &names,
            None,
            &prog,
            &conflicts,
        )
        .unwrap();

        assert_eq!(out.files, 2);
        assert_eq!(fs::read(root.join("out/a/03.jpg")).unwrap(), b"AAA");
        assert_eq!(fs::read(root.join("out/b/03.jpg")).unwrap(), b"BBB");
        assert!(!root.join("out/skip.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// 组合场景：加密 + 固实 + 分卷 + 头加密一次全开，验证解锁、解压和错误密码。
    #[test]
    fn extracts_encrypted_solid_split_7z_combination() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-combo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let mut x: u32 = 0x51ED_2701;
        let mut data = |n: usize| -> Vec<u8> {
            (0..n)
                .map(|_| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (x >> 24) as u8
                })
                .collect()
        };
        let a = root.join("a.bin");
        let b = root.join("b.bin");
        let da = data(700_000);
        let db = data(700_000);
        fs::write(&a, &da).unwrap();
        fs::write(&b, &db).unwrap();

        let single = root.join("combo.7z");
        crate::engine::native::create_7z(
            &[a, b],
            &single,
            5,
            2,
            Some("combo-pw"),
            true,
            true,
            16,
            &Progress::new(),
        )
        .unwrap();
        let first = root.join("combo.7z.001");
        split_volumes(&single, &first, 512 * 1024, &Progress::new()).unwrap();
        assert!(root.join("combo.7z.002").is_file(), "没有切出第二卷");

        // 头加密：不带密码连目录都看不到
        match crate::preview::load(&first) {
            crate::preview::Preview::Locked { wrong } => assert!(!wrong, "还没输密码就标成密码错误"),
            _ => panic!("头加密分卷应锁定"),
        }

        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut top = PathBuf::new();

        // 没有密码：直接拒绝
        assert!(
            extract(
                &pool,
                &first,
                &root.join("no-pw"),
                &Progress::new(),
                None,
                &conflicts,
                &mut top,
            )
            .is_err(),
            "没有密码却解压成功"
        );

        // 密码错误：同样拒绝，不能产出文件
        assert!(
            extract(
                &pool,
                &first,
                &root.join("bad-pw"),
                &Progress::new(),
                Some("wrong-pw"),
                &conflicts,
                &mut top,
            )
            .is_err(),
            "错误密码却解压成功"
        );

        // 正确密码：从 .001 解出两个文件，内容逐字节一致
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let mut top = PathBuf::new();
        let res = extract(
            &pool,
            &first,
            &out,
            &Progress::new(),
            Some("combo-pw"),
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert_eq!(res.files, 2);
        fn find(dir: &Path, name: &str) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p, name) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == name).unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        assert_eq!(fs::read(find(&out, "a.bin").expect("没解出 a.bin")).unwrap(), da);
        assert_eq!(fs::read(find(&out, "b.bin").expect("没解出 b.bin")).unwrap(), db);
        let _ = fs::remove_dir_all(&root);
    }

    /// `.7z.001` 分卷：先合并再走普通解压，内容和单文件一致；预览也能列目录。
    #[test]
    fn extracts_split_7z_from_first_volume() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-vol-extract-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let src = root.join("payload.bin");
        let data = vec![5u8; 200_000];
        fs::write(&src, &data).unwrap();

        let single = root.join("vol.7z");
        crate::engine::native::create_7z(
            &[src],
            &single,
            0,
            2,
            None,
            false,
            true,
            16,
            &Progress::new(),
        )
        .unwrap();
        let first = root.join("vol.7z.001");
        split_volumes(&single, &first, 64 * 1024, &Progress::new()).unwrap();
        assert!(root.join("vol.7z.002").is_file(), "没有切出第二卷");

        // 预览：分卷也应能列出条目
        match crate::preview::load(&first) {
            crate::preview::Preview::List { files, .. } => assert!(files >= 1),
            crate::preview::Preview::Failed(e) => panic!("预览分卷失败：{e}"),
            crate::preview::Preview::Locked { .. } => panic!("分卷预览不该要求密码"),
            crate::preview::Preview::Info { .. } => panic!("预览分卷没有目录"),
        }

        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut top = PathBuf::new();
        let res = extract(
            &pool,
            &first,
            &out,
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert!(res.files >= 1);

        fn find(dir: &Path) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == "payload.bin").unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        let got = find(&out).expect("解压后没找到 payload.bin");
        assert_eq!(fs::read(got).unwrap(), data);
        let _ = fs::remove_dir_all(&root);
    }

    /// 头加密包：无密码解压失败，带正确密码能完整展开。
    #[test]
    fn extracts_header_encrypted_7z_with_password() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-hp-extract-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let src = root.join("secret.bin");
        let data = vec![3u8; 100_000];
        fs::write(&src, &data).unwrap();
        let arc = root.join("hp.7z");
        crate::engine::native::create_7z(
            &[src],
            &arc,
            0,
            2,
            Some("hp-pw"),
            true,
            true,
            16,
            &Progress::new(),
        )
        .unwrap();

        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut top = PathBuf::new();

        let out_no = root.join("out-no-pw");
        fs::create_dir_all(&out_no).unwrap();
        assert!(
            extract(
                &pool,
                &arc,
                &out_no,
                &Progress::new(),
                None,
                &conflicts,
                &mut top,
            )
            .is_err(),
            "头加密包不带密码不该解开"
        );

        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let res = extract(
            &pool,
            &arc,
            &out,
            &Progress::new(),
            Some("hp-pw"),
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert!(res.files >= 1);
        fn find(dir: &Path) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == "secret.bin").unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        let got = find(&out).expect("解压后没找到 secret.bin");
        assert_eq!(fs::read(got).unwrap(), data);
        let _ = fs::remove_dir_all(&root);
    }

    /// 魔数：ISO / CAB / LZH 都该落到原生引擎分支。
    #[test]
    fn sniff_recognizes_native_containers() {
        let root = std::env::temp_dir().join(format!("mio-sniff-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let cab = root.join("a.cab");
        fs::write(&cab, b"MSCF\0\0\0\0").unwrap();
        assert!(matches!(sniff(&cab).unwrap().container, Container::Native));

        // ISO9660 的卷描述符在第 16 个扇区（0x8000），标识在 0x8001
        let iso = root.join("a.iso");
        let mut buf = vec![0u8; 0x8006];
        buf[0x8001..0x8006].copy_from_slice(b"CD001");
        fs::write(&iso, &buf).unwrap();
        assert!(matches!(sniff(&iso).unwrap().container, Container::Native));

        // LHA 头：大小、校验和之后是 5 字节方法名
        let lzh = root.join("a.lzh");
        let mut buf = vec![0u8; 32];
        buf[2..7].copy_from_slice(b"-lh5-");
        fs::write(&lzh, &buf).unwrap();
        assert!(matches!(sniff(&lzh).unwrap().container, Container::Native));

        for (name, magic) in [
            ("a.cpio", b"070701".as_slice()),
            ("a.rpm", [0xED, 0xAB, 0xEE, 0xDB].as_slice()),
            ("a.wim", b"MSWIM\0\0\0".as_slice()),
        ] {
            let p = root.join(name);
            let mut buf = magic.to_vec();
            buf.resize(64, 0);
            fs::write(&p, &buf).unwrap();
            assert!(
                matches!(sniff(&p).unwrap().container, Container::Native),
                "{name} 应识别为原生归档"
            );
        }

        // DEB：ar 全局头 + 第一个成员 debian-binary
        let deb = root.join("a.deb");
        let mut buf = b"!<arch>\n".to_vec();
        buf.resize(8 + 16, b' ');
        buf[8..22].copy_from_slice(b"debian-binary/");
        fs::write(&deb, &buf).unwrap();
        assert!(matches!(sniff(&deb).unwrap().container, Container::Native));

        // 带 `PK\0\0` 跨卷前缀的 ZIP：只认 `PK\3\4` 会漏掉，双击就进了压缩页
        let span = root.join("a.zip");
        let mut buf = b"PK\x30\x30PK\x03\x04".to_vec();
        buf.resize(64, 0);
        fs::write(&span, &buf).unwrap();
        assert!(matches!(sniff(&span).unwrap().container, Container::Native));

        let _ = fs::remove_dir_all(&root);
    }

    /// 合成最小 DEB（ar + debian-binary + control.tar + data.tar），
    /// 跑通识别、目录预览和整包解压，补上真实安装包之外的可重复样本。
    #[test]
    fn extracts_synthetic_deb_end_to_end() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-deb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        fn tar_bytes(name: &str, data: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            {
                let mut b = tar::Builder::new(&mut out);
                let mut h = tar::Header::new_gnu();
                h.set_path(name).unwrap();
                h.set_size(data.len() as u64);
                h.set_mode(0o644);
                h.set_mtime(0);
                h.set_cksum();
                b.append(&h, data).unwrap();
                b.finish().unwrap();
            }
            out
        }
        fn ar_add(out: &mut Vec<u8>, name: &str, data: &[u8]) {
            let hdr = format!(
                "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                name,
                "0",
                "0",
                "0",
                "100644",
                data.len()
            );
            assert_eq!(hdr.len(), 60, "ar 头必须是 60 字节");
            out.extend_from_slice(hdr.as_bytes());
            out.extend_from_slice(data);
            if data.len() % 2 == 1 {
                out.push(b'\n');
            }
        }

        let control = tar_bytes("./control", b"Package: demo\nVersion: 1.0\nArchitecture: all\n");
        let data_tar = tar_bytes("./usr/share/demo/hello.txt", b"hello deb");
        let mut deb_bytes = b"!<arch>\n".to_vec();
        ar_add(&mut deb_bytes, "debian-binary", b"2.0\n");
        ar_add(&mut deb_bytes, "control.tar", &control);
        ar_add(&mut deb_bytes, "data.tar", &data_tar);
        let deb = root.join("demo.deb");
        fs::write(&deb, &deb_bytes).unwrap();

        match crate::preview::load(&deb) {
            crate::preview::Preview::List { items, .. } => {
                assert!(items.iter().any(|i| i.name.ends_with("control.tar")));
                assert!(items.iter().any(|i| i.name.ends_with("data.tar")));
            }
            _ => panic!("DEB 目录读取失败"),
        }

        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut top = PathBuf::new();
        let res = extract(
            &pool,
            &deb,
            &out,
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert_eq!(res.files, 2, "DEB 应解出 control.tar 与 data.tar");
        fn find(dir: &Path, name: &str) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p, name) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == name).unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        assert_eq!(fs::read(find(&out, "control.tar").unwrap()).unwrap(), control);
        assert_eq!(fs::read(find(&out, "data.tar").unwrap()).unwrap(), data_tar);
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn volume_join_reuses_cached_merge() {
        let root = std::env::temp_dir().join(format!("mio-vol-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let first = root.join("vol.7z.001");
        fs::write(&first, b"AAA").unwrap();
        fs::write(root.join("vol.7z.002"), b"BBB").unwrap();

        let j1 = join_volumes(&first, None).unwrap().unwrap();
        let p1 = j1.path().to_path_buf();
        assert_eq!(fs::read(&p1).unwrap(), b"AAABBB");
        drop(j1);

        // 第二次命中缓存：路径不变，文件还在
        let j2 = join_volumes(&first, None).unwrap().unwrap();
        assert_eq!(p1, j2.path());
        drop(j2);

        // 改动第二卷：大小变了，必须重拼
        fs::write(root.join("vol.7z.002"), b"CCCC").unwrap();
        let j3 = join_volumes(&first, None).unwrap().unwrap();
        assert_ne!(p1, j3.path());
        assert_eq!(fs::read(j3.path()).unwrap(), b"AAACCCC");
        let _ = fs::remove_dir_all(&root);
    }

    /// 选中解压：CAB 里只取 a.txt，b.txt 不能跟着出来。
    #[test]
    fn extracts_selected_cab_entries() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let makecab = Path::new("C:\\Windows\\System32\\makecab.exe");
        if !makecab.is_file() {
            eprintln!("跳过：系统没有 makecab.exe");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-cab-sel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), b"AAA").unwrap();
        fs::write(root.join("b.txt"), b"BBB").unwrap();
        fs::write(
            root.join("files.ddf"),
            ".Set CabinetNameTemplate=out.cab\n\
             .Set DiskDirectoryTemplate=.\n\
             .Set CompressionType=MSZIP\n\
             a.txt\nb.txt\n",
        )
        .unwrap();
        let ok = std::process::Command::new(makecab)
            .current_dir(&root)
            .args(["/F", "files.ddf"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            let _ = fs::remove_dir_all(&root);
            eprintln!("跳过：makecab 造双文件样本失败");
            return;
        }
        let cab = root.join("out.cab");
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let res = extract_entries(
            &cab,
            &out,
            &["a.txt".to_string()],
            None,
            &Progress::new(),
            &conflicts,
        )
        .unwrap();
        assert_eq!(res.files, 1);
        assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"AAA");
        assert!(!out.join("b.txt").exists(), "没选中的 b.txt 不该被解出");
        let _ = fs::remove_dir_all(&root);
    }

    /// 整包解压：CAB 用系统自带 makecab 造样本。
    #[test]
    fn extracts_cab_with_native_engine() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let makecab = Path::new("C:\\Windows\\System32\\makecab.exe");
        if !makecab.is_file() {
            eprintln!("跳过：系统没有 makecab.exe");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-cab-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let body = b"hello from cab\n".repeat(100);
        fs::write(root.join("hello.txt"), &body).unwrap();
        let ok = std::process::Command::new(makecab)
            .current_dir(&root)
            .args(["hello.txt", "out.cab"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            let _ = fs::remove_dir_all(&root);
            eprintln!("跳过：makecab 造样本失败");
            return;
        }
        let cab = root.join("out.cab");
        assert!(matches!(sniff(&cab).unwrap().container, Container::Native));
        // 预览列目录和整包解压共用同一张条目表
        let items = crate::engine::native::list(&cab).unwrap();
        assert!(
            items.iter().any(|e| e.path.eq_ignore_ascii_case("hello.txt")),
            "CAB 条目里没有 hello.txt：{items:?}"
        );

        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let mut top = PathBuf::new();
        let res = extract(
            &pool,
            &cab,
            &out,
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert!(res.files >= 1, "CAB 没有解出文件");
        fn find(dir: &Path) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == "hello.txt").unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        let got = find(&out).expect("解压后没找到 hello.txt");
        assert_eq!(fs::read(got).unwrap(), body);
        let _ = fs::remove_dir_all(&root);
    }

    /// WinZip 分卷命名：`.z01…zip` 与 `.zx01…zipx` 都要认，普通 ZIP 不能误判。
    #[test]
    fn winzip_split_zip_detects_volume_names() {
        let root = std::env::temp_dir().join(format!("mio-zsplit-name-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let z01 = root.join("pack.z01");
        let z02 = root.join("pack.z02");
        let zip = root.join("pack.zip");
        let plain = root.join("plain.zip");
        for p in [&z01, &z02, &zip, &plain] {
            fs::write(p, b"x").unwrap();
        }
        assert_eq!(winzip_split_zip(&z01), Some(zip.clone()));
        assert_eq!(winzip_split_zip(&zip), Some(zip.clone()));
        // 中间卷也指向最后一卷：用户在资源管理器里随手点中任意一卷都能开
        assert_eq!(winzip_split_zip(&z02), Some(zip));
        // 只有普通 ZIP 时不能当成分卷
        assert_eq!(winzip_split_zip(&plain), None);

        let zx = root.join("pack.zipx");
        let zx01 = root.join("pack.zx01");
        fs::write(&zx, b"x").unwrap();
        fs::write(&zx01, b"x").unwrap();
        assert_eq!(winzip_split_zip(&zx01), Some(zx));

        let _ = fs::remove_dir_all(&root);
    }

    /// ZIP 分卷往返：先写单文件再切成 WinZip `.z01…zip`，
    /// 拼回去必须与单文件逐字节一致，且 7z.dll 从首卷/末卷都能列出并解出。
    #[test]
    fn creates_and_extracts_winzip_split_zip() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-zsplit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let mut x: u32 = 0x51ED_2701;
        let data: Vec<u8> = (0..200_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        fs::write(root.join("blob.bin"), &data).unwrap();

        // 用 zip crate 直接造单文件，专门隔离切分与读取两条路径
        let single = root.join("onefile.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&single).unwrap());
            let opt = zip::write::SimpleFileOptions::default();
            zw.start_file("blob.bin", opt).unwrap();
            zw.write_all(&data).unwrap();
            zw.finish().unwrap();
        }

        let last = root.join("split.zip");
        split_zip_volumes(&single, &last, 64 * 1024, &Progress::new()).unwrap();
        let z01 = root.join("split.z01");
        assert!(z01.is_file(), "没有切出首卷 split.z01");
        assert_eq!(
            fs::metadata(&z01).unwrap().len(),
            64 * 1024,
            "除最后一卷外，每卷应恰好等于分卷大小"
        );
        // WinZip 分卷在首卷最前面放 4 字节标记，缺了它 WinZip / WinRAR 不认
        assert_eq!(fs::read(&z01).unwrap()[..4], [0x50, 0x4B, 0x07, 0x08]);

        // 卷名连续，且除末卷外体积一致
        let mut i = 1;
        while root.join(format!("split.z{i:02}")).is_file() {
            assert_eq!(
                fs::metadata(root.join(format!("split.z{i:02}"))).unwrap().len(),
                64 * 1024
            );
            i += 1;
        }
        assert!(i > 1, "只切出一卷，测试样本不够大");

        // 界面上整组卷要算一个归档：从任意一卷进来都是同一个主卷、同一个名字、
        // 同一个卷数（解压清单只该剩一行）
        for p in [&z01, &last] {
            let v = volume_set(p).expect("分卷没被认成一组");
            assert_eq!(v.main, last, "{} 没归到主卷", p.display());
            assert_eq!(v.parts.len(), i as usize, "{} 的卷数不对", p.display());
            assert_eq!(v.label(), "split.zip");
            assert_eq!(v.kind(), format!("ZIP · 分卷 {i} 卷"));
        }

        // 首卷与末卷都要能列目录（7z.dll 自己按卷回调索要其余卷）
        for p in [&z01, &last] {
            match crate::preview::load(p) {
                crate::preview::Preview::List { items, .. } => assert!(
                    items.iter().any(|e| e.name.ends_with("blob.bin")),
                    "{} 的目录里没有 blob.bin",
                    p.display()
                ),
                crate::preview::Preview::Failed(e) => panic!("预览分卷 ZIP 失败：{e}"),
                _ => panic!("分卷 ZIP 预览没有目录：{}", p.display()),
            }
        }

        // 从首卷整包解压，内容必须与原文件一致
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut top = PathBuf::new();
        let res = extract(
            &pool,
            &z01,
            &out,
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert!(res.files >= 1);
        fn find(dir: &Path) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == "blob.bin").unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        let got = find(&out).expect("分卷 ZIP 解压后没找到 blob.bin");
        assert_eq!(fs::read(got).unwrap(), data);
        let _ = fs::remove_dir_all(&root);
    }

    /// 分卷 RAR：unrar 高层不支持跨卷，必须从任意一卷都能列目录并完整解出。
    /// 造样本依赖 WinRAR，未安装时跳过（与 makecab 的 CAB 用例同一口径）。
    #[test]
    fn extracts_split_rar_from_any_volume() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let Some(rar) = [
            "C:\\Program Files\\WinRAR\\rar.exe",
            "C:\\Program Files (x86)\\WinRAR\\rar.exe",
        ]
        .iter()
        .map(Path::new)
        .find(|p| p.is_file())
        else {
            eprintln!("跳过：没装 WinRAR");
            return;
        };
        let root = std::env::temp_dir().join(format!("mio-rsplit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let mut x: u32 = 0x9E37_79B9;
        let data: Vec<u8> = (0..200_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        fs::write(root.join("blob.bin"), &data).unwrap();
        let ok = std::process::Command::new(rar)
            .current_dir(&root)
            .args(["a", "-v64k", "-m0", "-ep", "split.rar", "blob.bin"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok || !root.join("split.part1.rar").is_file() {
            let _ = fs::remove_dir_all(&root);
            eprintln!("跳过：WinRAR 造分卷样本失败");
            return;
        }

        // 中间卷列目录：unrar 一旦触碰跨卷就会失败，这里必须走原生引擎
        let mid = root.join("split.part2.rar");
        assert!(mid.is_file(), "没有切出 split.part2.rar");
        match crate::preview::load(&mid) {
            crate::preview::Preview::List { items, .. } => assert!(
                items.iter().any(|e| e.name.ends_with("blob.bin")),
                "分卷 RAR 目录里没有 blob.bin"
            ),
            crate::preview::Preview::Failed(e) => panic!("预览分卷 RAR 失败：{e}"),
            _ => panic!("分卷 RAR 预览没有目录"),
        }

        // 从中间卷整包解压，内容必须完整
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut top = PathBuf::new();
        let res = extract(
            &pool,
            &mid,
            &out,
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .unwrap();
        assert!(res.files >= 1);
        fn find(dir: &Path) -> Option<PathBuf> {
            for e in fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n == "blob.bin").unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        let got = find(&out).expect("分卷 RAR 解压后没找到 blob.bin");
        assert_eq!(fs::read(got).unwrap(), data);
        let _ = fs::remove_dir_all(&root);
    }
}
