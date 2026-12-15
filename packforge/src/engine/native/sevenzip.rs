//! 7z.dll 的最小绑定：只声明打开归档、列条目用到的接口。
//!
//! 7z.dll 不提供 C 头文件，所有接口都是 COM 风格的 vtable。这里按 x64 的
//! 调用约定手写 vtable 布局，和 `preview/shellthumb.rs` 里 `IShellItemImageFactory`
//! 的做法一致：只实现真正调用的方法，其余留在结构体之外。
//!
//! 注意 `IInArchive` 对象由 7z.dll 实现，我们只读它的 vtable；
//! 反过来 `IInStream` 由我们实现，交给 7z.dll 回调。

use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

pub type Hresult = i32;
pub const S_OK: Hresult = 0;
pub const E_FAIL: Hresult = -2147467259; // 0x80004005
pub const E_NOINTERFACE: Hresult = -2147467262; // 0x80004002

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

/// IUnknown：所有接口都必须能应答
pub const IID_IUNKNOWN: Guid = Guid {
    d1: 0,
    d2: 0,
    d3: 0,
    d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

/// {23170F69-40C1-278A-0000-000600600000}
pub const IID_IINARCHIVE: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0x60, 0, 0],
};

/// {23170F69-40C1-278A-0000-000300030000}
const IID_IINSTREAM: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x03, 0, 0x03, 0, 0],
};

/// {23170F69-40C1-278A-0000-000600100000}
pub const IID_IARCHIVEOPENCALLBACK: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0x10, 0, 0],
};

/// {23170F69-40C1-278A-0000-000600300000}
pub const IID_IARCHIVEOPENVOLUMECALLBACK: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0x30, 0, 0],
};

/// {23170F69-40C1-278A-0000-000600200000}
pub const IID_IARCHIVEEXTRACTCALLBACK: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0x20, 0, 0],
};

/// {23170F69-40C1-278A-0000-000500100000}
pub const IID_ICRYPTOGETTEXTPASSWORD: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x05, 0, 0x10, 0, 0],
};

/// {23170F69-40C1-278A-0000-000500110000}
/// 创建加密包时 7-Zip 会通过它询问「有没有密码」。
pub const IID_ICRYPTOGETTEXTPASSWORD2: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x05, 0, 0x11, 0, 0],
};

/// 7z 格式处理器的类 ID。创建归档时不需要遍历格式表，直接用它。
/// {23170F69-40C1-278A-1000-000110070000}
pub const CLSID_7Z: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0x10, 0x00, 0x00, 0x01, 0x10, 0x07, 0x00, 0x00],
};

/// {23170F69-40C1-278A-0000-000600A00000}
pub const IID_IOUTARCHIVE: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0xA0, 0, 0],
};

/// {23170F69-40C1-278A-0000-000600800000}
pub const IID_IARCHIVEUPDATECALLBACK: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0x80, 0, 0],
};

/// {23170F69-40C1-278A-0000-000300040000}
pub const IID_IOUTSTREAM: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x03, 0, 0x04, 0, 0],
};

/// {23170F69-40C1-278A-0000-000600030000}
pub const IID_ISETPROPERTIES: Guid = Guid {
    d1: 0x2317_0F69,
    d2: 0x40C1,
    d3: 0x278A,
    d4: [0, 0, 0, 0x06, 0, 0x03, 0, 0],
};

/// PROPVARIANT。x64 上结构体 24 字节：8 字节头 + 16 字节联合体。
/// 只读 `vt` 与联合体前 8 字节（BSTR 指针 / 布尔 / 整数），够列目录用。
#[repr(C)]
pub struct PropVariant {
    pub vt: u16,
    r1: u16,
    r2: u16,
    r3: u16,
    pub data: [usize; 2],
}

impl PropVariant {
    pub fn zeroed() -> Self {
        Self {
            vt: 0,
            r1: 0,
            r2: 0,
            r3: 0,
            data: [0; 2],
        }
    }

    pub fn bstr(&self) -> *const u16 {
        self.data[0] as *const u16
    }

    pub fn bool_val(&self) -> bool {
        self.data[0] as u16 != 0
    }

    pub fn u64_val(&self) -> u64 {
        self.data[0] as u64
    }

    /// kClassID 的返回是个特例：vt 仍是 VT_BSTR，但内容是 16 字节 GUID 二进制。
    pub fn guid(&self) -> Guid {
        unsafe { *(self.data[0] as *const Guid) }
    }
}

pub const VT_BSTR: u16 = 8;
pub const VT_BOOL: u16 = 11;
pub const VT_UI4: u16 = 19;
pub const VT_UI8: u16 = 21;
/// FILETIME：联合体里直接是 100ns 单位的 64 位整数
pub const VT_FILETIME: u16 = 64;

/// NArchive::NHandlerPropID
pub const HP_NAME: u32 = 0;
pub const HP_CLASS_ID: u32 = 1;
pub const HP_EXTENSION: u32 = 2;

/// 条目属性 ID（7-Zip 的 PropID.h）
pub const KPID_PATH: u32 = 3;
pub const KPID_IS_DIR: u32 = 6;
pub const KPID_SIZE: u32 = 7;
/// 文件属性位（只读 / 隐藏 / 目录标记），解压时尽量还原
pub const KPID_ATTRIB: u32 = 9;
/// 修改时间
pub const KPID_MTIME: u32 = 12;
/// 条目是否加密。用来在解压前判断「该不该先弹密码框」。
pub const KPID_ENCRYPTED: u32 = 15;

pub type CreateObjectFn =
    unsafe extern "system" fn(*const Guid, *const Guid, *mut *mut c_void) -> Hresult;
pub type GetNumberOfFormatsFn = unsafe extern "system" fn(*mut u32) -> Hresult;
pub type GetHandlerProperty2Fn =
    unsafe extern "system" fn(u32, u32, *mut PropVariant) -> Hresult;

/// IInArchive 的前七个槽位。后面的 Extract / GetArchiveProperty 等
/// 排在更后面，不声明也不会影响调用（vtable 布局是固定顺序）。
#[repr(C)]
pub struct InArchiveVtbl {
    pub query_interface:
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    pub release: unsafe extern "system" fn(*mut c_void) -> u32,
    pub open: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const u64,
        *mut c_void,
    ) -> Hresult,
    pub close: unsafe extern "system" fn(*mut c_void) -> Hresult,
    pub get_number_of_items: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult,
    pub get_property: unsafe extern "system" fn(*mut c_void, u32, u32, *mut PropVariant) -> Hresult,
    pub extract: unsafe extern "system" fn(
        *mut c_void,
        *const u32,
        u32,
        i32,
        *mut c_void,
    ) -> Hresult,
}

#[repr(C)]
pub struct InArchive {
    pub vtbl: *const InArchiveVtbl,
}

/// 我们提供给 7z.dll 的文件流。只需实现 ISequentialInStream + IInStream。
#[repr(C)]
struct StreamVtbl {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    read: unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32) -> Hresult,
    seek: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> Hresult,
}

#[repr(C)]
pub struct Stream {
    vtbl: *const StreamVtbl,
    file: File,
    refs: u32,
}

static STREAM_VTBL: StreamVtbl = StreamVtbl {
    query_interface: stream_qi,
    add_ref: stream_add_ref,
    release: stream_release,
    read: stream_read,
    seek: stream_seek,
};

impl Stream {
    /// 把文件包成 IInStream，返回裸指针交给 7z.dll。
    /// 调用方在 `close` 之后必须再调一次 `release`。
    pub fn into_raw_stream(file: File) -> *mut c_void {
        let s = Box::new(Stream {
            vtbl: &STREAM_VTBL,
            file,
            refs: 1,
        });
        Box::into_raw(s) as *mut c_void
    }
}

/// 释放我们交给 7z.dll 的文件流。7z.dll 用完会减一次引用，
/// 调用方退出时再减一次，计数归零才真正关闭文件。
pub unsafe fn release_stream(p: *mut c_void) {
    if !p.is_null() {
        stream_release(p);
    }
}

unsafe extern "system" fn stream_qi(
    this: *mut c_void,
    iid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    if *iid == IID_IUNKNOWN || *iid == IID_IINSTREAM {
        stream_add_ref(this);
        *out = this;
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn stream_add_ref(this: *mut c_void) -> u32 {
    let s = &mut *(this as *mut Stream);
    s.refs = s.refs.saturating_add(1);
    s.refs
}

unsafe extern "system" fn stream_release(this: *mut c_void) -> u32 {
    let s = &mut *(this as *mut Stream);
    s.refs = s.refs.saturating_sub(1);
    let left = s.refs;
    if left == 0 {
        drop(Box::from_raw(this as *mut Stream));
    }
    left
}

unsafe extern "system" fn stream_read(
    this: *mut c_void,
    buf: *mut c_void,
    len: u32,
    read: *mut u32,
) -> Hresult {
    let s = &mut *(this as *mut Stream);
    let slice = std::slice::from_raw_parts_mut(buf as *mut u8, len as usize);
    match s.file.read(slice) {
        Ok(n) => {
            if !read.is_null() {
                *read = n as u32;
            }
            S_OK
        }
        Err(_) => E_FAIL,
    }
}

unsafe extern "system" fn stream_seek(
    this: *mut c_void,
    offset: i64,
    origin: u32,
    new_pos: *mut u64,
) -> Hresult {
    let s = &mut *(this as *mut Stream);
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

/// BSTR 的字符数存在指针前 4 字节（字节长度，不含结尾 0）。
pub unsafe fn bstr_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let bytes = *((p as *const u8).sub(4) as *const u32) as usize;
    if bytes == 0 {
        return String::new();
    }
    let s = std::slice::from_raw_parts(p, bytes / 2);
    String::from_utf16_lossy(s)
}

/// HRESULT 的低 16 位是错误码，高位是设施码。直接按十六进制展示，
/// 方便对照 7-Zip 源码里的 `E_FAIL` / `S_FALSE`。
pub fn hr_text(hr: Hresult) -> String {
    format!("0x{:08X}", hr as u32)
}
