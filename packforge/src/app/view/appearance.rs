use super::*;
mod picker;
pub(super) fn appearance(app: &mut App, sk: &mut Sk) -> f32 {
    use theme::Preset;
    let p = *sk.pal;
    sk.head("外观", "选择预设，或为不同页面单独配色。");
    let current = app.ui.prefs.colors.preset;
    let mut marker = None;
    for (i, (preset, name, en)) in [
        (Preset::Warm, "暖灰", "WARM GREY"),
        (Preset::Pink, "樱粉", "BLOSSOM"),
        (Preset::Mint, "薄荷", "MINT"),
    ]
    .into_iter()
    .enumerate()
    {
        let sw = theme::palette(app.ui.dark, preset);
        let x = i as f32 * 338.;
        let r = sk.rect(x, 68., 324., 80.);
        let hit = sk
            .ui
            .interact(r, egui::Id::new(("palette", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = current == preset;
        sk.fill(r, 0., sw.surface);
        sk.stroke(
            r,
            0.,
            theme::mix(
                sw.divider,
                sw.accent,
                if selected {
                    0.
                } else {
                    widgets::action_motion(&hit)
                },
            ),
            1.,
        );
        sk.text(
            x + 16.,
            92.,
            Align2::LEFT_CENTER,
            name,
            theme::semibold(17.),
            sw.text,
        );
        let caption = if r.width() < 235. {
            en.to_owned()
        } else {
            format!("MIO  /  {en}")
        };
        sk.text(
            x + 16.,
            121.,
            Align2::LEFT_CENTER,
            caption,
            theme::mono(11.),
            sw.text2,
        );
        for (j, c) in [sw.card, sw.field, sw.primary, sw.mark]
            .into_iter()
            .enumerate()
        {
            sk.fill(sk.rect(x + 151. + j as f32 * 31., 94., 30., 28.), 0., c);
        }
        if selected {
            marker = Some((
                widgets::slide_rect(sk.ui.ctx(), sk.ui.id().with("palette-frame"), i, sk.o, r),
                sw.accent,
            ));
            sk.icon(
                egui::pos2(x + 298., 108.),
                16.,
                Ic::Check,
                sw.accent,
                1.6,
                sw.surface,
            );
        }
        if hit.clicked() {
            app.ui.prefs.colors.preset = preset;
            app.ui.prefs.colors.enabled = false;
            app.retarget(sk.ui.ctx(), p, 0.20);
        }
    }
    if let Some((r, c)) = marker {
        sk.stroke(r, 0., c, 1.5);
    }
    let cy = 20.;
    let mode = if app.ui.prefs.follow_dark {
        2
    } else {
        usize::from(app.ui.dark)
    };
    let width = (sk.w(DW) - 275.).clamp(228., 294.);
    let group = Rect::from_min_size(
        Pos2::new(sk.x(DW) - width, sk.y(cy) - 17.),
        Vec2::new(width, 34.),
    );
    sk.fill(group, 0., p.card);
    let unit = (width - 28.) / 3.;
    widgets::segment_indicator(sk.ui, &p, "appearance", group, unit, 3, mode);
    for (i, (icon, label)) in [
        (Ic::Sun, "浅色"),
        (Ic::Moon, "深色"),
        (Ic::Desktop, "跟随系统"),
    ]
    .into_iter()
    .enumerate()
    {
        let cell = Rect::from_min_size(
            group.min + Vec2::new(i as f32 * unit, 0.),
            Vec2::new(if i == 2 { unit + 28. } else { unit }, 34.),
        );
        let resp = sk
            .ui
            .interact(cell, egui::Id::new(("appearance-thm", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = mode == i;
        let hover = widgets::anim_bool(sk.ui.ctx(), resp.id.with("hot"), resp.hovered(), 0.12);
        widgets::segment_surface(sk.ui, &p, &resp, on, hover);
        let fg = if on { p.accent } else { p.text2 };
        let font = if on {
            theme::semibold(13.)
        } else {
            theme::ui(13.)
        };
        let center = cell.center();
        let x = center.x - (sk.measure(label, &font) + 21.) / 2.;
        widgets::icon(
            sk.ui.painter(),
            Pos2::new(x + 7., center.y),
            14.,
            icon,
            fg,
            1.5,
            p.card,
        );
        sk.painter().text(
            Pos2::new(x + 21., center.y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
        if resp.clicked() && !on {
            app.ui.prefs.follow_dark = i == 2;
            if i == 2 {
                if let Some(dark) = app.ui.sys_dark {
                    app.fade_to(dark, sk.ui.ctx());
                }
            } else {
                app.ui.prefs.dark = i == 1;
                app.fade_to(i == 1, sk.ui.ctx());
            }
        }
    }
    let top = 166.;
    let enabled = app.ui.prefs.colors.enabled;
    let short = sk.w(DW) < 800.;
    let h = if !enabled {
        64.
    } else if short {
        570.
    } else {
        400.
    };
    sk.fill(sk.rect(0., top, DW, h), theme::RADIUS as f32, p.section());
    sk.text(
        PAD_X,
        top + 32.,
        Align2::LEFT_CENTER,
        "自定义配色",
        theme::semibold(16.),
        p.text,
    );
    let switch = sk.rect(DW - PAD_X - 110., top + 12., 110., 40.);
    let resp = sk
        .ui
        .interact(switch, egui::Id::new("colors-toggle"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    widgets::paint_switch(
        &sk.painter(),
        switch.right_center() - egui::vec2(16., 0.),
        &p,
        widgets::motion(sk.ui.ctx(), resp.id.with("switch"), enabled, 0.16),
    );
    if resp.clicked() {
        app.ui.prefs.colors.enabled = !enabled;
        app.retarget(sk.ui.ctx(), p, 0.16);
    }
    if enabled {
        custom(app, sk, top, short);
    }
    top + h + TAIL_DY
}

fn custom(app: &mut App, sk: &mut Sk, top: f32, short: bool) {
    let p = *sk.pal;
    let dark = app.ui.dark;
    let id = egui::Id::new("palette-scope");
    let mut index = sk.ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    sk.hair(PAD_X, top + 60., DW - PAD_X * 2.);
    let w = (DW - 2. * PAD_X) / theme::SCOPES.len() as f32;
    let active = index;
    for (i, (_, name)) in theme::SCOPES.iter().enumerate() {
        let r = sk.rect(PAD_X + i as f32 * w, top + 70., w, 34.);
        let hit = sk
            .ui
            .interact(r, id.with(i), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.clicked() {
            index = i;
            sk.ui.data_mut(|d| d.insert_temp(id, i));
        }
        let on = i == active;
        let c = theme::mix(
            p.text2,
            p.accent,
            if on { 1. } else { widgets::action_motion(&hit) },
        );
        let text = sk.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *name,
            if on {
                theme::semibold(13.)
            } else {
                theme::ui(13.)
            },
            c,
        );
        if on {
            let line = Rect::from_min_size(
                Pos2::new(text.left(), r.bottom() - 1.),
                Vec2::new(text.width(), 2.),
            );
            widgets::sliding_line(sk.ui, id, i, sk.o, line, p.mark);
        } else if hit.has_focus() {
            sk.painter()
                .hline(text.x_range(), r.bottom(), Stroke::new(2., c));
        }
    }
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
        theme::ui(12.5),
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
        let pos = area.min + egui::vec2((i % 2) as f32 * (width + 18.), (i / 2) as f32 * 89.);
        sk.painter()
            .text(pos, Align2::LEFT_TOP, name, theme::semibold(13.), p.text);
        let rect = Rect::from_min_size(pos + egui::vec2(0., 24.), egui::vec2(width, 36.));
        let uid = id.with((&key, i));
        sk.ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(uid)
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().interact_size = egui::vec2(32., 30.);
                restore_inheritance |= picker::swatch(ui, &p, uid, name, &mut values[i], local);
                let mut draft = ui
                    .data(|d| d.get_temp::<String>(uid))
                    .unwrap_or_else(|| format!("#{}", theme::hex(values[i])));
                let field = widgets::line_edit(
                    ui,
                    &p,
                    egui::TextEdit::singleline(&mut draft)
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
    sample(sk, preview, &colors.resolve(dark, scope));
    sk.text(
        PAD_X,
        top + if short { 537. } else { 369. },
        Align2::LEFT_CENTER,
        "文字与底线自动匹配，成功、警告和错误色保持独立。",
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
        egui::StrokeKind::Inside,
    );
    for (i, s) in ["压缩文件", "Photos", "Spring.zip", "Notes.txt"]
        .into_iter()
        .enumerate()
    {
        let pos = r.min + egui::vec2(14., 23. + i as f32 * 37.);
        if i == 2 {
            let row = Rect::from_min_size(
                pos - egui::vec2(6., 15.),
                egui::vec2(side.width() - 16., 30.),
            );
            paint.rect_filled(row, crate::theme::RADIUS, p.sel);
            paint.rect_filled(row.with_max_x(row.left() + 3.), 0, p.mark);
        }
        paint.text(
            pos,
            Align2::LEFT_CENTER,
            s,
            if i == 0 {
                theme::semibold(14.)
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
        field.left_center() + egui::vec2(9., 0.),
        Align2::LEFT_CENTER,
        "Spring.zip",
        theme::ui(13.),
        p.text,
    );
    paint.hline(field.x_range(), field.bottom(), Stroke::new(1., p.field));
    let center = side.left_top() + egui::vec2(0., 80.);
    paint.text(
        center,
        Align2::LEFT_CENTER,
        "使用源目录",
        theme::ui(12.),
        ink,
    );
    widgets::paint_switch(&paint, egui::pos2(side.right() - 15., center.y), p, 1.);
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
