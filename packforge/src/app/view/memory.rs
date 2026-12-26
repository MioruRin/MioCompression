//! 高级设置中的工作内存预算。仅估算编码器和活动缓冲区，不包含系统文件缓存。
use super::{theme, widgets, App, Format, Pal};
use crate::engine::algo::Algo;

#[derive(Clone, Copy)]
struct Model {
    format: Format,
    algo: Algo,
    level: i32,
    threads: usize,
    block: u32,
    dict: u32,
    encrypted: bool,
}

impl Model {
    // 以下常数是用于界面提示的 MiB 预算，非编码器承诺的内存上限。
    fn estimate(self) -> u64 {
        let threads = self.threads.max(1) as u64;
        let block = self.block as u64;
        let work = match self.algo {
            Algo::Store => 1,
            Algo::Lz4 | Algo::Snappy => 2,
            Algo::Deflate => 3,
            Algo::Bzip2 => 2 + self.level.clamp(1, 9) as u64,
            Algo::Brotli => match self.level {
                0..=4 => 12,
                5..=9 => 48,
                _ => 128,
            },
            Algo::Zstd => match self.level {
                0..=3 => 6,
                4..=9 => 20,
                10..=15 => 64,
                16..=19 => 160,
                _ => 512,
            },
            Algo::Xz => [4, 10, 18, 34, 50, 96, 96, 192, 384, 768][self.level.clamp(0, 9) as usize],
        };
        let mib = match self.format {
            // csa::compress 在提交一个批次前保留全部编码结果。
            Format::Csa => (threads * 2).max(8) * block + threads * (block + work),
            // 加密 ZIP 走串行 ZipWriter，普通 ZIP 按 zipwrite 的分块窗口估算。
            Format::Zip if self.encrypted => 6,
            Format::Zip | Format::Sfx => {
                (threads * 4).clamp(8, 64) * (crate::engine::zipwrite::CHUNK as u64 >> 20)
                    + 3 * threads
            }
            Format::SevenZ if self.level == 0 => 4,
            Format::SevenZ => {
                let dict = self.dict as u64;
                let match_finder = if self.level < 5 { 6 } else { 11 };
                threads.div_ceil(2) * (dict * match_finder + 8)
            }
            Format::Tar | Format::Raw if self.algo == Algo::Zstd => work * threads + 4 * threads,
            Format::Tar | Format::Raw => work,
        };
        (mib + 8) << 20
    }

    fn reduce(mut self, budget: u64) -> Self {
        if self.format.uses_threads(self.algo) && !(self.format == Format::Zip && self.encrypted) {
            while self.threads > 1 && self.estimate() > budget {
                self.threads -= 1;
            }
        }
        while self.format == Format::SevenZ && self.dict > 16 && self.estimate() > budget {
            self.dict = [16, 32, 64, 128, 256]
                .into_iter()
                .rev()
                .find(|&d| d < self.dict)
                .unwrap_or(16);
        }
        if self.format == Format::Csa {
            while self.block > 1 && self.estimate() > budget {
                self.block /= 2;
            }
        }
        self
    }
}

pub(super) fn show(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    let o = &mut app.opt;
    let model = Model {
        format: if o.format == Format::Sfx && o.codec == 2 {
            Format::SevenZ
        } else {
            o.format
        },
        algo: o.algo,
        level: o.level,
        threads: o.threads,
        block: o.block_mb,
        dict: o.dict_mb,
        encrypted: !app.pw.comp_pw.is_empty(),
    };
    let peak = model.estimate();
    let free = crate::winfx::available_ram();
    let budget = free.map(|n| n - n / 4).unwrap_or(u64::MAX);
    let high = peak > budget;
    let summary = format!(
        "预计内存 {}  ·  可用 {}",
        widgets::human_bytes(peak),
        free.map(widgets::human_bytes)
            .unwrap_or_else(|| "未知".into())
    );
    let hint = format!("{summary}\\n按编码器、线程和活动缓冲区估算，不含系统文件缓存。实际峰值受文件大小与内容影响。");
    // 高内存提醒与估算共用一行，拖动滑杆时不改变面板高度。
    ui.add_space(widgets::controls::NOTE_GAP - ui.spacing().item_spacing.y);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 18.;
        if !high {
            ui.add(
                mioui::Label::new(
                    mioui::RichText::new(&summary)
                        .font(theme::ui(12.))
                        .color(p.text3),
                )
                .truncate(),
            )
            .on_hover_text(hint);
            return;
        }
        let lower = model.reduce(budget);
        if lower.estimate() < peak {
            ui.label(
                mioui::RichText::new(format!("预计内存 {}", widgets::human_bytes(peak)))
                    .color(p.warn)
                    .size(13.),
            )
            .on_hover_text(hint);
            let mut changes = Vec::new();
            if lower.threads != o.threads {
                changes.push(format!("{} 线程", lower.threads));
            }
            if lower.dict != o.dict_mb {
                changes.push(format!("字典 {} MB", lower.dict));
            }
            if lower.block != o.block_mb {
                changes.push(format!("分块 {} MB", lower.block));
            }
            let hint = format!(
                "调整为{}，预计峰值 {}",
                changes.join("、"),
                widgets::human_bytes(lower.estimate())
            );
            if widgets::inline_link(ui, p, "降低占用")
                .on_hover_text(hint)
                .clicked()
            {
                o.threads = lower.threads;
                o.dict_mb = lower.dict;
                o.block_mb = lower.block;
            }
        } else {
            let text = "可用内存偏低，建议降低等级";
            ui.add(mioui::Label::new(mioui::RichText::new(text).color(p.warn)).truncate())
                .on_hover_text(hint);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resource_hints_respect_format_and_budget() {
        let mut m = Model {
            format: Format::SevenZ,
            algo: Algo::Zstd,
            level: 5,
            threads: 8,
            block: 4,
            dict: 128,
            encrypted: false,
        };
        let reduced = m.reduce(256 << 20);
        assert!(
            reduced.estimate() <= 256 << 20 && reduced.dict < m.dict && reduced.threads < m.threads
        );
        assert_eq!(m.reduce(u64::MAX).estimate(), m.estimate());
        m.format = Format::Csa;
        let lower = m.reduce(64 << 20);
        assert!(lower.estimate() <= 64 << 20);
        assert!(lower.threads < m.threads);
        m.format = Format::Zip;
        let parallel = m.estimate();
        m.encrypted = true;
        assert!(m.estimate() < parallel);
        m.format = Format::Raw;
        m.algo = Algo::Deflate;
        let stream = m.estimate();
        m.threads = 1;
        assert_eq!(stream, m.estimate());
    }
}
