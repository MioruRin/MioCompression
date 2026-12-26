//! 窗口背景偏好和实际呈现分开保存。系统策略、配色或设备变化不能改写用户的选择。

pub use mioui::WindowMaterial;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    Solid,
    CustomColor,
    EffectsOff,
    Unavailable,
    Active(WindowMaterial),
}

impl Backdrop {
    pub fn resolve(requested: WindowMaterial, effects: bool, custom_sidebar: bool) -> Self {
        if requested == WindowMaterial::Solid {
            Self::Solid
        } else if !effects {
            Self::EffectsOff
        } else if custom_sidebar {
            Self::CustomColor
        } else {
            Self::Active(requested)
        }
    }

    pub fn material(self) -> WindowMaterial {
        match self {
            Self::Active(m) => m,
            _ => WindowMaterial::Solid,
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Solid => "用于主窗口的标题栏与侧栏",
            Self::CustomColor => "当前页面优先使用自定义侧栏颜色",
            Self::EffectsOff => "系统已关闭透明效果，当前使用纯色",
            Self::Unavailable => "当前系统不支持云母，已回退到纯色",
            Self::Active(WindowMaterial::MicaAlt) => "增强云母，壁纸色调更明显",
            Self::Active(_) => "云母随桌面壁纸和窗口明暗变化",
        }
    }
}

#[test]
fn material_policy_keeps_preference_separate_from_fallback() {
    use WindowMaterial::*;
    for m in [Mica, MicaAlt] {
        assert_eq!(Backdrop::resolve(m, true, false).material(), m);
        assert_eq!(Backdrop::resolve(m, true, true), Backdrop::CustomColor);
        assert_eq!(Backdrop::resolve(m, false, false), Backdrop::EffectsOff);
        assert_eq!(Backdrop::resolve(m, false, true).material(), Solid);
    }
    assert_eq!(Backdrop::resolve(Solid, true, false), Backdrop::Solid);
    assert_eq!(Backdrop::Unavailable.material(), Solid);
}
