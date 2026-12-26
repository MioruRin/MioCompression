use super::*;
mod picker;

/// 缩略图与工作区共用色板。跟随系统的图标同时显示两种明暗。
fn thumbnail(paint: &mioui::Painter, area: Rect, mode: usize) {
    let unit = area.width() / 136.;
    let box_at = |x, y, w, h| {
        Rect::from_min_size(area.min + mioui::vec2(x, y) * unit, Vec2::new(w, h) * unit)
    };
    for dark in [false, true] {
        if mode != 2 && dark != (mode == 1) {
            continue;
        }
        let p = theme::pal(dark);
        let clip = match (mode, dark) {
            (2, false) => area.with_max_x(area.center().x),
            (2, true) => area.with_min_x(area.center().x),
            _ => area,
        };
        let paint = paint.with_clip_rect(clip.intersect(paint.clip_rect()));
        let draw = |x, y, w, h, c| {
            paint.rect_filled(box_at(x, y, w, h), 2, c);
        };
        paint.rect_filled(area, 6, p.sidebar);
        draw(6., 5., 6., 6., mioui::Color32::from_rgb(244, 169, 163));
        draw(15., 7., 16., 2., p.text2);
        draw(102., 5., 15., 5., p.card);
        for i in 0..3 {
            draw(120. + i as f32 * 4., 7., 2., 2., p.text3);
        }
        draw(28., 15., 105., 64., p.bg);
        draw(4., 18., 20., 8., p.card);
        for (i, y) in [21., 31., 44., 54.].into_iter().enumerate() {
            draw(7., y, 3., 3., p.text2);
            draw(12., y + 0.5, 9., 2., if i == 0 { p.text } else { p.text3 });
        }
        draw(34., 21., 19., 3., p.text);
        draw(92., 16., 40., 51., p.surface);
        draw(96., 21., 16., 3., p.text2);
        draw(96., 29., 11., 6., p.card);
        draw(109., 29., 19., 6., p.border);
        draw(116., 30., 5., 4., p.card);
        draw(96., 39., 32., 6., p.card);
        draw(99., 41., 12., 1.5, p.text3);
        draw(96., 48., 32., 6., p.card);
        draw(121., 58., 7., 4., p.primary);
        draw(96., 70., 32., 6., p.primary);
        draw(34., 72., 19., 2., p.border);
        widgets::object(
            &paint,
            &p,
            box_at(51., 34., 17., 17.).center(),
            18. * unit,
            Ic::Folder,
        );
        draw(49., 55., 21., 2., p.text2);
        draw(45., 60., 14., 5., p.primary);
        draw(61., 60., 14., 5., p.card_alt);
        paint.rect_stroke(
            area,
            6,
            Stroke::new(1., p.border),
            mioui::StrokeKind::Inside,
        );
    }
}

fn preview_card(
    sk: &mut Sk,
    r: Rect,
    name: &str,
    active: bool,
    enabled: bool,
    draw: impl FnOnce(&mioui::Painter, Rect),
) -> bool {
    let p = *sk.pal;
    let response = sk
        .ui
        .interact(
            r,
            sk.ui.id().with(("preview-card", name)),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_cursor(if enabled {
            mioui::CursorIcon::PointingHand
        } else {
            mioui::CursorIcon::Default
        });
    response.widget_info(|| {
        mioui::WidgetInfo::selected(
            mioui::WidgetType::RadioButton,
            response.enabled(),
            active,
            name,
        )
    });
    let paint = sk.painter();
    let face = r.with_max_y(r.bottom() - 34.);
    widgets::Feedback::for_response(&response, active).paint(
        &paint,
        &p,
        face,
        widgets::SurfaceRole::Preview,
    );
    draw(&paint, face);
    paint.text(
        face.center_bottom() + mioui::vec2(0., 19.),
        Align2::CENTER_CENTER,
        name,
        if active {
            theme::semibold(13.)
        } else {
            theme::ui(13.)
        },
        if active { p.text } else { p.text2 },
    );
    enabled && response.clicked()
}

fn mode_cards(app: &mut App, sk: &mut Sk) {
    let p = *sk.pal;
    let current = if app.ui.prefs.follow_dark {
        2
    } else {
        usize::from(app.ui.dark)
    };
    for (i, name) in ["浅色", "深色", "跟随系统"].into_iter().enumerate() {
        let r = sk.rect(i as f32 * 338., 46., 324., 134.);
        let active = i == current;
        let clicked = preview_card(sk, r, name, active, true, |paint, face| {
            let width = (r.width() * 0.68).clamp(90., 126.);
            let thumb = Rect::from_center_size(face.center(), Vec2::new(width, width * 82. / 136.));
            paint.add(
                mioui::Shadow {
                    offset: [0, 3],
                    blur: 8,
                    spread: 0,
                    color: theme::alpha(p.shadow, if p.dark { 65 } else { 24 }),
                }
                .as_shape(thumb, 6),
            );
            thumbnail(paint, thumb, i);
        });
        if clicked && !active {
            app.ui.prefs.follow_dark = i == 2;
            let dark = if i == 2 {
                app.ui.sys_dark = crate::syscolor::dark().or(app.ui.sys_dark);
                app.ui.sys_dark.unwrap_or(app.ui.dark)
            } else {
                app.ui.prefs.dark = i == 1;
                i == 1
            };
            app.fade_to(dark, sk.ui.ctx());
        }
    }
}

fn archive_cards(app: &mut App, sk: &mut Sk, top: f32) {
    use crate::icons::Family;
    let busy = app.ui.assoc_job.is_some() || !app.ui.assoc_queue.is_empty();
    let active = app.ui.pending_icons.unwrap_or(app.ui.prefs.file_icons);
    let p = *sk.pal;
    sk.text(
        0.,
        top + 16.,
        Align2::LEFT_CENTER,
        "归档文件图标",
        theme::semibold(16.),
        p.text,
    );
    sk.text(
        DW,
        top + 16.,
        Align2::RIGHT_CENTER,
        if app.ui.pending_icons.is_some() {
            "正在更新图标…"
        } else {
            "用于 Windows 中已关联的文件"
        },
        theme::ui(12.),
        p.text3,
    );
    let width = (DW - 3. * 14.) / 4.;
    for (i, family) in Family::ALL.into_iter().enumerate() {
        let r = sk.rect(i as f32 * (width + 14.), top + 44., width, 116.);
        let ctx = sk.ui.ctx().clone();
        let clicked = preview_card(
            sk,
            r,
            family.label(),
            active == family,
            !busy,
            |paint, face| {
                let size = ((face.width() - 28.) / 3.).clamp(34., 50.);
                for (index, ext) in ["zip", "7z", "rar"].into_iter().enumerate() {
                    let key = mioui::Id::new(("archive-icon", family, ext));
                    let texture = ctx
                        .data(|d| d.get_temp::<mioui::TextureHandle>(key))
                        .or_else(|| {
                            let png = family.png(ext, 96)?;
                            let data = image::load_from_memory(png).ok()?.into_rgba8();
                            let img = mioui::ColorImage::from_rgba_unmultiplied([96, 96], &data);
                            let tex = ctx.load_texture(
                                format!("{}-{ext}", family.key()),
                                img,
                                mioui::TextureOptions::LINEAR,
                            );
                            ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
                            Some(tex)
                        });
                    if let Some(tex) = texture {
                        let center =
                            face.center() + mioui::vec2((index as f32 - 1.) * (size + 3.), 0.);
                        paint.image(
                            tex.id(),
                            Rect::from_center_size(center, Vec2::splat(size)),
                            Rect::from_min_max(Pos2::ZERO, mioui::pos2(1., 1.)),
                            mioui::Color32::WHITE,
                        );
                    }
                }
            },
        );
        if clicked {
            app.queue_assoc(crate::assoc::Op::FileIcons(family));
            ctx.request_repaint();
        }
    }
}

fn toggle_row(
    sk: &mut Sk,
    top: f32,
    label: &str,
    note: &str,
    on: bool,
    swatch: Option<mioui::Color32>,
) -> bool {
    let p = sk.pal;
    let r = sk.rect(0., top, DW, 64.);
    let ic = match label {
        "界面动效" => Ic::Bolt,
        "自定义配色" => Ic::Palette,
        _ => Ic::Desktop,
    };
    widgets::preference(
        sk.ui,
        p,
        r,
        widgets::Preference {
            icon: ic,
            label,
            note: Some((note, p.text3)),
            on,
            swatch,
        },
    )
}

pub(super) fn appearance(app: &mut App, sk: &mut Sk) -> f32 {
    let p = *sk.pal;
    sk.text(
        0.,
        16.,
        Align2::LEFT_CENTER,
        "主题模式",
        theme::semibold(16.),
        p.text,
    );
    mode_cards(app, sk);
    let accent = app.ui.prefs.colors.system_accent;
    let enabled = app.ui.prefs.colors.enabled;
    let short = sk.w(DW) < 808.;
    let phase = widgets::motion(
        sk.ui.ctx(),
        sk.ui.id().with("custom-colors"),
        enabled,
        widgets::Motion::Expand,
    );
    let h = 64. + phase * if short { 516. } else { 346. };
    archive_cards(app, sk, 194.);
    let material_top = 372.;
    let start = material_top + 64.;
    let top = start + 128.;
    let group = sk.rect(0., material_top, DW, 192. + h);
    widgets::rule(sk.ui, &p, group.left(), group.right(), group.top());
    for y in [start, start + 64., top] {
        widgets::preference_divider(sk.ui, &p, sk.rect(0., y, DW, 64.));
    }
    let materials = crate::material::WindowMaterial::ALL;
    if let Some(index) = widgets::preference_choice(
        sk.ui,
        &p,
        sk.rect(0., material_top, DW, 64.),
        "window-material",
        widgets::ChoicePreference {
            icon: Ic::Layers,
            label: "窗口材质",
            note: app.ui.backdrop.note(),
            options: &["纯色", "Mica", "Mica Alt"],
            selected: materials
                .iter()
                .position(|m| *m == app.ui.prefs.window_material)
                .unwrap_or_default(),
        },
    ) {
        app.ui.prefs.window_material = materials[index];
        sk.ui.ctx().request_repaint();
    }
    let enabled_motion = app.ui.prefs.animations;
    if toggle_row(
        sk,
        start + 64.,
        "界面动效",
        "遵循 Windows 动画设置",
        enabled_motion,
        None,
    ) {
        app.ui.prefs.animations = !enabled_motion;
        sk.ui.ctx().request_repaint();
    }
    let hint = if app.ui.sys_accent.is_none() {
        "暂时无法读取系统颜色，使用当前配色"
    } else if enabled {
        "开启后，系统强调色优先用于主按钮、开关与选中标记"
    } else {
        "主按钮、开关和选中标记跟随系统颜色"
    };
    if toggle_row(
        sk,
        start,
        "使用 Windows 强调色",
        hint,
        accent,
        app.ui.sys_accent,
    ) {
        app.begin_theme_change(sk.ui.ctx());
        app.ui.sys_accent = crate::syscolor::accent().or(app.ui.sys_accent);
        app.ui.prefs.colors.system_accent = !accent;
    }
    let changed = toggle_row(
        sk,
        top,
        "自定义配色",
        "按页面调整颜色，浅色与深色分别保存",
        enabled,
        None,
    );
    if changed {
        app.begin_theme_change(sk.ui.ctx());
        app.ui.prefs.colors.enabled = !enabled;
    }
    if phase > 0. {
        let r = sk.rect(0., top + 64., DW, h - 64.);
        sk.fill(r, theme::PANEL_RADIUS as f32, p.section());
        let mut child = sk.ui.new_child(
            mioui::UiBuilder::new()
                .id_salt("palette-editor")
                .max_rect(r),
        );
        child.shrink_clip_rect(r);
        child.multiply_opacity(phase);
        if !enabled {
            child.disable();
        }
        custom(
            app,
            &mut Sk::new(&mut child, sk.pal, sk.o, sk.k),
            top + 8.,
            short,
        );
    }
    let target = sk.rect(
        0.,
        top,
        DW,
        (h + 10.).min(sk.ui.clip_rect().height().max(1.) - 1.),
    );
    widgets::follow_reveal(
        sk.ui,
        sk.ui.id().with("custom-colors"),
        changed && !enabled,
        app.ui.prefs.colors.enabled,
        phase,
        target,
    );
    top + h + TAIL_DY
}
fn custom(app: &mut App, sk: &mut Sk, top: f32, short: bool) {
    let p = *sk.pal;
    let dark = app.ui.dark;
    let id = mioui::Id::new("palette-scope");
    let mut index = sk.ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    let strip = sk.rect(PAD_X, top + 70., DW - PAD_X * 2., 34.);
    let mut tabs = widgets::pane(sk.ui, "palette-scopes", strip);
    if strip.width() < 626. {
        let mut next = index;
        let scopes: Vec<_> = theme::SCOPES
            .iter()
            .enumerate()
            .map(|(i, (_, label))| (i, *label))
            .collect();
        widgets::choice(&mut tabs, &p, "scope", &mut next, &scopes);
        index = next;
    } else {
        let labels: Vec<_> = theme::SCOPES.iter().map(|(_, label)| *label).collect();
        if let Some(next) = widgets::page_tabs(&mut tabs, &p, "scope-tabs", &labels, index, None) {
            index = next;
        }
    }
    sk.ui.data_mut(|d| d.insert_temp(id, index));
    let scope = theme::SCOPES[index].0;
    let key = theme::scope_key(dark, scope);
    let colors = &mut app.ui.prefs.colors;
    let local = colors.overrides.contains_key(&key);
    let mode = if dark { "深色" } else { "浅色" };
    let note = if index == 0 {
        "未单独设置的页面将沿用这组颜色"
    } else if local {
        "当前页面已单独配色"
    } else {
        "沿用全局配色，修改后仅此页生效"
    };
    sk.text(
        PAD_X,
        top + 130.,
        Align2::LEFT_CENTER,
        format!("{mode}  ·  {note}"),
        theme::ui(12.),
        p.text2,
    );
    if sk
        .text_action(
            sk.rect(DW - PAD_X - 160., top + 113., 160., 34.),
            id.with("reset"),
            if index == 0 {
                "恢复预设"
            } else {
                "恢复全局配色"
            },
            local,
        )
        .clicked()
    {
        colors.overrides.remove(&key);
    }
    let sw = colors.resolve(dark, scope);
    let mut values = [sw.bg, sw.sidebar, sw.primary, sw.mark];
    let initial = values;
    let mut restore_inheritance = false;
    let area = sk.rect(
        PAD_X,
        top + 160.,
        if short { DW - PAD_X * 2. } else { 443. },
        170.,
    );
    let width = (area.width() - 18.) / 2.;
    for (i, name) in ["页面背景", "侧栏背景", "主按钮", "开关与标记"]
        .into_iter()
        .enumerate()
    {
        let pos = area.min + mioui::vec2((i % 2) as f32 * (width + 18.), (i / 2) as f32 * 89.);
        sk.painter()
            .text(pos, Align2::LEFT_TOP, name, theme::semibold(13.), p.text);
        let rect = Rect::from_min_size(pos + mioui::vec2(0., 24.), mioui::vec2(width, 36.));
        let uid = id.with((&key, i));
        sk.ui.scope_builder(
            mioui::UiBuilder::new()
                .id_salt(uid)
                .max_rect(rect)
                .layout(mioui::Layout::left_to_right(mioui::Align::Center)),
            |ui| {
                ui.spacing_mut().interact_size = mioui::vec2(32., 30.);
                restore_inheritance |= picker::swatch(ui, &p, uid, name, &mut values[i], local);
                let mut draft = ui
                    .data(|d| d.get_temp::<String>(uid))
                    .unwrap_or_else(|| format!("#{}", theme::hex(values[i])));
                let field = widgets::line_edit(
                    ui,
                    &p,
                    mioui::TextEdit::singleline(&mut draft)
                        .id(uid.with("hex"))
                        .margin(theme::FIELD_PAD)
                        .desired_width((ui.available_width() - 20.).min(114.)),
                );
                if field.changed() {
                    if let Some(c) = theme::parse_hex(&draft) {
                        values[i] = c;
                    }
                }
                if field.has_focus() {
                    if theme::parse_hex(&draft).is_none() {
                        widgets::field_error(ui, &p, field.interact_rect);
                    }
                    ui.data_mut(|d| d.insert_temp(uid, draft));
                } else {
                    ui.data_mut(|d| d.remove::<String>(uid));
                }
            },
        );
    }
    if restore_inheritance {
        colors.overrides.remove(&key);
    } else if values != initial {
        colors.overrides.insert(key, values);
    }
    let preview = if short {
        sk.rect(PAD_X, top + 333., DW - PAD_X * 2., 170.)
    } else {
        sk.rect(500., top + 157., DW - 500. - PAD_X, 183.)
    };
    sample(
        sk,
        preview,
        &colors.effective(dark, scope, app.ui.sys_accent),
    );
    sk.text(
        PAD_X,
        top + if short { 537. } else { 369. },
        Align2::LEFT_CENTER,
        if colors.system_accent {
            "当前使用系统强调色。关闭后恢复自定义按钮和标记颜色。"
        } else {
            "文字颜色自动适配背景，状态色保持独立。"
        },
        theme::ui(12.),
        p.text3,
    );
}

fn sample(sk: &Sk, r: Rect, p: &Pal) {
    let paint = sk.painter().with_clip_rect(r);
    let side = r.with_min_x(r.center().x);
    paint.rect_filled(r, crate::theme::RADIUS, p.bg);
    paint.rect_filled(side, crate::theme::RADIUS, p.sidebar);
    paint.rect_stroke(
        r,
        crate::theme::RADIUS,
        Stroke::new(1., p.divider),
        mioui::StrokeKind::Inside,
    );
    for (i, s) in ["压缩文件", "Photos", "Spring.zip", "Notes.txt"]
        .into_iter()
        .enumerate()
    {
        let pos = r.min + mioui::vec2(14., 23. + i as f32 * 37.);
        if i == 2 {
            let row = Rect::from_min_size(
                pos - mioui::vec2(6., 15.),
                mioui::vec2(side.width() - 16., 30.),
            );
            paint.rect_filled(row, crate::theme::RADIUS, p.sel);
            paint.rect_filled(row.with_max_x(row.left() + 3.), 0, p.mark);
        }
        paint.text(
            pos,
            Align2::LEFT_CENTER,
            s,
            if i == 0 {
                theme::semibold(13.)
            } else {
                theme::ui(13.)
            },
            p.text,
        );
    }
    let side = side.shrink(12.);
    let ink = theme::contrast_ink(p.sidebar);
    paint.text(side.min, Align2::LEFT_TOP, "文件名", theme::ui(13.), ink);
    let field = side
        .with_min_y(side.top() + 23.)
        .with_max_y(side.top() + 54.);
    paint.rect_filled(field, crate::theme::RADIUS, p.card);
    paint.text(
        field.left_center() + mioui::vec2(9., 0.),
        Align2::LEFT_CENTER,
        "Spring.zip",
        theme::ui(13.),
        p.text,
    );
    paint.hline(field.x_range(), field.bottom(), Stroke::new(1., p.field));
    let center = side.left_top() + mioui::vec2(0., 80.);
    paint.text(
        center,
        Align2::LEFT_CENTER,
        "使用源目录",
        theme::ui(12.),
        ink,
    );
    widgets::paint_switch(&paint, mioui::pos2(side.right() - 15., center.y), p, 1.);
    let btn = side.with_min_y(side.bottom() - 33.);
    paint.rect_filled(btn, crate::theme::RADIUS, p.primary);
    paint.text(
        btn.center(),
        Align2::CENTER_CENTER,
        "开始压缩",
        theme::semibold(13.),
        p.primary_ink,
    );
}
