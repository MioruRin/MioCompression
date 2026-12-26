//! Windows 11 右键菜单：稀疏包 + `IExplorerCommand`（标准新菜单）。
//!
//! 传统 `HKCR\*\shell\...` 动词只能进「显示更多选项」，也不会出现在
//! 「设置 → 个性化 → 上下文菜单 → 应用扩展」列表里。要进新菜单必须有包标识：
//! 这里只注册一个只含清单的稀疏包，EXE 仍是外面那个，不把程序本体打进 MSIX。
//!
//! 之前把 explorer.exe 搞崩的根因是 DLL 常驻 + 更新时覆盖已映射文件。
//! 现在：
//! - 清单用 `com:SurrogateServer`，COM 激活在代理进程，Explorer 不映射我们的 DLL；
//! - DLL 每次安装写**新版本文件名**，绝不覆盖旧文件；
//! - 卸载只退包，不删 DLL 文件。
//!
//! - 文件 / 文件夹 → 「使用 MioCompression 压缩」→ `exe --compress <选中项...>`
//! - 归档文件     → 「使用 MioCompression 打开（解压）」→ `exe --open <选中项...>`

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CLSID_ROOT: &str = "3E5A9C24-7B18-4E63-9D2A-6F0B8C4E1D57";
const CLSID_COMPRESS: &str = "A7C3E1F2-5B4D-4E8A-9C61-2D7F8B3E5A10";
const CLSID_OPEN: &str = "7B4D2E83-91A6-4C15-B208-6E4F137AC592";
const REG_KEY: &str = "Software\\MioCompressionMenu";
const DLL_BASE: &str = "MioCompressionMenu";

/// 清单里的 `<Logo>` / `Square*Logo` 必须是**真实存在**的 PNG：缺了它，
/// 右键菜单里那一组的图标会退成一张白纸（本机实测：调试目录里没有 `res\` 时
/// 就是这样）。安装包与便携包都会带 `res\`，调试目录不会，
/// 所以这里内嵌一份 256 px 的 logo，缺什么补什么。
const LOGO_PNG: &[u8] = include_bytes!("../res/logo256.png");

const ARCHIVES: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz4", "csa", "br", "iso", "cab",
    "lzh", "cpio", "deb", "rpm", "wim",
];

/// 找到随包分发的菜单 DLL。
///
/// 安装包和便携包都放在 `menu\` 子目录；早期布局放在 `MioCompressionMenu\`，
/// 裸放程序目录也认。**这三条必须都保留**：打包脚本改了目录名时，
/// 只认一条就会变成「安装包和便携包都提示缺少组件」。
fn find_dll(dir: &Path) -> Option<PathBuf> {
    let name = format!("{DLL_BASE}.dll");
    [
        dir.join("menu").join(&name),
        dir.join(DLL_BASE).join(&name),
        dir.join(&name),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// 界面上「可安装 / 组件缺失」的判据：DLL 真的在才算可安装。
pub fn available() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| find_dll(&app_dir(&exe)))
        .is_some()
}

/// 部署服务会为每个包在 HKCU 下留一个 `PackagedCom\Package\<包全名>` 键；
/// 包被移掉它就没了。拿它当「真的装了没」的第二判据：
/// 只看自己的标记时，被卸载器 / 系统设置移掉的包会让界面一直显示「已安装」。
fn package_present() -> bool {
    let Ok(root) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Classes\PackagedCom\Package")
    else {
        return false;
    };
    root.enum_keys()
        .filter_map(Result::ok)
        .any(|k| k.starts_with("MioCompressionMenu_"))
}

/// 是否已装：界面每帧都会问。读注册表很便宜，但枚举一次包键不算免费，
/// 所以按 [`INSTALLED_TTL`] 缓存一拍。
pub fn installed() -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    const INSTALLED_TTL: Duration = Duration::from_millis(700);
    static CACHE: Mutex<Option<(bool, Instant)>> = Mutex::new(None);
    if let Ok(g) = CACHE.lock() {
        if let Some((v, t)) = *g {
            if t.elapsed() < INSTALLED_TTL {
                return v;
            }
        }
    }
    let flag = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(REG_KEY)
        .ok()
        .and_then(|k| k.get_value::<String, _>("Installed").ok())
        .as_deref()
        == Some("1");
    let v = flag && package_present();
    if let Ok(mut g) = CACHE.lock() {
        *g = Some((v, Instant::now()));
    }
    v
}

/// 清掉「已安装」标记。写注册表必须用**可写**句柄：
/// `open_subkey` 拿到的只读句柄上 `set_value` 会失败，`let _ =` 一吞就变成
/// 「卸载后界面还显示已安装」。
fn clear_installed_flag() {
    use winreg::enums::{KEY_READ, KEY_WRITE};
    if let Ok(k) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(REG_KEY, KEY_READ | KEY_WRITE)
    {
        let _ = k.set_value("Installed", &"0");
    }
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// 跑一段 PowerShell，返回它的标准输出；失败时带回**可读的**错误文本。
///
/// 截图里那条「Add-AppxPackage：□□□f□□□…」就是这里出的：PowerShell 的报错是
/// GBK 字节，按 UTF-8 硬解就成了方框。所以不再依赖控制台编码，而是让脚本在
/// `catch` 里把异常文本逐字符转成 4 位十六进制码元吐出来——纯 ASCII，管道怎么
/// 编码都不会坏。脚本自己崩了（没走到 catch）时，再按系统 OEM 代码页兜底解码。
fn run_ps(script: &str) -> Result<String> {
    // 调用方的脚本包进 try/catch：成功打 OK，失败打 ERR:<UTF-16 码元的十六进制>
    let head = "$ProgressPreference='SilentlyContinue'; try { ";
    let tail = " } catch { 'ERR:' + (($_.Exception.Message.ToCharArray() | \
                ForEach-Object { '{0:x4}' -f [int]$_ }) -join ''); exit 1 }";
    let wrapped = format!("{head}{script}{tail}");
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("powershell");
        // CREATE_NO_WINDOW：GUI 程序拉起控制台程序会闪一个黑框
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("powershell");
    let out = cmd
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &wrapped,
        ])
        .output()
        .context("启动 PowerShell 失败")?;
    let stdout = decode_ps(&out.stdout);
    let stderr = decode_ps(&out.stderr);
    if !out.status.success() {
        anyhow::bail!("{}", ps_error(&stdout, &stderr));
    }
    Ok(stdout.trim().to_string())
}

/// 还原 PowerShell 的报错，并给最常见的三种失败补一句人话。
fn ps_error(stdout: &str, stderr: &str) -> String {
    let raw = stdout
        .lines()
        .find_map(|l| l.trim().strip_prefix("ERR:"))
        .and_then(decode_units)
        .unwrap_or_else(|| {
            [stdout.trim(), stderr.trim()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join("\n")
        });
    let lower = raw.to_lowercase();
    let hint = if raw.contains("0x80080204") {
        "（清单没有通过系统校验，上面给出了具体的行列与原因）"
    } else if raw.contains("0x800B0109") || lower.contains("not trusted") {
        "（包未受信任：在「设置 → 系统 → 开发者选项」里开启开发者模式后重试）"
    } else if raw.contains("0x80073CFF") || lower.contains("sideload") {
        "（系统策略禁止旁加载应用）"
    } else {
        ""
    };
    format!("{raw}{hint}")
}

/// `ERR:` 后面是每个 UTF-16 码元的 4 位十六进制。
fn decode_units(hex: &str) -> Option<String> {
    let hex = hex.trim();
    let units: Vec<u16> = hex
        .as_bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect::<Option<_>>()?;
    if units.is_empty() || !hex.len().is_multiple_of(4) {
        return None;
    }
    String::from_utf16(&units).ok()
}

/// PowerShell 的字节流 → 文本：先按 UTF-8 严格解，解不开（GBK 报错）再按系统 OEM 代码页解。
fn decode_ps(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.trim().to_string();
    }
    decode_oem(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).trim().to_string())
}

fn app_dir(exe: &Path) -> PathBuf {
    exe.parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 清掉上一轮「标准 Shell 动词」方案留下的项，避免旧菜单里出现重复条目。
fn remove_legacy_verbs() {
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    let mut keys = vec![
        r"Software\Classes\*\shell\MioCompression".to_string(),
        r"Software\Classes\*\shell\MioCompression.Compress".to_string(),
        r"Software\Classes\Directory\shell\MioCompression".to_string(),
        r"Software\Classes\Directory\shell\MioCompression.Compress".to_string(),
    ];
    for ext in ARCHIVES {
        keys.push(format!(
            r"Software\Classes\SystemFileAssociations\.{ext}\shell\MioCompression.Open"
        ));
    }
    for k in keys {
        let _ = cu.delete_subkey_all(&k);
    }
}

/// 补齐清单引用的图标。
///
/// 只放一张无变体名的 PNG 是不够的：Explorer 在「应用扩展」里给这一组画的是
/// **应用的 App 图标**，它会按 UWP 资源的命名约定去找 `scale-*` / `targetsize-*`
/// 变体，一张都对不上时那一行就是空的（本机实测：菜单名出来了、图标位置一片空白）。
/// 所以这里按标准资产把变体补齐。已存在的文件不动（安装包带的就是原图）。
fn ensure_logos(dir: &Path) {
    let res = dir.join("res");
    if std::fs::create_dir_all(&res).is_err() {
        return;
    }
    let Ok(src) = image::load_from_memory(LOGO_PNG) else {
        return;
    };
    // (基名, 基准边长)
    let stems = [
        ("StoreLogo", 50u32),
        ("Square44x44Logo", 44),
        ("Square150x150Logo", 150),
    ];
    for (stem, base) in stems {
        write_logo(&res, &src, &format!("{stem}.png"), base);
        for scale in [100u32, 125, 150, 200, 400] {
            let px = (base * scale / 100).max(1);
            write_logo(&res, &src, &format!("{stem}.scale-{scale}.png"), px);
        }
    }
    // 44 那一档再给一组 targetsize：菜单 / 任务栏按像素取图
    for px in [16u32, 24, 32, 48, 64, 256] {
        write_logo(
            &res,
            &src,
            &format!("Square44x44Logo.targetsize-{px}.png"),
            px,
        );
        write_logo(
            &res,
            &src,
            &format!("Square44x44Logo.targetsize-{px}_altform-unplated.png"),
            px,
        );
    }
}

/// 等比缩到 `side` 以内，再贴到正方形透明画布正中：系统按正方形取图。
fn write_logo(res: &Path, src: &image::DynamicImage, name: &str, side: u32) {
    let p = res.join(name);
    if p.is_file() {
        return;
    }
    let fit = src.thumbnail(side, side).to_rgba8();
    let mut canvas = image::RgbaImage::from_pixel(side, side, image::Rgba([0, 0, 0, 0]));
    let ox = ((side - fit.width()) / 2) as i64;
    let oy = ((side - fit.height()) / 2) as i64;
    image::imageops::overlay(&mut canvas, &fit, ox, oy);
    let _ = canvas.save(&p);
}

/// 新式菜单注册失败时的退路：HKCU 下的经典动词（在「显示更多选项」里）。
/// 键名与 `assoc::register` 写的一致，两处不会各长出一条。
fn ensure_classic_verbs(exe: &Path, icon: &Path) -> Result<()> {
    let classes = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey("Software\\Classes")
        .context("打开 Software\\Classes 失败")?
        .0;
    write_classic_verbs(&classes, exe, icon)
}
pub(crate) fn write_classic_verbs(classes: &RegKey, exe: &Path, icon: &Path) -> Result<()> {
    let exe_s = exe.display().to_string();
    let icon_s = if icon.is_file() {
        icon.display().to_string()
    } else {
        exe_s.clone()
    };
    for base in ["*", "Directory"] {
        let (k, _) = classes
            .create_subkey(format!(r"{base}\shell\MioCompression"))
            .with_context(|| format!("创建 {base}\\shell\\MioCompression 失败"))?;
        k.set_value("MUIVerb", &"用 MioCompression 压缩")?;
        k.set_value("Icon", &icon_s)?;
        let (c, _) = k.create_subkey("command")?;
        c.set_value("", &format!("\"{exe_s}\" --compress \"%1\""))?;
    }
    Ok(())
}

/// 设置页里旧包残留的开关项；退包后由 Windows 重新生成。
fn remove_stale_pref() {
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    let base =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\ContextMenu\Preferences\extensions";
    let Ok(root) = cu.open_subkey(base) else {
        return;
    };
    for name in root.enum_keys().filter_map(Result::ok) {
        if name.starts_with("MioCompressionMenu_") {
            let _ = root.delete_subkey_all(&name);
        }
    }
}

/// 稀疏包清单。
///
/// `<Application>` 上**不要**写 `uap10:RuntimeBehavior="win32App"` / `uap10:TrustLevel`，
/// `<Properties>` 里也不要 `uap10:AllowExternalContent`：这组写法 2026-12-04 实测被
/// 部署服务以 0x80080204 拒绝，理由是「RuntimeBehavior 值为 win32App 的应用程序
/// 必须声明 EntryPoint」——`EntryPoint="Windows.FullTrustApplication"` 本身就等价于
/// packagedClassicApp + mediumIL，再声明 win32App 是自相矛盾。清单里**不出现任何
/// 注释**，只用纯元素：部署服务对清单只做 schema 校验，没必要拿注释去冒险。
/// 今天 19:46 / 20:10 / 20:22 三次注册成功的，就是下面这个组合。
///
/// `desktop5:ItemType/@Type` 只接受 `*`、`.扩展名`、`Directory`、`Directory\Background`
/// 这几种（2026-12-05 实测：写 `AllFilesystemObjects` 会被部署服务以
/// 「'AllFilesystemObjects' 違反 pattern 條件」挡回来），文件夹用 `Directory` 单独给一条。
///
/// `version` 每次安装都变：同名包残留时 Register 会当成升级，版本一样则直接冲突。
fn manifest_xml(dll: &str, version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
  xmlns:desktop4="http://schemas.microsoft.com/appx/manifest/desktop/windows10/4"
  xmlns:desktop5="http://schemas.microsoft.com/appx/manifest/desktop/windows10/5"
  xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap uap10 desktop4 desktop5 com rescap">
  <Identity Name="MioCompressionMenu" Publisher="CN=MioCompression" Version="{version}" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>使用 MioCompression 操作</DisplayName>
    <PublisherDisplayName>MioCompression</PublisherDisplayName>
    <Logo>res\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.22000.0" MaxVersionTested="10.0.26320.0" />
  </Dependencies>
  <Resources>
    <Resource Language="zh-cn" />
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="Menu" Executable="MioCompression.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="使用 MioCompression 操作" Description="MioCompression 的文件资源管理器扩展"
                          BackgroundColor="transparent"
                          Square150x150Logo="res\Square150x150Logo.png"
                          Square44x44Logo="res\Square44x44Logo.png" />
      <Extensions>
        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:SurrogateServer DisplayName="MioCompression context menus">
              <com:Class Id="{CLSID_ROOT}" Path="{dll}" ThreadingModel="STA" />
              <com:Class Id="{CLSID_COMPRESS}" Path="{dll}" ThreadingModel="STA" />
              <com:Class Id="{CLSID_OPEN}" Path="{dll}" ThreadingModel="STA" />
            </com:SurrogateServer>
          </com:ComServer>
        </com:Extension>
        <desktop4:Extension Category="windows.fileExplorerContextMenus">
          <desktop4:FileExplorerContextMenus>
            <desktop5:ItemType Type="*">
              <desktop5:Verb Id="MioRoot" Clsid="{CLSID_ROOT}" />
            </desktop5:ItemType>
            <desktop5:ItemType Type="Directory">
              <desktop5:Verb Id="MioRootDir" Clsid="{CLSID_ROOT}" />
            </desktop5:ItemType>
          </desktop4:FileExplorerContextMenus>
        </desktop4:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
  </Capabilities>
</Package>
"#
    )
}

pub fn install() -> Result<String> {
    let exe = std::env::current_exe().context("取当前 exe 路径失败")?;
    let dir = app_dir(&exe);
    let Some(src_dll) = find_dll(&dir) else {
        anyhow::bail!(
            "缺少右键菜单组件 {DLL_BASE}.dll：请把安装包或便携包里的 menu 文件夹放在程序目录下。"
        );
    };

    // 版本化文件名：Explorer / 代理进程映射着的旧 DLL 永远不被覆盖。
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let dll_name = format!("{DLL_BASE}-v{stamp}.dll");
    std::fs::copy(&src_dll, dir.join(&dll_name))
        .with_context(|| format!("复制菜单组件失败：{dll_name}"))?;
    // 包版本跟着安装时间走：残留的同名包会被当成升级，而不是「版本相同」的冲突
    let version = format!("1.0.{}.{}", stamp / 86_400, stamp % 86_400);

    let manifest = dir.join("AppxManifest.xml");
    ensure_logos(&dir);
    std::fs::write(&manifest, manifest_xml(&dll_name, &version))
        .with_context(|| format!("写清单失败：{}", manifest.display()))?;

    let icon = dir.join("res").join("miocompression.ico");
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(REG_KEY)
        .context("写注册表失败")?;
    key.set_value("ExePath", &exe.display().to_string())?;
    key.set_value(
        "IconPath",
        &if icon.is_file() {
            icon.display().to_string()
        } else {
            exe.display().to_string()
        },
    )?;
    remove_stale_pref();

    // 开发者模式下无签名稀疏包可以直接 Register。先按前缀退掉所有旧包（包括
    // 上次失败留下的半成品），注册后再回查一次——只看 exit code 会把
    // 「命令跑过了但包没装上」当成成功。
    let script = format!(
        "$ProgressPreference='SilentlyContinue'; \
         Get-AppxPackage -Name 'MioCompressionMenu*' | Remove-AppxPackage -ErrorAction SilentlyContinue; \
         Add-AppxPackage -Register {} -ErrorAction Stop; \
         if (-not (Get-AppxPackage -Name 'MioCompressionMenu*')) {{ throw '注册后没有查到已安装的菜单包' }}; \
         'OK'",
        ps_quote(&manifest.to_string_lossy())
    );
    match run_ps(&script) {
        Ok(out) if out.contains("OK") => {
            // 新菜单已经生效，把旧式动词撤掉，避免「显示更多选项」里出现重复条目
            remove_legacy_verbs();
            key.set_value("Installed", &"1")?;
            // 旧版本化 DLL 的清理放在注册成功之后：当前清单引用的那一份永远不删，
            // 仍被 explorer 映射着的删不掉也不管——不能因为清理去动正在使用的组件。
            cleanup_old_dlls(&dir, &dll_name);
            crate::assoc::notify_shell();
            Ok(
                "右键菜单已安装：文件 / 文件夹可压缩，压缩包可打开。若菜单没出现，\
                 在任务管理器里重启「Windows 资源管理器」。"
                    .into(),
            )
        }
        // 系统策略 / 未签名 / 清单被拒：退回 HKCU 里的经典动词（「显示更多选项」里）。
        // 有菜单总比「点了安装什么都没发生」强，但要把原因说清楚。
        res => {
            let why = match res {
                Ok(out) => format!("注册脚本没有返回成功标记：{out}"),
                Err(e) => format!("{e:#}"),
            };
            key.set_value("Installed", &"1")?;
            ensure_classic_verbs(&exe, &icon)?;
            crate::assoc::notify_shell();
            Ok(format!(
                "Windows 11 新式右键菜单没能注册：{why}\n\
                 已改为经典菜单（在「显示更多选项」里）：「使用 MioCompression 压缩」。\n\
                 想用新式菜单，请在「设置 → 系统 → 开发者选项」里打开开发者模式后重试。"
            ))
        }
    }
}

/// 删掉历次安装留下的 `MioCompressionMenu-v<秒>.dll`，只保留 `keep`（当前清单引用的）。
/// 删除失败（文件正被 explorer 映射）就跳过，下次再清。
fn cleanup_old_dlls(dir: &Path, keep: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name == keep || !name.starts_with(&format!("{DLL_BASE}-v")) || !name.ends_with(".dll") {
            continue;
        }
        let _ = std::fs::remove_file(e.path());
    }
}

pub fn uninstall() -> Result<String> {
    clear_installed_flag();

    // Remove-AppxPackage 偶尔会卡几十秒，放后台线程，避免主窗口「未响应」。
    std::thread::spawn(uninstall_blocking);

    Ok("右键菜单正在卸载；完成后若菜单仍在，请重启资源管理器。".into())
}

/// 同步卸载：命令行 `--menu-uninstall` 与卸载器用，它们要等到包真的退掉才算完成。
/// 只退包不删 DLL：仍被 explorer 映射着的组件动不得。
pub fn uninstall_blocking() -> Result<String> {
    // 按前缀退：升级过程留下的半成品包也能一起清掉，否则下次安装会撞版本
    let script = "$ProgressPreference='SilentlyContinue'; Get-AppxPackage -Name 'MioCompressionMenu*' | Remove-AppxPackage -ErrorAction SilentlyContinue; 'OK'";
    run_ps(script).context("卸载稀疏包失败")?;
    // 走到这里包已经退掉，标记必须跟着落下来——卸载器走的就是这条路
    clear_installed_flag();
    remove_legacy_verbs();
    remove_stale_pref();
    crate::assoc::notify_shell();
    Ok("右键菜单已卸载；若菜单仍在，请重启资源管理器。".into())
}

/// 字节流按系统 OEM 代码页解成文本。PowerShell 的输出不是 UTF-8（报错信息是 GBK），
/// 按 UTF-8 解不开时走这里。
fn decode_oem(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{GetOEMCP, MultiByteToWideChar};
    // SAFETY: 纯计算，指针与长度都来自同一个切片
    unsafe {
        let cp = GetOEMCP();
        let n = MultiByteToWideChar(
            cp,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if n <= 0 {
            return None;
        }
        let mut buf = vec![0u16; n as usize];
        if MultiByteToWideChar(
            cp,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            buf.as_mut_ptr(),
            n,
        ) != n
        {
            return None;
        }
        String::from_utf16(&buf).ok()
    }
}
