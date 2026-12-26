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

#[path = "../../packforge/shared/archive_types.rs"]
pub mod archive_types;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::OnceLock;

use windows::core::{implement, Interface, Result, GUID, HRESULT, PWSTR};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY,
    S_FALSE, S_OK,
};
use windows::Win32::System::Com::{
    CoTaskMemAlloc, CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl,
};
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl,
    IShellItemArray, ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_ENABLED, ECS_HIDDEN, SIGDN_FILESYSPATH,
};

/// 与 `packforge/src/menu.rs` 里的 CLSID 必须一致。
///
/// 顶层只注册一个 `CLSID_ROOT`：Win11 里一条 IExplorerCommand 可以由自己
/// `EnumSubCommands` 给出子项，这样菜单名的图标走的是 `GetIcon`（实测可用），
/// 而不是包的 App 图标（那张图在稀疏包上经常解析不出来，表现为一行空白）。
const CLSID_ROOT: GUID = GUID::from_values(
    0x3E5A9C24,
    0x7B18,
    0x4E63,
    [0x9D, 0x2A, 0x6F, 0x0B, 0x8C, 0x4E, 0x1D, 0x57],
);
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
    /// 顶层那一行：自己再给两个子命令
    Root,
    Compress,
    Open,
}

impl Mode {
    fn from_clsid(id: &GUID) -> Option<Self> {
        if *id == CLSID_ROOT {
            Some(Self::Root)
        } else if *id == CLSID_COMPRESS {
            Some(Self::Compress)
        } else if *id == CLSID_OPEN {
            Some(Self::Open)
        } else {
            None
        }
    }

    fn accepts(self, items: Option<&IShellItemArray>, paths: &[String]) -> bool {
        match self {
            Self::Root | Self::Compress => !paths.is_empty(),
            Self::Open => {
                paths.len() == 1
                    && items.is_some_and(|a| unsafe { a.GetCount() }.ok() == Some(1))
                    && is_archive(items, &paths[0])
            }
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Root => "使用 MioCompression 操作",
            Self::Compress => "使用 MioCompression 压缩",
            Self::Open => "使用 MioCompression 打开（解压）",
        }
    }

    fn arg(self) -> &'static str {
        match self {
            Self::Root | Self::Compress => "--compress",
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
            Mode::Root => CLSID_ROOT,
            Mode::Compress => CLSID_COMPRESS,
            Mode::Open => CLSID_OPEN,
        })
    }

    fn GetState(
        &self,
        items: Option<&IShellItemArray>,
        _slow: windows::Win32::Foundation::BOOL,
    ) -> Result<u32> {
        // 顶层和「压缩」对任何选中项都给——包括归档本身，有人要拿它套娃
        // （zip 再压一层），输出名由主程序避开同名，见 `out_file_name`；
        // 「打开（解压）」只给归档。
        let paths = selected_paths(items);
        let show = self.mode.accepts(items, &paths);
        Ok(if show {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(&self, items: Option<&IShellItemArray>, _pbc: Option<&IBindCtx>) -> Result<()> {
        // 顶层那行只负责展开子菜单，点了不做事
        if matches!(self.mode, Mode::Root) {
            return Ok(());
        }
        let paths = selected_paths(items);
        if !self.mode.accepts(items, &paths) {
            return Err(E_INVALIDARG.into());
        }
        let exe = exe_path()
            .filter(|p| !p.is_empty())
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let mut cmd = std::process::Command::new(exe.as_str());
        cmd.arg(self.mode.arg());
        for p in paths {
            cmd.arg(p);
        }
        cmd.spawn().map_err(|e| {
            windows::core::Error::from(windows::core::HRESULT::from_win32(
                e.raw_os_error().unwrap_or(1) as u32,
            ))
        })?;
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(match self.mode {
            // 有子命令必须在 flags 里声明，否则资源管理器不会去问 EnumSubCommands
            Mode::Root => (ECF_DEFAULT.0 | ECF_HASSUBCOMMANDS.0) as u32,
            _ => ECF_DEFAULT.0 as u32,
        })
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        if !matches!(self.mode, Mode::Root) {
            return Err(E_NOTIMPL.into());
        }
        let items: Vec<IExplorerCommand> = [Mode::Compress, Mode::Open]
            .into_iter()
            .map(|mode| {
                OBJECTS.fetch_add(1, Ordering::SeqCst);
                IExplorerCommand::from(MenuCommand { mode })
            })
            .collect();
        Ok(SubEnum {
            items,
            pos: AtomicUsize::new(0),
        }
        .into())
    }
}

/// `EnumSubCommands` 的返回值：一个只读的命令列表。
#[implement(IEnumExplorerCommand)]
struct SubEnum {
    items: Vec<IExplorerCommand>,
    pos: AtomicUsize,
}

impl IEnumExplorerCommand_Impl for SubEnum_Impl {
    fn Next(
        &self,
        celt: u32,
        puicommand: *mut Option<IExplorerCommand>,
        pceltfetched: *mut u32,
    ) -> HRESULT {
        let mut n = 0u32;
        for i in 0..celt as usize {
            let k = self.pos.fetch_add(1, Ordering::SeqCst);
            let Some(cmd) = self.items.get(k) else {
                self.pos.store(self.items.len(), Ordering::SeqCst);
                break;
            };
            unsafe { std::ptr::write(puicommand.add(i), Some(cmd.clone())) };
            n += 1;
        }
        if !pceltfetched.is_null() {
            unsafe { *pceltfetched = n };
        }
        // 没取满就是「后面没有了」，按 COM 约定回 S_FALSE
        if n == celt {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        let k = (self.pos.load(Ordering::SeqCst) + celt as usize).min(self.items.len());
        self.pos.store(k, Ordering::SeqCst);
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.pos.store(0, Ordering::SeqCst);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        Ok(SubEnum {
            items: self.items.clone(),
            pos: AtomicUsize::new(self.pos.load(Ordering::SeqCst)),
        }
        .into())
    }
}

/// Only ask the Shell for the item type after checking the extension.
/// A ZIP can be a virtual folder, while FILESYSANCESTOR denotes a filesystem container.
fn is_archive(items: Option<&IShellItemArray>, path: &str) -> bool {
    use windows::Win32::{
        System::SystemServices::SFGAO_FILESYSANCESTOR, UI::Shell::SIATTRIBFLAGS_AND,
    };
    if !std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(archive_types::is_archive_extension)
    {
        return false;
    }
    items
        .and_then(|list| unsafe {
            list.GetAttributes(SIATTRIBFLAGS_AND, SFGAO_FILESYSANCESTOR)
                .ok()
        })
        .is_some_and(|attrs| !attrs.contains(SFGAO_FILESYSANCESTOR))
}

#[implement(IClassFactory)]
struct Factory {
    mode: Mode,
}

impl Drop for Factory {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Option<&windows::core::IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> Result<()> {
        if riid.is_null() || ppv.is_null() {
            return Err(E_INVALIDARG.into());
        }
        unsafe { *ppv = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        let cmd: IExplorerCommand = MenuCommand { mode: self.mode }.into();
        // MenuCommand::drop owns the decrement even when QueryInterface fails.
        unsafe { cmd.query(riid, ppv) }.ok()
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

/// # Safety
/// The caller supplies readable CLSID/IID pointers and a writable COM output slot.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_INVALIDARG;
    }
    unsafe { *ppv = std::ptr::null_mut() };
    let Some(mode) = Mode::from_clsid(unsafe { &*rclsid }) else {
        return CLASS_E_CLASSNOTAVAILABLE;
    };
    OBJECTS.fetch_add(1, Ordering::SeqCst);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_factory_contract() {
        let mut slot = std::ptr::null_mut();
        unsafe {
            assert_eq!(
                DllGetClassObject(std::ptr::null(), &IClassFactory::IID, &mut slot),
                E_INVALIDARG
            );
            assert_eq!(
                DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut slot),
                CLASS_E_CLASSNOTAVAILABLE
            );
            assert!(slot.is_null());
            assert_eq!(DllCanUnloadNow(), S_OK);
            assert_eq!(
                DllGetClassObject(&CLSID_ROOT, &IClassFactory::IID, &mut slot),
                S_OK
            );
            assert!(!slot.is_null());
            let factory = IClassFactory::from_raw(slot);
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            assert!(factory.CreateInstance::<_, IClassFactory>(None).is_err());
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            let command: IExplorerCommand = factory.CreateInstance(None).unwrap();
            drop(factory);
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            drop(command);
            assert_eq!(DllCanUnloadNow(), S_OK);
        }
    }
}
