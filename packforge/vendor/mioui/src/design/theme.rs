//! Shared type and color roles for R12 controls.
pub use crate::design::{contrast_ink, mix, Pal, CONTROL_H, RADIUS};
use crate::*;
pub const GAP_4: f32 = 16.;
pub fn alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgb(r, g, b).gamma_multiply(f32::from(a) / 255.)
}

pub fn font_ui() -> FontFamily {
    FontFamily::Proportional
}

pub fn font_bold() -> FontFamily {
    FontFamily::Name("ui-semibold".into())
}

pub fn ui(size: f32) -> FontId {
    FontId::new(size, font_ui())
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(
        size,
        if size >= 16. {
            FontFamily::Name("heading".into())
        } else {
            font_bold()
        },
    )
}

pub const PANEL_RADIUS: u8 = 10;
