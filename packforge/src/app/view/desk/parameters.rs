//! 输出格式、压缩参数和保存位置。
use super::*;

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
fn formats(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    let mut f = app.opt().format;
    let (active, suggest_fast) = app.profile_hint();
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
    app.choose_profile(f, chosen);
    let f = app.opt().format;
    if app.needs_container()
        && widgets::inline_link(ui, p, "多项或文件夹建议使用 ZIP，点击切换").clicked()
    {
        app.choose_profile(Format::Zip, None);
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
fn encryption(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    if let Some(mut en) = app.encryption() {
        if widgets::switch_row(ui, p, &mut en, "文件加密   ·   AES-256") {
            app.set_encryption(en);
        }
        widgets::reveal_area(ui, "password", en, |ui| {
            widgets::field_caption(ui, p, "密码");
            let pw = app.pw_mut();
            widgets::password_field(ui, p, &mut pw.comp_pw, &mut pw.comp_show_pw, "输入密码");
            widgets::field_caption(ui, p, "确认密码");
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut pw.comp_pw2)
                    .password(!pw.comp_show_pw)
                    .hint_text("确认密码")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );

            widgets::reveal_area(ui, "head-encrypt", app.opt().solid_and_names(), |ui| {
                widgets::check(ui, p, &mut app.opt_mut().head_encrypt, "同时加密文件名");
            });
            widgets::reveal_area(
                ui,
                "mismatch",
                app.pw().comp_pw != app.pw().comp_pw2,
                |ui| {
                    ui.add(
                        mioui::Label::new(T::new("两次输入的密码不一致").size(12.).color(p.err))
                            .truncate(),
                    );
                },
            );
        });
    }
}

fn advanced_section(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    let mut open = app.ui().prefs.advanced
        || cfg!(feature = "shot") && std::env::var_os("MIO_ADVANCED").is_some();
    let title = if app.opt().format == Format::Sfx {
        "高级与自解压设置"
    } else if app.opt().format == Format::Raw {
        "高级设置"
    } else {
        "高级设置与分卷"
    };
    widgets::disclosure(ui, p, title, &mut open, |ui| advanced(app, ui, p));
    app.ui_mut().prefs.advanced = open;
    if !open && app.opt().vol_mb != 0 && !matches!(app.opt().format, Format::Raw | Format::Sfx) {
        caption(ui, p, format!("已开启分卷，每卷 {} MB", app.opt().vol_mb));
    }
}

mod advanced;
use advanced::advanced;

fn rail<N: mioui::math::Numeric>(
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
    use mioui::{Event, Key, PointerButton, RawInput};
    for (width, scale, dark, main) in [
        (200., 1., false, true),
        (220., 1.25, true, true),
        (300., 1.5, true, true),
        (420., 2., false, true),
        (410., 1., true, false),
        (760., 1.5, false, true),
    ] {
        let ctx = mioui::Context::default();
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
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        let builder = mioui::UiBuilder::new().id_salt(("form", main));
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
fn output_folder(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    let batch = app.ui().page == Page::Extract && app.list().len() > 1;
    if app.quick() {
        if batch {
            widgets::switch_row(
                ui,
                p,
                &mut app.desk_mut().per_source,
                "使用各压缩包所在目录",
            );
        }
    } else {
        let source = if app.list().len() > 1 {
            "第一项所在目录"
        } else {
            "源文件所在目录"
        };
        let choices = [(0, source), (1, "自定义目录"), (2, "各压缩包所在目录")];
        let mut selected = if batch && app.desk().per_source {
            2
        } else {
            usize::from(!app.opt().same_dir)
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
            app.desk_mut().per_source = selected == 2;
        }
        if selected != 2 {
            app.opt_mut().same_dir = selected == 0;
        }
    }
    let visible = !(batch && app.desk().per_source) && (app.quick() || !app.opt().same_dir);
    if app.quick() && !batch {
        output_address(app, ui, p);
    } else {
        widgets::reveal_area(ui, "custom-output", visible, |ui| {
            output_address(app, ui, p)
        });
    }
}

fn output_address(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    let mut value = if app.quick() {
        app.taskwin().qout.clone()
    } else {
        app.opt().out_dir.clone()
    };
    let original = value.clone();
    let origin = ui.id().with("previous-output");
    let hint = app.resolve_out().display().to_string();
    let mut address =
        |ui: &mut Ui| widgets::address(ui, p, &mut value, &hint, false, theme::ui(13.));
    let state = if app.quick() {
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
            if app.quick() {
                app.taskwin_mut().qout = old;
            } else {
                app.opt_mut().same_dir = same_dir;
                app.opt_mut().out_dir = old;
            }
        }
        return;
    }
    if state == widgets::Address::Editing {
        ui.data_mut(|d| {
            d.get_temp_mut_or_insert_with(origin, || {
                (
                    app.opt().same_dir,
                    if app.quick() {
                        original.clone()
                    } else {
                        app.opt().out_dir.clone()
                    },
                )
            });
        });
    } else {
        ui.data_mut(|d| d.remove::<(bool, String)>(origin));
    }
    if value != original {
        if app.quick() {
            app.taskwin_mut().qout = value;
        } else {
            app.opt_mut().out_dir = value;
            app.opt_mut().same_dir = false;
        }
    }
}

pub(super) fn options(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    let ext = app.ui().page == Page::Extract;
    // 表单共享控件列和说明文字基线。
    widgets::controls::form_spacing(ui);
    let gap = widgets::inspector_gap(ui.ctx().screen_rect().height(), app.quick());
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
                    TextEdit::singleline(&mut app.opt_mut().out_name)
                        .id_salt("output-name")
                        .hint_text(&name)
                        .margin(theme::FIELD_PAD)
                        .desired_width(f32::INFINITY),
                );
                if ui.painter().text_width(&name, &theme::ui(13.)) > field.rect.width() {
                    field.on_hover_text(name);
                }
            },
        );
    } else {
        let desk = app.desk_mut();
        widgets::field_pair(
            ui,
            widgets::FieldPair::Equal,
            |ui| {
                form_field(ui, p, "解压方式", "", |ui| {
                    widgets::choice(
                        ui,
                        p,
                        "route",
                        &mut desk.extraction,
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
                        &mut desk.conflict,
                        &[
                            (None, "询问我"),
                            (Some(ConflictAct::Skip), "跳过"),
                            (Some(ConflictAct::Overwrite), "覆盖已有文件"),
                        ],
                    )
                })
            },
        );
        let route = if app.desk().extraction.smart() {
            "智能解压仅在有多项内容时新建文件夹"
        } else if app.desk().extraction.creates_folder() {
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
            app.desk().conflict == Some(ConflictAct::Overwrite),
            |ui| {
                widgets::check(
                    ui,
                    p,
                    &mut app.desk_mut().remember_overwrite,
                    "以后也直接覆盖同名文件",
                );
                widgets::warning(
                    ui,
                    p,
                    if app.desk().remember_overwrite {
                        "后续解压将直接覆盖同名文件，不再询问。"
                    } else {
                        "仅本次任务直接覆盖同名文件。"
                    },
                );
            },
        );
        if app.desk().conflict != Some(ConflictAct::Overwrite) {
            app.desk_mut().remember_overwrite = false;
        }
    }
    ui.push_id("output", |ui| output_folder(app, ui, p));
    if ext {
        widgets::form_divider(ui, p);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 24.;
            ui.label(T::new("解压密码").font(theme::ui(13.)).color(p.text2));
            ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                if widgets::inline_link(ui, p, "密码库").clicked() {
                    app.pw_mut().picker = true;
                    app.ui_mut().pw_session += 1;
                }
                if let [src] = app.list().as_slice() {
                    if let Some(entry) = app.matching_archive(src) {
                        if widgets::inline_link(ui, p, "填入匹配密码")
                            .on_hover_text(entry.note)
                            .clicked()
                        {
                            app.fill_entry(entry.id, false);
                        }
                    }
                }
            });
        });
        ui.add_space(widgets::controls::LABEL_GAP - ui.spacing().item_spacing.y);
        let pw = app.pw_mut();
        widgets::password_field(ui, p, &mut pw.password, &mut pw.show_pw, "未加密时留空");
        ui.add_space(3. - ui.spacing().item_spacing.y);
        ui.horizontal_wrapped(|ui| {
            if widgets::check(ui, p, &mut app.pw_mut().save_pw, "记住密码").changed() {
                app.password_save_changed();
            }
        });
        widgets::reveal_area(ui, "save-password", app.pw().save_pw, |ui| {
            widgets::field_caption(ui, p, "密码备注（必填）");
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw_mut().save_note)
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
    if !ext && app.encryption() == Some(false) {
        ui.add_space(4. - ui.spacing().item_spacing.y);
    }
    widgets::switch_row(ui, p, &mut app.opt_mut().open_after, "完成后打开文件夹");
    if !ext {
        widgets::form_divider(ui, p);
        ui.add_space(7. - ui.spacing().item_spacing.y);
        advanced_section(app, ui, p);
    }
    if gap >= 9. {
        ui.add_space(theme::GAP_2);
    }
}
