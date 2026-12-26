//! Native services for archive workers. Independent of UI state and window lifetimes.
use super::*;
use std::{fs::File, os::windows::ffi::OsStrExt, sync::OnceLock};
use windows_sys::Win32::System::LibraryLoader::{
    BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
};

pub(crate) trait ArchiveSystem: Sync {
    fn gb18030(&self, b: &[u8]) -> Option<String>;
    fn local_offset(&self) -> i64;
    fn thumbnail(&self, path: &Path, size: u32) -> Option<(Vec<u8>, u32, u32)>;
    fn available(&self, parent: &Path) -> Option<u64>;
    fn write_at(&self, f: &File, buf: &[u8], off: u64) -> std::io::Result<()>;
    fn resources(&self, path: &Path, resources: &[(usize, usize, Vec<u8>)]) -> anyhow::Result<()>;
    fn refresh(&self, path: &Path);
}
pub(crate) fn system() -> &'static dyn ArchiveSystem {
    &Windows
}
impl ArchiveSystem for Windows {
    fn thumbnail(&self, path: &Path, size: u32) -> Option<(Vec<u8>, u32, u32)> {
        crate::shellthumb::thumbnail(path, size)
    }
    /// GB18030 兜底：国内归档里的 .txt / .nfo 大多是这一档。
    fn gb18030(&self, b: &[u8]) -> Option<String> {
        use windows_sys::Win32::Globalization::MultiByteToWideChar;
        const CP_GB18030: u32 = 54936;
        unsafe {
            let n = MultiByteToWideChar(
                CP_GB18030,
                0,
                b.as_ptr(),
                b.len() as i32,
                std::ptr::null_mut(),
                0,
            );
            if n <= 0 {
                return None;
            }
            let mut out = vec![0u16; n as usize];
            let k = MultiByteToWideChar(
                CP_GB18030,
                0,
                b.as_ptr(),
                b.len() as i32,
                out.as_mut_ptr(),
                n,
            );
            if k <= 0 {
                return None;
            }
            out.truncate(k as usize);
            Some(String::from_utf16_lossy(&out))
        }
    }

    fn local_offset(&self) -> i64 {
        static OFF: OnceLock<i64> = OnceLock::new();
        *OFF.get_or_init(|| unsafe {
            use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
            let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
            // Bias 是「本地时间 + Bias = UTC」，取反才是我要的方向
            let bias = GetTimeZoneInformation(&mut tz);
            if bias == u32::MAX {
                0
            } else {
                // 只算标准时段的 Bias：夏令时那套需要看 SYSTEMTIME，国内用不到
                -(tz.Bias as i64) * 60
            }
        })
    }

    fn available(&self, parent: &Path) -> Option<u64> {
        use windows_sys::Win32::UI::Shell::SHGetDiskFreeSpaceExW;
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

    fn write_at(&self, f: &File, buf: &[u8], off: u64) -> std::io::Result<()> {
        use std::os::windows::fs::FileExt;
        let mut written = 0usize;
        while written < buf.len() {
            let n = f.seek_write(&buf[written..], off + written as u64)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "写入 0 字节",
                ));
            }
            written += n;
        }
        Ok(())
    }

    fn resources(&self, path: &Path, resources: &[(usize, usize, Vec<u8>)]) -> anyhow::Result<()> {
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // The update handle owns only this job's temporary stub. Keep all buffers
        // alive until the final commit and discard on the first failed resource.
        unsafe {
            let update = BeginUpdateResourceW(wide.as_ptr(), 0);
            if update.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            for (kind, id, data) in resources {
                if UpdateResourceW(
                    update,
                    *kind as _,
                    *id as _,
                    0,
                    data.as_ptr().cast(),
                    data.len() as u32,
                ) == 0
                {
                    let err = std::io::Error::last_os_error();
                    EndUpdateResourceW(update, 1);
                    return Err(err.into());
                }
            }
            if EndUpdateResourceW(update, 0) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        Ok(())
    }

    /// Invalidate just the completed EXE, including when its name was reused.
    fn refresh(&self, path: &Path) {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_PATHW};
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: SHCNF_PATHW takes a nul-terminated absolute UTF-16 path.
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEITEM as i32,
                SHCNF_PATHW,
                name.as_ptr().cast(),
                std::ptr::null(),
            );
        }
    }
}
