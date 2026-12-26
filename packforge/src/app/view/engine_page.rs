use super::*;
pub(super) fn engine_page(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    let hw = &app.sys.hw;

    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover());
        widgets::symbol(ui, p, r.center(), Ic::Cpu);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            ui.add(
                mioui::Label::new(mioui::RichText::new(&hw.model).font(theme::semibold(15.)))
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
    graphics(app, ui, p);
    ui.add_space(12.);
    widgets::section_title(ui, p, "算法与后端");
    // The descriptors are immutable. Keep live hit tests outside the
    // retained decoration so scrolling, tooltips and keyboard input stay live.
    comparison_table(ui, p);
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

fn graphics(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    use mioui::render::Acceleration;
    widgets::section_title(ui, p, "界面渲染");
    let prefs = &mut app.ui.prefs;
    let mode = &mut prefs.graphics.mode;
    let status = app
        .sys
        .graphics
        .as_ref()
        .map(|device| {
            if device.software {
                if device.fallback {
                    "硬件不可用，已回退到 WARP".to_owned()
                } else {
                    "当前使用 WARP 软件渲染".to_owned()
                }
            } else {
                format!("当前使用 {}", device.name)
            }
        })
        .unwrap_or_default();
    let original = (prefs.graphics.adapter, *mode, prefs.frame_limit);
    let note = if app
        .sys
        .graphics
        .as_ref()
        .is_some_and(|d| d.requested.mode != *mode)
    {
        "重新启动后生效"
    } else {
        &status
    };
    widgets::preference_menu(
        ui,
        p,
        "ui-renderer",
        (Ic::Layers, "渲染方式", note),
        mode,
        &[
            (Acceleration::Auto, "自动"),
            (Acceleration::Hardware, "强制 GPU 加速"),
            (Acceleration::Software, "软件渲染（WARP）"),
        ],
    );
    if *mode != Acceleration::Software {
        let adapters = app.sys.adapters.as_deref().unwrap_or_default();
        let mut choices = vec![(None, "由 Windows 选择")];
        choices.extend(adapters.iter().map(|a| (Some(a.id), a.name.as_str())));
        if !choices.iter().any(|(id, _)| *id == prefs.graphics.adapter) {
            choices.push((prefs.graphics.adapter, "所选显卡不可用"));
        }
        widgets::preference_menu(
            ui,
            p,
            "ui-adapter",
            (Ic::Cpu, "图形设备", "更改后重启软件生效"),
            &mut prefs.graphics.adapter,
            &choices,
        );
    }
    let hz = ui.ctx().input(|i| i.viewport().refresh_millihertz);
    let note = hz
        .map(|v| format!("当前显示器 {:.0} Hz，静止时停止绘制", v as f32 / 1000.))
        .unwrap_or_else(|| "不超过显示器刷新率".to_owned());
    widgets::preference_menu(
        ui,
        p,
        "ui-fps",
        (Ic::Bolt, "帧率上限", &note),
        &mut prefs.frame_limit,
        &[
            (0, "跟随显示器刷新率"),
            (30, "30 FPS"),
            (60, "60 FPS"),
            (90, "90 FPS"),
            (120, "120 FPS"),
            (144, "144 FPS"),
            (165, "165 FPS"),
            (240, "240 FPS"),
        ],
    );
    if original != (prefs.graphics.adapter, *mode, prefs.frame_limit) {
        ui.ctx()
            .set_frame_rate(mioui::FrameRate::from_hz(prefs.frame_limit));
        ui.ctx().request_repaint()
    }
}

fn comparison_table(ui: &mut mioui::Ui, p: &Pal) {
    use crate::engine::algo::Algo;
    static DATA: std::sync::OnceLock<Vec<[String; 6]>> = std::sync::OnceLock::new();
    let rows = DATA.get_or_init(|| {
        let mut rows =
            vec![["算法", "等级", "实现库", "多线程", "速度", "压缩率"].map(String::from)];
        for a in Algo::ALL {
            let (lo, hi) = a.level_range();
            rows.push([
                a.label().to_owned(),
                if lo == hi {
                    "—".into()
                } else {
                    format!("{lo}–{hi}")
                },
                a.backend().to_owned(),
                if a.native_mt() {
                    "原生".into()
                } else {
                    "—".into()
                },
                format!("{} / 5", a.speed()),
                format!("{} / 5", a.ratio()),
            ]);
        }
        rows
    });
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        for (index, items) in rows.iter().enumerate() {
            let header = index == 0;
            let (row, _) = ui.allocate_exact_size(
                mioui::vec2(
                    ui.available_width(),
                    if header {
                        widgets::FILE_HEAD_H
                    } else {
                        widgets::FILE_ROW_H
                    },
                ),
                Sense::hover(),
            );
            let body = row.shrink2(mioui::vec2(12., 0.));
            let unit = (body.width() * 0.018).clamp(9., 12.);
            let center = |x: f32| Pos2::new(body.left() + x * body.width(), body.center().y);
            let columns = [0., 0.20, 0.34, 0.64, 0.79, 0.935];
            let key = mioui::Id::new((
                "algorithm-metrics",
                index,
                p,
                [row.left(), row.top(), row.right(), row.bottom()].map(f32::to_bits),
            ));
            ui.painter().cached_drawing(key, |paint| {
                if header {
                    widgets::table_header(ui, p, row);
                } else {
                    paint.hline(
                        row.x_range(),
                        row.top(),
                        Stroke::new(
                            widgets::controls::hairline_width(ui),
                            theme::mix(p.section(), p.divider, 0.72),
                        ),
                    );
                }
                for (i, (s, x)) in items.iter().zip(columns).enumerate() {
                    let at = center(x);
                    if !header && i >= 4 {
                        let value = s.chars().next().and_then(|n| n.to_digit(10)).unwrap_or(0);
                        for j in 0..5 {
                            let rect = Rect::from_center_size(
                                at + Vec2::new((j as f32 - 2.) * unit, 0.),
                                Vec2::new(unit - 2., 5.),
                            );
                            paint.rect_filled(
                                rect,
                                2,
                                if j < value {
                                    theme::mix(p.text, p.section(), 0.22)
                                } else {
                                    p.divider
                                },
                            );
                        }
                        continue;
                    }
                    let font = if header || body.width() < 560. {
                        theme::ui(12.)
                    } else if i == 1 && s != "—" {
                        theme::mono(12.)
                    } else if i == 0 {
                        theme::semibold(13.)
                    } else {
                        theme::ui(13.)
                    };
                    paint.text_ref(
                        at,
                        if i < 3 {
                            Align2::LEFT_CENTER
                        } else {
                            Align2::CENTER_CENTER
                        },
                        s,
                        font,
                        if header || s == "—" {
                            p.text3
                        } else {
                            p.text
                        },
                    );
                }
            });
            if !header {
                for i in 4..6 {
                    ui.interact(
                        Rect::from_center_size(center(columns[i]), Vec2::new(unit * 5., 28.)),
                        ui.id().with((&items[0], i)),
                        Sense::hover(),
                    )
                    .on_hover_text(&items[i]);
                }
            }
        }
    });
}
