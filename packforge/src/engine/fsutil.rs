//! 文件系统小工具：统一口径的目录遍历、临时文件守卫、路径安全处理。
//!
//! 目录遍历一律用 `symlink_metadata` **不跟随**目录联接 / 符号链接：
//! 大小统计、tar 打包、ZIP 目录都走这里，联接成环时不会无限递归，
//! 各处的字节数口径也保持一致。

use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 递归统计路径的总字节数（目录不存在 / 不可读返回 0；不跟随链接）。
pub fn tree_size(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(md) if md.is_dir() => dir_size(p),
        Ok(md) => md.len(),
        Err(_) => 0,
    }
}

fn dir_size(dir: &Path) -> u64 {
    let mut n = 0u64;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            n += tree_size(&e.path());
        }
    }
    n
}

/// 不跟随链接判断是否为普通目录。
pub fn is_real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

/// 路径是否已存在（含断链的符号链接：`Path::exists` 会跟随链接而漏掉它们）
pub fn exists_any(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// 状态栏一行放得下的条目名
pub fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// 临时文件守卫
// ---------------------------------------------------------------------------

/// 临时文件：离开作用域自动删除，只有显式 [`TempFile::commit`] 才转正。
///
/// 以前压缩失败 / 取消会在输出目录留半截产物，解压用的中间 tar 也会滞留系统临时目录；
/// 有了这个守卫，所有「先写临时文件再改名」的路径都不再需要手工清理。
pub struct TempFile {
    path: PathBuf,
    keep: bool,
}

impl TempFile {
    /// 在系统临时目录里新建一个未创建的临时文件路径
    pub fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "miocompression-{tag}-{}-{}.tmp",
            std::process::id(),
            unique_suffix()
        ));
        Self { path, keep: false }
    }

    /// 在目标文件旁边建一个临时文件路径：与目标同卷，改名不会跨盘。
    pub fn beside(dst: &Path) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = dst.with_file_name(format!(
            ".mio-{}-{}-{seq}.part",
            std::process::id(),
            unique_suffix()
        ));
        Self {
            path: p,
            keep: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 把临时文件改名到最终位置（覆盖已有文件），返回落盘字节数。
    pub fn commit(mut self, dst: &Path) -> std::io::Result<u64> {
        let size = fs::metadata(&self.path)?.len();
        // Never unlink the previous version when replacement fails.
        fs::rename(&self.path, dst)?;
        self.keep = true;
        Ok(size)
    }

    /// 丢弃临时文件
    pub fn discard(mut self) {
        let _ = fs::remove_file(&self.path);
        self.keep = true;
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

// ---------------------------------------------------------------------------
// 归档条目路径安全
// ---------------------------------------------------------------------------

/// 把归档内路径转成安全的相对路径：
/// 丢弃 `.`，拒绝绝对路径与 `..`，并对 Windows 非法字符做替换。
///
/// ZIP / 7z / RAR 共用：来自外部归档的路径一律先过这道门再落到磁盘。
pub fn safe_rel(name: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in name.components() {
        match c {
            Component::Normal(s) => {
                let fixed = sanitize(&s.to_string_lossy());
                if !fixed.is_empty() {
                    out.push(fixed);
                }
            }
            Component::CurDir => {}
            // Prefix(盘符) / RootDir(绝对路径) / ParentDir(`..`) 全部拒绝
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 清理 Windows 文件名非法字符（日文游戏包里常混入 `:` `?` `*`）。
pub fn sanitize(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        o.push(match ch {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        });
    }
    let t = o.trim_end_matches(['.', ' ']).to_string();
    // 保留名（CON/PRN/AUX/NUL/COM1…）在 Windows 上无法创建
    let stem = t.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem[3..].chars().all(|c| c.is_ascii_digit()));
    if reserved {
        format!("_{t}")
    } else {
        t
    }
}

/// 超过 240 字符时加 `\\?\` 前缀，绕开 Win32 MAX_PATH 限制。
/// 游戏归档里常见 `assets/…/…/…` 深嵌套，不加会直接失败。
pub fn long_path(p: PathBuf) -> PathBuf {
    if p.as_os_str().len() < 240 {
        return p;
    }
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir().map(|c| c.join(&p)).unwrap_or(p)
    };
    let s = abs.to_string_lossy().to_string();
    if s.starts_with(r"\\?\") {
        return PathBuf::from(s);
    }
    PathBuf::from(format!(r"\\?\{s}"))
}

/// 确保父目录存在
pub fn ensure_parent(p: &Path) -> std::io::Result<()> {
    if let Some(par) = p.parent() {
        if !par.as_os_str().is_empty() {
            fs::create_dir_all(par)?;
        }
    }
    Ok(())
}

/// 原子写小文件（配置 / 状态文件）：先写临时再改名，读端永远看不到半截内容。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(par) = path.parent() {
        fs::create_dir_all(par)?;
    }
    let tmp = TempFile::beside(path);
    let mut f = File::create_new(tmp.path())?;
    f.write_all(bytes)?;
    f.flush()?;
    drop(f);
    tmp.commit(path)?;
    Ok(())
}

#[cfg(test)]
mod replacement_tests {
    use super::*;

    #[test]
    fn failed_commit_keeps_original_and_sibling_files() {
        let dst = TempFile::new("replace");
        fs::write(dst.path(), b"old").unwrap();
        let missing = TempFile::beside(dst.path());
        let other = TempFile::beside(dst.path());
        assert_ne!(missing.path(), other.path());
        assert!(missing.commit(dst.path()).is_err());
        assert_eq!(fs::read(dst.path()).unwrap(), b"old");
        write_atomic(dst.path(), b"new").unwrap();
        assert_eq!(fs::read(dst.path()).unwrap(), b"new");
    }

    #[cfg(windows)]
    #[test]
    fn locked_destination_survives_failed_replacement() {
        use std::os::windows::fs::OpenOptionsExt;
        let dst = TempFile::new("locked");
        fs::write(dst.path(), b"old").unwrap();
        let lock = File::options()
            .read(true)
            .share_mode(0)
            .open(dst.path())
            .unwrap();
        let tmp = TempFile::beside(dst.path());
        let staged = tmp.path().to_owned();
        fs::write(&staged, b"new").unwrap();
        assert!(tmp.commit(dst.path()).is_err());
        drop(lock);
        assert_eq!(fs::read(dst.path()).unwrap(), b"old");
        assert!(!staged.exists());
    }

    #[test]
    fn directory_is_never_replaced_by_a_file() {
        let dir = TempFile::new("dir");
        fs::create_dir(dir.path()).unwrap();
        let child = dir.path().join("keep");
        fs::write(&child, b"keep").unwrap();
        assert!(write_atomic(dir.path(), b"bad").is_err());
        assert_eq!(fs::read(&child).unwrap(), b"keep");
        fs::remove_file(child).unwrap();
        fs::remove_dir(dir.path()).unwrap();
    }
}
