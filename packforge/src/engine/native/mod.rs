//! 7-Zip 原生引擎（`7z.dll`）。
//!
//! 引擎分工见 `DEVELOPMENT.md` 的「引擎层」：官方 C++ 实现负责 7z 创建、
//! RAR / ISO / CAB / LZH / ZPAQ 等解压、ZIP 的非标准方法；Rust 侧只保留
//! CSA、ZIP 的 Store/Deflate、TAR、单流与界面层。
//!
//! 加载规则：只从程序目录按绝对路径加载，不读 PATH、不读当前目录，
//! 避免同名 DLL 劫持。找不到时返回 `None`，调用方给出「缺少原生引擎」的提示，
//! 而不是让程序崩溃或静默降级。

mod extract;
mod sevenzip;
mod write;

pub use extract::{extract_all, extract_selected, list_entries, test_archive};
pub use write::{create_7z, create_encoded, SevenZOptions};

use std::ffi::c_void;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{anyhow, bail, Result};
use windows_sys::Win32::Foundation::{FreeLibrary, SysFreeString, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use sevenzip::*;

/// 7z.dll 的导出函数。句柄在进程生命周期内一直有效，
/// 导出函数本身可跨线程调用（每次 `CreateObject` 得到独立对象）。
struct Api {
    /// 句柄只为「不卸载」而持有：进程存活期间 7z.dll 一直有效，
    /// 避免卸载后仍有对象在别处被使用。
    _module: HMODULE,
    create_object: CreateObjectFn,
    get_number_of_formats: GetNumberOfFormatsFn,
    get_handler_property2: GetHandlerProperty2Fn,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: OnceLock<Option<Api>> = OnceLock::new();
static FORMATS: OnceLock<Vec<Handler>> = OnceLock::new();

/// 一种格式的处理器。
pub struct Handler {
    pub name: String,
    pub ext: Vec<String>,
    pub clsid: Guid,
}

/// 列目录用到的条目信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub encrypted: bool,
}

/// 引擎是否可用。界面和命令行用它决定提示文案。
pub fn available() -> bool {
    api().is_some()
}

/// 实际加载到的 7z.dll 路径，用于日志与诊断。
pub fn engine_path() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file())
}

/// 已注册的格式列表（来自 `GetHandlerProperty2`）。
pub fn handlers() -> &'static [Handler] {
    formats()
}

fn api() -> Option<&'static Api> {
    API.get_or_init(load).as_ref()
}

fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // 安装版与便携版都要求 dll 与 exe 同目录
            v.push(dir.join("7z.dll"));
        }
    }
    // 开发构建直接读仓库里的副本，省去手工复制到 target
    #[cfg(debug_assertions)]
    v.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../native")
            .join("x64")
            .join("7z.dll"),
    );
    v
}

fn load() -> Option<Api> {
    for path in candidates() {
        if !path.is_file() {
            continue;
        }
        let wide: Vec<u16> = {
            use std::os::windows::ffi::OsStrExt;
            path.as_os_str().encode_wide().chain([0]).collect()
        };
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() {
            continue;
        }
        unsafe {
            let create_object: Option<CreateObjectFn> = sym(module, b"CreateObject\0");
            let get_number_of_formats: Option<GetNumberOfFormatsFn> =
                sym(module, b"GetNumberOfFormats\0");
            let get_handler_property2: Option<GetHandlerProperty2Fn> =
                sym(module, b"GetHandlerProperty2\0");
            match (create_object, get_number_of_formats, get_handler_property2) {
                (Some(c), Some(n), Some(h)) => {
                    return Some(Api {
                        _module: module,
                        create_object: c,
                        get_number_of_formats: n,
                        get_handler_property2: h,
                    })
                }
                _ => {
                    FreeLibrary(module);
                }
            }
        }
    }
    None
}

/// 按名字取导出地址并转成具体函数指针。
unsafe fn sym<T: Copy>(module: HMODULE, name: &[u8]) -> Option<T> {
    debug_assert!(name.ends_with(b"\0"));
    let p = GetProcAddress(module, name.as_ptr())?;
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of_val(&p));
    Some(std::mem::transmute_copy(&p))
}

fn formats() -> &'static [Handler] {
    FORMATS.get_or_init(|| {
        let Some(api) = api() else {
            return Vec::new();
        };
        unsafe {
            let mut total = 0u32;
            if (api.get_number_of_formats)(&mut total) != S_OK {
                return Vec::new();
            }
            let mut out = Vec::with_capacity(total as usize);
            for i in 0..total {
                let mut name = PropVariant::zeroed();
                let mut ext = PropVariant::zeroed();
                let mut clsid = PropVariant::zeroed();
                let ok = (api.get_handler_property2)(i, HP_NAME, &mut name) == S_OK
                    && (api.get_handler_property2)(i, HP_EXTENSION, &mut ext) == S_OK
                    && (api.get_handler_property2)(i, HP_CLASS_ID, &mut clsid) == S_OK;
                if ok && clsid.vt == VT_BSTR {
                    out.push(Handler {
                        name: if name.vt == VT_BSTR {
                            bstr_to_string(name.bstr())
                        } else {
                            String::new()
                        },
                        ext: if ext.vt == VT_BSTR {
                            bstr_to_string(ext.bstr())
                                .split_whitespace()
                                .map(|s| s.to_ascii_lowercase())
                                .collect()
                        } else {
                            Vec::new()
                        },
                        clsid: clsid.guid(),
                    });
                }
                SysFreeString(name.bstr());
                SysFreeString(ext.bstr());
                SysFreeString(clsid.bstr());
            }
            out
        }
    })
}

/// 打开归档并列出全部条目。
///
/// 这一步只读文件头和文件列表，不碰数据块，所以对固实归档也很快。
pub fn list(path: &Path) -> Result<Vec<Entry>> {
    let (arch, _stream, _handler) = unsafe { open_with(path, std::ptr::null_mut())? };
    unsafe {
        let mut count = 0u32;
        let hr = ((*arch.vtbl).get_number_of_items)(arch.ptr, &mut count);
        if hr != S_OK {
            bail!("读取条目数失败：{}", hr_text(hr));
        }
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            out.push(read_entry(arch.ptr, arch.vtbl, i));
        }
        Ok(out)
    }
}

/// 依次尝试各个处理器打开归档，扩展名匹配的排前面。
///
/// RAR4 与 RAR5 是 7-Zip 里两个独立处理器，扩展名都是 `rar`；
/// 只按扩展名取第一个，用 RAR4 处理器打开 RAR5 文件会直接返回 `S_FALSE`。
/// 这里退化为「挨个试」，成功的那个才是真正的处理器。
pub(super) unsafe fn open_with(
    path: &Path,
    open_cb: *mut c_void,
) -> Result<(ArchiveGuard, StreamGuard, &'static Handler)> {
    let api = api().ok_or_else(|| {
        anyhow!("缺少原生引擎 7z.dll：请将安装包或便携包里的 7z.dll 放在程序目录下")
    })?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut order: Vec<&'static Handler> = formats().iter().collect();
    order.sort_by_key(|h| u8::from(!h.ext.contains(&ext)));

    let mut last = String::from("没有可用的处理器");
    for h in order {
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) => {
                return Err(anyhow::Error::new(e).context(format!("打开失败：{}", path.display())))
            }
        };
        let stream = StreamGuard(Stream::into_raw_stream(file));
        let mut obj: *mut c_void = std::ptr::null_mut();
        let hr = (api.create_object)(&h.clsid, &IID_IINARCHIVE, &mut obj);
        if hr != S_OK || obj.is_null() {
            last = hr_text(hr);
            continue;
        }
        let arch = ArchiveGuard::new(obj);
        // 签名搜索窗口：7-Zip 官方客户端示例用 8 MiB。
        // 传 0 会让自解压包、带注释的 RAR 等「头部有偏移」的归档直接打不开。
        let check = 1u64 << 23;
        let hr = ((*arch.vtbl).open)(arch.ptr, stream.0, &check as *const u64, open_cb);
        if hr == S_OK {
            return Ok((arch, stream, h));
        }
        last = hr_text(hr);
    }
    bail!("原生引擎打不开这个归档（最后一次错误：{last}）")
}

unsafe fn read_entry(ptr: *mut c_void, vtbl: *const InArchiveVtbl, index: u32) -> Entry {
    let get = (*vtbl).get_property;

    let mut p = PropVariant::zeroed();
    let path = if get(ptr, index, KPID_PATH, &mut p) == S_OK && p.vt == VT_BSTR {
        let s = bstr_to_string(p.bstr());
        SysFreeString(p.bstr());
        s
    } else {
        String::new()
    };

    let mut d = PropVariant::zeroed();
    let is_dir = get(ptr, index, KPID_IS_DIR, &mut d) == S_OK && d.vt == VT_BOOL && d.bool_val();

    let mut s = PropVariant::zeroed();
    let size = if get(ptr, index, KPID_SIZE, &mut s) == S_OK && (s.vt == VT_UI8 || s.vt == VT_UI4) {
        s.u64_val()
    } else {
        0
    };

    let mut e = PropVariant::zeroed();
    let encrypted =
        get(ptr, index, KPID_ENCRYPTED, &mut e) == S_OK && e.vt == VT_BOOL && e.bool_val();

    Entry {
        path,
        is_dir,
        size,
        encrypted,
    }
}

/// 归档对象的关闭与释放顺序固定：先 `Close`，再 `Release`。
pub(super) struct ArchiveGuard {
    ptr: *mut c_void,
    vtbl: *const InArchiveVtbl,
}

impl ArchiveGuard {
    fn new(ptr: *mut c_void) -> Self {
        let vtbl = unsafe { (*(ptr as *const InArchive)).vtbl };
        Self { ptr, vtbl }
    }
}

impl Drop for ArchiveGuard {
    fn drop(&mut self) {
        unsafe {
            ((*self.vtbl).close)(self.ptr);
            ((*self.vtbl).release)(self.ptr);
        }
    }
}

/// 文件流的引用计数由 7z.dll 与我们一起持有，退出时必须显式释放一次。
pub(super) struct StreamGuard(*mut c_void);

impl Drop for StreamGuard {
    fn drop(&mut self) {
        unsafe { release_stream(self.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn lists_zip_via_native_engine() {
        if !available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let dir = std::env::temp_dir().join("mio-native-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.zip");
        {
            let f = File::create(&path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("a.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"hello").unwrap();
            zw.finish().unwrap();
        }
        let items = list(&path).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, "a.txt");
        assert_eq!(items[0].size, 5);
        assert!(!items[0].is_dir);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lists_real_7z_file() {
        if !available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        // 用系统 7z.exe 生成样本；没装 7-Zip 的机器跳过这条，
        // 7z 容器的 COM 链路与 zip 完全一致，zip 用例已覆盖主要路径。
        let exe = Path::new("C:\\Program Files\\7-Zip\\7z.exe");
        if !exe.is_file() {
            eprintln!("跳过：没找到 7z.exe");
            return;
        }
        let dir = std::env::temp_dir().join("mio-native-test");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.txt");
        std::fs::write(&src, b"hello").unwrap();
        let path = dir.join("sample.7z");
        let _ = std::fs::remove_file(&path);
        let out = std::process::Command::new(exe)
            .arg("a")
            .arg("-y")
            .arg(&path)
            .arg(&src)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "7z 创建失败：{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let items = list(&path).unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].path.ends_with("a.txt"));
        assert_eq!(items[0].size, 5);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&src);
    }

    /// RAR4 与 RAR5 是两个处理器、扩展名都是 rar，只试第一个会打不开另一种。
    #[test]
    fn lists_rar5_despite_shared_extension() {
        if !available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let rar = Path::new("C:\\Program Files\\WinRAR\\Rar.exe");
        if !rar.is_file() {
            eprintln!("跳过：没找到 Rar.exe");
            return;
        }
        let dir = std::env::temp_dir().join("mio-native-test");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("r.txt");
        std::fs::write(&src, b"rar").unwrap();
        let path = dir.join("sample.rar");
        let _ = std::fs::remove_file(&path);
        let out = std::process::Command::new(rar)
            .current_dir(&dir)
            .args(["a", "-idq", "-m0", "sample.rar", "r.txt"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "创建 RAR 失败：{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let items = list(&path).unwrap();
        assert!(items.iter().any(|e| e.path.ends_with("r.txt")));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&src);
    }

    #[test]
    fn recognises_common_formats() {
        if !available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let exts: Vec<&str> = formats()
            .iter()
            .flat_map(|h| h.ext.iter().map(|s| s.as_str()))
            .collect();
        for want in ["7z", "zip", "rar", "tar", "iso", "cab", "lzh", "wim"] {
            assert!(exts.contains(&want), "缺少格式：{want}");
        }
    }
}
