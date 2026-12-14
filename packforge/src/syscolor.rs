//! Read Windows app light/dark preference.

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
