//! 输出格式、压缩参数和保存位置。
use super::*;
fn profile(f: Format, n: usize) -> (Algo, i32) {
    match f {
        Format::Sfx | Format::Zip => (Algo::Deflate, [1, 5, 9][n]),
        Format::SevenZ => (Algo::Xz, [1, 5, 9][n]),
        _ => [(Algo::Lz4, 0), (Algo::Zstd, 3), (Algo::Xz, 9)][n],
    }
}
fn preset(app: &mut App, n: usize) {
    let (a, l) = profile(app.opt.format, n);
    if !matches!(app.opt.format, Format::Sfx | Format::Zip | Format::SevenZ) {
        app.set_algo(a);
    }
    app.opt.level = l;
}
fn parameters(o: &crate::app::Opt) -> String {
    format!(
        "{},{},{},{},{},{},{},{},{}",
        o.algo.id(),
        o.level,
        o.threads,
        o.block_mb,
        o.verify as u8,
        o.vol_mb,
        o.solid as u8,
        o.dict_mb,
        o.codec
    )
}

fn apply_parameters(app: &mut App, data: &str) -> bool {
    let Ok(values) = data
        .split(',')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    let [id, l, t, b, v, vol, s, d, ..] = values[..] else {
        return false;
    };
    let Some(a) = u8::try_from(id).ok().and_then(Algo::from_id) else {
        return false;
    };
    let o = &mut app.opt;
    let f = o.format;
    o.codec = values.get(8).copied().unwrap_or(0);
    o.algo = a;
    o.level = l.min(i32::MAX as u32) as i32;
    o.threads = (t as usize).clamp(1, app.sys.hw.logical.max(1));
    o.block_mb = b.clamp(1, 16);
    o.verify = v == 1;
    o.vol_mb = vol.min(f.vol_max_mb());
    o.solid = s == 1;
    o.dict_mb = d.clamp(1, 1536);
    app.set_format(f);
    true
}

pub(super) fn switch_format(app: &mut App, f: Format) {
    // 当前格式随主配置保存，离开时另存一份，切换回来时恢复。
    app.ui
        .prefs
        .last_options
        .insert(app.opt.format.code().into(), parameters(&app.opt));
    app.opt.codec = 0;
    app.opt.vol_mb = 0;
    app.set_format(f);
    if let Some(data) = app.ui.prefs.last_options.get(f.code()).cloned() {
        if apply_parameters(app, &data) {
            return;
        }
    }
    preset(app, 1);
}

use widgets::{field_note, form_field};

fn preference_row(ui: &mut Ui, p: &Pal, active: Option<usize>, suggest: bool) -> Option<usize> {
    let title = if active.is_none() {
        "压缩偏好 · 自定义"
    } else {
        "压缩偏好"
    };
    let fast = if suggest && active != Some(0) {
        let action = if active.is_none() && ui.available_width() < 180. {
            "快速"
        } else {
            "改用快速"
        };
        widgets::field_action(ui, p, title, action, "这些文件已经压缩过，点击改用快速模式")
    } else {
        widgets::field_caption(ui, p, title);
        false
    };
    let chosen = widgets::segmented_choice(
        ui,
        p,
        "level",
        &["快速", "平衡", "极限"],
        active.unwrap_or(usize::MAX),
        None,
    );
    if fast {
        Some(0)
    } else {
        chosen
    }
}
fn formats(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut f = app.opt.format;
    let fixed = matches!(f, Format::Sfx | Format::Zip | Format::SevenZ);
    let active = (0..3).find(|&i| {
        let (algo, level) = profile(f, i);
        level == app.opt.level && (fixed || algo == app.opt.algo)
    });
    let suggest_fast = !app.list().is_empty()
        && app.list().iter().take(40).all(|v| {
            v.extension().is_some_and(|e| {
                matches!(
                    e.to_string_lossy().to_ascii_lowercase().as_str(),
                    "mp4" | "jpeg" | "jpg" | "7z" | "zip" | "png" | "webp" | "mkv" | "mp3"
                )
            })
        })
        && !(f == Format::Tar && app.opt.algo == Algo::Store);
    let (_, chosen) = widgets::field_pair(
        ui,
        widgets::FieldPair::FormatPreset,
        |ui| {
            form_field(ui, p, "输出格式", "", |ui| {
                widgets::grouped_choice(
                    ui,
                    p,
                    "format",
                    &mut f,
                    &[
                        (Format::Zip, "ZIP"),
                        (Format::SevenZ, "7z"),
                        (Format::Csa, "CSA"),
                        (Format::Tar, "TAR"),
                        (Format::Sfx, "EXE"),
                        (Format::Raw, "单文件流"),
                    ],
                    Some(4),
                );
            })
        },
        |ui| preference_row(ui, p, active, suggest_fast),
    );
    let format_changed = f != app.opt.format;
    if format_changed {
        if !matches!(f, Format::Sfx | Format::Zip | Format::SevenZ)
            && (app.desk.encrypt || !app.pw.comp_pw.is_empty() || !app.pw.comp_pw2.is_empty())
        {
            app.desk.pending = Some(f);
        } else {
            switch_format(app, f);
        }
    }
    let f = app.opt.format;
    if f == Format::Raw
        && (app.list().len() > 1 || app.list().first().is_some_and(|v| v.is_dir()))
        && widgets::inline_link(ui, p, "多项或文件夹建议使用 ZIP，点击切换").clicked()
    {
        switch_format(app, Format::Zip);
    }
    if let Some(i) = chosen.filter(|_| !format_changed) {
        preset(app, i);
    }
    let note = match f {
        Format::Sfx => "EXE 适用于 Windows x64",
        Format::Csa => "CSA 需用兼容工具解压",
        _ => "",
    };
    widgets::reveal_area(ui, "format-note", !note.is_empty(), |ui| {
        field_note(ui, p, note)
    });
}
fn encryption(app: &mut App, ui: &mut Ui, p: &Pal) {
    let f = app.opt.format;
    if matches!(f, Format::Zip | Format::SevenZ | Format::Sfx) {
        let mut en = app.desk.encrypt
            || !app.pw.comp_pw.is_empty()
            || !app.pw.comp_pw2.is_empty()
            || (f == Format::SevenZ && app.opt.head_encrypt);
        if widgets::switch_row(ui, p, &mut en, "文件加密   ·   AES-256") && !en {
            clear_pw(app);
        }
        app.desk.encrypt = en;
        widgets::reveal_area(ui, "password", en, |ui| {
            widgets::field_caption(ui, p, "密码");
            widgets::password_field(
                ui,
                p,
                &mut app.pw.comp_pw,
                &mut app.pw.comp_show_pw,
                "输入密码",
            );
            widgets::field_caption(ui, p, "确认密码");
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.comp_pw2)
                    .password(!app.pw.comp_show_pw)
                    .hint_text("确认密码")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );

            widgets::reveal_area(
                ui,
                "head-encrypt",
                f == Format::SevenZ
                    || (f == Format::Sfx && app.opt.codec == 2 && app.opt.level > 0),
                |ui| {
                    widgets::check(ui, p, &mut app.opt.head_encrypt, "同时加密文件名");
                },
            );
            widgets::reveal_area(ui, "mismatch", app.pw.comp_pw != app.pw.comp_pw2, |ui| {
                ui.add(
                    egui::Label::new(T::new("两次输入的密码不一致").size(12.).color(p.err))
                        .truncate(),
                );
            });
        });
    }
}

fn advanced_section(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut open = app.ui.prefs.advanced
        || cfg!(feature = "shot") && std::env::var_os("MIO_ADVANCED").is_some();
    let title = if app.opt.format == Format::Sfx {
        "高级与自解压设置"
    } else if app.opt.format == Format::Raw {
        "高级设置"
    } else {
        "高级设置与分卷"
    };
    widgets::disclosure(ui, p, title, &mut open, |ui| advanced(app, ui, p));
    app.ui.prefs.advanced = open;
    if !open && app.opt.vol_mb != 0 && !matches!(app.opt.format, Format::Raw | Format::Sfx) {
        caption(ui, p, format!("已开启分卷，每卷 {} MB", app.opt.vol_mb));
    }
}

pub(super) fn clear_pw(app: &mut App) {
    app.pw.comp_pw.clear();
    app.pw.comp_pw2.clear();
    app.pw.comp_show_pw = false;
    app.opt.head_encrypt = false;
    app.desk.encrypt = false;
}
mod advanced;
use advanced::advanced;

fn rail<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    title: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    recommended: N,
) -> Rect {
    widgets::numeric_slider(ui, p, title, value, range, recommended)
}
#[test]
fn rail_keeps_position_across_presets_and_accepts_keyboard_and_double_click() {
    use egui::{Event, Key, PointerButton, RawInput};
    for (width, scale, dark, main) in [
        (200., 1., false, true),
        (220., 1.25, true, true),
        (300., 1.5, true, true),
        (420., 2., false, true),
        (410., 1., true, false),
        (760., 1.5, false, true),
    ] {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx.set_pixels_per_point(scale);
        let p = theme::pal(dark);
        let mut level = 3;
        let mut frame = |events| {
            let mut bounds = Rect::NOTHING;
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let builder = egui::UiBuilder::new().id_salt(("form", main));
                        let form = Rect::from_min_size(ui.cursor().min, vec2(width, 600.));
                        ui.scope_builder(builder.max_rect(form), |ui| {
                            let _ = preference_row(ui, &p, (level == 3).then_some(1), false);
                            let right = ui.max_rect().right();
                            bounds = rail(ui, &p, "压缩等级", &mut level, 1..=22, 3);
                            assert!((bounds.right() - right).abs() <= 1.);
                            assert!((bounds.width() - width).abs() <= 1.);
                        });
                    });
                },
            );
            (bounds, level)
        };
        let (rect, _) = frame(vec![]);
        let point = |v: f32| {
            Pos2::new(
                rect.left() + 7. + (rect.width() - 14.) * (v - 1.) / 21.,
                rect.center().y,
            )
        };
        let click = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(point(3.)), click(point(3.), true)]);
        for n in [8, 4, 3, 4] {
            assert_eq!(frame(vec![Event::PointerMoved(point(n as f32))]), (rect, n));
        }
        frame(vec![click(point(4.), false)]);
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        assert_eq!(frame(vec![key(Key::ArrowRight)]), (rect, 5));
        assert_eq!(frame(vec![key(Key::ArrowLeft)]), (rect, 4));
        for _ in 0..2 {
            frame(vec![
                Event::PointerMoved(point(10.)),
                click(point(10.), true),
            ]);
            frame(vec![click(point(10.), false)]);
        }
        assert_eq!(frame(vec![]), (rect, 3));
    }
}

/// 使用一个选择框表达互斥的目标目录策略，输入路径或浏览会切换到自定义目录。
fn output_folder(app: &mut App, ui: &mut Ui, p: &Pal) {
    let batch = app.ui.page == Page::Extract && app.list().len() > 1;
    if app.quick {
        if batch {
            widgets::switch_row(ui, p, &mut app.desk.per_source, "使用各压缩包所在目录");
        }
    } else {
        let source = if app.list().len() > 1 {
            "第一项所在目录"
        } else {
            "源文件所在目录"
        };
        let choices = [(0, source), (1, "自定义目录"), (2, "各压缩包所在目录")];
        let mut selected = if batch && app.desk.per_source {
            2
        } else {
            usize::from(!app.opt.same_dir)
        };
        form_field(
            ui,
            p,
            "保存位置",
            "可直接粘贴路径或点击浏览选择目录。",
            |ui| {
                widgets::choice(
                    ui,
                    p,
                    "output-folder",
                    &mut selected,
                    &choices[..if batch { 3 } else { 2 }],
                );
            },
        );
        if batch {
            app.desk.per_source = selected == 2;
        }
        if selected != 2 {
            app.opt.same_dir = selected == 0;
        }
    }
    let visible = !(batch && app.desk.per_source) && (app.quick || !app.opt.same_dir);
    if app.quick && !batch {
        output_address(app, ui, p);
    } else {
        widgets::reveal_area(ui, "custom-output", visible, |ui| {
            output_address(app, ui, p)
        });
    }
}

fn output_address(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut value = if app.quick {
        app.taskwin.qout.clone()
    } else {
        app.opt.out_dir.clone()
    };
    let original = value.clone();
    let origin = ui.id().with("previous-output");
    let hint = app.resolve_out().display().to_string();
    let mut address =
        |ui: &mut Ui| widgets::address(ui, p, &mut value, &hint, false, theme::ui(13.));
    let state = if app.quick {
        form_field(ui, p, "保存位置", "", address)
    } else {
        ui.add_space(widgets::controls::LABEL_GAP - ui.spacing().item_spacing.y);
        address(ui)
    };
    if state == widgets::Address::Browse {
        app.pick(PendingPick::BrowseOut);
    }
    if state == widgets::Address::Cancelled {
        if let Some((same_dir, old)) = ui.data_mut(|d| d.remove_temp::<(bool, String)>(origin)) {
            if app.quick {
                app.taskwin.qout = old;
            } else {
                app.opt.same_dir = same_dir;
                app.opt.out_dir = old;
            }
        }
        return;
    }
    if state == widgets::Address::Editing {
        ui.data_mut(|d| {
            d.get_temp_mut_or_insert_with(origin, || {
                (
                    app.opt.same_dir,
                    if app.quick {
                        original.clone()
                    } else {
                        app.opt.out_dir.clone()
                    },
                )
            });
        });
    } else {
        ui.data_mut(|d| d.remove::<(bool, String)>(origin));
    }
    if value != original {
        if app.quick {
            app.taskwin.qout = value;
        } else {
            app.opt.out_dir = value;
            app.opt.same_dir = false;
        }
    }
}

pub(super) fn options(app: &mut App, ui: &mut Ui, p: &Pal) {
    let ext = app.ui.page == Page::Extract;
    // 表单共享控件列和说明文字基线。
    widgets::controls::form_spacing(ui);
    let gap = widgets::inspector_gap(ui.ctx().screen_rect().height(), app.quick);
    ui.spacing_mut().item_spacing.y = gap;
    if !ext {
        ui.push_id("compression-settings", |ui| formats(app, ui, p));
        widgets::form_divider(ui, p);
        form_field(
            ui,
            p,
            "文件名",
            "留空时使用第一项的名称，自动添加当前格式的扩展名。",
            |ui| {
                let name = app.out_file_name();
                let field = widgets::line_edit(
                    ui,
                    p,
                    TextEdit::singleline(&mut app.opt.out_name)
                        .id_salt("output-name")
                        .hint_text(&name)
                        .margin(theme::FIELD_PAD)
                        .desired_width(f32::INFINITY),
                );
                if ui
                    .painter()
                    .layout_no_wrap(name.clone(), theme::ui(13.), p.text)
                    .size()
                    .x
                    > field.rect.width()
                {
                    field.on_hover_text(name);
                }
            },
        );
    } else {
        widgets::field_pair(
            ui,
            widgets::FieldPair::Equal,
            |ui| {
                form_field(ui, p, "解压方式", "", |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "route",
                        &mut app.desk.extraction,
                        &[
                            (Route::Direct, "保留目录结构"),
                            (Route::Folders, "同名文件夹"),
                            (Route::Smart, "智能解压"),
                        ],
                    );
                })
            },
            |ui| {
                form_field(ui, p, "同名文件", "", |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "conflict",
                        &mut app.desk.conflict,
                        &[
                            (None, "询问我"),
                            (Some(ConflictAct::Skip), "跳过"),
                            (Some(ConflictAct::Overwrite), "覆盖已有文件"),
                        ],
                    )
                })
            },
        );
        let route = if app.desk.extraction.smart() {
            "智能解压仅在有多项内容时新建文件夹"
        } else if app.desk.extraction.creates_folder() {
            "每个归档新建同名文件夹，重名时编号"
        } else {
            "保留内部目录，直接解压到保存位置"
        };
        field_note(ui, p, route);
        widgets::form_divider(ui, p);
    }
    if ext {
        widgets::reveal_area(
            ui,
            "overwrite",
            app.desk.conflict == Some(ConflictAct::Overwrite),
            |ui| {
                widgets::check(
                    ui,
                    p,
                    &mut app.desk.remember_overwrite,
                    "以后也直接覆盖同名文件",
                );
                widgets::warning(
                    ui,
                    p,
                    if app.desk.remember_overwrite {
                        "后续解压将直接覆盖同名文件，不再询问。"
                    } else {
                        "仅本次任务直接覆盖同名文件。"
                    },
                );
            },
        );
        if app.desk.conflict != Some(ConflictAct::Overwrite) {
            app.desk.remember_overwrite = false;
        }
    }
    ui.push_id("output", |ui| output_folder(app, ui, p));
    if ext {
        widgets::form_divider(ui, p);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 24.;
            ui.label(T::new("解压密码").font(theme::ui(13.)).color(p.text2));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::inline_link(ui, p, "密码库").clicked() {
                    app.pw.picker = true;
                    app.ui.pw_session += 1;
                }
                if let [src] = app.list().as_slice() {
                    if let Some(entry) = app.pw.vault.matching_archive(src) {
                        if widgets::inline_link(ui, p, "填入匹配密码")
                            .on_hover_text(&entry.note)
                            .clicked()
                        {
                            let pw = entry.password.clone();
                            let note = entry.note.clone();
                            match app.pw.vault.touch(&pw) {
                                Ok(()) => {
                                    app.pw.save_note = note;
                                    app.pw.password = pw;
                                }
                                Err(e) => app.toast(e, true),
                            }
                        }
                    }
                }
            });
        });
        ui.add_space(widgets::controls::LABEL_GAP - ui.spacing().item_spacing.y);
        widgets::password_field(
            ui,
            p,
            &mut app.pw.password,
            &mut app.pw.show_pw,
            "未加密时留空",
        );
        ui.add_space(3. - ui.spacing().item_spacing.y);
        ui.horizontal_wrapped(|ui| {
            if widgets::check(ui, p, &mut app.pw.save_pw, "记住密码").changed()
                && app.pw.save_pw
                && app.pw.save_note.is_empty()
            {
                app.pw.save_note = app
                    .list()
                    .first()
                    .map(|v| engine::archive::base_stem(v))
                    .unwrap_or_default();
            }
        });
        widgets::reveal_area(ui, "save-password", app.pw.save_pw, |ui| {
            widgets::field_caption(ui, p, "密码备注（必填）");
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.save_note)
                    .hint_text("保存备注（必填）")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );
            widgets::warning(ui, p, "密码仅做混淆，勿在共用电脑上保存。");
        });
    } else {
        widgets::form_divider(ui, p);
        ui.add_space(7. - ui.spacing().item_spacing.y);
        encryption(app, ui, p);
    }
    if !ext
        && matches!(app.opt.format, Format::Zip | Format::SevenZ | Format::Sfx)
        && !app.desk.encrypt
    {
        ui.add_space(4. - ui.spacing().item_spacing.y);
    }
    widgets::switch_row(ui, p, &mut app.opt.open_after, "完成后打开文件夹");
    if !ext {
        widgets::form_divider(ui, p);
        ui.add_space(7. - ui.spacing().item_spacing.y);
        advanced_section(app, ui, p);
    }
    if gap >= 9. {
        ui.add_space(theme::GAP_2);
    }
}
