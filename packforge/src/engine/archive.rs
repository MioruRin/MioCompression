//! 标准归档格式的识别、创建与解压。
//!
//! 识别采用「魔数优先 + 扩展名兜底」，因此改错扩展名的文件也能正确处理。

use anyhow::{Context, Result};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use super::algo::{wrap_decoder, Algo};
use super::conflicts::{ask_dst, ConflictAct, ConflictReq, Conflicts};
use super::csa;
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
    } else {
        let rest = ext.strip_prefix('z')?;
        if !numbered(rest) {
            return None;
        }
        ("zip", "z01")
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

    if name.to_ascii_lowercase().ends_with(".7z.001") {
        name.truncate(name.len() - 4);
    }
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
    if stem.is_empty() || !(3..=4).contains(&ext.len()) || !ext.bytes().all(|b| b.is_ascii_digit())
    {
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
    if stem.is_empty() || !(3..=4).contains(&ext.len()) || !ext.bytes().all(|b| b.is_ascii_digit())
    {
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
        let name = self
            .main
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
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
        return Some(VolumeSet {
            main: last,
            parts,
            format: "ZIP",
        });
    }
    let parts = split_set(path)?;
    Some(VolumeSet {
        main: parts[0].clone(),
        parts,
        format: "7Z",
    })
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
    let first = &parts[0];
    let prefix = format!(
        "{}.",
        first.file_stem().unwrap_or_default().to_string_lossy()
    );
    let parent = first
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let gap = fs::read_dir(parent)?.flatten().any(|entry| {
        let name = entry.file_name();
        name.to_string_lossy()
            .strip_prefix(&prefix)
            .is_some_and(|suffix| {
                (3..=4).contains(&suffix.len())
                    && suffix.parse::<usize>().is_ok_and(|n| n > parts.len() + 1)
                    && entry.path().is_file()
            })
    });
    if gap || !parts.iter().any(|p| p == path) {
        anyhow::bail!("缺少分卷 {:03}", parts.len() + 1);
    }
    if head(first, 6)?.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return Ok(Some(VolumeJoin {
            path: first.clone(),
        }));
    }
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
    let merged = dir.join(stem);
    let joined = VolumeJoin {
        path: merged.clone(),
    };

    let total: u64 = parts
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .fold(0, u64::saturating_add);
    super::space::ensure(&root, total, "合并分卷的临时目录")?;
    fs::create_dir_all(&dir)?;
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
/// 入参为 `(路径字符串, 是否目录)`，空目录也计入顶层项。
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
        if !is_dir {
            files += 1;
        }
        // 归档内可能混用 / 与 \ 作为分隔符
        let comps: Vec<&str> = name
            .split(['/', '\\'])
            .filter(|s| !s.is_empty() && *s != ".")
            .collect();
        if comps.is_empty() {
            if is_dir {
                continue;
            }
            return Layout::Loose;
        }
        match &root {
            None => root = Some(comps[0].to_string()),
            Some(r) if r == comps[0] => {}
            Some(_) => return Layout::Loose,
        }
        if comps.len() == 1 && !is_dir {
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

/// 利用 seek 跳过文件内容，避免只看前几项而漏掉后面的顶层目录。
fn tar_layout(p: &Path, out_dir: &Path, prog: &Progress) -> Result<Layout> {
    let mut ar = tar::Archive::new(BufReader::new(File::open(p)?));
    let mut total = 0u64;
    let mut error = None;
    let mut entries = ar
        .entries_with_seek()?
        .map_while(|entry| {
            if prog.cancelled() {
                return None;
            }
            match entry {
                Ok(e) => {
                    let is_dir = e.header().entry_type().is_dir();
                    if !is_dir {
                        total = total.saturating_add(e.size());
                    }
                    let name = e
                        .path()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    Some((name, is_dir))
                }
                Err(e) => {
                    error = Some(e);
                    None
                }
            }
        })
        .fuse();
    let layout = layout_of(&mut entries);
    // 判定为多顶层后也要累计剩余条目的大小。
    entries.for_each(drop);
    check(prog)?;
    if let Some(e) = error {
        return Err(e.into());
    }
    super::space::ensure(out_dir, total, "TAR 解压目录")?;
    Ok(layout)
}

#[test]
fn smart_layout_counts_top_level_directories() {
    assert!(matches!(layout_of([("a".into(), false)]), Layout::Single));
    assert!(matches!(
        layout_of([("a/".into(), true), ("a/b".into(), false)]),
        Layout::Root(_)
    ));
    assert!(matches!(layout_of([("a/".into(), true)]), Layout::Root(_)));
    assert!(matches!(
        layout_of([("a/".into(), true), ("b".into(), false)]),
        Layout::Loose
    ));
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
pub(crate) fn target_for(
    out_dir: &Path,
    layout: &Layout,
    archive: &Path,
    route: super::conflicts::Route,
) -> PathBuf {
    if !route.smart() {
        return out_dir.to_path_buf();
    }
    // 由实际写入的第一项创建目录，密码错误时不占用包名。
    match layout {
        Layout::Root(_) | Layout::Single => out_dir.to_path_buf(),
        Layout::Loose => unique_path(out_dir.join(base_stem(archive))),
    }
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
                    anyhow::ensure!(!out.is_dir(), "同名目录已保留：{}", out.display())
                }
            }
        }
        ensure_parent(&out)?;
        let size = ent.header().size().unwrap_or(0);
        let id = prog.push_row(rel.to_string_lossy().to_string(), size);
        prog.touch_row(id);
        let tmp = TempFile::beside(&out);
        match ent.unpack(tmp.path()).and_then(|_| {
            if prog.cancelled() {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            tmp.commit(&out)
        }) {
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

pub(crate) fn zip_needs_native(method: zip::CompressionMethod) -> bool {
    use zip::CompressionMethod::*;
    !matches!(method, Stored | Deflated | Bzip2 | Zstd)
}

// 复用解压前的大小统计。None 表示整次请求交给原生引擎，避免中途切换重复写出。
fn zip_plan<R: Read + Seek>(
    ar: &mut zip::ZipArchive<R>,
    prog: &Progress,
    password: Option<&str>,
    want: Option<&std::collections::HashSet<String>>,
) -> Result<Option<u64>> {
    let mut total = 0u64;
    let mut native = false;
    for i in 0..ar.len() {
        check(prog)?;
        if want.is_some_and(|set| {
            !set.contains(&ar.name_for_index(i).unwrap_or("").replace('\\', "/"))
        }) {
            continue;
        }
        let e = ar.by_index_raw(i)?;
        if e.is_dir() {
            continue;
        }
        if e.encrypted() && password.is_none_or(str::is_empty) {
            return Err(anyhow::Error::new(Fail::NeedPassword));
        }
        native |= zip_needs_native(e.compression());
        total = total.saturating_add(e.size());
    }
    Ok((!native).then_some(total))
}

/// 逐条目解 ZIP，支持传统 ZipCrypto 与 WinZip AES 两种加密。
///
/// 不用 `ZipArchive::extract`，因为它遇到加密条目只会直接报错；
/// 这里走 `by_index_decrypt` 自己流式落盘，顺带能做进度与取消。
fn unzip<R: Read + Seek>(
    ar: &mut zip::ZipArchive<R>,
    plain: u64,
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

    let mut buffer = vec![0; 1 << 20];
    super::space::ensure(target, plain, "ZIP 解压目录")?;
    prog.set_total_floor(prog.done().saturating_add(plain));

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
                    anyhow::ensure!(!out.is_dir(), "同名目录已保留：{}", out.display())
                }
            }
        }
        ensure_parent(&out)?;
        let n = match write_entry(&mut f, &out, size, prog, &mut buffer) {
            Ok(n) => n,
            Err(e) => {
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
pub(super) fn write_entry(
    r: &mut dyn Read,
    dst: &Path,
    expected: u64,
    prog: &Progress,
    buffer: &mut [u8],
) -> std::io::Result<u64> {
    let tmp = TempFile::beside(dst);
    let mut file = File::create_new(tmp.path())?;
    let n = copy_prog(r, &mut file, prog, buffer)?;
    drop(file);
    if n != expected {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "解压文件大小不符",
        ));
    }
    if prog.cancelled() {
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    tmp.commit(dst)
}

fn copy_prog<R: Read + ?Sized, W: Write>(
    r: &mut R,
    w: &mut W,
    prog: &Progress,
    buf: &mut [u8],
) -> std::io::Result<u64> {
    let mut n = 0u64;
    loop {
        if prog.cancelled() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        let k = r.read(buf)?;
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
    let mut buffer = vec![0; 1 << 20];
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
                    anyhow::ensure!(!dst.is_dir(), "同名目录已保留：{}", dst.display())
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
            let Some(total) = zip_plan(&mut ar, prog, pw, Some(&want))? else {
                drop(ar);
                return super::native::extract_selected(path, dest, names, pw, prog, conflicts);
            };
            super::space::ensure(dest, total, "选中项解压目录")?;
            prog.set_total_floor(prog.done().saturating_add(total));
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
                let Some((dst, _)) = place(&name, size)? else {
                    continue;
                };
                let id = prog.push_row(name.clone(), size);
                prog.touch_row(id);
                let n = write_entry(&mut e, &dst, size, prog, &mut buffer)?;
                prog.set_row(id, RowState::Done, "");
                out.files += 1;
                out.bytes += n;
            }
        }
        Container::SevenZ => {
            let mut rd =
                crate::engine::sevenz::open(path, sevenz_rust2::Password::from(pw.unwrap_or("")))
                    .map_err(|e| super::sevenz::map_err(e, pw.is_some()))?;
            let total = rd
                .archive()
                .files
                .iter()
                .filter(|f| !f.is_directory() && want.contains(&f.name.replace('\\', "/")))
                .map(|f| f.size())
                .fold(0, u64::saturating_add);
            super::space::ensure(dest, total, "选中项解压目录")?;
            prog.set_total_floor(prog.done().saturating_add(total));
            let mut err: Option<anyhow::Error> = None;
            let decoded = rd.for_each_entries(|entry, r| {
                if err.is_some() {
                    return Ok(false);
                }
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
                if let Err(e) = write_entry(r, &dst, size, prog, &mut buffer) {
                    err =
                        Some(anyhow::Error::new(e).context(format!("写入失败：{}", dst.display())));
                    return Ok(false);
                }
                out.files += 1;
                out.bytes += size;
                Ok(true)
            });
            if let Some(e) = err {
                return Err(e);
            }
            decoded.map_err(|e| super::sevenz::map_err(e, pw.is_some()))?;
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
                .map_err(|e| anyhow::anyhow!("读取 RAR 失败：{e}"))?;
            loop {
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
                super::space::ensure(dest, size, "RAR 解压目录")?;
                let Some((dst, _)) = place(&name, size)? else {
                    cursor = entry.skip()?;
                    continue;
                };
                let tmp = TempFile::beside(&dst);
                cursor = entry
                    .extract_to(tmp.path())
                    .map_err(|e| anyhow::anyhow!("解出 RAR 失败：{e}"))?;
                check(prog)?;
                tmp.commit(&dst)?;
                prog.add_done(size);
                out.files += 1;
                out.bytes += size;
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
                let layout = tar_layout(tmp.path(), out_dir, prog)?;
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
                Ok(Outcome { files: 1, bytes: n })
            }
        }
        Container::Zip => {
            prog.set_phase("展开 ZIP…");
            let f = File::open(path)?;
            let mut ar = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, f))
                .context("ZIP 归档损坏")?;
            let Some(plain) = zip_plan(&mut ar, prog, password, None)? else {
                drop(ar);
                return super::native::extract_all(path, out_dir, password, prog, conflicts, top);
            };
            let layout = zip_layout(&mut ar);
            let target = target_for(out_dir, &layout, path, conflicts.route);
            *top = top_dir(out_dir, &layout, &target);
            unzip(&mut ar, plain, &target, password, prog, conflicts)
        }
        Container::SevenZ => super::sevenz::extract(path, out_dir, prog, password, conflicts, top),
        Container::Stream => match det.algo {
            None if det.is_tar => {
                let layout = tar_layout(path, out_dir, prog)?;
                let target = target_for(out_dir, &layout, path, conflicts.route);
                *top = top_dir(out_dir, &layout, &target);
                unpack_tar(path, &target, prog, conflicts)
            }
            Some(algo) => {
                let f = File::open(path)?;
                prog.set_phase("展开压缩流（无法预估解压大小）…");
                let mut dec = wrap_decoder(algo, BufReader::with_capacity(1 << 20, f))?;
                fs::create_dir_all(out_dir)?;
                let tmp = TempFile::beside(&out_dir.join("stream"));
                let mut w = BufWriter::with_capacity(1 << 20, File::create(tmp.path())?);
                let res = copy_prog(&mut dec, &mut w, prog, &mut vec![0; 1 << 20]);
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
                    let layout = tar_layout(tmp.path(), out_dir, prog)?;
                    let target = target_for(out_dir, &layout, path, conflicts.route);
                    *top = top_dir(out_dir, &layout, &target);
                    unpack_tar(tmp.path(), &target, prog, conflicts)
                } else {
                    let Some(dst) = ask_dst(conflicts, prog, out_dir.join(base_stem(path)), false)?
                    else {
                        return Ok(Outcome::default());
                    };
                    tmp.commit(&dst)?;
                    Ok(Outcome { files: 1, bytes: n })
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

pub use super::native::create_7z;

/// 把单文件归档按固定大小切成 `.001` / `.002` 分卷。
///
/// 7-Zip 的分卷就是对归档字节流的顺序切分，拼回去仍是一个完整文件；
/// 因此可以先写单文件再切，比在编码回调里维护多卷流简单得多，产物也完全等价。
pub fn split_volumes(src: &Path, first: &Path, volume_bytes: u64, prog: &Progress) -> Result<u64> {
    if volume_bytes == 0 {
        return Err(anyhow::anyhow!("分卷大小必须大于 0"));
    }
    let size = fs::metadata(src)?.len();
    // `first` 的目录与名字（含 `.7z`），去掉 `.001` 后作为其余卷的前缀
    let s = first.to_string_lossy();
    let base = s.strip_suffix(".001").unwrap_or(&s).to_string();
    let count = size.div_ceil(volume_bytes).max(1);
    if count > 9999 {
        anyhow::bail!("分卷数量超过 9999，请调大分卷大小");
    }
    let mut staged = Vec::new();
    if PathBuf::from(format!("{base}.{:03}", count + 1)).exists() {
        anyhow::bail!("已有同名后续分卷，请更换输出名称");
    }
    prog.set_total_floor(prog.done() + size);
    prog.set_phase(&format!("切分 {count} 卷…"));

    let mut r = BufReader::with_capacity(1 << 20, File::open(src)?);
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    for i in 0..count {
        check(prog)?;
        let want = (size - done).min(volume_bytes);
        let path = PathBuf::from(format!("{base}.{:03}", i + 1));
        if path.exists() {
            anyhow::bail!("分卷已存在，请更换输出名称 {}", path.display());
        }
        let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        let mut w = BufWriter::with_capacity(1 << 20, tmp);
        let mut left = want;
        while left > 0 {
            check(prog)?;
            let cap = (buf.len() as u64).min(left) as usize;
            let n = r.read(&mut buf[..cap])?;
            if n == 0 {
                anyhow::bail!("分卷源文件提前结束");
            }
            w.write_all(&buf[..n])?;
            left -= n as u64;
            done += n as u64;
            prog.add_done(n as u64);
        }
        w.flush()?;
        staged.push((path, w.into_inner()?.into_temp_path()));
    }
    prog.clear_current();
    check(prog)?;
    let mut committed = Vec::new();
    for (path, tmp) in staged.into_iter().rev() {
        if let Err(e) = tmp.persist_noclobber(&path) {
            for p in committed {
                let _ = fs::remove_file(p);
            }
            return Err(e.into());
        }
        committed.push(path);
    }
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
    let mut n_segments = total.div_ceil(volume_bytes);
    if n_segments > 0x1_0000 && !use64 {
        use64 = true;
        total += Z64_TAIL;
        n_segments = total.div_ceil(volume_bytes);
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
    create_zip_method(pool, inputs, dst, level, prog, password, 0)
}
pub fn create_zip_method(
    pool: &rayon::ThreadPool,
    inputs: &[PathBuf],
    dst: &Path,
    level: i32,
    prog: &Progress,
    password: Option<&str>,
    codec: u32,
) -> Result<u64> {
    let codec = if level == 0 { 0 } else { codec };
    if codec == 3 {
        return super::native::create_encoded(
            inputs,
            dst,
            super::native::SevenZOptions {
                level,
                threads: 1,
                password,
                header_encrypt: false,
                solid: false,
                dict_mb: 16,
            },
            prog,
            3,
            true,
        );
    }
    let pw = password.filter(|s| !s.is_empty());
    if pw.is_none() && codec == 0 {
        return super::zipwrite::write_zip(pool, inputs, dst, level, prog);
    }
    prog.set_phase("写入 ZIP…");
    let f = File::create(dst)?;
    let mut zw = zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, f));
    let base: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().large_file(true);
    let base = if level == 0 {
        base.compression_method(zip::CompressionMethod::Stored)
    } else {
        base.compression_method(match codec {
            0 => zip::CompressionMethod::Deflated,
            1 => zip::CompressionMethod::Zstd,
            2 => zip::CompressionMethod::Bzip2,
            _ => anyhow::bail!("未知 ZIP 算法"),
        })
        .compression_level(Some(level as i64))
    };
    let opt = if let Some(pw) = pw {
        base.with_aes_encryption(zip::AesMode::Aes256, pw)
    } else {
        base
    };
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
mod entry_tests;
