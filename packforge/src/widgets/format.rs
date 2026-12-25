//! 尺寸、时间、路径与文字省略。
use super::*;

pub use controls::compact_destination;

pub fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE));
    let w = galley.size().x;
    if w <= max_w {
        return text.to_owned();
    }
    let ratio = (max_w / w).clamp(0.0, 1.0) * 0.96;
    let n = ((text.chars().count() as f32) * ratio).floor() as usize;
    let s: String = text.chars().take(n.saturating_sub(1)).collect();
    format!("{s}…")
}

/// 人类可读的字节数
pub fn human_bytes(v: u64) -> String {
    const U: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut x = v as f64;
    let mut i = 0;
    while x >= 1024.0 && i < U.len() - 1 {
        x /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", v, U[0])
    } else if x >= 100.0 {
        format!("{:.0} {}", x, U[i])
    } else {
        format!("{:.1} {}", x, U[i])
    }
}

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
