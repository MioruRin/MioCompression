//! 各归档格式的高级选项与资源估算。
use super::*;
pub(super) fn advanced(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    let f = app.opt().format;
    if let Some(choices) = app.opt().method_choices() {
        form_field(
            ui,
            p,
            "压缩算法",
            "等级 0 仅存储。ZIP 使用 Deflate 时兼容性最佳，其他算法需要接收方支持。",
            |ui| {
                let mut selected = app.opt().current_method();
                widgets::choice(ui, p, "archive-method", &mut selected, choices);
                if selected != app.opt().current_method() {
                    app.opt_mut().choose_method(selected);
                }
            },
        );
        widgets::reveal_area(ui, "solid", app.opt().solid_and_names(), |ui| {
            widgets::switch_row(ui, p, &mut app.opt_mut().solid, "固实压缩");
        });
        widgets::reveal_area(ui, "dictionary", app.opt().dictionary(), |ui| {
            form_field(
                ui,
                p,
                "字典大小",
                "较大的字典能利用间隔更远的重复内容，也需要更多压缩和解压内存。",
                |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "dict",
                        &mut app.opt_mut().dict_mb,
                        &[
                            (16, "16 MB"),
                            (32, "32 MB"),
                            (64, "64 MB"),
                            (128, "128 MB"),
                            (256, "256 MB"),
                        ],
                    );
                },
            );
        });
    } else {
        let mut a = app.opt().algo;
        let all = app
            .opt()
            .algorithms()
            .iter()
            .copied()
            .map(|x| (x, x.label()))
            .collect::<Vec<_>>();
        form_field(
            ui,
            p,
            "压缩算法",
            "选择当前格式使用的编码算法。",
            |ui| {
                widgets::choice(ui, p, "algo", &mut a, &all);
            },
        );
        if a != app.opt().algo {
            app.set_algo(a);
        }
        if f == Format::Csa {
            form_field(
                ui,
                p,
                "分块大小",
                "较大的块可保留更多重复内容，每个工作线程需要更多缓冲空间。",
                |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "block",
                        &mut app.opt_mut().block_mb,
                        &[
                            (1, "1 MB"),
                            (2, "2 MB"),
                            (4, "4 MB"),
                            (8, "8 MB"),
                            (16, "16 MB"),
                        ],
                    );
                },
            );
            widgets::switch_row(ui, p, &mut app.opt_mut().verify, "BLAKE3 完整性校验");
        }
    }

    let crate::app::compression::Limits {
        lo,
        hi,
        workers,
        level,
        recommended,
        threads,
        suggested,
    } = app.limits();
    let opt = app.opt_mut();
    let quality = |ui: &mut Ui| {
        rail(ui, p, "压缩等级", &mut opt.level, lo..=hi, recommended);
    };
    let cores = |ui: &mut Ui| {
        rail(ui, p, "工作线程", &mut opt.threads, 1..=threads, suggested);
    };
    if level && workers && ui.available_width() >= 326. {
        let mut quality = quality;
        let mut cores = cores;
        ui.columns(2, |cols| {
            quality(&mut cols[0]);
            cores(&mut cols[1]);
        });
    } else {
        widgets::reveal_area(ui, "level", level, quality);
        widgets::reveal_area(ui, "workers", workers, cores);
    }
    crate::app::view::memory::show(app, ui, p);
    widgets::reveal_area(ui, "sfx", f == Format::Sfx, |ui| {
        widgets::form_section(ui, p, "自解压设置");
        widgets::field_caption(ui, p, "程序图标");
        ui.push_id("sfx-icon-address", |ui| {
            if widgets::address(
                ui,
                p,
                &mut app.opt_mut().sfx_icon,
                "默认图标",
                false,
                theme::ui(13.),
            ) == widgets::Address::Browse
            {
                app.pick(PendingPick::SfxIcon);
            }
        });
        widgets::field_caption(ui, p, "解压窗口标题");
        widgets::line_edit(
            ui,
            p,
            TextEdit::singleline(&mut app.opt_mut().sfx_title)
                .char_limit(60)
                .hint_text("默认使用文件名")
                .margin(theme::FIELD_PAD)
                .desired_width(f32::INFINITY),
        );
        app.opt_mut().edit_sfx_title();
        form_field(
            ui,
            p,
            "默认解压位置",
            "将在所选位置新建同名文件夹，收件人仍可修改。",
            |ui| {
                widgets::choice(
                    ui,
                    p,
                    "sfx-dest",
                    &mut app.opt_mut().sfx_desktop,
                    &[(false, "程序所在目录"), (true, "桌面")],
                );
            },
        );
    });
    widgets::reveal_area(
        ui,
        "volume",
        !matches!(f, Format::Raw | Format::Sfx),
        |ui| {
            widgets::form_divider(ui, p);
            let (text, mb) = app.volume();
            volume::row(ui, p, f, text, mb);
        },
    );
}
