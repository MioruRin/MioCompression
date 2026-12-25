//! 各归档格式的高级选项与资源估算。
use super::*;
pub(super) fn advanced(app: &mut App, ui: &mut Ui, p: &Pal) {
    let f = app.opt.format;
    if matches!(f, Format::Sfx | Format::Zip | Format::SevenZ) {
        let methods: &[(u32, &str)] = if f == Format::Sfx {
            &[(0, "Deflate"), (1, "Zstandard"), (2, "LZMA2")]
        } else if f == Format::Zip {
            &[(0, "Deflate"), (1, "Zstandard"), (2, "BZip2"), (3, "LZMA")]
        } else {
            &[(0, "LZMA2"), (1, "LZMA"), (2, "BZip2"), (3, "PPMd")]
        };
        form_field(
            ui,
            p,
            "压缩算法",
            "等级 0 仅存储。ZIP 使用 Deflate 时兼容性最佳，其他算法需要接收方支持。",
            |ui| {
                let mut selected = if app.opt.level == 0 { 4 } else { app.opt.codec };
                let mut choices = methods.to_vec();
                choices.push((4, "仅存储"));
                widgets::choice(ui, p, "archive-method", &mut selected, &choices);
                if selected == 4 {
                    app.opt.level = 0;
                } else {
                    app.opt.codec = selected;
                    if app.opt.level == 0 {
                        app.opt.level = 5;
                    }
                }
            },
        );
        widgets::reveal_area(
            ui,
            "solid",
            f == Format::SevenZ || (f == Format::Sfx && app.opt.codec == 2 && app.opt.level > 0),
            |ui| {
                widgets::switch_row(ui, p, &mut app.opt.solid, "固实压缩");
            },
        );
        widgets::reveal_area(
            ui,
            "dictionary",
            app.opt.level > 0
                && ((f == Format::SevenZ && app.opt.codec != 2)
                    || (f == Format::Sfx && app.opt.codec == 2)),
            |ui| {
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
                            &mut app.opt.dict_mb,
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
            },
        );
    } else {
        let mut a = app.opt.algo;
        let all = (if f == Format::Raw {
            &Algo::STREAM[..]
        } else {
            &Algo::ALL[..]
        })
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
        if a != app.opt.algo {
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
                        &mut app.opt.block_mb,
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
            widgets::switch_row(ui, p, &mut app.opt.verify, "BLAKE3 完整性校验");
        }
    }

    let (lo, hi) = f.level_range(app.opt.algo);
    let workers =
        f.uses_threads(app.opt.algo) && !fixed_single_thread(f, app.opt.codec, app.opt.level);
    let level = f.has_level(app.opt.algo);
    let recommended = match f {
        Format::Sfx | Format::Zip | Format::SevenZ => profile(f, 1).1,
        _ => app.opt.algo.default_level(),
    };
    let threads = app.sys.hw.logical.max(1);
    let suggested = app.sys.hw.physical.clamp(1, threads);
    let quality = |ui: &mut Ui| {
        rail(ui, p, "压缩等级", &mut app.opt.level, lo..=hi, recommended);
    };
    let cores = |ui: &mut Ui| {
        rail(
            ui,
            p,
            "工作线程",
            &mut app.opt.threads,
            1..=threads,
            suggested,
        );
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
                &mut app.opt.sfx_icon,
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
            TextEdit::singleline(&mut app.opt.sfx_title)
                .char_limit(60)
                .hint_text("默认使用文件名")
                .margin(theme::FIELD_PAD)
                .desired_width(f32::INFINITY),
        );
        app.opt.sfx_title.retain(|c| !c.is_control());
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
                    &mut app.opt.sfx_desktop,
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
            volume::row(ui, p, f, &mut app.vol_text, &mut app.opt.vol_mb);
        },
    );
}

fn fixed_single_thread(f: Format, codec: u32, level: i32) -> bool {
    matches!(f, Format::Sfx | Format::Zip | Format::SevenZ)
        && (level == 0
            || (f == Format::Sfx && codec == 1)
            || (f == Format::Zip && codec != 0)
            || (f == Format::SevenZ && codec == 3))
}
