//! 支持键盘、拖动和双击复位的数值滑块。
use super::*;

pub fn numeric_slider<N: mioui::math::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    title: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
) -> Rect {
    let help = if title == "压缩等级" {
        "等级越高通常压得越小，耗时和内存占用也可能增加。"
    } else {
        "提高并行度可加快处理，也会增加处理器负载和内存占用。"
    };
    controls::slider::numeric_slider(ui, p, title, value, range, recommended, help)
}
