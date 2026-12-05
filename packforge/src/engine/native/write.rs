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
    set_properties:
        unsafe extern "system" fn(*mut c_void, *const *const u16, *const PropVariant, u32) -> Hresult,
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
        S_OK
    } else {
        E_NOINTERFACE
    }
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
    *out = Stream::new(file);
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

/// 用官方引擎创建一个 `.7z`。
///
/// `level` 会被夹到 0..=9（7-Zip 的等级区间），`threads` 通过 `mt` 属性
/// 交给 LZMA2；属性设置失败不会中断创建，退回处理器默认参数。
pub fn create_7z(
    inputs: &[PathBuf],
    dst: &Path,
    level: i32,
    threads: usize,
    prog: &Progress,
) -> Result<u64> {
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
    let hr = unsafe { (api.create_object)(&CLSID_7Z, &IID_IOUTARCHIVE, &mut obj) };
    if hr != S_OK || obj.is_null() {
        bail!("创建 7z 处理器失败：{}", hr_text(hr));
    }
    let arch = unsafe {
        let vtbl = (*(obj as *const OutArchive)).vtbl;
        OutArchiveGuard { ptr: obj, vtbl }
    };

    // 属性只是锦上添花：失败就按处理器默认值走
    unsafe {
        let level = PropVariant::ui4(level.clamp(0, 9) as u32);
        set_one_prop(arch.ptr, arch.vtbl, "x", level);
        let mt = PropVariant::ui4(threads.max(1) as u32);
        set_one_prop(arch.ptr, arch.vtbl, "mt", mt);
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
    let cb = UpdateCb {
        vtbl: &UPDATE_VTBL,
        refs: 1,
        sink: &mut sink as *mut Sink,
    };
    let cb_ptr = &cb as *const UpdateCb as *mut c_void;

    prog.set_phase("写入 7z…");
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

unsafe fn set_one_prop(arch: *mut c_void, vtbl: *const OutArchiveVtbl, name: &str, value: PropVariant) {
    let mut p: *mut c_void = std::ptr::null_mut();
    if ((*vtbl).qi)(arch, &IID_ISETPROPERTIES, &mut p) != S_OK || p.is_null() {
        return;
    }
    let spv = (*(p as *const SetProps)).vtbl;
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let names = [wide.as_ptr()];
    let _ = ((*spv).set_properties)(p, names.as_ptr(), &value, 1);
    ((*spv).release)(p);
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
        create_7z(&[root.clone()], &out, 5, 2, &prog).unwrap();
        assert!(out.is_file());

        let items = crate::engine::native::list(&out).unwrap();
        assert!(items.iter().any(|e| e.path.ends_with("a.txt") && e.size == 5));
        assert!(items.iter().any(|e| e.path.ends_with("b.bin") && e.size == 4096));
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
        create_7z(&[src], &out, 9, 2, &Progress::new()).unwrap();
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
}
