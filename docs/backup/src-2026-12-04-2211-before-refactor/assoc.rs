//! 文件关联、图标接管与右键菜单的注册表实现（只写 HKCU，不需要管理员）。
//!
//! 这里刻意分三层写，因为它们各自的生效范围完全不同，混在一起会给人「设了默认
//! 程序」的错觉：
//!
//! 1. **ProgID**（`HKCU\Software\Classes\MioCompression.zip`）—— 定义「用 MioCompression
//!    打开 .zip」这件事：显示名、图标、命令行。这是能被系统真正采纳的实体。
//! 2. **OpenWithProgids**（`...\Classes\.zip\OpenWithProgids`）—— 只把我们塞进
//!    「打开方式」候选列表，不动用户当前的默认选择。软件无权替用户改默认。
//! 3. **图标接管**（`...\Classes\.zip\DefaultIcon`）—— 让资源管理器直接显示我们的
//!    图标，即使默认程序还是系统自带的「压缩文件夹」。这一层是纯装饰，随时可撤销。
//!
//! 还有 **RegisteredApplications + Capabilities**：注册后 MioCompression 会出现在
//! 设置 →「默认应用」的列表里，用户可以自己去那里把某一类文件指派给我们——这是
//! 唯一不违反 UserChoice 保护的「设默认」途径。

use std::path::PathBuf;

use anyhow::{Context, Result};
use winreg::enums::*;
use winreg::RegKey;

/// 我们接管（或试图接管）的格式。顺序与图标清单保持一致。
pub struct Kind {
    pub ext: &'static str,
    pub desc: &'static str,
}

pub const KINDS: &[Kind] = &[
    Kind { ext: "csa", desc: "CSA 归档" },
    Kind { ext: "zip", desc: "ZIP 压缩文件" },
    Kind { ext: "rar", desc: "RAR 压缩文件" },
    Kind { ext: "7z", desc: "7z 压缩文件" },
    Kind { ext: "tar", desc: "TAR 归档" },
    Kind { ext: "gz", desc: "GZip 压缩文件" },
    Kind { ext: "xz", desc: "XZ 压缩文件" },
    Kind { ext: "bz2", desc: "BZip2 压缩文件" },
    Kind { ext: "zst", desc: "Zstandard 压缩文件" },
    Kind { ext: "lz4", desc: "LZ4 压缩文件" },
    Kind { ext: "br", desc: "Brotli 压缩文件" },
    Kind { ext: "sz", desc: "Snappy 压缩文件" },
];

pub fn progid(ext: &str) -> String {
    format!("MioCompression.{ext}")
}

/// 当前 exe 的绝对路径。注册表里必须写绝对路径，否则换工作目录就失效。
pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("MioCompression.exe"))
}

/// 图标存放目录。用 %LOCALAPPDATA% 而不是 %APPDATA%：图标是可重建的缓存，
/// 不该跟着漫游配置一起同步到别的机器。
pub fn icon_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("MioCompression").join("icons")
}

pub fn icon_path(ext: &str) -> PathBuf {
    icon_dir().join(format!("{ext}.ico"))
}

fn app_icon() -> PathBuf {
    icon_dir().join("miocompression.ico")
}

fn hkcu() -> Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags("", KEY_READ | KEY_WRITE)
        .context("打开 HKCU 失败")
}

// ---------------------------------------------------------------------------
// 状态查询
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// 完全没注册
    None,
    /// 注册过但图标文件被删了（比如清过 %LOCALAPPDATA%）
    Stale,
    /// 已就绪
    Ok,
}

pub fn state() -> State {
    let cu = match hkcu() {
        Ok(k) => k,
        Err(_) => return State::None,
    };
    let classes = match cu.open_subkey("Software\\Classes") {
        Ok(k) => k,
        Err(_) => return State::None,
    };
    if classes.open_subkey(progid("zip")).is_err() {
        return State::None;
    }
    if !icon_path("zip").exists() {
        return State::Stale;
    }
    State::Ok
}

/// 已注册的格式数量（用于界面显示「12/12」这类信息）
pub fn registered_count() -> usize {
    let cu = match hkcu() {
        Ok(k) => k,
        Err(_) => return 0,
    };
    let classes = match cu.open_subkey("Software\\Classes") {
        Ok(k) => k,
        Err(_) => return 0,
    };
    KINDS
        .iter()
        .filter(|k| classes.open_subkey(progid(k.ext)).is_ok())
        .count()
}

// ---------------------------------------------------------------------------
// 注册
// ---------------------------------------------------------------------------

/// 完整的注册流程。`paint_icons` 为真时额外接管各扩展名的图标（纯装饰层）。
/// 返回已注册的格式数量。
/// 改名前那套 `PackForge.*` 注册项不能留在系统里当僵尸：
/// 它们指向已经不存在的 PackForge.exe，会出现在「打开方式」候选里。
fn purge_legacy(cu: &winreg::RegKey, classes: &winreg::RegKey) {
    for k in KINDS {
        let old_pid = format!("PackForge.{}", k.ext);
        let _ = classes.delete_subkey_all(&old_pid);
        let ow = format!(".{}\\OpenWithProgids", k.ext);
        if let Ok(key) = classes.open_subkey_with_flags(&ow, KEY_READ | KEY_WRITE) {
            let _ = key.delete_value(&old_pid);
        }
        let di_path = format!(".{}\\DefaultIcon", k.ext);
        if let Ok(di) = classes.open_subkey_with_flags(&di_path, KEY_READ | KEY_WRITE) {
            let mine = di
                .get_value::<String, _>("")
                .map(|v| v.contains("PackForge"))
                .unwrap_or(false);
            if mine {
                let _ = classes.delete_subkey_all(&di_path);
            }
        }
    }
    let _ = classes.delete_subkey_all("Applications\\PackForge.exe");
    let _ = classes.delete_subkey_all("*\\shell\\PackForge");
    let _ = classes.delete_subkey_all("Directory\\shell\\PackForge");
    let _ = cu.delete_subkey_all("Software\\PackForge");
    if let Ok(ra) = cu.open_subkey_with_flags("Software\\RegisteredApplications", KEY_WRITE) {
        let _ = ra.delete_value("PackForge");
    }
}

pub fn register(paint_icons: bool) -> Result<usize> {
    // 图标文件先落地：注册表写进去的路径不存在时，资源管理器会显示白纸，
    // 比没注册还难看。
    crate::icons::write_icons(&icon_dir())?;

    let exe = exe_path();
    let exe_s = exe.display().to_string();
    let cu = hkcu()?;
    let classes = cu
        .create_subkey("Software\\Classes")
        .context("创建 Software\\Classes 失败")?
        .0;
    purge_legacy(&cu, &classes);

    for k in KINDS {
        let pid = progid(k.ext);
        let (root, _) = classes
            .create_subkey(&pid)
            .with_context(|| format!("创建 ProgID {pid} 失败"))?;
        root.set_value("", &format!("{} (MioCompression)", k.desc))?;
        root.set_value("FriendlyTypeName", &format!("{} (MioCompression)", k.desc))?;
        // 双击 .csa 直接进解压页看内容；其它格式同理——归档的本意就是展开。
        let (cmd, _) = root.create_subkey("shell\\open\\command")?;
        cmd.set_value("", &format!("\"{exe_s}\" --open \"%1\""))?;
        let (open, _) = root.create_subkey("shell\\open")?;
        open.set_value("", &"用 MioCompression 打开")?;
        let (icon, _) = root.create_subkey("DefaultIcon")?;
        icon.set_value("", &icon_path(k.ext).display().to_string())?;

        // 2) 打开方式候选
        let (owp, _) = classes.create_subkey(format!(".{}\\OpenWithProgids", k.ext))?;
        owp.set_raw_value(
            &pid,
            &winreg::RegValue {
                bytes: Vec::new(),
                vtype: REG_NONE,
            },
        )?;

        // 3) 图标装饰层
        if paint_icons {
            let (di, _) = classes.create_subkey(format!(".{}\\DefaultIcon", k.ext))?;
            di.set_value("", &icon_path(k.ext).display().to_string())?;
        }
    }

    // 自己的格式直接接管：.csa 是 MioCompression 专有容器，不存在「别的程序也想打开」
    let (csa, _) = classes.create_subkey(".csa")?;
    csa.set_value("", &progid("csa"))?;

    // 「打开方式 → 更多应用」列表里出现 MioCompression.exe
    let (app, _) = classes.create_subkey("Applications\\MioCompression.exe")?;
    app.set_value("", &"MioCompression")?;
    let (appcmd, _) = app.create_subkey("shell\\open\\command")?;
    appcmd.set_value("", &format!("\"{exe_s}\" --open \"%1\""))?;
    let (appicon, _) = app.create_subkey("DefaultIcon")?;
    appicon.set_value("", &app_icon().display().to_string())?;
    let (sup, _) = app.create_subkey("SupportedTypes")?;
    for k in KINDS {
        sup.set_value(&format!(".{}", k.ext), &"")?;
    }

    // 设置 → 默认应用 里的条目
    let caps_path = "Software\\MioCompression\\Capabilities";
    let (caps, _) = cu.create_subkey(caps_path)?;
    caps.set_value("ApplicationName", &"MioCompression")?;
    caps.set_value("ApplicationDescription", &"多核硬件加速的压缩与解压工具")?;
    caps.set_value("ApplicationIcon", &app_icon().display().to_string())?;
    let (fa, _) = caps.create_subkey("FileAssociations")?;
    for k in KINDS {
        fa.set_value(&format!(".{}", k.ext), &progid(k.ext))?;
    }
    let (ra, _) = cu.create_subkey("Software\\RegisteredApplications")?;
    ra.set_value("MioCompression", &caps_path)?;

    // 经典右键菜单的兜底项：真·Win11 菜单要装稀疏包（见 menu/ 目录），
    // 万一包没装上，这两条仍然能在「显示更多选项」里用。
    let (fc, _) = classes.create_subkey("*\\shell\\MioCompression")?;
    fc.set_value("MUIVerb", &"用 MioCompression 压缩")?;
    fc.set_value("Icon", &app_icon().display().to_string())?;
    let (fcc, _) = fc.create_subkey("command")?;
    fcc.set_value("", &format!("\"{exe_s}\" --compress \"%1\""))?;
    let (dc, _) = classes.create_subkey("Directory\\shell\\MioCompression")?;
    dc.set_value("MUIVerb", &"用 MioCompression 压缩")?;
    dc.set_value("Icon", &app_icon().display().to_string())?;
    let (dcc, _) = dc.create_subkey("command")?;
    dcc.set_value("", &format!("\"{exe_s}\" --compress \"%1\""))?;

    notify_shell();
    Ok(registered_count())
}

pub fn unregister() -> Result<()> {
    let cu = hkcu()?;
    let classes = cu
        .open_subkey_with_flags("Software\\Classes", KEY_READ | KEY_WRITE)
        .context("打开 Software\\Classes 失败")?;

    for k in KINDS {
        let _ = classes.delete_subkey_all(progid(k.ext));
        let _ = classes.delete_subkey_all(format!(".{}\\OpenWithProgids", k.ext));
        // 只在自己写过的默认图标值上动手：如果用户被别的软件重设过，就别擦人家。
        let di_path = format!(".{}\\DefaultIcon", k.ext);
        if let Ok(di) = classes.open_subkey_with_flags(&di_path, KEY_READ | KEY_WRITE) {
            let mine = di
                .get_value::<String, _>("")
                .map(|v| v.contains("MioCompression"))
                .unwrap_or(false);
            if mine {
                let _ = classes.delete_subkey_all(&di_path);
            }
        }
    }
    // .csa 的默认 ProgID 是我们写的，撤销时一并清掉
    if let Ok(k) = classes.open_subkey_with_flags(".csa", KEY_READ) {
        let mine = k
            .get_value::<String, _>("")
            .map(|v| v == progid("csa"))
            .unwrap_or(false);
        if mine {
            if let Ok(kw) = classes.open_subkey_with_flags(".csa", KEY_WRITE) {
                let _ = kw.delete_value("");
            }
        }
    }
    let _ = classes.delete_subkey_all("Applications\\MioCompression.exe");
    let _ = classes.delete_subkey_all("*\\shell\\MioCompression");
    let _ = classes.delete_subkey_all("Directory\\shell\\MioCompression");
    let _ = cu.delete_subkey_all("Software\\MioCompression");
    if let Ok(ra) = cu.open_subkey_with_flags("Software\\RegisteredApplications", KEY_WRITE) {
        let _ = ra.delete_value("MioCompression");
    }
    // 图标缓存文件留着没意义，删掉；目录空了也无所谓
    let _ = std::fs::remove_dir_all(icon_dir());

    notify_shell();
    Ok(())
}

// ---------------------------------------------------------------------------
// 系统交互
// ---------------------------------------------------------------------------

/// 通知外壳图标/关联变了。不调用的话资源管理器会一直用缓存里的旧图标，
/// 用户会以为注册失败。
pub fn notify_shell() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

/// 打开 设置 → 默认应用。这是唯一合规的「设为默认」入口。
pub fn open_default_apps() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let uri: Vec<u16> = "ms-settings:defaultapps\0".encode_utf16().collect();
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            uri.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        );
    }
}

/// 打开的是哪一个 URI——用于「默认应用」页里直接定位到 MioCompression（Win11 支持）
#[allow(dead_code)] // 预留入口：将来可在设置页直接定位本应用
pub fn open_default_apps_for_app() {
    open_default_apps();
}

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[allow(dead_code)]
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}
