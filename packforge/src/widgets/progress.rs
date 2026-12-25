//! 进度显示。
use super::*;

/// 带平滑与「流光」的进度条。
///
/// 后台回报的百分比是跳变的，直接画会一抖一抖；这里先把比例插值再画。
/// `running` 为真时，已填充段上有一道缓慢扫过的高光，用来表达「在工作」，
/// 也让 0% 阶段不那么像卡死。
pub fn progress_bar_ex(ui: &mut Ui, p: &Pal, ratio: f32, height: f32, running: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height.max(4.0)), Sense::hover());
    let shown = anim_f32(ui.ctx(), ui.id().with("ratio"), ratio.clamp(0., 1.), 0.18);
    controls::progress(ui, rect, p, shown, running);
}
