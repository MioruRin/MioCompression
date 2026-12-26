//! 窗口背景偏好和实际呈现分开保存。系统策略、配色或设备变化不能改写用户的选择。

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowMaterial {
    #[default]
    Solid,
    Mica,
    MicaAlt,
}

impl WindowMaterial {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Mica, Self::MicaAlt];

    pub fn key(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Mica => "mica",
            Self::MicaAlt => "mica_alt",
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|m| m.key() == s)
            .unwrap_or_default()
    }
}
