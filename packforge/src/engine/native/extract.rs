//! 原生引擎的解压路径：实现 `IArchiveExtractCallback` 与
//! `IArchiveOpenVolumeCallback`，把 7z.dll 解出的数据流写到目标目录。
//!
//! 分卷 RAR 能解开，全靠 `IArchiveOpenVolumeCallback::GetStream`：跨卷时
//! 7z.dll 会向调用方要下一卷的文件名，我们按同目录打开即可。`unrar` 0.5.8
//! 的高层封装把这一步直接拒绝了，所以单卷仍走原来的 Rust 路径。
//!
//! 加密分卷通过 `ICryptoGetTextPassword` 取密码，`-p`（只加密数据）与
//! `-hp`（连文件名一起加密）两种都支持；密码错误时返回 `Fail::NeedPassword`。

use std::ffi::c_void;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};

use super::sevenzip::*;
use super::Entry;
use crate::engine::archive::{layout_of, target_for, top_dir};
use crate::engine::conflicts::{ConflictAct, ConflictReq, Conflicts};
use crate::engine::error::Fail;
use crate::engine::fsutil::{ensure_parent, exists_any, long_path, safe_rel, shorten, TempFile};
use crate::engine::progress::{Progress, RowState};
use crate::engine::Outcome;

const S_FALSE: Hresult = 1;
const E_ABORT: Hresult = -2147467260; // 0x80004004
const E_OUTOFMEMORY: Hresult = -2147024882; // 0x8007000E

/// WinZip 分卷 ZIP 要打开最后的 `.zip`，由 7z.dll 再去索要 `.z01` 等。
fn real_src(src: &Path) -> PathBuf {
    crate::engine::archive::winzip_split_zip(src).unwrap_or_else(|| src.to_path_buf())
}

/// 解压过程中的共享状态。回调由 7z.dll 在我们调用 `Extract` 的线程上同步触发，
/// 所以内部不需要锁，只需要一个稳定的地址。
struct Sink<'a> {
    items: &'a [Entry],
    target: PathBuf,
    prog: &'a Progress,
    conflicts: &'a Conflicts,
    row: Option<(u64, PathBuf, u64)>,
    pending: Option<TempFile>,
    files: usize,
    bytes: u64,
    last: u64,
    failed: Option<i32>,
    aborted: bool,
    /// 测试模式：不落盘，只让 7z.dll 校验数据与 CRC
    test: bool,
}

#[repr(C)]
struct ExtractCb<'a> {
    vtbl: *const ExtractVtbl,
    refs: u32,
    sink: *mut Sink<'a>,
    crypto: *mut CryptoCb,
}

type QiFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult;
type AddRefFn = unsafe extern "system" fn(*mut c_void) -> u32;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

#[repr(C)]
struct ExtractVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    set_total: unsafe extern "system" fn(*mut c_void, u64) -> Hresult,
    set_completed: unsafe extern "system" fn(*mut c_void, *const u64) -> Hresult,
    get_stream: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void, u32) -> Hresult,
    prepare_operation: unsafe extern "system" fn(*mut c_void, u32) -> Hresult,
    set_operation_result: unsafe extern "system" fn(*mut c_void, i32) -> Hresult,
}

#[repr(C)]
struct OutVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    write: unsafe extern "system" fn(*mut c_void, *const c_void, u32, *mut u32) -> Hresult,
}

#[repr(C)]
struct OutStream {
    vtbl: *const OutVtbl,
    refs: u32,
    file: File,
}

static EXTRACT_VTBL: ExtractVtbl = ExtractVtbl {
    qi: extract_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    set_total,
    set_completed,
    get_stream,
    prepare_operation: ignore_prepare,
    set_operation_result,
};

static OUT_VTBL: OutVtbl = OutVtbl {
    qi: out_qi,
    add_ref: out_add_ref,
    release: out_release,
    write: out_write,
};

#[repr(C)]
struct OpenCb<'a> {
    vtbl: *const OpenVtbl,
    refs: u32,
    volume: *mut VolumeCb<'a>,
    crypto: *mut CryptoCb,
}

/// 单独的密码回调对象。`ICryptoGetTextPassword` 的 vtable 与
/// Extract / Open 回调的布局不同（第四槽是取密码），
/// 所以不能在原对象上直接应答 QI，只能另建一个对象返回。
#[repr(C)]
struct CryptoCb {
    vtbl: *const CryptoVtbl,
    refs: u32,
    password: String,
}

#[repr(C)]
struct CryptoVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    get_text_password: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> Hresult,
}

static CRYPTO_VTBL: CryptoVtbl = CryptoVtbl {
    qi: crypto_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    get_text_password: crypto_get_text_password,
};

unsafe extern "system" fn crypto_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == iid_unknown() || *iid == IID_ICRYPTOGETTEXTPASSWORD {
        cb_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

/// 返回 `S_OK` 并给出密码；没有密码时返回 `S_FALSE`，
/// 7-Zip 会按空密码继续尝试。
unsafe extern "system" fn crypto_get_text_password(
    this: *mut c_void,
    out: *mut *mut u16,
) -> Hresult {
    if out.is_null() {
        return E_FAIL;
    }
    *out = std::ptr::null_mut();
    let cb = &*(this as *const CryptoCb);
    if cb.password.is_empty() {
        return S_FALSE;
    }
    let wide: Vec<u16> = cb.password.encode_utf16().chain([0]).collect();
    let b = windows_sys::Win32::Foundation::SysAllocString(wide.as_ptr());
    if b.is_null() {
        return E_OUTOFMEMORY;
    }
    *out = b as *mut u16;
    S_OK
}

#[repr(C)]
struct VolumeCb<'a> {
    vtbl: *const VolumeVtbl,
    refs: u32,
    dir: &'a Path,
    /// 首卷的文件名。7-Zip 靠 `GetProperty(kpidName)` 拿它推导后续卷名，
    /// 返回空值不会立刻报错，但跨卷时会直接失败且不来要下一卷。
    name: String,
}

#[repr(C)]
struct OpenVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    set_total: unsafe extern "system" fn(*mut c_void, *const u64, *const u64) -> Hresult,
    set_completed: unsafe extern "system" fn(*mut c_void, *const u64, *const u64) -> Hresult,
}

#[repr(C)]
struct VolumeVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    get_property: unsafe extern "system" fn(*mut c_void, u32, *mut PropVariant) -> Hresult,
    get_stream: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> Hresult,
}

static OPEN_VTBL: OpenVtbl = OpenVtbl {
    qi: open_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    set_total: ignore_open_progress,
    set_completed: ignore_open_progress,
};

static VOLUME_VTBL: VolumeVtbl = VolumeVtbl {
    qi: volume_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    get_property: volume_property,
    get_stream: volume_stream,
};

unsafe extern "system" fn ignore_prepare(_: *mut c_void, _: u32) -> Hresult {
    S_OK
}

unsafe extern "system" fn ignore_open_progress(
    _: *mut c_void,
    _: *const u64,
    _: *const u64,
) -> Hresult {
    S_OK
}

/// 7-Zip 只在这里问 `kpidName`（4），拿到首卷文件名后据此推导每一卷。
unsafe extern "system" fn volume_property(
    this: *mut c_void,
    prop: u32,
    value: *mut PropVariant,
) -> Hresult {
    if value.is_null() {
        return E_FAIL;
    }
    if prop != 4 {
        return S_FALSE;
    }
    let cb = &*(this as *const VolumeCb);
    let wide: Vec<u16> = cb.name.encode_utf16().chain([0]).collect();
    let b = windows_sys::Win32::Foundation::SysAllocString(wide.as_ptr());
    if b.is_null() {
        return E_FAIL;
    }
    (*value).vt = VT_BSTR;
    (*value).data[0] = b as usize;
    S_OK
}

/// 解全部条目。返回值与 `rar::extract` 一致，便于直接在分派处替换。
/// 分卷 RAR 与 ISO / CAB / LZH 都走这里。
pub fn extract_all(
    src: &Path,
    out_dir: &Path,
    password: Option<&str>,
    prog: &Progress,
    conflicts: &Conflicts,
    out_dest: &mut PathBuf,
) -> Result<Outcome> {
    if !super::available() {
        bail!("缺少原生引擎 7z.dll：解压这种归档需要它，请使用完整的安装版或便携包");
    }
    let src = real_src(src);
    let src = src.as_path();
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let volume = VolumeCb {
        vtbl: &VOLUME_VTBL,
        refs: 1,
        dir,
        name,
    };
    let volume_ptr = &volume as *const VolumeCb as *mut VolumeCb;
    let crypto = CryptoCb {
        vtbl: &CRYPTO_VTBL,
        refs: 1,
        password: password.unwrap_or("").to_string(),
    };
    let crypto_ptr = &crypto as *const CryptoCb as *mut CryptoCb;
    let open_cb = OpenCb {
        vtbl: &OPEN_VTBL,
        refs: 1,
        volume: volume_ptr,
        crypto: crypto_ptr,
    };
    let open_ptr = &open_cb as *const OpenCb as *mut c_void;

    let (arch, _stream, _handler) = unsafe { super::open_with(src, open_ptr)? };

    unsafe {
        let items = read_items(arch.ptr, arch.vtbl)?;
        let shape: Vec<(String, bool)> = items.iter().map(|e| (e.path.clone(), e.is_dir)).collect();
        let layout = layout_of(shape);
        let target = target_for(out_dir, &layout, src, conflicts.route);
        *out_dest = top_dir(out_dir, &layout, &target);

        let has_password = password.map(|p| !p.is_empty()).unwrap_or(false);
        if !has_password && items.iter().any(|e| e.encrypted && !e.is_dir) {
            // 提前拦下：让界面直接弹密码框，而不是等 7-Zip 报一个模糊的数据错误。
            // 这一步只读条目属性，不会写任何文件。
            return Err(anyhow::Error::new(Fail::NeedPassword));
        }
        run_extract(
            &arch,
            crypto_ptr,
            ExtractPlan {
                items: &items,
                target: &target,
                indices: None,
                has_password,
            },
            prog,
            conflicts,
        )
    }
}

/// 只解预览里选中的条目，落点规则与 ZIP / RAR 的「解出选中项」一致：
/// 保留包内路径，直接写到 `dest`，不再套一层归档名目录。
pub fn extract_selected(
    src: &Path,
    dest: &Path,
    names: &[String],
    password: Option<&str>,
    prog: &Progress,
    conflicts: &Conflicts,
) -> Result<Outcome> {
    if !super::available() {
        bail!("缺少原生引擎 7z.dll：解压这种归档需要它，请使用完整的安装版或便携包");
    }
    let src = real_src(src);
    let src = src.as_path();
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let volume = VolumeCb {
        vtbl: &VOLUME_VTBL,
        refs: 1,
        dir,
        name,
    };
    let volume_ptr = &volume as *const VolumeCb as *mut VolumeCb;
    let crypto = CryptoCb {
        vtbl: &CRYPTO_VTBL,
        refs: 1,
        password: password.unwrap_or("").to_string(),
    };
    let crypto_ptr = &crypto as *const CryptoCb as *mut CryptoCb;
    let open_cb = OpenCb {
        vtbl: &OPEN_VTBL,
        refs: 1,
        volume: volume_ptr,
        crypto: crypto_ptr,
    };
    let open_ptr = &open_cb as *const OpenCb as *mut c_void;
    let (arch, _stream, _handler) = unsafe { super::open_with(src, open_ptr)? };

    unsafe {
        let items = read_items(arch.ptr, arch.vtbl)?;
        let want: std::collections::HashSet<String> =
            names.iter().map(|n| n.replace('\\', "/")).collect();
        let indices: Vec<u32> = items
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.is_dir && want.contains(&e.path.replace('\\', "/")))
            .map(|(i, _)| i as u32)
            .collect();
        if indices.is_empty() {
            return Ok(Outcome::default());
        }
        let has_password = password.map(|p| !p.is_empty()).unwrap_or(false);
        let encrypted = indices
            .iter()
            .any(|&i| items.get(i as usize).map(|e| e.encrypted).unwrap_or(false));
        if !has_password && encrypted {
            return Err(anyhow::Error::new(Fail::NeedPassword));
        }
        run_extract(
            &arch,
            crypto_ptr,
            ExtractPlan {
                items: &items,
                target: dest,
                indices: Some(&indices),
                has_password,
            },
            prog,
            conflicts,
        )
    }
}

/// 列条目，带卷回调与密码。分卷 RAR 的目录只有 7z.dll 能完整读出。
pub fn list_entries(src: &Path, password: Option<&str>) -> Result<Vec<Entry>> {
    if !super::available() {
        bail!("缺少原生引擎 7z.dll：解压这种归档需要它，请使用完整的安装版或便携包");
    }
    let src = real_src(src);
    let src = src.as_path();
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let volume = VolumeCb {
        vtbl: &VOLUME_VTBL,
        refs: 1,
        dir,
        name,
    };
    let volume_ptr = &volume as *const VolumeCb as *mut VolumeCb;
    let crypto = CryptoCb {
        vtbl: &CRYPTO_VTBL,
        refs: 1,
        password: password.unwrap_or("").to_string(),
    };
    let crypto_ptr = &crypto as *const CryptoCb as *mut CryptoCb;
    let open_cb = OpenCb {
        vtbl: &OPEN_VTBL,
        refs: 1,
        volume: volume_ptr,
        crypto: crypto_ptr,
    };
    let open_ptr = &open_cb as *const OpenCb as *mut c_void;
    let (arch, _stream, _handler) = unsafe { super::open_with(src, open_ptr)? };
    unsafe { read_items(arch.ptr, arch.vtbl) }
}

/// 用 7z.dll 的测试模式整包校验：只读数据、验 CRC，不往磁盘写任何条目。
pub fn test_archive(src: &Path, password: Option<&str>, prog: &Progress) -> Result<Outcome> {
    if !super::available() {
        bail!("缺少原生引擎 7z.dll：校验这种归档需要它，请使用完整的安装版或便携包");
    }
    let src = real_src(src);
    let src = src.as_path();
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let volume = VolumeCb {
        vtbl: &VOLUME_VTBL,
        refs: 1,
        dir,
        name,
    };
    let volume_ptr = &volume as *const VolumeCb as *mut VolumeCb;
    let crypto = CryptoCb {
        vtbl: &CRYPTO_VTBL,
        refs: 1,
        password: password.unwrap_or("").to_string(),
    };
    let crypto_ptr = &crypto as *const CryptoCb as *mut CryptoCb;
    let open_cb = OpenCb {
        vtbl: &OPEN_VTBL,
        refs: 1,
        volume: volume_ptr,
        crypto: crypto_ptr,
    };
    let open_ptr = &open_cb as *const OpenCb as *mut c_void;
    let (arch, _stream, _handler) = unsafe { super::open_with(src, open_ptr)? };

    unsafe {
        let items = read_items(arch.ptr, arch.vtbl)?;
        let has_password = password.map(|p| !p.is_empty()).unwrap_or(false);
        let encrypted = items.iter().any(|e| !e.is_dir && e.encrypted);
        if !has_password && encrypted {
            return Err(anyhow::Error::new(Fail::NeedPassword));
        }
        let total: u64 = items.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        prog.set_total_floor(prog.done() + total);
        prog.set_phase("7-Zip 校验中…");

        // 测试模式不会触发同名询问，给一个永不提问的闸门即可
        let conflicts = Conflicts::with_policy(ConflictAct::Skip);
        let mut sink = Sink {
            items: &items,
            target: PathBuf::new(),
            prog,
            conflicts: &conflicts,
            row: None,
            pending: None,
            files: 0,
            bytes: 0,
            last: 0,
            failed: None,
            aborted: false,
            test: true,
        };
        let cb = ExtractCb {
            vtbl: &EXTRACT_VTBL,
            refs: 1,
            sink: &mut sink as *mut Sink,
            crypto: crypto_ptr,
        };
        let cb_ptr = &cb as *const ExtractCb as *mut c_void;

        // 第 4 个参数 1 = NExtract::NMode::kTest
        let hr = ((*arch.vtbl).extract)(arch.ptr, std::ptr::null(), u32::MAX, 1, cb_ptr);
        prog.clear_current();
        if sink.aborted || hr == E_ABORT {
            return Err(crate::engine::error::bail_cancel());
        }
        if let Some(code) = sink.failed {
            return Err(operation_error(code, has_password));
        }
        if hr != S_OK {
            return Err(anyhow!("校验失败：{}", hr_text(hr)));
        }
        Ok(Outcome {
            files: sink.files,
            bytes: sink.bytes,
        })
    }
}

struct ExtractPlan<'a> {
    items: &'a [Entry],
    target: &'a Path,
    indices: Option<&'a [u32]>,
    has_password: bool,
}

/// `indices` 为 `None` 时解全部；否则只解这些下标（7-Zip 的 `Extract` 原生支持）。
unsafe fn run_extract(
    arch: &super::ArchiveGuard,
    crypto_ptr: *mut CryptoCb,
    plan: ExtractPlan<'_>,
    prog: &Progress,
    conflicts: &Conflicts,
) -> Result<Outcome> {
    let ExtractPlan {
        items,
        target,
        indices,
        has_password,
    } = plan;
    // 整包时目录条目 7-Zip 不会回调，提前建好；选中项不建无关目录
    if indices.is_none() {
        for e in items {
            if e.is_dir {
                if let Some(rel) = safe_rel(Path::new(&e.path.replace('\\', "/"))) {
                    let _ = fs::create_dir_all(long_path(target.join(rel)));
                }
            }
        }
    }

    let total: u64 = match indices {
        Some(v) => v
            .iter()
            .filter_map(|&i| items.get(i as usize))
            .filter(|e| !e.is_dir)
            .map(|e| e.size)
            .fold(0, u64::saturating_add),
        None => items
            .iter()
            .filter(|e| !e.is_dir)
            .map(|e| e.size)
            .fold(0, u64::saturating_add),
    };
    crate::engine::space::ensure(target, total, "解压目录")?;
    prog.set_total_floor(prog.done().saturating_add(total));
    prog.set_phase("原生引擎解压…");

    let mut sink = Sink {
        items,
        target: target.to_path_buf(),
        prog,
        conflicts,
        row: None,
        pending: None,
        files: 0,
        bytes: 0,
        last: 0,
        failed: None,
        aborted: false,
        test: false,
    };
    let cb = ExtractCb {
        vtbl: &EXTRACT_VTBL,
        refs: 1,
        sink: &mut sink as *mut Sink,
        crypto: crypto_ptr,
    };
    let cb_ptr = &cb as *const ExtractCb as *mut c_void;

    let (idx_ptr, idx_count) = match indices {
        Some(v) => (v.as_ptr(), v.len() as u32),
        None => (std::ptr::null(), u32::MAX),
    };
    let hr = ((*arch.vtbl).extract)(arch.ptr, idx_ptr, idx_count, 0, cb_ptr);
    prog.clear_current();
    if sink.aborted || hr == E_ABORT {
        return Err(crate::engine::error::bail_cancel());
    }
    if let Some(code) = sink.failed {
        return Err(operation_error(code, has_password));
    }
    if hr != S_OK {
        return Err(anyhow!("解压失败：{}", hr_text(hr)));
    }
    Ok(Outcome {
        files: sink.files,
        bytes: sink.bytes,
    })
}

fn operation_error(code: i32, has_password: bool) -> anyhow::Error {
    match code {
        // SetOperationResult 的结果码与 7-Zip 的 NArchive::NExtract::NOperationResult 一致
        1 => anyhow!("不支持的压缩方法"),
        2 => anyhow!("数据错误：条目已损坏，或密码不正确"),
        3 => anyhow!("CRC 校验失败：条目已损坏"),
        5 => anyhow!("数据提前结束：分卷可能不完整"),
        // 带密码还失败，说明密码不对；没带密码则是需要输入
        9 if has_password => anyhow::Error::new(Fail::WrongPassword),
        9 => anyhow::Error::new(Fail::NeedPassword),
        _ => anyhow!("解压失败：操作结果码 {code}"),
    }
}

unsafe fn read_items(ptr: *mut c_void, vtbl: *const InArchiveVtbl) -> Result<Vec<Entry>> {
    let mut count = 0u32;
    let hr = ((*vtbl).get_number_of_items)(ptr, &mut count);
    if hr != S_OK {
        bail!("读取条目数失败：{}", hr_text(hr));
    }
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        out.push(super::read_entry(ptr, vtbl, i));
    }
    Ok(out)
}

// ---------- ExtractCallback ----------

unsafe fn sink<'a>(this: *mut c_void) -> &'a mut Sink<'a> {
    &mut *((*(this as *mut ExtractCb)).sink)
}

unsafe extern "system" fn extract_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == iid_unknown() || *iid == IID_IARCHIVEEXTRACTCALLBACK {
        cb_add_ref(this);
        *out = this;
        return S_OK;
    }
    if *iid == IID_ICRYPTOGETTEXTPASSWORD {
        let c = (*(this as *mut ExtractCb)).crypto;
        if c.is_null() {
            return E_NOINTERFACE;
        }
        cb_add_ref(c as *mut c_void);
        *out = c as *mut c_void;
        return S_OK;
    }
    E_NOINTERFACE
}

const fn iid_unknown() -> Guid {
    Guid {
        d1: 0,
        d2: 0,
        d3: 0,
        d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
    }
}

/// 所有回调对象的头部布局相同：vtbl 指针 + 引用计数。
/// 引用计数只用于满足 COM 协议，对象的实际生命周期由 Rust 侧的栈变量掌握。
#[repr(C)]
struct ComHead {
    _vtbl: *const c_void,
    refs: u32,
}

unsafe fn head(this: *mut c_void) -> &'static mut ComHead {
    &mut *(this as *mut ComHead)
}

unsafe extern "system" fn cb_add_ref(this: *mut c_void) -> u32 {
    let h = head(this);
    h.refs = h.refs.saturating_add(1);
    h.refs
}

unsafe extern "system" fn cb_release(this: *mut c_void) -> u32 {
    let h = head(this);
    h.refs = h.refs.saturating_sub(1);
    h.refs
}

unsafe extern "system" fn set_total(_: *mut c_void, _: u64) -> Hresult {
    S_OK
}
unsafe extern "system" fn set_completed(this: *mut c_void, done: *const u64) -> Hresult {
    let s = sink(this);
    if s.prog.cancelled() {
        s.aborted = true;
        return E_ABORT;
    }
    if !done.is_null() {
        let v = *done;
        if v > s.last {
            s.prog.add_done(v - s.last);
            s.last = v;
        }
    }
    S_OK
}

unsafe extern "system" fn get_stream(
    this: *mut c_void,
    index: u32,
    out: *mut *mut c_void,
    ask: u32,
) -> Hresult {
    let s = sink(this);
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    if s.prog.cancelled() {
        s.aborted = true;
        return E_ABORT;
    }
    // ask：0 = 解压，1 = 测试，2 = 跳过
    if ask != 0 {
        // 测试模式也要记住条目，SetOperationResult 才能累计文件数、字节数，
        // 并在 CRC / 数据错误时把结果码带出去
        if s.test {
            if let Some(item) = s.items.get(index as usize) {
                if !item.is_dir {
                    s.row = Some((u64::MAX, PathBuf::new(), item.size));
                }
            }
        }
        return S_OK;
    }
    let Some(item) = s.items.get(index as usize) else {
        return S_FALSE;
    };
    if item.is_dir {
        return S_OK;
    }
    let Some(rel) = safe_rel(Path::new(&item.path.replace('\\', "/"))) else {
        // 绝对路径或含 `..`：拒绝，防止写到目标目录之外
        s.failed = Some(-1);
        return S_OK;
    };
    let dest = long_path(s.target.join(&rel));
    let row = s
        .prog
        .push_row(rel.to_string_lossy().to_string(), item.size);
    s.prog.touch_row(row);
    s.row = Some((row, dest.clone(), item.size));

    if exists_any(&dest) {
        match s.conflicts.ask(
            ConflictReq {
                path: dest.clone(),
                compress: false,
            },
            s.prog,
        ) {
            ConflictAct::Skip => {
                s.prog.set_row(row, RowState::Skipped, "同名，已跳过");
                s.row = None;
                return S_OK;
            }
            ConflictAct::Cancel => {
                s.aborted = true;
                return E_ABORT;
            }
            ConflictAct::Overwrite => {}
        }
    }
    if ensure_parent(&dest).is_err() {
        s.failed = Some(-2);
        return S_OK;
    }
    let tmp = TempFile::beside(&dest);
    let file = match File::create_new(tmp.path()) {
        Ok(f) => f,
        Err(_) => {
            s.failed = Some(-2);
            return S_OK;
        }
    };
    s.prog
        .set_phase(&format!("展开 {}", shorten(&rel.to_string_lossy(), 42)));
    s.pending = Some(tmp);
    let st = Box::new(OutStream {
        vtbl: &OUT_VTBL,
        refs: 1,
        file,
    });
    if !out.is_null() {
        *out = Box::into_raw(st) as *mut c_void;
    }
    S_OK
}

unsafe extern "system" fn set_operation_result(this: *mut c_void, result: i32) -> Hresult {
    let s = sink(this);
    if let Some((row, dest, size)) = s.row.take() {
        let pending = s.pending.take();
        let result = if result != 0 || s.test {
            result
        } else if s.prog.cancelled() {
            s.aborted = true;
            return E_ABORT;
        } else if pending.is_some_and(|tmp| tmp.commit(&dest).is_ok()) {
            0
        } else {
            -2
        };
        if result == 0 {
            s.files += 1;
            s.bytes += size;
            if row != u64::MAX {
                s.prog.set_row(row, RowState::Done, "");
            }
        } else {
            s.failed = Some(result);
            if row != u64::MAX {
                s.prog.set_row(row, RowState::Failed, "解出失败");
            }
        }
    }
    S_OK
}

// ---------- OutStream ----------

unsafe extern "system" fn out_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    let iid_seq = Guid {
        d1: 0x2317_0F69,
        d2: 0x40C1,
        d3: 0x278A,
        d4: [0, 0, 0, 0x03, 0, 0x02, 0, 0],
    };
    if *iid == iid_unknown() || *iid == iid_seq {
        out_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn out_add_ref(this: *mut c_void) -> u32 {
    let s = &mut *(this as *mut OutStream);
    s.refs = s.refs.saturating_add(1);
    s.refs
}

unsafe extern "system" fn out_release(this: *mut c_void) -> u32 {
    let s = &mut *(this as *mut OutStream);
    s.refs = s.refs.saturating_sub(1);
    let left = s.refs;
    if left == 0 {
        drop(Box::from_raw(this as *mut OutStream));
    }
    left
}

unsafe extern "system" fn out_write(
    this: *mut c_void,
    buf: *const c_void,
    len: u32,
    processed: *mut u32,
) -> Hresult {
    use std::io::Write;
    let s = &mut *(this as *mut OutStream);
    let data = std::slice::from_raw_parts(buf as *const u8, len as usize);
    match s.file.write(data) {
        Ok(n) => {
            if !processed.is_null() {
                *processed = n as u32;
            }
            if n == 0 && len > 0 {
                E_OUTOFMEMORY
            } else {
                S_OK
            }
        }
        Err(_) => E_FAIL,
    }
}

// ---------- OpenCallback / OpenVolumeCallback ----------

unsafe extern "system" fn open_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == iid_unknown() || *iid == IID_IARCHIVEOPENCALLBACK {
        cb_add_ref(this);
        *out = this;
        return S_OK;
    }
    if *iid == IID_IARCHIVEOPENVOLUMECALLBACK {
        let vol = (*(this as *mut OpenCb)).volume as *mut c_void;
        cb_add_ref(vol);
        *out = vol;
        return S_OK;
    }
    if *iid == IID_ICRYPTOGETTEXTPASSWORD {
        let c = (*(this as *mut OpenCb)).crypto;
        if c.is_null() {
            return E_NOINTERFACE;
        }
        cb_add_ref(c as *mut c_void);
        *out = c as *mut c_void;
        return S_OK;
    }
    E_NOINTERFACE
}

unsafe extern "system" fn volume_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == iid_unknown() || *iid == IID_IARCHIVEOPENVOLUMECALLBACK {
        cb_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

/// 7z.dll 跨卷时会拿一个文件名来要下一卷的流。
unsafe extern "system" fn volume_stream(
    this: *mut c_void,
    name: *const u16,
    out: *mut *mut c_void,
) -> Hresult {
    if out.is_null() {
        return E_FAIL;
    }
    *out = std::ptr::null_mut();
    let cb = &*(this as *const VolumeCb);
    let want = wide_to_string(name);
    if want.is_empty() {
        return S_FALSE;
    }
    let candidate = Path::new(&want);
    let path = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        cb.dir.join(&want)
    };
    match File::open(&path) {
        Ok(f) => {
            *out = Stream::into_raw_stream(f);
            S_OK
        }
        Err(_) => S_FALSE,
    }
}

/// `GetStream` 的 name 是普通的 null 结尾宽字符串，**不是 BSTR**，
/// 不能用 `bstr_to_string`（那会读指针前 4 字节当作长度，直接越界）。
unsafe fn wide_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

// 归档与文件流的生命周期由 `super::open_with` 返回的守卫对象负责。
