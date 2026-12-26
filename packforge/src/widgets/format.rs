//! 尺寸、时间、路径与文字省略。
use super::*;

pub use controls::compact_destination;

pub use crate::units::human_bytes;
pub fn human_time(s: f64) -> String {
    if s < 1.0 {
        "<1 秒".into()
    } else if s < 60.0 {
        format!("{:.0} 秒", s)
    } else if s < 3600.0 {
        format!("{:.0} 分 {:.0} 秒", (s / 60.0).floor(), s % 60.0)
    } else {
        format!(
            "{:.0} 时 {:.0} 分",
            (s / 3600.0).floor(),
            (s % 3600.0) / 60.0
        )
    }
}
