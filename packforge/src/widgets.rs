//! 应用界面的统一控件入口。页面只调用 widgets 的公开接口，
//! 主题、几何、焦点与状态反馈由各控件实现。

use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Id, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::theme::{self, Pal};

#[path = "../shared/controls.rs"]
pub mod controls;
pub use controls::{address, chevron, object, underline, Address};

mod flow;
pub use flow::{flow, Placement};
mod motion;
pub use motion::*;

pub use controls::icons::*;

mod toast;
pub use toast::Toast;

mod dialogs;
pub use dialogs::*;

mod buttons;
pub use buttons::*;

mod navigation;
pub use navigation::*;

mod slider;
pub use slider::*;

mod drop_zone;
pub use drop_zone::*;

mod fields;
pub use fields::*;

mod files;
pub use files::*;

mod menus;
pub use menus::*;

mod hierarchy;
pub use hierarchy::*;

mod surface;
pub use surface::*;
mod rows;
pub use rows::*;
mod layout;
pub use layout::*;

mod format;
pub use format::*;

mod progress;
pub use progress::*;

#[cfg(test)]
mod tests;
