//! 输出格式、压缩参数、预设和保存位置。
use super::*;
fn profile(f: Format, n: usize) -> (Algo, i32) {
    match f {
        Format::Zip => (Algo::Deflate, [1, 5, 9][n]),
        Format::SevenZ => (Algo::Xz, [1, 5, 9][n]),
        _ => [(Algo::Lz4, 0), (Algo::Zstd, 3), (Algo::Xz, 9)][n],
    }
}
fn preset(app: &mut App, n: usize) {
    let (a, l) = profile(app.opt.format, n);
    if !matches!(app.opt.format, Format::Zip | Format::SevenZ) {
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
    // 当前格式随主配置保存，离开时另存一份，避免覆盖手动预设。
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
            Some(68.),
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
        ui.add_space((ui.available_width() - 204.).max(0.));
        choices(ui)
    })
    .inner
}

fn formats(app: &mut App, ui: &mut Ui, p: &Pal) {
    let mut f = app.opt.format;
    ui.horizontal(|ui| {
        field_label(ui, p, "输出格式");
        let gap = (ui.available_width() - 204.).max(0.);
        ui.add_space(gap);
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
                (Format::Raw, "单文件流   ·   仅一个文件"),
            ],
        );
    });
    if f != app.opt.format {
        if !matches!(f, Format::Zip | Format::SevenZ)
            && (app.desk.encrypt || !app.pw.comp_pw.is_empty() || !app.pw.comp_pw2.is_empty())
        {
            app.desk.pending = Some(f);
        } else {
            switch_format(app, f);
        }
    }
    let f = app.opt.format;
    if f == Format::Csa {
        caption(ui, p, "适合本地备份。接收方需使用支持 CSA 的工具。");
    }
    if f == Format::Raw
        && (app.list().len() > 1 || app.list().first().is_some_and(|v| v.is_dir()))
        && ui.link("多项或文件夹建议使用 ZIP，点击切换").clicked()
    {
        switch_format(app, Format::Zip);
    }
    if !app.list().is_empty()
        && app.list().iter().take(40).all(|v| {
            v.extension().is_some_and(|e| {
                matches!(
                    e.to_string_lossy().to_ascii_lowercase().as_str(),
                    "mp4" | "jpeg" | "jpg" | "7z" | "zip" | "png" | "webp" | "mkv" | "mp3"
                )
            })
        })
        && !(f == Format::Tar && app.opt.algo == Algo::Store)
    {
        caption(ui, p, "这些文件通常已压缩，建议快速打包。");
        if ui.link("使用快速模式").clicked() {
            preset(app, 0);
        }
    }
    let fixed = matches!(f, Format::Zip | Format::SevenZ);
    let active = (0..3).find(|&i| {
        let (algo, level) = profile(f, i);
        level == app.opt.level && (fixed || algo == app.opt.algo)
    });
    if let Some(i) = preference_row(ui, p, active) {
        preset(app, i);
    }
    if fixed {
        let mut en = app.desk.encrypt
            || !app.pw.comp_pw.is_empty()
            || !app.pw.comp_pw2.is_empty()
            || (f == Format::SevenZ && app.opt.head_encrypt);
        if widgets::switch_row(ui, p, &mut en, "文件加密   ·   AES-256") && !en {
            clear_pw(app);
        }
        app.desk.encrypt = en;
        if en {
            let show = app.pw.comp_show_pw;
            let field = widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.comp_pw)
                    .password(!show)
                    .hint_text("输入密码")
                    .margin(egui::Margin {
                        left: 10,
                        right: 34,
                        top: 8,
                        bottom: 8,
                    })
                    .desired_width(f32::INFINITY),
            );
            widgets::reveal(
                ui,
                p,
                field.rect.with_max_x(field.rect.right() + 34.),
                &mut app.pw.comp_show_pw,
            );
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.pw.comp_pw2)
                    .password(!show)
                    .hint_text("确认密码")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );

            if f == Format::SevenZ {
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
    let id = ui.make_persistent_id("advanced-options");
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        app.ui.prefs.advanced
            || cfg!(feature = "shot") && std::env::var_os("MIO_ADVANCED").is_some(),
    );
    let mut toggle = false;
    let mut header = state.show_header(ui, |ui| {
        toggle = ui
            .add(
                egui::Label::new(T::new("高级设置").font(theme::semibold(13.)).color(p.text))
                    .sense(Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            preset_trigger(app, ui, p);
        });
    });
    if toggle {
        header.toggle();
    }
    app.ui.prefs.advanced = header.is_open();
    header.body(|ui| advanced(app, ui, p));
}

pub(super) fn clear_pw(app: &mut App) {
    app.pw.comp_pw.clear();
    app.pw.comp_pw2.clear();
    app.pw.comp_show_pw = false;
    app.opt.head_encrypt = false;
    app.desk.encrypt = false;
}
const RAIL_VALUE_WIDTH: f32 = 32.;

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
        let track_width = ui.available_width() - RAIL_VALUE_WIDTH - ui.spacing().item_spacing.x;
        let (r, hit) = ui.allocate_exact_size(
            vec2(track_width.max(22.), theme::CONTROL_H),
            Sense::click_and_drag(),
        );
        let a = r.left() + 7.;
        let b = r.right() - 7.;
        let y = r.center().y;
        let lo = range.start().to_f64();
        let span = range.end().to_f64() - lo;
        if hit.clicked() || hit.drag_started() {
            hit.request_focus();
        }
        if hit.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    hit.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                )
            });
            let step = ui.input(|i| {
                i.num_presses(egui::Key::ArrowRight) as f64
                    - i.num_presses(egui::Key::ArrowLeft) as f64
            });
            *value = N::from_f64((value.to_f64() + step).clamp(lo, lo + span));
        }
        if hit.double_clicked() {
            *value = N::from_f64(recommended.to_f64().clamp(lo, lo + span));
        } else if let Some(pos) = hit.interact_pointer_pos() {
            *value = N::from_f64(
                (lo + span * egui::remap_clamp(pos.x, a..=b, 0.0..=1.0) as f64).round(),
            );
        }
        let t = ((value.to_f64() - lo) / span.max(1.)).clamp(0., 1.) as f32;
        let c = Pos2::new(a + t * (b - a), y);
        let painter = ui.painter();
        painter.line_segment(
            [Pos2::new(a, y), Pos2::new(b, y)],
            Stroke::new(2., p.border),
        );
        painter.line_segment([Pos2::new(a, y), c], Stroke::new(2., p.accent));
        let size = if hit.hovered() || hit.dragged() {
            12.
        } else {
            10.
        };
        painter.rect_filled(
            Rect::from_center_size(c, Vec2::splat(size)),
            theme::RADIUS,
            p.accent,
        );
        if hit.has_focus() {
            painter.rect_stroke(
                r,
                theme::RADIUS as f32,
                Stroke::new(1., p.accent),
                egui::StrokeKind::Inside,
            );
        }
        hit.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "左右方向键微调，双击恢复推荐值 {}",
                recommended.to_f64()
            ));
        let (readout, _) =
            ui.allocate_exact_size(vec2(RAIL_VALUE_WIDTH, theme::CONTROL_H), Sense::hover());
        ui.painter().text(
            readout.right_center(),
            Align2::RIGHT_CENTER,
            format!("{:.0}", value.to_f64()),
            theme::semibold(13.),
            p.text,
        );
        r
    })
    .inner
}
#[test]
fn rail_keeps_position_across_presets_and_accepts_keyboard_and_double_click() {
    use egui::{Event, Key, PointerButton, RawInput};
    for (width, scale, dark) in [
        (200., 1., false),
        (220., 1.25, true),
        (300., 1.5, true),
        (420., 2., false),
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
                        ui.set_width(width);
                        let _ = preference_row(ui, &p, (level == 3).then_some(1));
                        let right = ui.max_rect().right();
                        bounds = rail(ui, &p, "压缩等级", &mut level, 1..=22, 3);
                        assert!(bounds.right() + RAIL_VALUE_WIDTH <= right + 1.);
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
        let space = ui.available_width();
        ui.add_space((space - 138.).max(0.));
        control(ui);
    });
}

fn advanced(app: &mut App, ui: &mut Ui, p: &Pal) {
    let f = app.opt.format;
    if matches!(f, Format::Zip | Format::SevenZ) {
        let methods: &[(u32, &str)] = if f == Format::Zip {
            &[(0, "Deflate"), (1, "Zstandard"), (2, "BZip2"), (3, "LZMA")]
        } else {
            &[(0, "LZMA2"), (1, "LZMA"), (2, "BZip2"), (3, "PPMd")]
        };
        parameter_row(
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
        if f == Format::SevenZ {
            widgets::switch_row(ui, p, &mut app.opt.solid, "固实压缩");
        }
        if f == Format::SevenZ && app.opt.level > 0 && app.opt.codec != 2 {
            parameter_row(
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
        }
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
        parameter_row(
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
            parameter_row(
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
    if f.has_level(app.opt.algo) {
        let recommended = match f {
            Format::Zip | Format::SevenZ => profile(f, 1).1,
            _ => app.opt.algo.default_level(),
        };
        rail(ui, p, "压缩等级", &mut app.opt.level, lo..=hi, recommended);
    }
    if f.uses_threads(app.opt.algo) && !(fixed_single_thread(f, app.opt.codec, app.opt.level)) {
        rail(
            ui,
            p,
            "工作线程",
            &mut app.opt.threads,
            1..=app.sys.hw.logical.max(1),
            app.sys.hw.physical.clamp(1, app.sys.hw.logical.max(1)),
        );
    }
    super::super::memory::show(app, ui, p);
    if f != Format::Raw {
        ui.separator();
        volume::row(ui, p, f, &mut app.vol_text, &mut app.opt.vol_mb);
    }
}

fn preset_trigger(app: &mut App, ui: &mut Ui, p: &Pal) {
    let width = ui.available_width().min(204.);
    let format = app.opt.format;
    ui.add_enabled_ui(!app.busy(), |ui| {
        widgets::show_dropdown(
            ui,
            p,
            "preset",
            width,
            "预设",
            widgets::MENU_ROW * 3. + 11.,
            |ui| {
                preset_menu(app, ui, p, format);
            },
        )
    });
}

fn preset_menu(app: &mut App, ui: &mut Ui, p: &Pal, f: Format) {
    if widgets::menu_item(ui, p, "恢复推荐值", Some(Ic::Bolt), false).clicked() {
        ui.memory_mut(|m| m.close_popup());
        preset(app, 1);
        app.opt.block_mb = 4;
        app.opt.verify = true;
        app.opt.vol_mb = 0;
        app.sync_volume();
        app.opt.solid = true;
        app.opt.dict_mb = 16;
        app.opt.threads = engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
    }
    let key = f.code();
    let can_save = !app.invalid_volume();
    let saved = app.ui.prefs.profiles.get(key).cloned();
    if saved.is_some() {
        widgets::menu_separator(ui, p);
    }
    let save = ui
        .add_enabled_ui(can_save, |ui| {
            widgets::menu_item(ui, p, "保存预设", Some(Ic::Doc), false)
        })
        .inner
        .on_hover_text("保存当前格式的参数，不包含密码和路径");
    if save.clicked() && can_save {
        ui.memory_mut(|m| m.close_popup());
        app.ui
            .prefs
            .profiles
            .insert(key.into(), parameters(&app.opt));
        app.toast(format!("已保存 {} 预设", f.label()), false);
    }
    if let Some(data) = saved {
        if widgets::menu_item(ui, p, "套用预设", Some(Ic::Play), false).clicked() {
            ui.memory_mut(|m| m.close_popup());
            if !apply_parameters(app, &data) {
                app.toast("预设无效，请重新保存", true);
            }
        }
    }
}
pub(super) fn options(app: &mut App, ui: &mut Ui, p: &Pal) {
    let ext = app.ui.page == Page::Extract;
    // 表单节奏：标签→控件、控件→说明都 8，分组之间另补 group_gap() 到 16。
    ui.spacing_mut().item_spacing = egui::vec2(theme::FIELD_GAP.x, theme::GAP_2);
    ui.spacing_mut().button_padding = vec2(10., 6.);
    ui.spacing_mut().interact_size.y = theme::CONTROL_H;
    if !app.quick && ui.ctx().screen_rect().width() >= 850. {
        ui.horizontal(|ui| {
            heading(ui, if ext { "解压设置" } else { "压缩设置" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                overline(ui, p, if ext { "02   EXTRACT" } else { "01   COMPRESS" })
            });
        });
        ui.add_space(12.);
    }
    if !ext {
        formats(app, ui, p);
        ui.add_space(theme::GAP_3);
        field_label(ui, p, "文件名");
        let name = app.out_file_name();
        widgets::line_edit(
            ui,
            p,
            TextEdit::singleline(&mut app.opt.out_name)
                .hint_text(name)
                .margin(theme::FIELD_PAD)
                .desired_width(f32::INFINITY),
        );
    } else {
        ui.horizontal(|ui| {
            field_label(ui, p, "解压方式");
            let gap = (ui.available_width() - 204.).max(0.);
            ui.add_space(gap);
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
                "只有一个顶层文件或目录时直接解压，多项时创建同名文件夹。"
            } else if app.desk.extraction.creates_folder() {
                "每个压缩包单独放入同名文件夹，重名时追加编号。"
            } else {
                "保留包内目录结构，不额外创建包名文件夹。"
            },
        );
    }
    group_gap(ui);
    field_label(ui, p, "保存到");
    let batch = ext && app.list().len() > 1;
    if batch {
        widgets::switch_row(ui, p, &mut app.desk.per_source, "使用各压缩包所在目录");
    }
    if !batch || !app.desk.per_source {
        let mut value = if app.quick {
            app.taskwin.qout.clone()
        } else if app.opt.same_dir {
            app.resolve_out().display().to_string()
        } else {
            app.opt.out_dir.clone()
        };
        let original = value.clone();
        let hint = app.resolve_out().display().to_string();
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        response.on_hover_text(if value.is_empty() { &hint } else { &value });
        let mut sk = Sk::new(ui, p, r.min, 1.);
        if sk
            .addr_field(
                egui::Rect::from_min_size(egui::pos2(0., 0.), egui::vec2(r.width(), 36.)),
                &mut value,
                &hint,
                false,
                &["浏览"],
            )
            .is_some()
        {
            app.pick(PendingPick::BrowseOut);
        }
        if value != original {
            if app.quick {
                app.taskwin.qout = value;
            } else {
                app.opt.out_dir = value;
                app.opt.same_dir = false;
            }
        }
        if !app.quick {
            let multi = app.list().len() > 1;
            widgets::switch_row(
                ui,
                p,
                &mut app.opt.same_dir,
                if multi {
                    "使用第一项所在目录"
                } else {
                    "使用源文件所在目录"
                },
            );
        }
    }
    if ext {
        group_gap(ui);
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
        let field = widgets::line_edit(
            ui,
            p,
            TextEdit::singleline(&mut app.pw.password)
                .password(!app.pw.show_pw)
                .hint_text("未加密可留空")
                .margin(egui::Margin {
                    left: 10,
                    right: 34,
                    top: 8,
                    bottom: 8,
                })
                .desired_width(f32::INFINITY),
        );
        widgets::reveal(
            ui,
            p,
            field.rect.with_max_x(field.rect.right() + 34.),
            &mut app.pw.show_pw,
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
            caption(ui, p, "密码仅做混淆，勿在共用电脑上保存。");
        }
    }
    group_gap(ui);
    widgets::switch_row(ui, p, &mut app.opt.open_after, "完成后打开文件夹");
    if let Some(why) = app.start_blocker() {
        if !(app.list().is_empty()
            || app.ui.page == Page::Compress && app.invalid_volume() && app.ui.prefs.advanced)
        {
            ui.colored_label(p.warn, why);
        }
    }
    ui.add_space(4.);
}

fn fixed_single_thread(f: Format, codec: u32, level: i32) -> bool {
    matches!(f, Format::Zip | Format::SevenZ)
        && (level == 0 || (f == Format::Zip && codec != 0) || (f == Format::SevenZ && codec == 3))
}
