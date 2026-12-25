//! 进度显示。
use super::*;

pub fn progress_bar_ex(ui: &mut Ui, p: &Pal, ratio: f32, height: f32, running: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height.max(4.0)), Sense::hover());
    controls::progress(ui, rect, p, ratio, running);
}
