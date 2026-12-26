//! Windows-specific services. A failed request always restores an opaque frame.
#[cfg(feature = "backdrop")]
use mioui::WindowMaterial;
#[cfg(feature = "backdrop")]
use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    },
    UI::Controls::MARGINS,
};

pub(super) fn effects_enabled() -> bool {
    use windows::UI::ViewManagement::{AccessibilitySettings, UISettings};
    UISettings::new()
        .and_then(|s| s.AdvancedEffectsEnabled())
        .unwrap_or(false)
        && !AccessibilitySettings::new()
            .and_then(|s| s.HighContrast())
            .unwrap_or(true)
}

/// Apply a system backdrop to an application-owned window.
///
/// # Safety
/// The caller must own a valid HWND on the current UI thread.
#[cfg(feature = "backdrop")]
pub(super) unsafe fn set_backdrop(handle: isize, material: WindowMaterial) -> bool {
    let hwnd = HWND(handle as *mut _);
    let set = |kind: i32| unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&kind as *const i32).cast(),
            4,
        )
        .is_ok()
    };
    let extend = |n| unsafe {
        DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS {
                cxLeftWidth: n,
                cxRightWidth: n,
                cyTopHeight: n,
                cyBottomHeight: n,
            },
        )
        .is_ok()
    };
    let kind = match material {
        WindowMaterial::Solid => 1,
        WindowMaterial::Mica => 2,
        WindowMaterial::MicaAlt => 4,
    };
    if kind != 1 && set(kind) && extend(-1) {
        return true;
    }
    extend(0);
    set(1);
    false
}
