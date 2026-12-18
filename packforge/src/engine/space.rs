//! 按实际落盘目录检查当前用户可用的空间。网络盘无法查询时仍允许写入。
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::UI::Shell::SHGetDiskFreeSpaceExW;

pub(super) fn available(dir: &Path) -> Option<u64> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let parent = dir.ancestors().find(|p| p.is_dir())?;
    let path: Vec<u16> = parent.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    // SAFETY: path 末尾有 NUL，bytes 在整个调用期间可写，其余两项不需要。
    let ok = unsafe {
        SHGetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(bytes)
}

fn compare(dir: &Path, need: u64, free: Option<u64>, stage: &str) -> anyhow::Result<()> {
    if let Some(free) = free.filter(|n| *n < need) {
        anyhow::bail!(
            "{stage}空间不足：{}，预计需要 {} MiB，可用 {} MiB。请释放空间或更换目录。",
            dir.display(),
            need.div_ceil(1 << 20),
            free >> 20
        );
    }
    Ok(())
}

pub fn ensure(dir: &Path, need: u64, stage: &str) -> anyhow::Result<()> {
    if need == 0 {
        return Ok(());
    }
    compare(dir, need, available(dir), stage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_existing_parent_and_handles_unknown_capacity() {
        let path = std::env::temp_dir()
            .join("mio-space-uncreated")
            .join("nested");
        assert!(available(&path).is_some());
        assert!(ensure(&path, u64::MAX, "分卷合并").is_err());
        assert!(compare(&path, 123, Some(123), "目标盘").is_ok());
        assert!(compare(&path, 123, None, "目标盘").is_ok());
        let msg = compare(&path, 124, Some(123), "临时盘")
            .unwrap_err()
            .to_string();
        assert!(msg.contains("临时盘") && msg.contains("可用"));
    }
}
