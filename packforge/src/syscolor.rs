//! 读 Windows 自己的颜色：浅色/深色模式、系统主题色（强调色）。
//!
//! 只读 HKCU，不需要管理员、不挂消息钩子。调用方按秒级节流轮询即可——
//! 这三处注册表都是规整的 DWORD，读一次几十微秒，比监听 `WM_SETTINGCHANGE`
//! 简单得多，也不用担心窗口还没建好就漏掉消息。

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

fn dword(sub: &str, name: &str) -> Option<u32> {
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    let k = cu.open_subkey(sub).ok()?;
    k.get_value::<u32, _>(name).ok()
}

/// 系统是不是深色（专指「应用」模式，不是任务栏）。
/// 读不到就返回 None，由调用方保持现状。
pub fn dark() -> Option<bool> {
    const SUB: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    dword(SUB, "AppsUseLightTheme").map(|v| v == 0)
}

/// 系统强调色。三个来源依次尝试：
///
/// 1. `DWM\AccentColor` —— Win10/11 都有，存的顺序是 `0xAABBGGRR`（红在最低字节，
///    最容易读反的地方）；
/// 2. `Explorer\Accent\AccentColorMenu` —— 同一套顺序，开始菜单用的那一份；
/// 3. `DWM\ColorizationColor` —— `0xAARRGGBB` 的老字段，顺序和上面两个相反。
///
/// 都没有就返回 None（用内置蓝）。
pub fn accent() -> Option<[u8; 3]> {
    let abgr = |v: u32| {
        [
            (v & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            ((v >> 16) & 0xFF) as u8,
        ]
    };
    if let Some(v) = dword("Software\\Microsoft\\Windows\\DWM", "AccentColor") {
        // 全 0 是「未设置」，别把它当成纯黑主题色
        if v != 0 {
            return Some(abgr(v));
        }
    }
    if let Some(v) = dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent",
        "AccentColorMenu",
    ) {
        if v != 0 {
            return Some(abgr(v));
        }
    }
    let v = dword("Software\\Microsoft\\Windows\\DWM", "ColorizationColor")?;
    Some([
        ((v >> 16) & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        (v & 0xFF) as u8,
    ])
}
