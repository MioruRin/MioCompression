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

// Reserve a shared trailing column without stretching short controls across the page.
const CONTROL_COLUMN: f32 = 204.;
const MAIN_FORM: &str = "desk-main-settings";
pub(super) fn main_form() -> egui::UiBuilder {
    egui::UiBuilder::new().ui_stack_info(egui::UiStackInfo::default().with_tag(MAIN_FORM))
}
fn main_settings(ui: &Ui) -> bool {
    ui.stack()
        .iter()
        .any(|node| node.tags().contains(MAIN_FORM))
}
fn main_column(width: f32) -> f32 {
    (width * 0.56).clamp(CONTROL_COLUMN, 320.)
}
fn align_control(ui: &mut Ui) {
    let target = if main_settings(ui) {
        main_column(ui.max_rect().width())
    } else {
        (ui.max_rect().width() * 0.52).clamp(204., 320.)
    };
    ui.add_space((ui.available_width() - target).max(0.));
}

fn preference_row(ui: &mut Ui, p: &Pal, active: Option<usize>) -> Option<usize> {
    let labels = ["快速", "平衡", "极限"];
    let width = ui.available_width();
    let choices = |ui: &mut Ui| {
        widgets::segmented_ex(
            ui,
            p,
            "level",
            &labels,
            active.unwrap_or(usize::MAX),
            main_settings(ui).then_some(main_column(width) / 3.),
        )
    };
    // 自定义提示与档位共用固定行高，滑杆跨过预设值时不改变布局。
    if width < 276. {
        ui.horizontal(|ui| {
            field_label(ui, p, "压缩偏好");
            if active.is_none() {
                caption(ui, p, "自定义参数");
            }
        });
        return choices(ui);
    }
    ui.horizontal(|ui| {
        let title = match active {
            None if width >= 350. => "压缩偏好  ·  自定义",
            None => "自定义参数",
            Some(_) => "压缩偏好",
        };
        field_label(ui, p, title);
        align_control(ui);
        choices(ui)
    })
    .inner
}

fn formats(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut f = app.opt.format;
    ui.horizontal(|ui| {
        field_label(ui, p, "输出格式");
        align_control(ui);
        widgets::choice(
            ui,
            p,
            "format",
            &mut f,
            &[
                (Format::Zip, "ZIP   ·   通用兼容"),
                (Format::SevenZ, "7z   ·   高压缩率"),
                (Format::Csa, "CSA   ·   高速多核"),
                (Format::Tar, "TAR   ·   打包归档"),
                (Format::Sfx, "EXE   ·   自解压程序"),
                (Format::Raw, "单文件流   ·   仅一个文件"),
            ],
        );
    });
    if f != app.opt.format {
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
    if suggest_fast || matches!(f, Format::Sfx | Format::Csa) {
        ui.horizontal_wrapped(|ui| {
            if f == Format::Sfx {
                widgets::description(ui, p, "仅支持 Windows x64")
                    .on_hover_text("双击后选择位置，确认后解压。");
            }
            if f == Format::Csa {
                caption(ui, p, "需使用支持 CSA 的工具解压。");
            }
            if suggest_fast {
                widgets::description(ui, p, "文件通常已压缩，建议用");
                if widgets::inline_link(ui, p, "快速模式").clicked() {
                    preset(app, 0);
                }
            }
        });
    }
    let fixed = matches!(f, Format::Sfx | Format::Zip | Format::SevenZ);
    let active = (0..3).find(|&i| {
        let (algo, level) = profile(f, i);
        level == app.opt.level && (fixed || algo == app.opt.algo)
    });
    if let Some(i) = preference_row(ui, p, active) {
        preset(app, i);
    }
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
        if en {
            widgets::password_field(
                ui,
                p,
                &mut app.pw.comp_pw,
                &mut app.pw.comp_show_pw,
                "输入密码",
            );
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.comp_pw2)
                    .password(!app.pw.comp_show_pw)
                    .hint_text("确认密码")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );

            if f == Format::SevenZ || (f == Format::Sfx && app.opt.codec == 2 && app.opt.level > 0)
            {
                widgets::check(ui, p, &mut app.opt.head_encrypt, "同时加密文件名");
            }
            if app.pw.comp_pw != app.pw.comp_pw2 {
                ui.add(
                    egui::Label::new(T::new("两次输入的密码不一致").size(12.5).color(p.err))
                        .truncate(),
                );
            }
        }
    }
}

fn advanced_section(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut open = app.ui.prefs.advanced
        || cfg!(feature = "shot") && std::env::var_os("MIO_ADVANCED").is_some();
    let title = if matches!(app.opt.format, Format::Raw | Format::Sfx) {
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
    ui.horizontal(|ui| {
        ui.label(title).on_hover_text(if title == "压缩等级" {
            "等级越高通常压得越小，耗时和内存占用也可能增加。"
        } else {
            "提高并行度可加快处理，也会增加处理器负载和内存占用。"
        });
        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
        if main_settings(ui) {
            align_control(ui);
        }
        widgets::numeric_slider(ui, p, value, range, recommended)
    })
    .inner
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
                        let builder = if main {
                            main_form()
                        } else {
                            egui::UiBuilder::new()
                        };
                        let form = Rect::from_min_size(ui.cursor().min, vec2(width, 600.));
                        ui.scope_builder(builder.max_rect(form), |ui| {
                            let _ = preference_row(ui, &p, (level == 3).then_some(1));
                            let right = ui.max_rect().right();
                            bounds = rail(ui, &p, "压缩等级", &mut level, 1..=22, 3);
                            let tail = widgets::RAIL_VALUE_WIDTH + ui.spacing().item_spacing.x;
                            assert!((bounds.right() + tail - right).abs() <= 1.);
                            if main {
                                assert!(
                                    bounds.width() + tail <= main_column(width) + 1.,
                                    "width={width} actual={} available={}",
                                    bounds.width() + tail,
                                    ui.max_rect().width()
                                );
                            } else {
                                assert!(bounds.width() > CONTROL_COLUMN);
                            }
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

fn parameter_row(ui: &mut Ui, p: &Pal, label: &str, hint: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(T::new(label).size(13.).color(p.text2))
            .on_hover_text(hint);
        align_control(ui);
        control(ui);
    });
}

/// 使用一个选择框表达互斥的目标目录策略，输入路径或浏览会切换到自定义目录。
fn output_folder(app: &mut App, ui: &mut Ui, p: &Pal) {
    let batch = app.ui.page == Page::Extract && app.list().len() > 1;
    if app.quick {
        if batch {
            widgets::switch_row(ui, p, &mut app.desk.per_source, "使用各压缩包所在目录");
        }
        if !batch || !app.desk.per_source {
            field_label(ui, p, "保存到");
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
        parameter_row(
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
    if batch && app.desk.per_source {
        return;
    }

    let auto = !app.quick && app.opt.same_dir;
    let waiting = auto && app.list().is_empty();
    let mut value = if app.quick {
        app.taskwin.qout.clone()
    } else if waiting {
        String::new()
    } else if auto {
        app.resolve_out().display().to_string()
    } else {
        app.opt.out_dir.clone()
    };
    let original = value.clone();
    let origin = ui.id().with("previous-output");
    let hint = if waiting {
        "添加文件后自动确定目录".into()
    } else {
        app.resolve_out().display().to_string()
    };
    let state = widgets::address(ui, p, &mut value, &hint, auto, theme::ui(13.));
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
    // 表单节奏：标签→控件、控件→说明都 8，分组之间另补 group_gap() 到 16。
    ui.spacing_mut().item_spacing = egui::vec2(theme::FIELD_GAP.x, theme::GAP_2);
    ui.spacing_mut().button_padding = vec2(10., 6.);
    ui.spacing_mut().interact_size.y = theme::CONTROL_H;
    if !app.quick {
        heading(ui, if ext { "解压设置" } else { "压缩设置" });
        ui.add_space(12.);
    }
    if !ext {
        ui.push_id("compression-settings", |ui| formats(app, ui, p));
        group_gap(ui);
        ui.separator();
        parameter_row(
            ui,
            p,
            "文件名",
            "留空时使用第一项的名称，自动添加当前格式的扩展名。",
            |ui| {
                let name = app.out_file_name();
                widgets::line_edit(
                    ui,
                    p,
                    TextEdit::singleline(&mut app.opt.out_name)
                        .id_salt("output-name")
                        .hint_text(&name)
                        .margin(theme::FIELD_PAD)
                        .desired_width(f32::INFINITY),
                )
                .on_hover_text(name);
            },
        );
    } else {
        ui.horizontal(|ui| {
            field_label(ui, p, "解压方式");
            align_control(ui);
            widgets::choice(
                ui,
                p,
                "route",
                &mut app.desk.extraction,
                &[
                    (Route::Direct, "按原目录结构解压"),
                    (Route::Folders, "创建同名文件夹解压"),
                    (Route::Smart, "智能解压"),
                ],
            );
        });
        caption(
            ui,
            p,
            if app.desk.extraction.smart() {
                "单项直接解压，多项新建同名文件夹。"
            } else if app.desk.extraction.creates_folder() {
                "每个压缩包单独放入同名文件夹，重名时追加编号。"
            } else {
                "保留包内目录结构，不额外创建包名文件夹。"
            },
        );
    }
    ui.push_id("output", |ui| output_folder(app, ui, p));
    group_gap(ui);
    ui.separator();
    if ext {
        parameter_row(
            ui,
            p,
            "同名文件",
            "选择解压遇到同名文件时的处理方式。",
            |ui| {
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
            },
        );
        if app.desk.conflict == Some(ConflictAct::Overwrite) {
            widgets::check(
                ui,
                p,
                &mut app.desk.remember_overwrite,
                "以后也直接覆盖同名文件",
            );
            ui.colored_label(
                p.warn,
                if app.desk.remember_overwrite {
                    "后续解压将直接覆盖同名文件，不再询问。"
                } else {
                    "仅本次任务直接覆盖同名文件。"
                },
            );
        } else {
            app.desk.remember_overwrite = false;
        }
        group_gap(ui);
        ui.horizontal_wrapped(|ui| {
            field_label(ui, p, "解压密码");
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
            if widgets::inline_link(ui, p, "从密码库选择").clicked() {
                app.pw.picker = true;
                app.ui.dlg_t0 = Instant::now();
            }
        });
        widgets::password_field(
            ui,
            p,
            &mut app.pw.password,
            &mut app.pw.show_pw,
            "未加密可留空",
        );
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
        if app.pw.save_pw {
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.save_note)
                    .hint_text("保存备注（必填）")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );
            widgets::warning(ui, p, "密码仅做混淆，勿在共用电脑上保存。");
        }
    } else {
        ui.push_id("encrypt", |ui| encryption(app, ui, p));
    }
    widgets::switch_row(ui, p, &mut app.opt.open_after, "完成后打开文件夹");
    if !ext {
        group_gap(ui);
        ui.separator();
        advanced_section(app, ui, p);
    }
    ui.add_space(4.);
}
