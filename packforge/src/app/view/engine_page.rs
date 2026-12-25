use super::*;
pub(super) fn engine_page(app: &App, ui: &mut egui::Ui, p: &Pal) {
    let hw = &app.sys.hw;

    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover());
        widgets::symbol(ui, p, r.center(), Ic::Cpu);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            ui.add(
                egui::Label::new(egui::RichText::new(&hw.model).font(theme::semibold(15.)))
                    .truncate(),
            )
            .on_hover_text(&hw.model);
            widgets::description(
                ui,
                p,
                format!("{}   ·   {}", app.sys.os_label, hw.accel_summary()),
            );
        });
    });
    ui.add_space(theme::GAP_1);
    widgets::readings(
        ui,
        p,
        [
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
        ],
        72.,
        None,
    );
    ui.add_space(12.);
    widgets::section_title(ui, p, "算法与后端");
    let row = |ui: &mut egui::Ui, items: [&str; 6], header: bool| {
        let (r, _) = ui.allocate_exact_size(
            egui::vec2(
                ui.available_width(),
                if header {
                    widgets::FILE_HEAD_H
                } else {
                    widgets::FILE_ROW_H
                },
            ),
            Sense::hover(),
        );
        if header {
            widgets::table_header(ui, p, r);
        } else {
            ui.painter().hline(
                r.x_range(),
                r.top(),
                Stroke::new(
                    widgets::controls::hairline_width(ui),
                    theme::mix(p.section(), p.divider, 0.72),
                ),
            );
        }
        let r = r.shrink2(egui::vec2(12., 0.));
        for (i, (s, x)) in items
            .iter()
            .zip([0., 0.20, 0.34, 0.64, 0.79, 0.935])
            .enumerate()
        {
            if !header && i >= 4 {
                let at = Pos2::new(r.left() + x * r.width(), r.center().y);
                let value = s.chars().next().and_then(|n| n.to_digit(10)).unwrap_or(0);
                let w = (r.width() * 0.018).clamp(9., 12.);
                for j in 0..5 {
                    let rect = Rect::from_center_size(
                        at + Vec2::new((j as f32 - 2.) * w, 0.),
                        Vec2::new(w - 2., 5.),
                    );
                    ui.painter().rect_filled(
                        rect,
                        2,
                        if j < value {
                            theme::mix(p.text, p.section(), 0.22)
                        } else {
                            p.divider
                        },
                    );
                }
                ui.interact(
                    Rect::from_center_size(at, Vec2::new(w * 5., 28.)),
                    ui.id().with((items[0], i)),
                    Sense::hover(),
                )
                .on_hover_text(*s);
                continue;
            }
            let font = if header || r.width() < 560. {
                theme::ui(12.)
            } else if i == 1 && *s != "—" {
                theme::mono(12.)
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
    widgets::description(ui, p, "速度和压缩率为相对评分，实际结果取决于文件内容。");
    ui.add_space(10.);
    widgets::collapsible(ui, p, "当前 CSA 参数", |ui| {
        ui.label(format!(
            "分块大小   {} MB      BLAKE3 校验   {}",
            app.opt.block_mb,
            if app.opt.verify { "开启" } else { "关闭" }
        ));
        ui.label("可在压缩页的高级设置中调整线程数和分块大小。");
    });
}
