//! 原生引擎的创建路径：通过 `IOutArchive` 让 7z.dll 写出 `.7z`。
//!
//! 分工与解压一侧对称：条目信息与输入流由我们通过
//! `IArchiveUpdateCallback` 提供，编码、固实块、头部都由官方实现完成。
//! 这样产出的包与 7-Zip 本体完全同源，LZMA2 / BCJ 等细节不用自己维护。
//!
//! 只实现真正用到的槽位：UpdateItems、UpdateCallback 的 8 个方法、
//! IOutStream 的 Write/Seek/SetSize。密码（`-p`/`-hp`）暂不在这条路径上，
//! 界面也只在 ZIP 下收密码，不会出现「收了密码却没加密」的错觉。

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{anyhow, bail, Result};

use super::sevenzip::*;
use crate::engine::error::{bail_cancel, check};
use crate::engine::fsutil::shorten;
use crate::engine::progress::{Progress, RowState};

const E_ABORT: Hresult = -2147467260; // 0x80004004
const E_OUTOFMEMORY: Hresult = -2147024882; // 0x8007000E
const E_INVALIDARG: Hresult = -2147024809; // 0x80070057
const S_FALSE: Hresult = 1;

type QiFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult;
type AddRefFn = unsafe extern "system" fn(*mut c_void) -> u32;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

/// 一个待写入的条目。目录也占一项：空目录不写进去，解压后就消失了。
struct Item {
    disk: PathBuf,
    /// 归档内路径。Windows 侧统一用 `\` 分隔，和 7-Zip 本体一致。
    name: String,
    is_dir: bool,
    size: u64,
    attrib: u32,
    mtime: Option<SystemTime>,
}

// ---------- IOutArchive ----------

#[repr(C)]
struct OutArchiveVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    update_items: unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut c_void) -> Hresult,
    get_file_time_type: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult,
}

#[repr(C)]
struct OutArchive {
    vtbl: *const OutArchiveVtbl,
}

struct OutArchiveGuard {
    ptr: *mut c_void,
    vtbl: *const OutArchiveVtbl,
}

impl Drop for OutArchiveGuard {
    fn drop(&mut self) {
        unsafe { ((*self.vtbl).release)(self.ptr) };
    }
}

// ---------- ISetProperties ----------

#[repr(C)]
struct SetPropsVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    set_properties: unsafe extern "system" fn(
        *mut c_void,
        *const *const u16,
        *const PropVariant,
        u32,
    ) -> Hresult,
}

#[repr(C)]
struct SetProps {
    vtbl: *const SetPropsVtbl,
}

// ---------- IArchiveUpdateCallback ----------

#[repr(C)]
struct UpdateVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    set_total: unsafe extern "system" fn(*mut c_void, u64) -> Hresult,
    set_completed: unsafe extern "system" fn(*mut c_void, *const u64) -> Hresult,
    get_update_item_info:
        unsafe extern "system" fn(*mut c_void, u32, *mut i32, *mut i32, *mut u32) -> Hresult,
    get_property: unsafe extern "system" fn(*mut c_void, u32, u32, *mut PropVariant) -> Hresult,
    get_stream: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> Hresult,
    set_operation_result: unsafe extern "system" fn(*mut c_void, i32) -> Hresult,
}

#[repr(C)]
struct UpdateCb<'a> {
    vtbl: *const UpdateVtbl,
    refs: u32,
    sink: *mut Sink<'a>,
    crypto1: *mut Crypto1Cb,
    crypto2: *mut Crypto2Cb,
}

// ---------- ICryptoGetTextPassword / ICryptoGetTextPassword2 ----------
//
// 创建加密包时 7-Zip 会向更新回调要密码：v2 先问「有没有密码」，
// v1 只取文本。两个接口的 vtable 布局不同，只能各建一个对象再在 QI 里分派。

#[repr(C)]
struct CryptoVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    get_password: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> Hresult,
}

#[repr(C)]
struct Crypto2Vtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    get_password2: unsafe extern "system" fn(*mut c_void, *mut i32, *mut *mut u16) -> Hresult,
}

#[repr(C)]
struct Crypto1Cb {
    vtbl: *const CryptoVtbl,
    refs: u32,
    password: String,
}

#[repr(C)]
struct Crypto2Cb {
    vtbl: *const Crypto2Vtbl,
    refs: u32,
    password: String,
}

static CRYPTO1_VTBL: CryptoVtbl = CryptoVtbl {
    qi: crypto1_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    get_password: crypto1_get,
};

static CRYPTO2_VTBL: Crypto2Vtbl = Crypto2Vtbl {
    qi: crypto2_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    get_password2: crypto2_get,
};

unsafe extern "system" fn crypto1_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == IID_IUNKNOWN || *iid == IID_ICRYPTOGETTEXTPASSWORD {
        cb_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn crypto2_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == IID_IUNKNOWN || *iid == IID_ICRYPTOGETTEXTPASSWORD2 {
        cb_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

/// v1：空密码回 `S_FALSE`，与解压侧的约定一致。
unsafe extern "system" fn crypto1_get(this: *mut c_void, out: *mut *mut u16) -> Hresult {
    if out.is_null() {
        return E_INVALIDARG;
    }
    *out = std::ptr::null_mut();
    let cb = &*(this as *const Crypto1Cb);
    if cb.password.is_empty() {
        return S_FALSE;
    }
    let b = alloc_bstr(&cb.password);
    if b.is_null() {
        return E_OUTOFMEMORY;
    }
    *out = b;
    S_OK
}

/// v2：`passwordIsDefined` 明确告诉 7-Zip 是否启用加密。
unsafe extern "system" fn crypto2_get(
    this: *mut c_void,
    defined: *mut i32,
    out: *mut *mut u16,
) -> Hresult {
    if defined.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    *out = std::ptr::null_mut();
    let cb = &*(this as *const Crypto2Cb);
    if cb.password.is_empty() {
        *defined = 0;
        return S_OK;
    }
    let b = alloc_bstr(&cb.password);
    if b.is_null() {
        return E_OUTOFMEMORY;
    }
    *defined = 1;
    *out = b;
    S_OK
}

struct Sink<'a> {
    items: &'a [Item],
    prog: &'a Progress,
    /// 每个条目只登记一次进度行，重试时不重复追加
    rows: Vec<Option<u64>>,
    /// 已打开、等待 SetOperationResult 的行
    pending: Vec<(u32, u64)>,
    last: u64,
    failed: Option<i32>,
    aborted: bool,
}

static UPDATE_VTBL: UpdateVtbl = UpdateVtbl {
    qi: cb_qi,
    add_ref: cb_add_ref,
    release: cb_release,
    set_total,
    set_completed,
    get_update_item_info,
    get_property,
    get_stream,
    set_operation_result,
};

unsafe extern "system" fn cb_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == IID_IUNKNOWN || *iid == IID_IARCHIVEUPDATECALLBACK {
        cb_add_ref(this);
        *out = this;
        return S_OK;
    }
    let cb = &*(this as *const UpdateCb);
    if *iid == IID_ICRYPTOGETTEXTPASSWORD {
        let c = cb.crypto1 as *mut c_void;
        if c.is_null() {
            return E_NOINTERFACE;
        }
        cb_add_ref(c);
        *out = c;
        return S_OK;
    }
    if *iid == IID_ICRYPTOGETTEXTPASSWORD2 {
        let c = cb.crypto2 as *mut c_void;
        if c.is_null() {
            return E_NOINTERFACE;
        }
        cb_add_ref(c);
        *out = c;
        return S_OK;
    }
    E_NOINTERFACE
}

/// 所有回调对象的头部布局相同：vtbl 指针 + 引用计数。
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

unsafe fn sink<'a>(this: *mut c_void) -> &'a mut Sink<'a> {
    &mut *((*(this as *mut UpdateCb)).sink)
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

/// 每一项都是「新数据 + 新属性」，没有沿用旧归档里的条目。
unsafe extern "system" fn get_update_item_info(
    this: *mut c_void,
    index: u32,
    new_data: *mut i32,
    new_properties: *mut i32,
    index_in_archive: *mut u32,
) -> Hresult {
    let s = sink(this);
    if index as usize >= s.items.len() {
        return E_INVALIDARG;
    }
    if !new_data.is_null() {
        *new_data = 1;
    }
    if !new_properties.is_null() {
        *new_properties = 1;
    }
    if !index_in_archive.is_null() {
        *index_in_archive = u32::MAX;
    }
    S_OK
}

unsafe extern "system" fn get_property(
    this: *mut c_void,
    index: u32,
    prop: u32,
    value: *mut PropVariant,
) -> Hresult {
    if value.is_null() {
        return E_INVALIDARG;
    }
    let s = sink(this);
    let Some(it) = s.items.get(index as usize) else {
        return E_INVALIDARG;
    };
    // 7-Zip 的更新路径把 GetProperty 的返回值当作硬性结果：
    // 不认识的属性要回一个「空值 + S_OK」，回 S_FALSE 会被当成失败直接放弃整个任务。
    *value = PropVariant::zeroed();
    match prop {
        KPID_PATH => {
            let b = alloc_bstr(&it.name);
            if b.is_null() {
                return E_OUTOFMEMORY;
            }
            (*value).vt = VT_BSTR;
            (*value).data[0] = b as usize;
            S_OK
        }
        KPID_IS_DIR => {
            (*value).vt = VT_BOOL;
            (*value).data[0] = usize::from(it.is_dir);
            S_OK
        }
        KPID_SIZE => {
            (*value).vt = VT_UI8;
            (*value).data[0] = it.size as usize;
            S_OK
        }
        KPID_ATTRIB => {
            (*value).vt = VT_UI4;
            (*value).data[0] = it.attrib as usize;
            S_OK
        }
        KPID_MTIME => match it.mtime {
            Some(t) => {
                (*value).vt = VT_FILETIME;
                (*value).data[0] = filetime(t) as usize;
                S_OK
            }
            None => S_OK,
        },
        _ => S_OK,
    }
}

unsafe extern "system" fn get_stream(
    this: *mut c_void,
    index: u32,
    out: *mut *mut c_void,
) -> Hresult {
    if out.is_null() {
        return E_INVALIDARG;
    }
    *out = std::ptr::null_mut();
    let s = sink(this);
    if s.prog.cancelled() {
        s.aborted = true;
        return E_ABORT;
    }
    let Some(it) = s.items.get(index as usize) else {
        return E_INVALIDARG;
    };
    // 目录没有数据流，7-Zip 只靠属性建目录
    if it.is_dir {
        return S_OK;
    }
    let file = match File::open(&it.disk) {
        Ok(f) => f,
        Err(_) => return E_FAIL,
    };
    let row = match s.rows[index as usize] {
        Some(r) => r,
        None => {
            let r = s.prog.push_row(it.name.clone(), it.size);
            s.rows[index as usize] = Some(r);
            r
        }
    };
    s.prog.touch_row(row);
    s.pending.push((index, row));
    s.prog.set_phase(&format!("写入 {}", shorten(&it.name, 42)));
    *out = Stream::into_raw_stream(file);
    S_OK
}

unsafe extern "system" fn set_operation_result(this: *mut c_void, result: i32) -> Hresult {
    let s = sink(this);
    if let Some((_, row)) = s.pending.pop() {
        if result == 0 {
            s.prog.set_row(row, RowState::Done, "");
        } else {
            s.failed = Some(result);
            s.prog.set_row(row, RowState::Failed, "写入失败");
        }
    }
    S_OK
}

// ---------- IOutStream ----------

#[repr(C)]
struct OutVtbl {
    qi: QiFn,
    add_ref: AddRefFn,
    release: ReleaseFn,
    write: unsafe extern "system" fn(*mut c_void, *const c_void, u32, *mut u32) -> Hresult,
    seek: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> Hresult,
    set_size: unsafe extern "system" fn(*mut c_void, u64) -> Hresult,
}

#[repr(C)]
struct FileOut {
    vtbl: *const OutVtbl,
    refs: u32,
    file: File,
}

static OUT_VTBL: OutVtbl = OutVtbl {
    qi: out_qi,
    add_ref: out_add_ref,
    release: out_release,
    write: out_write,
    seek: out_seek,
    set_size: out_set_size,
};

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
    if *iid == IID_IUNKNOWN || *iid == IID_IOUTSTREAM || *iid == iid_seq {
        out_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn out_add_ref(this: *mut c_void) -> u32 {
    let s = &mut *(this as *mut FileOut);
    s.refs = s.refs.saturating_add(1);
    s.refs
}

unsafe extern "system" fn out_release(this: *mut c_void) -> u32 {
    let s = &mut *(this as *mut FileOut);
    s.refs = s.refs.saturating_sub(1);
    let left = s.refs;
    if left == 0 {
        drop(Box::from_raw(this as *mut FileOut));
    }
    left
}

unsafe extern "system" fn out_write(
    this: *mut c_void,
    buf: *const c_void,
    len: u32,
    processed: *mut u32,
) -> Hresult {
    let s = &mut *(this as *mut FileOut);
    let data = std::slice::from_raw_parts(buf as *const u8, len as usize);
    // 用 write_all：7-Zip 期望「要么写完，要么报错」，部分写会让它误判
    match s.file.write_all(data) {
        Ok(()) => {
            if !processed.is_null() {
                *processed = len;
            }
            S_OK
        }
        Err(_) => E_FAIL,
    }
}

unsafe extern "system" fn out_seek(
    this: *mut c_void,
    offset: i64,
    origin: u32,
    new_pos: *mut u64,
) -> Hresult {
    let s = &mut *(this as *mut FileOut);
    let from = match origin {
        0 => SeekFrom::Start(offset.max(0) as u64),
        1 => SeekFrom::Current(offset),
        _ => SeekFrom::End(offset),
    };
    match s.file.seek(from) {
        Ok(p) => {
            if !new_pos.is_null() {
                *new_pos = p;
            }
            S_OK
        }
        Err(_) => E_FAIL,
    }
}

/// 7-Zip 写头部前会先算长度、预扩文件再回填。
unsafe extern "system" fn out_set_size(this: *mut c_void, size: u64) -> Hresult {
    let s = &mut *(this as *mut FileOut);
    match s.file.set_len(size) {
        Ok(()) => S_OK,
        Err(_) => E_FAIL,
    }
}

// ---------- 入口 ----------
pub struct SevenZOptions<'a> {
    pub level: i32,
    pub threads: usize,
    pub password: Option<&'a str>,
    pub header_encrypt: bool,
    pub solid: bool,
    pub dict_mb: u32,
}

/// 用官方引擎创建一个 `.7z`。
///
/// `level` 会被夹到 0..=9（7-Zip 的等级区间），`threads` 通过 `mt` 属性
/// 交给 LZMA2；属性设置失败不会中断创建，退回处理器默认参数。
/// `password` 非空时由 7-Zip 用 AES-256 加密数据；`header_encrypt`
/// 再打开 `he` 属性，把文件名等头信息也一起加密（等价 `-hp`）。
/// `solid` / `dict_mb` 对应 `-ms` / `-md`：多文件共享字典与字典大小。
pub fn create_7z(
    inputs: &[PathBuf],
    dst: &Path,
    options: SevenZOptions<'_>,
    prog: &Progress,
) -> Result<u64> {
    create_encoded(inputs, dst, options, prog, 0, false)
}
pub fn create_encoded(
    inputs: &[PathBuf],
    dst: &Path,
    options: SevenZOptions<'_>,
    prog: &Progress,
    codec: u32,
    zip: bool,
) -> Result<u64> {
    let SevenZOptions {
        level,
        threads,
        password,
        header_encrypt,
        solid,
        dict_mb,
    } = options;
    if !super::available() {
        bail!("缺少原生引擎 7z.dll：创建 7z 需要它，请使用完整的安装版或便携包");
    }
    let mut items = Vec::new();
    collect(inputs, &mut items, prog)?;
    if items.is_empty() {
        bail!("没有可写入 7z 的条目");
    }

    let api = super::api().ok_or_else(|| anyhow!("缺少原生引擎 7z.dll"))?;
    let mut obj: *mut c_void = std::ptr::null_mut();
    let mut class = CLSID_7Z;
    if zip {
        class.d4[5] = 1;
    }
    let hr = unsafe { (api.create_object)(&class, &IID_IOUTARCHIVE, &mut obj) };
    if hr != S_OK || obj.is_null() {
        bail!("创建 7z 处理器失败：{}", hr_text(hr));
    }
    let arch = unsafe {
        let vtbl = (*(obj as *const OutArchive)).vtbl;
        OutArchiveGuard { ptr: obj, vtbl }
    };

    // 必须一次传完：7-Zip 的 SetProperties 会先重置全部方法属性，分两次调用
    // 会把前一次的等级冲掉（表现为等级永远退回默认值）。
    unsafe {
        let mut names: Vec<&str> = vec!["x", "mt"];
        let mut values = vec![
            PropVariant::ui4(level.clamp(0, 9) as u32),
            PropVariant::ui4(threads.max(1) as u32),
        ];
        if zip {
            names.push("m");
            values.push(PropVariant::bstr_text("LZMA"));
            if password.is_some_and(|s| !s.is_empty()) {
                names.push("em");
                values.push(PropVariant::bstr_text("AES256"));
            }
        } else {
            if header_encrypt && password.is_some_and(|p| !p.is_empty()) {
                names.push("he");
                values.push(PropVariant::boolean(true));
            }
            names.push("s");
            values.push(PropVariant::boolean(solid));
            if level > 0 {
                let mb = dict_mb.clamp(1, 1536);
                let method = match codec {
                    0 => format!("LZMA2:d={mb}m"),
                    1 => format!("LZMA:d={mb}m"),
                    2 => "BZip2".into(),
                    3 => format!("PPMd:mem={mb}m"),
                    _ => bail!("未知 7z 算法"),
                };
                names.push("0");
                values.push(PropVariant::bstr_text(&method));
            }
        }
        set_props(arch.ptr, arch.vtbl, &names, &values)?;
    }

    let out = Box::into_raw(Box::new(FileOut {
        vtbl: &OUT_VTBL,
        refs: 1,
        file: File::create(dst)?,
    }));

    let mut sink = Sink {
        items: &items,
        prog,
        rows: vec![None; items.len()],
        pending: Vec::new(),
        last: 0,
        failed: None,
        aborted: false,
    };
    let crypto1 = Crypto1Cb {
        vtbl: &CRYPTO1_VTBL,
        refs: 1,
        password: password.unwrap_or("").to_string(),
    };
    let crypto2 = Crypto2Cb {
        vtbl: &CRYPTO2_VTBL,
        refs: 1,
        password: password.unwrap_or("").to_string(),
    };
    let cb = UpdateCb {
        vtbl: &UPDATE_VTBL,
        refs: 1,
        sink: &mut sink as *mut Sink,
        crypto1: &crypto1 as *const Crypto1Cb as *mut Crypto1Cb,
        crypto2: &crypto2 as *const Crypto2Cb as *mut Crypto2Cb,
    };
    let cb_ptr = &cb as *const UpdateCb as *mut c_void;

    prog.set_phase(if zip { "写入 ZIP…" } else { "写入 7z…" });
    let hr = unsafe {
        ((*arch.vtbl).update_items)(arch.ptr, out as *mut c_void, items.len() as u32, cb_ptr)
    };
    let len = unsafe { (*out).file.metadata().map(|m| m.len()).unwrap_or(0) };
    unsafe { out_release(out as *mut c_void) };
    prog.clear_current();

    if sink.aborted || hr == E_ABORT {
        return Err(bail_cancel());
    }
    if let Some(code) = sink.failed {
        return Err(anyhow!("7z 写入失败：操作结果码 {code}"));
    }
    if hr != S_OK {
        return Err(anyhow!("7z 写入失败：{}", hr_text(hr)));
    }
    Ok(len)
}

unsafe fn set_props(
    arch: *mut c_void,
    vtbl: *const OutArchiveVtbl,
    names: &[&str],
    values: &[PropVariant],
) -> Result<()> {
    let mut p: *mut c_void = std::ptr::null_mut();
    let qi = ((*vtbl).qi)(arch, &IID_ISETPROPERTIES, &mut p);
    if qi != S_OK || p.is_null() {
        for v in values {
            if v.vt == VT_BSTR {
                windows_sys::Win32::Foundation::SysFreeString(v.data[0] as *const u16);
            }
        }
        bail!("引擎无法设置压缩属性");
    }
    let spv = (*(p as *const SetProps)).vtbl;
    let wide: Vec<Vec<u16>> = names
        .iter()
        .map(|n| n.encode_utf16().chain([0]).collect())
        .collect();
    let ptrs: Vec<*const u16> = wide.iter().map(|w| w.as_ptr()).collect();
    let hr = ((*spv).set_properties)(
        p,
        ptrs.as_ptr(),
        values.as_ptr(),
        values.len().min(ptrs.len()) as u32,
    );
    // SetProperties 是同步解析，返回后 BSTR 可以释放
    for v in values {
        if v.vt == VT_BSTR {
            windows_sys::Win32::Foundation::SysFreeString(v.data[0] as *const u16);
        }
    }
    ((*spv).release)(p);
    if hr != S_OK {
        bail!("引擎拒绝压缩参数 {}", hr_text(hr));
    }
    Ok(())
}

fn collect(inputs: &[PathBuf], out: &mut Vec<Item>, prog: &Progress) -> Result<()> {
    for p in inputs {
        check(prog)?;
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let md = fs::symlink_metadata(p)?;
        // 符号链接 / 目录联接既不跟随也不写入，和 ZIP、TAR 的口径一致
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            out.push(item_for(p, name.clone(), true, &md));
            walk(p, &name, out, prog)?;
        } else {
            out.push(item_for(p, name, false, &md));
        }
    }
    Ok(())
}

fn walk(dir: &Path, name: &str, out: &mut Vec<Item>, prog: &Progress) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        check(prog)?;
        let e = entry?;
        let p = e.path();
        let md = fs::symlink_metadata(&p)?;
        if md.file_type().is_symlink() {
            continue;
        }
        let child = format!("{name}\\{}", e.file_name().to_string_lossy());
        if md.is_dir() {
            out.push(item_for(&p, child.clone(), true, &md));
            walk(&p, &child, out, prog)?;
        } else {
            out.push(item_for(&p, child, false, &md));
        }
    }
    Ok(())
}

fn item_for(path: &Path, name: String, is_dir: bool, md: &fs::Metadata) -> Item {
    // 目录标记位必须带上，否则某些工具会把条目当普通文件
    let attrib = md.file_attributes() | if is_dir { 0x10 } else { 0 };
    Item {
        disk: path.to_path_buf(),
        name,
        is_dir,
        size: if is_dir { 0 } else { md.len() },
        attrib,
        mtime: md.modified().ok(),
    }
}

fn alloc_bstr(s: &str) -> *mut u16 {
    let wide: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe { windows_sys::Win32::Foundation::SysAllocString(wide.as_ptr()) as *mut u16 }
}

/// SystemTime → FILETIME（100ns，起点 1601-01-01）。
fn filetime(t: SystemTime) -> u64 {
    const OFFSET: u64 = 116_444_736_000_000_000;
    match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => OFFSET + d.as_secs() * 10_000_000 + d.subsec_nanos() as u64 / 100,
        Err(e) => OFFSET.saturating_sub(e.duration().as_secs() * 10_000_000),
    }
}

impl PropVariant {
    /// 构造一个 VT_UI4（等级 / 线程数都用它）。
    fn ui4(v: u32) -> Self {
        let mut p = PropVariant::zeroed();
        p.vt = VT_UI4;
        p.data[0] = v as usize;
        p
    }

    /// 构造一个 VT_BOOL（`he` 头加密开关）。
    fn boolean(v: bool) -> Self {
        let mut p = PropVariant::zeroed();
        p.vt = VT_BOOL;
        p.data[0] = usize::from(v);
        p
    }

    /// 构造一个 VT_BSTR（`d` 字典大小这类带单位的参数）。
    fn bstr_text(s: &str) -> Self {
        let mut p = PropVariant::zeroed();
        p.vt = VT_BSTR;
        p.data[0] = alloc_bstr(s) as usize;
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mio-7z-write-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn creates_archive_with_dirs_and_files() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let dir = temp("basic");
        let root = dir.join("src");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::write(root.join("a.txt"), b"hello").unwrap();
        fs::write(root.join("sub").join("b.bin"), vec![7u8; 4096]).unwrap();

        let out = dir.join("out.7z");
        let prog = Progress::new();
        create_7z(
            std::slice::from_ref(&root),
            &out,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: true,
                dict_mb: 16,
            },
            &prog,
        )
        .unwrap();
        assert!(out.is_file());

        let items = crate::engine::native::list(&out).unwrap();
        assert!(items
            .iter()
            .any(|e| e.path.ends_with("a.txt") && e.size == 5));
        assert!(items
            .iter()
            .any(|e| e.path.ends_with("b.bin") && e.size == 4096));
        assert!(items.iter().any(|e| e.path.ends_with("empty") && e.is_dir));
        // 目录条目要带上，空目录解压后才不会消失
        assert!(items.iter().any(|e| e.path.ends_with("sub") && e.is_dir));
        let _ = fs::remove_dir_all(&dir);
    }

    /// 用官方 7z.exe 自检一次：自己写出的包必须能被 7-Zip 本体打开。
    #[test]
    fn archive_passes_7z_exe_test() {
        let exe = Path::new("C:\\Program Files\\7-Zip\\7z.exe");
        if !crate::engine::native::available() || !exe.is_file() {
            eprintln!("跳过：缺少 7z.dll 或 7z.exe");
            return;
        }
        let dir = temp("verify");
        let src = dir.join("one.txt");
        fs::write(&src, vec![b'z'; 100_000]).unwrap();
        let out = dir.join("one.7z");
        create_7z(
            &[src],
            &out,
            crate::engine::native::SevenZOptions {
                level: 9,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: true,
                dict_mb: 16,
            },
            &Progress::new(),
        )
        .unwrap();
        let r = std::process::Command::new(exe)
            .arg("t")
            .arg(&out)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "7z t 失败：{}",
            String::from_utf8_lossy(&r.stdout)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// 加密包：文件名仍然可见，数据必须凭密码才能校验通过。
    #[test]
    fn encrypted_archive_needs_password() {
        let exe = Path::new("C:\\Program Files\\7-Zip\\7z.exe");
        if !crate::engine::native::available() || !exe.is_file() {
            eprintln!("跳过：缺少 7z.dll 或 7z.exe");
            return;
        }
        let dir = temp("encrypted");
        let src = dir.join("secret.txt");
        fs::write(&src, vec![b's'; 200_000]).unwrap();
        let out = dir.join("secret.7z");
        create_7z(
            &[src],
            &out,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: Some("pw-7z"),
                header_encrypt: false,
                solid: true,
                dict_mb: 16,
            },
            &Progress::new(),
        )
        .unwrap();

        // 只加密数据：条目名不加密，列表仍能看到
        let items = crate::engine::native::list(&out).unwrap();
        assert!(items.iter().any(|e| e.path.ends_with("secret.txt")));

        let good = std::process::Command::new(exe)
            .arg("t")
            .arg("-ppw-7z")
            .arg(&out)
            .output()
            .unwrap();
        assert!(
            good.status.success(),
            "正确密码校验失败：{}",
            String::from_utf8_lossy(&good.stdout)
        );
        let bad = std::process::Command::new(exe)
            .arg("t")
            .arg("-pwrong")
            .arg(&out)
            .output()
            .unwrap();
        assert!(!bad.status.success(), "错误密码不该通过校验");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 头加密（-hp）：没有密码时连条目名都读不出来，有密码才能列出。
    #[test]
    fn header_encrypted_archive_hides_names() {
        let exe = Path::new("C:\\Program Files\\7-Zip\\7z.exe");
        if !crate::engine::native::available() || !exe.is_file() {
            eprintln!("跳过：缺少 7z.dll 或 7z.exe");
            return;
        }
        let dir = temp("header-enc");
        let src = dir.join("hidden.txt");
        fs::write(&src, vec![b'h'; 50_000]).unwrap();
        let out = dir.join("hidden.7z");
        create_7z(
            &[src],
            &out,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: Some("hp-pw"),
                header_encrypt: true,
                solid: true,
                dict_mb: 16,
            },
            &Progress::new(),
        )
        .unwrap();

        // 应用内不带密码列表：必须失败（文件名在加密头里）
        assert!(
            crate::engine::native::list(&out).is_err(),
            "头加密后不带密码不该列出条目"
        );

        let bad = std::process::Command::new(exe)
            .arg("l")
            .arg("-pwrong")
            .arg(&out)
            .output()
            .unwrap();
        assert!(!bad.status.success(), "错误密码不该列出条目");
        let good = std::process::Command::new(exe)
            .arg("l")
            .arg("-php-pw")
            .arg(&out)
            .output()
            .unwrap();
        assert!(
            good.status.success(),
            "正确密码列目录失败：{}",
            String::from_utf8_lossy(&good.stdout)
        );
        assert!(
            String::from_utf8_lossy(&good.stdout).contains("hidden.txt"),
            "正确密码下应能看到文件名"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// 固实与字典：固实应让重复内容只存一份，字典参数应出现在 7z 的方法串里。
    #[test]
    fn solid_and_dictionary_properties_apply() {
        let exe = Path::new("C:\\Program Files\\7-Zip\\7z.exe");
        if !crate::engine::native::available() || !exe.is_file() {
            eprintln!("跳过：缺少 7z.dll 或 7z.exe");
            return;
        }
        let dir = temp("solid-dict");
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        let mut x: u32 = 0x1234_5678;
        let data: Vec<u8> = (0..150_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        fs::write(src.join("a.bin"), &data).unwrap();
        fs::write(src.join("b.bin"), &data).unwrap();

        let solid = dir.join("solid.7z");
        create_7z(
            std::slice::from_ref(&src),
            &solid,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: true,
                dict_mb: 64,
            },
            &Progress::new(),
        )
        .unwrap();
        let plain = dir.join("plain.7z");
        create_7z(
            &[src],
            &plain,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: false,
                dict_mb: 64,
            },
            &Progress::new(),
        )
        .unwrap();

        let s_len = fs::metadata(&solid).unwrap().len();
        let p_len = fs::metadata(&plain).unwrap().len();
        assert!(
            s_len + 50_000 < p_len,
            "固实没有生效：solid={s_len} plain={p_len}"
        );

        // 字典：8 MiB 数据下，1 MiB 字典应显示 2^20；16 MiB 会被 7-Zip
        // 按数据大小钳到 2^23。两者不同才能证明 `d` 真的生效。
        let mut y: u32 = 0x9E37_79B9;
        let big: Vec<u8> = (0..8_000_000)
            .map(|_| {
                y = y.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (y >> 24) as u8
            })
            .collect();
        let big_path = dir.join("big.bin");
        fs::write(&big_path, &big).unwrap();
        let d1 = dir.join("d1.7z");
        create_7z(
            std::slice::from_ref(&big_path),
            &d1,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: true,
                dict_mb: 1,
            },
            &Progress::new(),
        )
        .unwrap();
        let d16 = dir.join("d16.7z");
        create_7z(
            &[big_path],
            &d16,
            crate::engine::native::SevenZOptions {
                level: 5,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: true,
                dict_mb: 16,
            },
            &Progress::new(),
        )
        .unwrap();

        let method = |p: &Path| {
            let out = std::process::Command::new(exe)
                .arg("l")
                .arg("-slt")
                .arg(p)
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).to_string()
        };
        let t1 = method(&d1);
        let t16 = method(&d16);
        assert!(t1.contains("LZMA2:20"), "1 MiB 字典没有生效：\n{t1}");
        assert!(t16.contains("LZMA2:23"), "16 MiB 字典没有生效：\n{t16}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 分卷：拼回去等于单文件，7-Zip 也能直接从 `.001` 打开。
    #[test]
    fn split_volumes_roundtrip() {
        let exe = Path::new("C:\\Program Files\\7-Zip\\7z.exe");
        if !crate::engine::native::available() || !exe.is_file() {
            eprintln!("跳过：缺少 7z.dll 或 7z.exe");
            return;
        }
        let dir = temp("volumes");
        let src = dir.join("big.bin");
        fs::write(&src, vec![9u8; 300_000]).unwrap();
        let single = dir.join("vol.7z");
        // 等级 0 = 仅存储，保证包体大于分卷阈值，能真正切出多卷
        create_7z(
            &[src],
            &single,
            crate::engine::native::SevenZOptions {
                level: 0,
                threads: 2,
                password: None,
                header_encrypt: false,
                solid: true,
                dict_mb: 16,
            },
            &Progress::new(),
        )
        .unwrap();

        let first = dir.join("vol.7z.001");
        let size = fs::metadata(&single).unwrap().len();
        crate::engine::archive::split_volumes(&single, &first, 64 * 1024, &Progress::new())
            .unwrap();
        assert!(first.is_file());
        assert!(dir.join("vol.7z.002").is_file(), "没有切出第二卷");
        let total: u64 = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("vol.7z."))
            .map(|e| e.metadata().unwrap().len())
            .sum();
        assert_eq!(total, size, "分卷总大小与单文件不一致");

        let r = std::process::Command::new(exe)
            .arg("t")
            .arg(&first)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "7z t .001 失败：{}",
            String::from_utf8_lossy(&r.stdout)
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
