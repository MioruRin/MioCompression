pub const RADIUS: u8 = 1;
use eframe::egui::{self, Color32, Rect, Stroke};
pub const FOOTER: f32 = 64.;
pub const START: egui::Vec2 = egui::vec2(96., 34.);
pub fn underline(painter: &egui::Painter, rect: Rect, color: Color32, h: f32) {
    if h > 0.001 {
        painter.hline(
            rect.left()..=rect.left() + rect.width() * h,
            rect.bottom() + 1.,
            Stroke::new(1_f32, color.gamma_multiply(h)),
        );
    }
}
pub fn baseline(ui: &egui::Ui, r: Rect, t: f32, color: Color32) {
    let stroke = Stroke::new(1. + t, color);
    ui.painter()
        .hline(r.x_range(), r.bottom() - stroke.width * 0.5, stroke);
}
