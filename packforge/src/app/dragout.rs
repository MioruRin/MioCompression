//! 拖出：把一组**真实存在的文件**交给 Shell 的 OLE 拖放。
//!
//! 预览窗口先选中的条目解到临时目录，再调这里的 [`run`]；用户把文件拖到
//! 资源管理器 / 桌面 / 其它程序，落点效果就是「解压到目标位置」。
//!
//! `windows-sys` 没有导出 IDropSource 的类型，这里按 COM 的 vtable 布局手写：
//! IUnknown 三个方法 + `GiveFeedback` + `QueryContinueDrag`，顺序与 `oleidl.h` 一致。

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{BOOL, HWND};
use windows_sys::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use windows_sys::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY};
use windows_sys::Win32::UI::Shell::{
    Common::ITEMIDLIST, SHCreateDataObject, SHDoDragDrop, SHParseDisplayName,
};

const S_OK: i32 = 0;
const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;
/// 拖放源约定的返回码（oleidl.h）
const DRAGDROP_S_DROP: i32 = 0x0004_0100;
const DRAGDROP_S_CANCEL: i32 = 0x0004_0101;
const DRAGDROP_S_USEDEFAULTCURSORS: i32 = 0x0004_0102;
/// MK_LBUTTON：左键还按着就继续拖
const MK_LBUTTON: u32 = 0x0001;

const IID_IDATAOBJECT: GUID = GUID::from_u128(0x0000_010e_0000_0000_c000_0000_0000_0046);
const IID_IDROPSOURCE: GUID = GUID::from_u128(0x0000_0121_0000_0000_c000_0000_0000_0046);
const IID_IUNKNOWN: GUID = GUID::from_u128(0x0000_0000_0000_0000_c000_0000_0000_0046);

#[repr(C)]
struct DropSourceVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    give_feedback: unsafe extern "system" fn(*mut c_void, DROPEFFECT) -> i32,
    query_continue_drag: unsafe extern "system" fn(*mut c_void, BOOL, u32) -> i32,
}

#[repr(C)]
struct DropSource {
    vtbl: *const DropSourceVtbl,
    refs: u32,
}

static DROP_SOURCE_VTBL: DropSourceVtbl = DropSourceVtbl {
    query_interface: ds_query_interface,
    add_ref: ds_add_ref,
    release: ds_release,
    give_feedback: ds_give_feedback,
    query_continue_drag: ds_query_continue_drag,
};

unsafe extern "system" fn ds_query_interface(
    this: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> i32 {
    if riid.is_null() || ppv.is_null() {
        return E_NOINTERFACE;
    }
    let iid = *riid;
    if guid_eq(&iid, &IID_IUNKNOWN) || guid_eq(&iid, &IID_IDROPSOURCE) {
        *ppv = this;
        ds_add_ref(this);
        S_OK
    } else {
        *ppv = std::ptr::null_mut();
        E_NOINTERFACE
    }
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn ds_add_ref(this: *mut c_void) -> u32 {
    let me = &mut *(this as *mut DropSource);
    me.refs += 1;
    me.refs
}

unsafe extern "system" fn ds_release(this: *mut c_void) -> u32 {
    let me = &mut *(this as *mut DropSource);
    me.refs = me.refs.saturating_sub(1);
    me.refs
}

unsafe extern "system" fn ds_give_feedback(_this: *mut c_void, _effect: DROPEFFECT) -> i32 {
    DRAGDROP_S_USEDEFAULTCURSORS
}

unsafe extern "system" fn ds_query_continue_drag(
    _this: *mut c_void,
    escape: BOOL,
    keys: u32,
) -> i32 {
    if escape != 0 {
        DRAGDROP_S_CANCEL
    } else if keys & MK_LBUTTON == 0 {
        DRAGDROP_S_DROP
    } else {
        S_OK
    }
}

/// 把一批文件交给系统拖放。阻塞到用户松手为止，必须在 UI 线程调用。
/// `owner` 是发起拖放的窗口句柄（预览窗自己的 HWND），0 表示没有。
/// 返回是否真的进入了拖放（调用方已经在别处解出文件，这里只负责「拖」）。
pub fn run(owner: isize, paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    unsafe {
        let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let owned = hr >= 0;
        let ok = drag(owner as HWND, paths);
        if owned {
            CoUninitialize();
        }
        ok
    }
}

unsafe fn drag(owner: HWND, paths: &[PathBuf]) -> bool {
    // 1) 路径 → PIDL。SHCreateDataObject 直接吃 PIDL 列表，
    //    比自己拼 CF_HDROP 再实现 IDataObject 短得多。
    let mut pidls: Vec<*const ITEMIDLIST> = Vec::with_capacity(paths.len());
    for p in paths {
        let pidl = parse_pidl(p);
        match pidl {
            Some(pidl) => pidls.push(pidl),
            None => {
                free_pidls(&pidls);
                return false;
            }
        }
    }

    // 2) 组数据对象
    let mut data: *mut c_void = std::ptr::null_mut();
    let hr = SHCreateDataObject(
        std::ptr::null(),
        pidls.len() as u32,
        pidls.as_ptr(),
        std::ptr::null_mut(),
        &IID_IDATAOBJECT,
        &mut data,
    );
    free_pidls(&pidls);
    if hr < 0 || data.is_null() {
        return false;
    }

    // 3) 拖放源 + 交给 Shell
    let src = Box::into_raw(Box::new(DropSource {
        vtbl: &DROP_SOURCE_VTBL,
        refs: 1,
    }));
    let mut effect: DROPEFFECT = DROPEFFECT_COPY;
    let _ = SHDoDragDrop(
        owner,
        data,
        src as *mut c_void,
        DROPEFFECT_COPY,
        &mut effect,
    );

    release_com(data);
    ds_release(src as *mut c_void);
    drop(Box::from_raw(src));
    true
}

unsafe fn parse_pidl(p: &Path) -> Option<*const ITEMIDLIST> {
    let wide: Vec<u16> = p
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
    let hr = SHParseDisplayName(
        wide.as_ptr(),
        std::ptr::null_mut(),
        &mut pidl,
        0,
        std::ptr::null_mut(),
    );
    (hr >= 0 && !pidl.is_null()).then_some(pidl as *const ITEMIDLIST)
}

unsafe fn free_pidls(pidls: &[*const ITEMIDLIST]) {
    for p in pidls {
        CoTaskMemFree(*p as *const c_void);
    }
}

/// 按 IUnknown 的布局释放一个 COM 对象（这里拿到的对象只取 vtable 首槽）。
unsafe fn release_com(obj: *mut c_void) {
    if obj.is_null() {
        return;
    }
    let vtbl = *(obj as *const *const c_void);
    if vtbl.is_null() {
        return;
    }
    let slot = *(vtbl as *const *const c_void).add(2);
    if slot.is_null() {
        return;
    }
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(slot);
    release(obj);
}
