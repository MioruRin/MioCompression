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

const CLSID_COMPRESS: &str = "A7C3E1F2-5B4D-4E8A-9C61-2D7F8B3E5A10";
const CLSID_OPEN: &str = "7B4D2E83-91A6-4C15-B208-6E4F137AC592";
const REG_KEY: &str = "Software\\MioCompressionMenu";
const DLL_BASE: &str = "MioCompressionMenu";

const ARCHIVES: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz4", "csa", "br",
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

/// 是否已装：界面每帧都会问，只看一个 REG_SZ，不启子进程。
pub fn installed() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(REG_KEY)
        .ok()
        .and_then(|k| k.get_value::<String, _>("Installed").ok())
        .as_deref()
        == Some("1")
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
        .chunks_exact(4)
        .map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect::<Option<_>>()?;
    if units.is_empty() || hex.len() % 4 != 0 {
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
    decode_codepage(bytes)
        .unwrap_or_else(|| String::from_utf8_lossy(bytes).trim().to_string())
}

#[cfg(windows)]
fn decode_codepage(bytes: &[u8]) -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetOEMCP() -> u32;
        fn MultiByteToWideChar(
            CodePage: u32,
            dwFlags: u32,
            lpMultiByteStr: *const u8,
            cbMultiByte: i32,
            lpWideCharStr: *mut u16,
            cchWideChar: i32,
        ) -> i32;
    }
    // SAFETY: 纯计算，指针与长度都来自同一个切片
    unsafe {
        let cp = GetOEMCP();
        let n = MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if n <= 0 {
            return None;
        }
        let mut buf = vec![0u16; n as usize];
        if MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, buf.as_mut_ptr(), n) != n {
            return None;
        }
        String::from_utf16(&buf).ok()
    }
}

#[cfg(not(windows))]
fn decode_codepage(_bytes: &[u8]) -> Option<String> {
    None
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

/// 设置页里旧包残留的开关项；退包后由 Windows 重新生成。
fn remove_stale_pref() {
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    let base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\ContextMenu\Preferences\extensions";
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
fn manifest_xml(dll: &str) -> String {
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
  <Identity Name="MioCompressionMenu" Publisher="CN=MioCompression" Version="1.0.1.0" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>MioCompression 右键菜单</DisplayName>
    <PublisherDisplayName>MioCompression</PublisherDisplayName>
    <Logo>res/StoreLogo.png</Logo>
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
      <uap:VisualElements DisplayName="MioCompression 右键菜单" Description="MioCompression 的文件资源管理器扩展"
                          BackgroundColor="transparent"
                          Square150x150Logo="res/Square150x150Logo.png"
                          Square44x44Logo="res/Square44x44Logo.png" />
      <Extensions>
        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:SurrogateServer DisplayName="MioCompression context menus">
              <com:Class Id="{CLSID_COMPRESS}" Path="{dll}" ThreadingModel="STA" />
              <com:Class Id="{CLSID_OPEN}" Path="{dll}" ThreadingModel="STA" />
            </com:SurrogateServer>
          </com:ComServer>
        </com:Extension>
        <desktop4:Extension Category="windows.fileExplorerContextMenus">
          <desktop4:FileExplorerContextMenus>
            <desktop5:ItemType Type="*">
              <desktop5:Verb Id="MioCompress" Clsid="{CLSID_COMPRESS}" />
              <desktop5:Verb Id="MioOpen" Clsid="{CLSID_OPEN}" />
            </desktop5:ItemType>
            <desktop5:ItemType Type="Directory">
              <desktop5:Verb Id="MioCompressDir" Clsid="{CLSID_COMPRESS}" />
              <desktop5:Verb Id="MioOpenDir" Clsid="{CLSID_OPEN}" />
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
            "缺少右键菜单组件 {DLL_BASE}.dll：请把安装包或便携包里的 menu 文件夹放在程序目录下（裸 exe 不带菜单组件）。"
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

    let manifest = dir.join("AppxManifest.xml");
    std::fs::write(&manifest, manifest_xml(&dll_name))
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
    remove_legacy_verbs();
    remove_stale_pref();

    // 开发者模式下无签名稀疏包可以直接 Register；已装时先退掉旧版本。
    let script = format!(
        "$ProgressPreference='SilentlyContinue'; Get-AppxPackage -Name 'MioCompressionMenu' | Remove-AppxPackage -ErrorAction SilentlyContinue; Add-AppxPackage -Register {} -ErrorAction Stop; 'OK'",
        ps_quote(&manifest.to_string_lossy())
    );
    let out = run_ps(&script).context("注册稀疏包失败")?;
    if !out.contains("OK") {
        anyhow::bail!("注册稀疏包失败：{out}");
    }
    // 注册真的成功了才标记，界面状态才对得上。
    key.set_value("Installed", &"1")?;
    crate::assoc::notify_shell();

    Ok("右键菜单已安装：文件或文件夹可压缩，压缩包可打开。若菜单未刷新，请重启资源管理器。".into())
}

pub fn uninstall() -> Result<String> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(REG_KEY).ok();
    if let Some(k) = key {
        let _ = k.set_value("Installed", &"0");
    }

    // Remove-AppxPackage 偶尔会卡几十秒，放后台线程，避免主窗口「未响应」。
    std::thread::spawn(|| {
        let _ = run_ps(
            "$ProgressPreference='SilentlyContinue'; Get-AppxPackage -Name 'MioCompressionMenu' | Remove-AppxPackage -ErrorAction SilentlyContinue; 'OK'",
        );
        remove_legacy_verbs();
        remove_stale_pref();
        crate::assoc::notify_shell();
    });

    Ok("右键菜单正在卸载；完成后若菜单仍在，请重启资源管理器。".into())
}
