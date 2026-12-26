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

/// 透明效果和高对比度由系统决定。不能确定可用时保留实色背景。
pub use mioui::windows::effects_enabled;

/// Windows 应用强调色。只读取应用样式，系统设置和窗口边框保持不变。
pub fn accent() -> Option<mioui::Color32> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let c = UISettings::new()
        .ok()?
        .GetColorValue(UIColorType::Accent)
        .ok()?;
    Some(mioui::Color32::from_rgb(c.R, c.G, c.B))
}

#[test]
fn windows_reports_application_accent() {
    if let Some(c) = accent() {
        println!("Windows accent {}", crate::theme::hex(c));
        assert_eq!(c.a(), 255);
    } else {
        println!("Windows accent unavailable");
    }
}
