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
    ui.add_space(4.);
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
    ui.add_space(8.);
    ui.separator();
    ui.label(egui::RichText::new("算法与后端").size(17.));
    let row = |ui: &mut egui::Ui, items: [&str; 6], header: bool| {
        ui.horizontal(|ui| {
            let w = ui.available_width() - ui.spacing().item_spacing.x * 5.;
            for (s, f) in items.iter().zip([0.23, 0.14, 0.24, 0.14, 0.12, 0.13]) {
                ui.allocate_ui_with_layout(
                    egui::vec2(w * f, 24.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(w * f);
                        ui.add(
                            egui::Label::new(egui::RichText::new(*s).size(13.).color(if header {
                                p.text3
                            } else {
                                p.text
                            }))
                            .wrap(),
                        );
                    },
                );
            }
        });
    };
    row(
        ui,
        ["算法", "等级", "实现库", "多线程", "速度", "压缩率"],
        true,
    );
    ui.separator();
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
    ui.separator();
    ui.colored_label(p.text2, "速度和压缩率为相对评分，实际结果取决于文件内容。");
    ui.collapsing("当前 CSA 参数", |ui| {
        ui.label(format!(
            "分块大小   {} MB      BLAKE3 校验   {}",
            app.opt.block_mb,
            if app.opt.verify { "开启" } else { "关闭" }
        ));
        ui.label("可在压缩页的高级设置中调整线程数和分块大小。");
    });
}
