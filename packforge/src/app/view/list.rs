/// 行高：三张列表卡一致。两行文字 24 + 上下各 10。
pub(super) const ROW_H: f32 = 44.0;

/// 列表卡上下内边距
pub(super) const LIST_PAD: f32 = 8.0;

/// 显示上限，超过后卡内滚动
pub(super) const LIST_MAX: usize = 6;

/// 无表头列表卡的高度。空态与 1 行同高——空态就是一行「带图标的提示行」。
pub(super) fn list_h(n: usize) -> f32 {
    LIST_PAD * 2.0 + ROW_H * n.clamp(1, LIST_MAX) as f32
}
