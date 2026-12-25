//! 尺寸、时间、路径与文字省略。
use super::*;

pub use controls::compact_destination;

pub fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    fit_label(ui, text, font, max_w, false)
}

/// 保留文件名两端，便于区分带相同前缀的文件、版本和分卷。
pub fn compact_filename(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    fit_label(ui, text, font, max_w, true)
}

fn fit_label(ui: &Ui, text: &str, font: &FontId, max_w: f32, keep_end: bool) -> String {
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE));
    let w = galley.size().x;
    if w <= max_w {
        return text.to_owned();
    }
    // Mixed Latin and CJK names have very different glyph widths. Use the actual
    // glyph positions, then check the shaped result including the ellipsis.
    let width = |v: &str| {
        ui.painter()
            .layout_no_wrap(v.into(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    let remaining = max_w - width("…");
    if remaining < 0. {
        return String::new();
    }
    let mut suffix = "";
    let mut space = remaining;
    if keep_end && galley.rows.len() == 1 {
        let budget = (remaining * 0.42).min(112.);
        let tail = galley.rows[0]
            .glyphs
            .iter()
            .rev()
            .take_while(|g| w - g.pos.x <= budget)
            .count();
        if tail > 0 {
            if let Some((i, _)) = text.char_indices().rev().nth(tail - 1) {
                let end = &text[i..];
                let available = max_w - width(&format!("…{end}"));
                if available > 0. {
                    space = available;
                    suffix = end;
                }
            }
        }
    }
    let mut prefix: String = galley
        .rows
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .take_while(|g| g.max_x() <= space)
        .map(|g| g.chr)
        .collect();
    loop {
        let result = format!("{}…{suffix}", prefix.trim_end());
        if width(&result) <= max_w || prefix.pop().is_none() {
            return result;
        }
    }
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
