//! MioCompression 的 Windows 11 右键菜单 COM 服务器（`IExplorerCommand`）。
//!
//! 两条命令：
//! - `MioCompression.Compress` → `--compress <选中项...>`（文件 / 文件夹）
//! - `MioCompression.Open`     → `--open <选中项...>`（zip/rar/7z 等归档）
//!
//! 稳定性约定（之前把 explorer.exe 搞崩的根因）：
//! 1. DLL 由稀疏包以 `com:SurrogateServer` 注册，COM 激活发生在代理进程，
//!    不在 Explorer 里映射我们的代码；
//! 2. `DllCanUnloadNow()` 按真实对象 / 锁计数返回，不再无条件常驻；
//! 3. 主程序升级时写**版本化目录**，从不覆盖可能已被加载的 DLL。
//!
//! 菜单构建阶段（GetTitle / GetIcon / GetState）不启进程、不做重 IO；
//! 只有 Invoke 才拉起主程序。

// DLL 文件名必须是 MioCompressionMenu.dll（COM 清单与注册表约定），
// 与 Rust crate 的 snake_case 建议冲突，这里明确豁免。
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

use windows::core::{implement, GUID, HRESULT, Interface, PWSTR, Result};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, S_FALSE,
    S_OK,
};
use windows::Win32::System::Com::{CoTaskMemAlloc, CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, ECF_DEFAULT,
    ECS_ENABLED, ECS_HIDDEN, SIGDN_FILESYSPATH,
};

/// 与 `packforge/src/menu.rs` 里的两个 CLSID 必须一致。
const CLSID_COMPRESS: GUID = GUID::from_values(
    0xA7C3E1F2,
    0x5B4D,
    0x4E8A,
    [0x9C, 0x61, 0x2D, 0x7F, 0x8B, 0x3E, 0x5A, 0x10],
);
const CLSID_OPEN: GUID = GUID::from_values(
    0x7B4D2E83,
    0x91A6,
    0x4C15,
    [0xB2, 0x08, 0x6E, 0x4F, 0x13, 0x7A, 0xC5, 0x92],
);

static OBJECTS: AtomicI32 = AtomicI32::new(0);
static LOCKS: AtomicI32 = AtomicI32::new(0);

#[derive(Clone, Copy)]
enum Mode {
    Compress,
    Open,
}

impl Mode {
    fn from_clsid(id: &GUID) -> Option<Self> {
        if *id == CLSID_COMPRESS {
            Some(Self::Compress)
        } else if *id == CLSID_OPEN {
            Some(Self::Open)
        } else {
            None
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Compress => "使用 MioCompression 压缩",
            Self::Open => "使用 MioCompression 打开（解压）",
        }
    }

    fn arg(self) -> &'static str {
        match self {
            Self::Compress => "--compress",
            Self::Open => "--open",
        }
    }
}

mod reg {
    const KEY: &str = "Software\\MioCompressionMenu";

    pub fn read(name: &str) -> Option<String> {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(KEY)
            .ok()?
            .get_value::<String, _>(name)
            .ok()
    }

    pub fn exe() -> Option<String> {
        read("ExePath")
    }

    pub fn icon() -> Option<String> {
        read("IconPath")
    }
}

fn exe_path() -> Option<&'static String> {
    static EXE: OnceLock<Option<String>> = OnceLock::new();
    EXE.get_or_init(reg::exe).as_ref()
}

fn icon_path() -> Option<&'static String> {
    static ICON: OnceLock<Option<String>> = OnceLock::new();
    ICON.get_or_init(reg::icon).as_ref()
}

fn alloc_wide(s: &str) -> Result<PWSTR> {
    let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let p = CoTaskMemAlloc(wide.len() * 2) as *mut u16;
        if p.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        Ok(PWSTR(p))
    }
}

fn selected_paths(items: Option<&IShellItemArray>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(arr) = items else {
        return out;
    };
    let count = unsafe { arr.GetCount() }.unwrap_or(0);
    for i in 0..count {
        let Ok(item) = (unsafe { arr.GetItemAt(i) }) else {
            continue;
        };
        let Ok(p) = (unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }) else {
            continue;
        };
        if let Ok(s) = unsafe { p.to_string() } {
            out.push(s);
        }
        unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    }
    out
}

#[implement(IExplorerCommand)]
struct MenuCommand {
    mode: Mode,
}

impl Drop for MenuCommand {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl IExplorerCommand_Impl for MenuCommand_Impl {
    fn GetTitle(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        alloc_wide(self.mode.title())
    }

    fn GetIcon(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        match icon_path().filter(|p| !p.is_empty()) {
            Some(p) => alloc_wide(p),
            None => Ok(PWSTR::null()),
        }
    }

    fn GetToolTip(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        Ok(PWSTR::null())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(match self.mode {
            Mode::Compress => CLSID_COMPRESS,
            Mode::Open => CLSID_OPEN,
        })
    }

    fn GetState(
        &self,
        items: Option<&IShellItemArray>,
        _slow: windows::Win32::Foundation::BOOL,
    ) -> Result<u32> {
        // 两条命令共用 `*` / `Directory` 注册，靠扩展名在这里各让一步：
        // 「打开（解压）」只给归档，「压缩」对任何选中项都给——包括归档本身，
        // 有人要拿它套娃（zip 再压一层）。输出名由主程序避开同名，见 `out_file_name`。
        const ARCHIVES: &[&str] = &[
            "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz4", "csa", "br",
        ];
        let is_archive = |p: &str| {
            std::path::Path::new(p)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| ARCHIVES.contains(&e.to_ascii_lowercase().as_str()))
                .unwrap_or(false)
        };
        let paths = selected_paths(items);
        let show = match self.mode {
            Mode::Compress => !paths.is_empty(),
            Mode::Open => paths.len() == 1 && is_archive(&paths[0]),
        };
        Ok(if show {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(
        &self,
        items: Option<&IShellItemArray>,
        _pbc: Option<&IBindCtx>,
    ) -> Result<()> {
        let Some(exe) = exe_path().filter(|p| !p.is_empty()) else {
            return Ok(());
        };
        let mut cmd = std::process::Command::new(exe.as_str());
        cmd.arg(self.mode.arg());
        for p in selected_paths(items) {
            cmd.arg(p);
        }
        let _ = cmd.spawn();
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Factory {
    mode: Mode,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Option<&windows::core::IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        let cmd: IExplorerCommand = MenuCommand { mode: self.mode }.into();
        match unsafe { cmd.query(riid, ppv) }.ok() {
            Ok(()) => Ok(()),
            Err(e) => {
                OBJECTS.fetch_sub(1, Ordering::SeqCst);
                Err(e)
            }
        }
    }

    fn LockServer(&self, lock: windows::Win32::Foundation::BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            LOCKS.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[no_mangle]
pub extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_INVALIDARG;
    }
    let Some(mode) = Mode::from_clsid(unsafe { &*rclsid }) else {
        return CLASS_E_CLASSNOTAVAILABLE;
    };
    let factory: IClassFactory = Factory { mode }.into();
    unsafe { factory.query(riid, ppv) }
        .ok()
        .map_or_else(|e| e.code(), |_| S_OK)
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
