use super::{theme, widgets, Pal, Screen};
pub(super) fn show(app: &mut Screen, ui: &mut mioui::Ui, p: &Pal) {
    let crate::app::budget::Advice {
        peak,
        free,
        high,
        reduction,
    } = app.memory_advice();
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
        if let Some(lower) = reduction {
            let o = &app.opt();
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
                widgets::human_bytes(lower.peak)
            );
            if widgets::inline_link(ui, p, "降低占用")
                .on_hover_text(hint)
                .clicked()
            {
                app.reduce_memory(lower);
            }
        } else {
            let text = "可用内存偏低，建议降低等级";
            ui.add(mioui::Label::new(mioui::RichText::new(text).color(p.warn)).truncate())
                .on_hover_text(hint);
        }
    });
}
