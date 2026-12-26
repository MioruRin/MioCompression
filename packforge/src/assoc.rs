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
//! 设置 →「默认应用」的列表里。
//!
//! 4. **默认打开方式**（`FileExts\.ext\UserChoice`）—— 系统给这个键挂了校验哈希，
//!    由用户在集成面板里明确勾选或「全部设为默认」时才写（算法见 `userchoice.rs`）。

use std::path::PathBuf;

use anyhow::{Context, Result};
use winreg::enums::*;
use winreg::RegKey;

pub use crate::archive_types::KINDS;

pub fn progid(ext: &str) -> String {
    format!("MioCompression.{ext}")
}

/// `Applications\MioCompression.exe`：「打开方式 → 更多应用」里的本程序。
/// 用户在系统对话框里选了「始终使用 MioCompression」，`UserChoice` 指向的就是它。
const APP_PROGID: &str = "Applications\\MioCompression.exe";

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

use crate::icons::Family;

fn icon_path(dir: &std::path::Path, family: Family, ext: &str) -> PathBuf {
    dir.join(family.key()).join(format!("{ext}.ico"))
}

fn managed_icon(dir: &std::path::Path, ext: &str, old: &str) -> bool {
    let ours = |p: PathBuf| old.eq_ignore_ascii_case(&p.to_string_lossy());
    ours(dir.join(format!("{ext}.ico")))
        || Family::ALL.iter().any(|&f| ours(icon_path(dir, f, ext)))
}

// 仅替换已经指向本程序的图标。既不新建关联，也不重写启动命令或默认应用。
fn change_icons(family: Family) -> Result<String> {
    let dir = icon_dir();
    let ts = targets(&registered_exts());
    let mut pending = Vec::new();
    if !ts.is_empty() {
        crate::icons::write_icons(&dir, family)?;
        let classes = hkcu()?.open_subkey("Software\\Classes")?;
        for t in &ts {
            let new = icon_path(&dir, family, t.icon).display().to_string();
            for key in [progid(&t.ext), format!(".{}", t.ext)] {
                let sub = format!("{key}\\DefaultIcon");
                let old = match classes
                    .open_subkey(&sub)
                    .and_then(|k| k.get_value::<String, _>(""))
                {
                    Ok(v) => v,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e.into()),
                };
                if old != new && managed_icon(&dir, t.icon, &old) {
                    let target = classes.open_subkey_with_flags(&sub, KEY_READ | KEY_SET_VALUE)?;
                    pending.push((target, old, new.clone()));
                }
            }
        }
    }
    let mut written = 0;
    let mut apply = || -> Result<()> {
        for (key, _, new) in &pending {
            key.set_value("", new)?;
            written += 1;
        }
        crate::settings::save_icons(family)?;
        Ok(())
    };
    if let Err(error) = apply() {
        for (key, old, _) in pending.iter().take(written).rev() {
            let _ = key.set_value("", old);
        }
        notify_shell();
        return Err(error.context("切换归档图标失败"));
    }
    if ts.is_empty() {
        Ok(format!("已选用{}，关联文件后生效", family.label()))
    } else {
        notify_shell();
        Ok(format!("已切换为{}", family.label()))
    }
}

fn app_icon() -> PathBuf {
    icon_dir().join("miocompression.ico")
}

/// 集成面板上的一个动作，在工作线程里执行（见 [`run_op`]）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    FileIcons(Family),
    /// 按勾选写入关联（连同分卷扩展名）
    Register(Vec<bool>),
    Unregister,
    /// 逐个格式开关默认打开方式
    SetDefault(Vec<(String, bool)>),
    /// 撤掉所有由我们占着的默认打开方式
    ClearDefaults,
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
    /// 一种格式都没注册
    None,
    /// 注册过但图标文件被删了（比如清过 %LOCALAPPDATA%）
    Stale,
    /// 已就绪
    Ok,
}

pub fn state() -> State {
    if !registered_exts().iter().any(|&b| b) {
        return State::None;
    }
    if !app_icon().exists() {
        return State::Stale;
    }
    State::Ok
}

/// 每种格式（按 [`KINDS`] 顺序）当前是否已注册
pub fn registered_exts() -> Vec<bool> {
    let empty = || vec![false; KINDS.len()];
    let Ok(cu) = hkcu() else { return empty() };
    let Ok(classes) = cu.open_subkey("Software\\Classes") else {
        return empty();
    };
    KINDS
        .iter()
        .map(|k| classes.open_subkey(progid(k.ext)).is_ok())
        .collect()
}

/// `.ext` 的默认打开方式当前是不是我们。两种 ProgID 都算：我们自己的
/// `MioCompression.zip`，以及用户在系统「打开方式」里选了本程序后留下的
/// `Applications\MioCompression.exe`。
pub fn is_default(ext: &str) -> bool {
    userchoice_progid(ext).is_some_and(|v| is_ours(ext, &v))
}

/// `UserChoice` 里记着的 ProgID（这个扩展名没有默认打开方式记录时为 `None`）
fn userchoice_progid(ext: &str) -> Option<String> {
    hkcu()
        .ok()?
        .open_subkey(crate::userchoice::userchoice_path(ext))
        .ok()?
        .get_value::<String, _>("ProgId")
        .ok()
}

fn is_ours(ext: &str, prog_id: &str) -> bool {
    prog_id == progid(ext) || prog_id == APP_PROGID
}

/// 这个扩展名上，凡是指向我们的默认打开方式记录（`UserChoice`）。
fn clear_default(ext: &str) {
    crate::userchoice::clear_default(ext, &[&progid(ext), APP_PROGID]);
}

/// 每种格式（按 [`KINDS`] 顺序）默认打开方式当前是不是我们
pub fn default_exts() -> Vec<bool> {
    KINDS.iter().map(|k| is_default(k.ext)).collect()
}

/// 已注册的格式数量
pub fn registered_count() -> usize {
    registered_exts().iter().filter(|&&b| b).count()
}

/// 一个待注册的扩展名：格式本身，或跟随它的分卷扩展名。
struct Target {
    ext: String,
    desc: &'static str,
    /// 用哪种格式的图标文件
    icon: &'static str,
    /// 分卷扩展名：只接「打开方式」与图标，不进默认应用列表
    volume: bool,
}

/// 分卷跟主格式走：`.z01`–`.z99` 跟 zip，`.001`–`.099` 跟 7z。
/// 分卷归档在磁盘上是好几个文件，只有第一个有图标的话，桌面上就是一排白纸。
fn targets(sel: &[bool]) -> Vec<Target> {
    let mut out = Vec::new();
    for (k, &on) in KINDS
        .iter()
        .zip(sel.iter().chain(std::iter::repeat(&false)))
    {
        if !on {
            continue;
        }
        out.push(Target {
            ext: k.ext.to_string(),
            desc: k.desc,
            icon: k.ext,
            volume: false,
        });
        let desc = match k.ext {
            "zip" => "ZIP 分卷",
            "7z" => "7z 分卷",
            _ => continue,
        };
        for ext in volume_exts(k.ext) {
            out.push(Target {
                ext,
                desc,
                icon: k.ext,
                volume: true,
            });
        }
    }
    out
}

/// `.ext` 上登记着的默认 ProgID（`HKCR\.ext` 的默认值）
fn ext_progid(classes: &RegKey, ext: &str) -> Option<String> {
    classes
        .open_subkey(format!(".{ext}"))
        .ok()?
        .get_value::<String, _>("")
        .ok()
        .filter(|v| !v.is_empty())
}

/// 这个 ProgID 的打开命令是不是本程序
fn runs_ours(classes: &RegKey, prog_id: &str) -> bool {
    classes
        .open_subkey(format!("{prog_id}\\shell\\open\\command"))
        .ok()
        .and_then(|k| k.get_value::<String, _>("").ok())
        .is_some_and(|c| c.to_ascii_lowercase().contains("miocompression"))
}

/// 资源管理器在用户「选择其它应用」打开未知扩展名时会生成 `<ext>_auto_file`：
/// 命令指向当时那个 exe，却没有 DefaultIcon。`.ext` 的默认值一旦登记成它，
/// 我们写的 `.ext\DefaultIcon` 就轮不到了——桌面上一卷有图标、另一卷是白纸。
///
/// 这种 ProgID 的命令本来就指向本程序，改登记到 `MioCompression.<ext>` 名下：
/// 由谁打开完全不变，图标与类型说明才跟其它卷统一。
fn adopt_auto_file(classes: &RegKey, ext: &str) {
    let ours = progid(ext);
    let Some(cur) = ext_progid(classes, ext) else {
        return;
    };
    if cur == ours || !cur.ends_with("_auto_file") || !runs_ours(classes, &cur) {
        return;
    }
    if let Ok((k, _)) = classes.create_subkey(format!(".{ext}")) {
        let _ = k.set_value("", &ours);
    }
    let _ = classes.delete_subkey_all(&cur);
}

fn write_target(
    classes: &RegKey,
    exe_s: &str,
    t: &Target,
    paint: bool,
    family: Family,
) -> Result<()> {
    let pid = progid(&t.ext);
    let (root, _) = classes
        .create_subkey(&pid)
        .with_context(|| format!("创建 ProgID {pid} 失败"))?;
    root.set_value("", &format!("{} (MioCompression)", t.desc))?;
    root.set_value("FriendlyTypeName", &format!("{} (MioCompression)", t.desc))?;
    // 双击归档直接进解压页看内容；分卷给任意一卷也是同一个归档
    let (cmd, _) = root.create_subkey("shell\\open\\command")?;
    cmd.set_value("", &format!("\"{exe_s}\" --open \"%1\""))?;
    let (open, _) = root.create_subkey("shell\\open")?;
    open.set_value("", &"用 MioCompression 打开")?;
    let (icon, _) = root.create_subkey("DefaultIcon")?;
    icon.set_value(
        "",
        &icon_path(&icon_dir(), family, t.icon).display().to_string(),
    )?;
    // 分卷卷号的默认程序常常是别的解压软件留下的（Bandizip.001 之类），ProgID 上的图标
    // 轮不到我们：分卷扩展名的图标无条件写到 `.ext\DefaultIcon`，否则桌面上一排白纸。
    let paint = paint || t.volume;

    // 「打开方式」候选：不动用户当前的默认选择
    let (owp, _) = classes.create_subkey(format!(".{}\\OpenWithProgids", t.ext))?;
    owp.set_raw_value(
        &pid,
        &winreg::RegValue {
            bytes: Vec::new(),
            vtype: REG_NONE,
        },
    )?;

    // 图标装饰层
    if paint {
        let (di, _) = classes.create_subkey(format!(".{}\\DefaultIcon", t.ext))?;
        di.set_value(
            "",
            &icon_path(&icon_dir(), family, t.icon).display().to_string(),
        )?;
    }
    adopt_auto_file(classes, &t.ext);
    Ok(())
}

/// 2026-12-07 之前卷号扩展名被写成了两位纯数字（`.01`–`.99`，漏了 `z`），
/// 那种分卷命名根本不存在，留下的是永远不会被用到的 ProgID。只擦指向我们自己的那份。
fn purge_misnamed_volumes(classes: &RegKey, cu: &RegKey) {
    let stale: Vec<Target> = (1..=99u32)
        .map(|i| Target {
            ext: format!("{i:02}"),
            desc: "",
            icon: "zip",
            volume: true,
        })
        .collect();
    let _ = remove_targets(classes, cu, &stale);
}

/// 撤销一个格式（连同它的分卷扩展名）。只擦自己写过的值。
fn remove_targets(classes: &RegKey, cu: &RegKey, ts: &[Target]) -> Result<()> {
    remove_associations(classes, cu, ts, clear_default)
}
fn remove_associations(
    classes: &RegKey,
    cu: &RegKey,
    ts: &[Target],
    mut on_default: impl FnMut(&str),
) -> Result<()> {
    for t in ts {
        let pid = progid(&t.ext);
        let _ = classes.delete_subkey_all(&pid);
        // 「打开方式」候选里只摘掉我们自己那一条：别的软件登记的条目不能动
        let ow_path = format!(".{}\\OpenWithProgids", t.ext);
        if let Ok(ow) = classes.open_subkey_with_flags(&ow_path, KEY_READ | KEY_WRITE) {
            let _ = ow.delete_value(&pid);
            if ow.enum_values().next().is_none() && ow.enum_keys().next().is_none() {
                drop(ow);
                let _ = classes.delete_subkey(&ow_path);
            }
        }
        let di_path = format!(".{}\\DefaultIcon", t.ext);
        if let Ok(di) = classes.open_subkey_with_flags(&di_path, KEY_READ | KEY_WRITE) {
            let mine = di
                .get_value::<String, _>("")
                .map(|v| v.contains("MioCompression"))
                .unwrap_or(false);
            if mine {
                let _ = classes.delete_subkey_all(&di_path);
            }
        }
        // `.ext` 的默认 ProgID 若是我们写的，一并清掉
        if let Ok(k) = classes.open_subkey_with_flags(format!(".{}", t.ext), KEY_READ | KEY_WRITE) {
            let mine = k
                .get_value::<String, _>("")
                .map(|v| v == pid)
                .unwrap_or(false);
            if mine {
                let _ = k.delete_value("");
            }
        }
        if !t.volume {
            if let Ok(fa) = cu.open_subkey_with_flags(
                "Software\\MioCompression\\Capabilities\\FileAssociations",
                KEY_READ | KEY_WRITE,
            ) {
                let _ = fa.delete_value(format!(".{}", t.ext));
            }
        }
        on_default(&t.ext);
    }
    Ok(())
}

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

/// 完整的注册流程，全部格式。`paint_icons` 为真时额外接管各扩展名的图标（纯装饰层）。
/// 返回已注册的格式数量。
pub fn register(paint_icons: bool) -> Result<usize> {
    register_sel(&vec![true; KINDS.len()], paint_icons)
}

/// 按勾选注册：`sel` 与 [`KINDS`] 等长，为真的格式（及其分卷扩展名）写入关联；
/// 没勾的不动。`paint_icons` 为真时额外接管图标。
pub fn register_sel(sel: &[bool], paint_icons: bool) -> Result<usize> {
    // 图标文件先落地：注册表写进去的路径不存在时，资源管理器会显示白纸，
    // 比没注册还难看。
    let family = crate::settings::file_icons();
    crate::icons::write_icons(&icon_dir(), family)?;

    let exe = exe_path();
    let exe_s = exe.display().to_string();
    let cu = hkcu()?;
    let classes = cu
        .create_subkey("Software\\Classes")
        .context("创建 Software\\Classes 失败")?
        .0;
    purge_legacy(&cu, &classes);
    purge_misnamed_volumes(&classes, &cu);

    let ts = targets(sel);
    for t in &ts {
        write_target(&classes, &exe_s, t, paint_icons, family)?;
    }
    // 卷号上已经指向本程序的默认打开方式，改记到主格式名下：记在 `Applications\…`
    // 下时系统给卷号显示的是程序图标，与其它卷的格式图标对不上。由谁打开不变。
    for t in ts.iter().filter(|t| t.volume) {
        if userchoice_progid(&t.ext).as_deref() == Some(APP_PROGID) {
            let _ = crate::userchoice::set_default(&t.ext, &progid(t.icon));
        }
    }

    // 自己的格式直接接管：.csa 是 MioCompression 专有容器，不存在「别的程序也想打开」
    if sel.first() == Some(&true) {
        let (csa, _) = classes.create_subkey(".csa")?;
        csa.set_value("", &progid("csa"))?;
    }

    // 「打开方式 → 更多应用」列表里出现 MioCompression.exe
    let (app, _) = classes.create_subkey(APP_PROGID)?;
    app.set_value("", &"MioCompression")?;
    let (appcmd, _) = app.create_subkey("shell\\open\\command")?;
    appcmd.set_value("", &format!("\"{exe_s}\" --open \"%1\""))?;
    let (appicon, _) = app.create_subkey("DefaultIcon")?;
    appicon.set_value("", &app_icon().display().to_string())?;
    let (sup, _) = app.create_subkey("SupportedTypes")?;
    for t in ts.iter().filter(|t| !t.volume) {
        sup.set_value(format!(".{}", t.ext), &"")?;
    }

    // 设置 → 默认应用 里的条目
    let caps_path = "Software\\MioCompression\\Capabilities";
    let (caps, _) = cu.create_subkey(caps_path)?;
    caps.set_value("ApplicationName", &"MioCompression")?;
    caps.set_value("ApplicationDescription", &"多核硬件加速的压缩与解压工具")?;
    caps.set_value("ApplicationIcon", &app_icon().display().to_string())?;
    let (fa, _) = caps.create_subkey("FileAssociations")?;
    for t in ts.iter().filter(|t| !t.volume) {
        fa.set_value(format!(".{}", t.ext), &progid(&t.ext))?;
    }
    let (ra, _) = cu.create_subkey("Software\\RegisteredApplications")?;
    ra.set_value("MioCompression", &caps_path)?;

    crate::menu::write_classic_verbs(&classes, &exe, &app_icon())?;

    notify_shell();
    Ok(sel.iter().filter(|&&b| b).count())
}

/// 把全部格式（含全部分卷扩展名）的关联撤销。
pub fn unregister() -> Result<()> {
    let cu = hkcu()?;
    let classes = cu
        .open_subkey_with_flags("Software\\Classes", KEY_READ | KEY_WRITE)
        .context("打开 Software\\Classes 失败")?;

    remove_targets(&classes, &cu, &targets(&vec![true; KINDS.len()]))?;
    purge_misnamed_volumes(&classes, &cu);
    let _ = classes.delete_subkey_all(APP_PROGID);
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

/// 一种格式的默认打开方式开关。关联必须已经写好。
///
/// 只写主扩展名。分卷扩展名（`.z01`–`.z99` / `.001`–`.099`）不进默认应用列表，
/// 也不写 `UserChoice`：一是设计上它们只跟着主格式走「打开方式」和图标，
/// 二是 zip/7z 各要写 99 个键，既慢又容易被系统判成批量篡改而重置。
pub fn set_default_registered(ext: &str, on: bool) -> Result<()> {
    if on {
        let pid = progid(ext);
        crate::userchoice::set_default(ext, &pid)?;
    } else {
        clear_default(ext);
    }
    notify_shell();
    Ok(())
}

/// 撤掉所有由我们占着的默认打开方式（分卷扩展名一并）。
pub fn clear_defaults() {
    for t in targets(&vec![true; KINDS.len()]) {
        clear_default(&t.ext);
    }
    notify_shell();
}

/// 一种格式带的全部分卷扩展名：`.z01`–`.z99` 跟 zip，`.001`–`.099` 跟 7z。
/// 与 `engine::archive::winzip_split_zip` / `split_parts` 认的命名一致。
pub fn volume_exts(ext: &str) -> Vec<String> {
    match ext {
        "zip" => (1..=99u32).map(|i| format!("z{i:02}")).collect(),
        "7z" => (1..=99u32).map(|i| format!("{i:03}")).collect(),
        _ => Vec::new(),
    }
}

/// 面板动作里一个扩展名在 [`KINDS`] 里的下标
fn kind_index(ext: &str) -> Result<usize> {
    KINDS
        .iter()
        .position(|k| k.ext == ext)
        .ok_or_else(|| anyhow::anyhow!("未知格式：{ext}"))
}

/// 工作线程里执行一个集成面板动作，返回给用户看的一句话。
pub fn run_op(op: &Op, paint_icons: bool) -> Result<String> {
    match op {
        Op::FileIcons(family) => change_icons(*family),
        // 按勾选同步：勾上的写入，勾掉又还注册着的撤掉（连同它的默认打开方式）
        Op::Register(sel) => {
            if sel.len() != KINDS.len() {
                anyhow::bail!("格式勾选与支持列表长度不一致");
            }
            let was = registered_exts();
            let n = register_sel(sel, paint_icons)?;
            let dropped: Vec<bool> = was.iter().zip(sel).map(|(w, s)| *w && !*s).collect();
            if dropped.iter().any(|&b| b) {
                let cu = hkcu()?;
                let classes = cu
                    .open_subkey_with_flags("Software\\Classes", KEY_READ | KEY_WRITE)
                    .context("打开 Software\\Classes 失败")?;
                remove_targets(&classes, &cu, &targets(&dropped))?;
            }
            notify_shell();
            Ok(format!("已注册 {n} 种格式的关联"))
        }
        Op::Unregister => unregister().map(|()| "已移除关联与图标".to_string()),
        // 先把要设默认的格式一次注册好，再逐个开关默认打开方式
        Op::SetDefault(list) => {
            let mut sel = registered_exts();
            for (ext, on) in list {
                if *on {
                    sel[kind_index(ext)?] = true;
                }
            }
            register_sel(&sel, paint_icons)?;
            let mut errs = Vec::new();
            for (ext, on) in list {
                kind_index(ext)?;
                if let Err(e) = set_default_registered(ext, *on) {
                    errs.push(format!(".{ext}：{e:#}"));
                }
            }
            if errs.is_empty() {
                let n = list.iter().filter(|(_, on)| *on).count();
                Ok(format!("已更新 {} 种格式的默认打开方式", n))
            } else {
                anyhow::bail!("{}", errs.join("\n"))
            }
        }
        Op::ClearDefaults => {
            clear_defaults();
            Ok("已撤掉全部默认打开方式".to_string())
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_switch_only_follows_our_own_icons() {
        let root = std::path::Path::new(r"C:\User\MioCompression\icons");
        assert!(managed_icon(
            root,
            "zip",
            r"C:\User\MioCompression\icons\zip.ico"
        ));
        for family in Family::ALL {
            let path = icon_path(root, family, "zip");
            assert!(managed_icon(root, "zip", &path.display().to_string()));
            assert!(!managed_icon(root, "7z", &path.display().to_string()));
        }
        assert!(!managed_icon(root, "zip", r"C:\Other\zip.ico"));
        assert!(!managed_icon(
            root,
            "zip",
            r"C:\User\MioCompression\icons\custom\zip.ico"
        ));
    }

    /// 卷号扩展名必须与引擎认的分卷命名一字不差：写成 `.01` 会让 `.z01` 注册不上
    #[test]
    fn volume_exts_match_engine_naming() {
        let z = volume_exts("zip");
        assert_eq!((z.len(), z[0].as_str(), z[98].as_str()), (99, "z01", "z99"));
        let s = volume_exts("7z");
        assert_eq!((s.len(), s[0].as_str(), s[98].as_str()), (99, "001", "099"));
        assert!(volume_exts("rar").is_empty());
        // 面板上的勾选框是按主格式给的，卷号跟在主格式后面
        let ts = targets(&vec![true; KINDS.len()]);
        assert!(ts
            .iter()
            .any(|t| t.ext == "z01" && t.volume && t.icon == "zip"));
        assert!(ts
            .iter()
            .any(|t| t.ext == "002" && t.volume && t.icon == "7z"));
        assert!(ts.iter().all(|t| t.ext != "01"));
    }
}

/// Only a newly-created private subtree is touched. Never call the global
/// registration, shell notification, default-app or package management paths.
#[test]
fn shell_registration_in_disposable_registry_root() -> Result<()> {
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    let path = format!(
        r"Software\MioCompressionRegression-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    let (root, created) = cu.create_subkey(&path)?;
    assert_eq!(created, REG_CREATED_NEW_KEY);
    struct Scratch<'a>(&'a RegKey, String);
    impl Drop for Scratch<'_> {
        fn drop(&mut self) {
            let _ = self.0.delete_subkey_all(&self.1);
        }
    }
    let guard = Scratch(&cu, path.clone());
    let classes = root.create_subkey(r"Software\Classes")?.0;
    let selected = targets(&vec![true; KINDS.len()]);
    assert_eq!(selected.len(), KINDS.len() + 198);
    let exe = r"C:\test folder\sample.exe";
    let other = classes.create_subkey(r".zip\OpenWithProgids")?.0;
    other.set_value("Foreign", &"unrelated")?;
    for target in &selected {
        let pid = progid(&target.ext);
        assert!(crate::archive_types::is_archive_extension(&target.ext));
        write_target(&classes, exe, target, false, Family::default())?;
        let command = classes.open_subkey(format!(r"{pid}\shell\open\command"))?;
        assert_eq!(
            command.get_value::<String, _>("")?,
            format!(r#""{exe}" --open "%1""#)
        );
        let candidates = classes.open_subkey(format!(r".{}\OpenWithProgids", target.ext))?;
        assert!(candidates.get_raw_value(&pid).is_ok());
    }
    crate::menu::write_classic_verbs(&classes, exe.as_ref(), exe.as_ref())?;
    for base in ["*", "Directory"] {
        let key = classes.open_subkey(format!(r"{base}\shell\MioCompression\command"))?;
        assert_eq!(
            key.get_value::<String, _>("")?,
            format!(r#""{exe}" --compress "%1""#)
        );
    }
    let mut cleared = Vec::new();
    remove_associations(&classes, &root, &selected, |s| cleared.push(s.to_owned()))?;
    assert!(cleared.iter().eq(selected.iter().map(|t| &t.ext)));
    for target in &selected {
        let pid = progid(&target.ext);
        assert!(classes.open_subkey(&pid).is_err());
        if let Ok(candidates) = classes.open_subkey(format!(r".{}\OpenWithProgids", target.ext)) {
            assert!(candidates.get_raw_value(&pid).is_err());
        }
    }
    assert_eq!(other.get_value::<String, _>("Foreign")?, "unrelated");
    drop((other, classes, root));
    drop(guard);
    assert!(cu.open_subkey(&path).is_err());
    Ok(())
}
