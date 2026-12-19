use super::*;
pub(super) fn engine_page(app: &App, ui: &mut egui::Ui, p: &Pal) {
    let hw = &app.sys.hw;
    ui.heading("性能与引擎");
    ui.add_space(6.);
    ui.label(egui::RichText::new(&hw.model).size(17.));
    ui.colored_label(
        p.text2,
        format!("{}    /    {}", app.sys.os_label, hw.accel_summary()),
    );
    ui.add_space(14.);
    egui::Frame::new()
        .fill(p.surface)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.columns(4, |cols| {
                for (col, (label, value)) in cols.iter_mut().zip([
                    ("物理核心", hw.physical.to_string()),
                    ("逻辑处理器", hw.logical.to_string()),
                    (
                        "内存",
                        app.sys
                            .ram_gb
                            .map(|v| format!("{v:.0} GB"))
                            .unwrap_or_else(|| "—".into()),
                    ),
                    ("工作线程", app.opt.threads.to_string()),
                ]) {
                    col.colored_label(p.text2, label);
                    col.label(egui::RichText::new(value).font(theme::semibold(21.)));
                }
            });
        });
    ui.add_space(20.);
    ui.label(egui::RichText::new("算法与后端").size(17.));
    let row = |ui: &mut egui::Ui, items: [&str; 6], header: bool| {
        let (r, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), if header { 30. } else { 34. }),
            Sense::hover(),
        );
        if header {
            ui.painter().rect_filled(r, crate::theme::RADIUS, p.surface);
        } else {
            ui.painter()
                .hline(r.x_range(), r.bottom(), Stroke::new(1., p.divider));
        }
        for (i, (s, x)) in items
            .iter()
            .zip([0.016, 0.225, 0.365, 0.66, 0.80, 0.935])
            .enumerate()
        {
            let font = if header || r.width() < 560. {
                theme::ui(12.)
            } else if i == 0 {
                theme::semibold(13.)
            } else {
                theme::ui(13.)
            };
            ui.painter().text(
                Pos2::new(r.left() + x * r.width(), r.center().y),
                if i < 3 {
                    Align2::LEFT_CENTER
                } else {
                    Align2::CENTER_CENTER
                },
                *s,
                font,
                if header || *s == "—" {
                    p.text3
                } else {
                    p.text
                },
            );
        }
    };
    ui.add_space(8.);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        row(
            ui,
            ["算法", "等级", "实现库", "多线程", "速度", "压缩率"],
            true,
        );
        for a in crate::engine::algo::Algo::ALL {
            let (lo, hi) = a.level_range();
            let level = if lo == hi {
                "—".into()
            } else {
                format!("{lo}–{hi}")
            };
            row(
                ui,
                [
                    a.label(),
                    &level,
                    a.backend(),
                    if a.native_mt() { "原生" } else { "—" },
                    &format!("{} / 5", a.speed()),
                    &format!("{} / 5", a.ratio()),
                ],
                false,
            );
        }
    });
    ui.add_space(10.);
    ui.colored_label(p.text2, "速度和压缩率为相对评分，实际结果取决于文件内容。");
    ui.add_space(10.);
    ui.collapsing("当前 CSA 参数", |ui| {
        ui.label(format!(
            "分块大小   {} MB      BLAKE3 校验   {}",
            app.opt.block_mb,
            if app.opt.verify { "开启" } else { "关闭" }
        ));
        ui.label("可在压缩页的高级设置中调整线程数和分块大小。");
    });
}
