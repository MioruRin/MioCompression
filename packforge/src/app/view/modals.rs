//! 弹窗

use super::*;

/// 统一模态外壳。`body` 的坐标原点 = 卡片内容区左上角（已扣掉 20 内边距）。
///
/// 点遮罩 = **完全忽略**：不关弹窗，也不当作任何一种选择。弹窗要么等用户点按钮，
/// 要么（能取消的那几种）按 Esc 关掉。遮罩只负责吞掉点击，底下的页面不该被误触。
pub(super) fn modal<R>(
    ctx: &egui::Context,
    p: &Pal,
    id: &str,
    size: Vec2,
    t0: Option<Instant>,
    body: impl FnOnce(&mut Sk) -> R,
) -> R {
    let screen = ctx.screen_rect();
    let dt = t0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(1.0);
    let t = if widgets::noanim() {
        1.0
    } else {
        (dt / 0.16).clamp(0.0, 1.0)
    };
    let a = t * t * (3.0 - 2.0 * t);
    // 淡入是时间驱动的，得自己催帧，不然一帧之后就停在半透明上
    if a < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    let lift = (1.0 - a) * 5.0;

    let mut ui = overlay_ui(ctx, id, screen);
    ui.set_opacity(a);
    // 遮罩吞掉点击：底下的页面不该被误触
    let _veil = ui.allocate_rect(screen, Sense::click());
    let card = Rect::from_center_size(screen.center() + Vec2::new(0.0, lift), size);
    widgets::paint_dialog(&ui, p, card);

    let inner = card.shrink(20.0);
    let out = {
        let mut sk = Sk::new(&mut ui, p, inner.min, 1.0);
        body(&mut sk)
    };

    out
}

pub(super) fn pw_add_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut ed) = app.pw.pw_edit.take() else {
        return;
    };
    let mut save = false;
    let mut close = false;
    modal(
        ctx,
        p,
        "pw_add",
        Vec2::new(420.0, 296.0),
        Some(app.ui.dlg_t0),
        |sk| {
            let title = if ed.original.is_some() {
                "编辑密码"
            } else {
                "添加密码"
            };
            sk.text(
                0.0,
                11.0,
                Align2::LEFT_CENTER,
                title,
                theme::semibold(16.0),
                p.text,
            );
            sk.text(
                0.0,
                44.0,
                Align2::LEFT_CENTER,
                "备注用于在密码库里认出这条密码，必填。",
                theme::ui(12.0),
                p.text3,
            );

            sk.text(
                0.0,
                70.0,
                Align2::LEFT_CENTER,
                "密码",
                theme::ui(11.0),
                p.text3,
            );
            let fr = sk.rect(0.0, 82.0, 380.0, 34.0);
            sk.fill(fr, theme::RADIUS as f32, p.card_alt);
            sk.stroke(fr, theme::RADIUS as f32, p.border, 1.0);
            let mut te = egui::TextEdit::singleline(&mut ed.pw)
                .frame(false)
                .font(theme::ui(13.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(0));
            if !ed.reveal {
                te = te.password(true);
            }
            sk.ui.put(
                fr.shrink2(Vec2::new(10.0, 6.0))
                    .with_max_x(fr.right() - 34.),
                te,
            );
            widgets::reveal(sk.ui, p, fr, &mut ed.reveal);

            sk.text(
                0.0,
                128.0,
                Align2::LEFT_CENTER,
                "备注（必填）",
                theme::ui(11.0),
                p.text3,
            );
            let nr = sk.rect(0.0, 140.0, 380.0, 34.0);
            sk.fill(nr, theme::RADIUS as f32, p.card_alt);
            sk.stroke(nr, theme::RADIUS as f32, p.border, 1.0);
            let nte = egui::TextEdit::singleline(&mut ed.note)
                .frame(false)
                .font(theme::ui(13.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(0))
                .hint_text(
                    egui::RichText::new("例如：客户 A 的季度备份")
                        .color(p.text3)
                        .font(theme::ui(12.0)),
                );
            sk.ui.put(nr.shrink2(Vec2::new(10.0, 6.0)), nte);

            if let Some(e) = &ed.error {
                widgets::icon(
                    &sk.painter(),
                    Pos2::new(sk.x(7.0), sk.y(194.0)),
                    13.0,
                    Ic::Warn,
                    p.err,
                    1.8,
                    p.card,
                );
                sk.text(
                    20.0,
                    194.0,
                    Align2::LEFT_CENTER,
                    e.clone(),
                    theme::ui(12.0),
                    p.err,
                );
            }

            // 底栏按钮统一靠右：主键贴卡片右缘（内容区宽 380），次键在它左边
            if sk
                .mbtn(sk.rect(172.0, 224.0, 76.0, 32.0), "取消", None, false)
                .clicked()
            {
                close = true;
            }
            if sk
                .mbtn(
                    sk.rect(264.0, 224.0, 116.0, 32.0),
                    "保存",
                    Some(Ic::Check),
                    true,
                )
                .clicked()
            {
                save = true;
            }
        },
    );

    if save {
        match app.pw.vault.upsert(ed.original.as_ref(), &ed.pw, &ed.note) {
            Ok(()) => {
                app.pw.vault_reveal = None;
                app.toast("密码已保存", false);
                close = true;
            }
            Err(e) => ed.error = Some(e),
        }
    }
    app.pw.pw_edit = if close { None } else { Some(ed) };
}

/// 解压时被加密拦下：就地补输密码，确认后原样重跑。
///
/// 这是「任务卡住等拍板」，画在**任务窗口**的 ctx 里（见 `task_modals`），
/// 不跟着主窗口走——用户的眼睛在任务窗口上。
pub(super) fn pw_ask_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut ask) = app.pw.pw_ask.take() else {
        return;
    };
    let vault = picker_entries(app);
    let list_h = vault.len().min(4) as f32 * ROW_H;
    let dialog_id = app.ui.dlg_t0;
    let layout_state = (ask.pick, ask.save);
    let btn_y = if !ask.pick {
        if ask.save {
            230.0
        } else {
            186.0
        }
    } else if vault.is_empty() {
        220.0
    } else {
        172.0 + list_h + 16.0
    };
    let mut go = false;
    let mut close = false;
    modal(
        ctx,
        p,
        "pw_ask",
        Vec2::new(420.0, btn_y + 72.0),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(
                0.0,
                11.0,
                Align2::LEFT_CENTER,
                "这个压缩包需要密码",
                theme::semibold(16.0),
                p.text,
            );
            sk.text(
                0.0,
                43.0,
                Align2::LEFT_CENTER,
                sk.ellipsis(
                    ask.retry
                        .as_ref()
                        .map(|r| r.name.as_str())
                        .unwrap_or("输入后会接着解压。"),
                    &theme::ui(12.0),
                    380.,
                ),
                theme::ui(12.0),
                p.text3,
            );

            // 收窄 84：右边给「密码库」。解压到一半才要密码时，用户十有八九
            // 是存过这条的，不该逼他切回主窗口翻一遍。
            let fr = sk.rect(0.0, 68.0, 296.0, 34.0);
            sk.fill(fr, theme::RADIUS as f32, p.card_alt);
            sk.stroke(fr, theme::RADIUS as f32, p.border, 1.0);
            let mut te = egui::TextEdit::singleline(&mut ask.pw)
                .id(egui::Id::new("pw_ask_field"))
                .frame(false)
                .font(theme::mono(13.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(0))
                .hint_text(
                    egui::RichText::new("输入密码")
                        .color(p.text3)
                        .font(theme::ui(12.0)),
                );
            if !ask.reveal {
                te = te.password(true);
            }
            let resp = sk.ui.put(
                fr.shrink2(Vec2::new(10.0, 6.0))
                    .with_max_x(fr.right() - 34.),
                te,
            );
            widgets::reveal(sk.ui, p, fr, &mut ask.reveal);
            if ask.focus {
                resp.request_focus();
                ask.focus = false;
            }
            if sk
                .mbtn(
                    sk.rect(304.0, 68.0, 76.0, 34.0),
                    "密码库",
                    Some(Ic::Key),
                    ask.pick,
                )
                .clicked()
            {
                ask.pick = !ask.pick;
                // 展开常用密码列表时先把「存入」关掉，两者的输入区不抢位置
                if ask.pick {
                    ask.save = false;
                }
            }

            let row = sk.rect(0., 111., 180., 26.);
            if sk
                .ui
                .scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
                    widgets::check(ui, p, &mut ask.save, "存入常用密码库")
                })
                .inner
                .changed()
            {
                // 勾选保存后收起密码库列表，给备注输入腾位置
                if ask.save {
                    ask.pick = false;
                }
            }

            if layout_state != (ask.pick, ask.save) {
                sk.ui.ctx().request_discard("Resize password prompt");
                return;
            }
            if ask.save {
                sk.text(
                    0.0,
                    144.0,
                    Align2::LEFT_CENTER,
                    "备注（必填）",
                    theme::ui(11.0),
                    p.text3,
                );
                let nr = sk.rect(0.0, 156.0, 380.0, 34.0);
                sk.fill(nr, theme::RADIUS as f32, p.card_alt);
                sk.stroke(nr, theme::RADIUS as f32, p.border, 1.0);
                let nte = egui::TextEdit::singleline(&mut ask.note)
                    .id(egui::Id::new("pw_ask_note"))
                    .frame(false)
                    .font(theme::ui(13.0))
                    .text_color(p.text)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::same(0))
                    .hint_text(
                        egui::RichText::new("例如：客户 A 的季度备份")
                            .color(p.text3)
                            .font(theme::ui(12.0)),
                    );
                sk.ui.put(nr.shrink2(Vec2::new(10.0, 6.0)), nte);
            }

            // 出错原因：保存备注时下移一行，避免压住输入框
            let err_y = if ask.save { 200.0 } else { 158.0 };
            if let Some(e) = &ask.error {
                if !ask.pick {
                    widgets::icon(
                        &sk.painter(),
                        Pos2::new(sk.x(7.0), sk.y(err_y)),
                        13.0,
                        Ic::Warn,
                        p.err,
                        1.8,
                        p.card,
                    );
                    sk.text(
                        20.0,
                        err_y,
                        Align2::LEFT_CENTER,
                        e.clone(),
                        theme::ui(12.0),
                        p.err,
                    );
                } else {
                    sk.text(
                        380.0,
                        158.0,
                        Align2::RIGHT_CENTER,
                        e.clone(),
                        theme::ui(12.0),
                        p.err,
                    );
                }
            }

            if sk
                .mbtn(sk.rect(172.0, btn_y, 76.0, 32.0), "取消", None, false)
                .clicked()
            {
                close = true;
            }
            if sk
                .mbtn(
                    sk.rect(264.0, btn_y, 116.0, 32.0),
                    "继续解压",
                    Some(Ic::Play),
                    true,
                )
                .clicked()
            {
                go = true;
            }

            // 展开的常用密码库：点一行就地填入，不用跳页
            if !ask.pick {
                return;
            }
            sk.text(
                0.0,
                158.0,
                Align2::LEFT_CENTER,
                "选择常用密码",
                theme::ui(11.0),
                p.text3,
            );
            if vault.is_empty() {
                sk.text(
                    0.0,
                    188.0,
                    Align2::LEFT_CENTER,
                    "密码库还是空的。勾选「存入常用密码库」解压一次即可收录。",
                    theme::ui(11.5),
                    p.text3,
                );
                return;
            }
            let list = sk.rect(0.0, 176.0, 380.0, list_h);
            if let Some(i) = password_rows(sk, vault, list, "pwask-pick", dialog_id) {
                ask.pw.clone_from(&vault[i].password);
                ask.pick = false;
                ask.focus = true;
            }
        },
    );

    if go {
        let pw = ask.pw.clone();
        if pw.is_empty() {
            ask.error = Some("请输入密码".into());
            ask.focus = true;
        } else if ask.save && ask.note.trim().is_empty() {
            ask.error = Some("请填写备注".into());
        } else {
            // 密码先落到卡片上，重跑才会带上；入库等解压成功后再做，
            // 免得把打不开的错误密码也存进库
            app.pw.password = pw;
            app.pw.save_pw = ask.save;
            if ask.save {
                app.pw.save_note = ask.note.trim().to_string();
            }
            app.pw.pw_ask = None;
            if let Some(mut record) = ask.retry.take() {
                record.save_note = ask.save.then(|| app.pw.save_note.clone());
                app.launch_record(ctx, record.with_password(app.pw.password.clone()));
            }
            return;
        }
    }
    if close {
        app.pw.pw_ask = None;
        return;
    }
    app.pw.pw_ask = Some(ask);
}

fn picker_entries(app: &App) -> &[crate::vault::Entry] {
    if app.ui.demo_vault_empty {
        &[]
    } else {
        &app.pw.vault.entries
    }
}

fn password_rows(
    sk: &mut Sk,
    entries: &[crate::vault::Entry],
    list: Rect,
    id: &str,
    opened: Instant,
) -> Option<usize> {
    let p = sk.pal;
    let key = egui::Id::new((id, "visible"));
    let mut visible = sk.ui.data(|d| d.get_temp::<Instant>(key) == Some(opened));
    let eye = Rect::from_min_size(list.min - Vec2::new(0., 34.), Vec2::new(list.width(), 34.));
    widgets::reveal(sk.ui, p, eye, &mut visible);
    sk.ui.data_mut(|d| {
        if visible {
            d.insert_temp(key, opened);
        } else {
            d.remove::<Instant>(key);
        }
    });
    let painter = sk
        .painter()
        .with_clip_rect(list.intersect(sk.ui.clip_rect()));
    let mut picked = None;
    for (i, r) in sk.scroll_rows(list, entries.len(), ROW_H, id) {
        let e = &entries[i];
        let resp = sk
            .ui
            .interact(r.intersect(list), egui::Id::new((id, i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = resp.hovered() || resp.has_focus();
        if hot {
            painter.rect_filled(r, 0., p.hover);
        }
        painter.hline(r.x_range(), r.top(), egui::Stroke::new(1., p.divider));
        let y = r.center().y;
        let left = r.left() + 8.;
        let note = e.note.trim();
        let label = if note.is_empty() {
            format!("密码 {:02}", i + 1)
        } else {
            note.to_owned()
        };
        let font = theme::semibold(13.);
        let label = widgets::ellipsize(sk.ui, &label, &font, r.width() - 94.);
        let clip = painter.with_clip_rect(
            r.shrink2(Vec2::new(0., 2.))
                .intersect(Rect::from_min_max(r.min, r.max - Vec2::new(84., 0.))),
        );
        clip.text(
            Pos2::new(left, y - 8.),
            Align2::LEFT_CENTER,
            label,
            font,
            p.text,
        );
        let pw = if visible {
            &e.password
        } else {
            "••••••••"
        };
        let font = theme::mono(11.5);
        let value = widgets::ellipsize(sk.ui, pw, &font, r.width() - 94.);
        clip.text(
            Pos2::new(left, y + 9.),
            Align2::LEFT_CENTER,
            value,
            font,
            p.text3,
        );
        painter.text(
            Pos2::new(r.right() - 32., y),
            Align2::RIGHT_CENTER,
            format!("{} 次", e.uses),
            theme::ui(11.5),
            p.text3,
        );
        widgets::icon(
            &painter,
            Pos2::new(r.right() - 13., y),
            14.,
            Ic::ChevronRight,
            if hot { p.text } else { p.text3 },
            1.5,
            p.card,
        );
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked
}

pub(super) fn pw_pick_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.pw.picker {
        return;
    }
    let rows = picker_entries(app);
    let list_h = rows.len().min(5) as f32 * ROW_H;
    let size = Vec2::new(420., if rows.is_empty() { 132. } else { 98. + list_h });
    let mut chosen = None;
    let mut close = false;
    modal(ctx, p, "pw_pick", size, Some(app.ui.dlg_t0), |sk| {
        sk.icon(egui::pos2(9., 11.), 18., Ic::Key, p.text, 1.6, p.card);
        sk.text(
            28.,
            11.,
            Align2::LEFT_CENTER,
            "选择常用密码",
            theme::semibold(16.),
            p.text,
        );
        close = widgets::icon_button(sk, sk.rect(348., -5., 32., 32.), Ic::Close, false, "关闭");
        if rows.is_empty() {
            sk.text(
                0.,
                49.,
                Align2::LEFT_CENTER,
                "还没有常用密码",
                theme::semibold(13.),
                p.text2,
            );
            sk.text(
                0.,
                73.,
                Align2::LEFT_CENTER,
                "解压时勾选「记住密码」，成功后即可在这里选择。",
                theme::ui(12.),
                p.text3,
            );
            return;
        }
        sk.text(
            0.,
            43.,
            Align2::LEFT_CENTER,
            format!("共 {} 项  ·  选择后填入解压密码", rows.len()),
            theme::ui(11.5),
            p.text3,
        );
        let list = sk.rect(0., 60., 380., list_h);
        chosen = password_rows(sk, rows, list, "pw-pick", app.ui.dlg_t0);
    });

    if let Some(i) = chosen {
        let pw = rows[i].password.clone();
        if let Err(e) = app.pw.vault.touch(&pw) {
            app.pw.picker = false;
            app.toast(e, true);
            return;
        }
        app.pw.password = pw;
        app.pw.picker = false;
        app.toast("已填入密码", false);
        return;
    }
    if close {
        app.pw.picker = false;
    }
}

/// 任务进行中关闭主窗口的确认框。
///
/// 「继续运行」是主键，贴右缘；「取消任务并退出」在它左边。Esc 等同继续运行。
pub(super) fn close_confirm_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.ui.confirm_close {
        return;
    }
    let mut quit = false;
    modal(
        ctx,
        p,
        "close_confirm",
        Vec2::new(440.0, 152.0),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(
                0.0,
                11.0,
                Align2::LEFT_CENTER,
                "任务还在进行",
                theme::semibold(16.0),
                p.text,
            );
            sk.text(
                0.0,
                44.0,
                Align2::LEFT_CENTER,
                "现在关闭会中断任务，已经写出的文件会留在原处。",
                theme::ui(12.0),
                p.text3,
            );
            // 内容区宽 400：退出键 150 宽，继续键 116 宽贴右缘
            if sk
                .mbtn(
                    sk.rect(118.0, 80.0, 150.0, 32.0),
                    "取消任务并退出",
                    None,
                    false,
                )
                .clicked()
            {
                quit = true;
            }
            if sk
                .mbtn(
                    sk.rect(284.0, 80.0, 116.0, 32.0),
                    "继续运行",
                    Some(Ic::Play),
                    true,
                )
                .clicked()
            {
                app.ui.confirm_close = false;
            }
        },
    );
    if quit {
        app.ui.confirm_close = false;
        app.task.quit_confirmed = true;
    }
}

pub(super) fn conflict_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(req) = app.task.conflict.clone() else {
        return;
    };
    let mut act: Option<engine::ConflictAct> = None;
    let mut apply = app.task.conflict_apply;
    modal(
        ctx,
        p,
        "conflict",
        Vec2::new(470.0, 260.0),
        Some(app.ui.dlg_t0),
        |sk| {
            sk.text(
                0.0,
                11.0,
                Align2::LEFT_CENTER,
                "同名文件冲突",
                theme::semibold(16.0),
                p.text,
            );
            let ct = if req.compress {
                "压缩输出"
            } else {
                "解压输出"
            };
            let cw = sk.measure(ct, &theme::ui(11.0)) + 18.0;
            let cr = sk.rect(430.0 - cw, 1.0, cw, 20.0);
            sk.fill(cr, theme::RADIUS as f32, theme::alpha(p.warn, 30));
            sk.painter().text(
                cr.center(),
                Align2::CENTER_CENTER,
                ct,
                theme::ui(11.0),
                p.warn,
            );

            // 压缩撞的是「自己的输出文件」，解压撞的是「对方包里的文件」，说法分开
            let ask = if req.compress {
                "目标目录里已经有同名的归档，要覆盖它吗？"
            } else {
                "目标目录里已经有同名的文件，要覆盖它吗？"
            };
            sk.text(
                0.0,
                44.0,
                Align2::LEFT_CENTER,
                ask,
                theme::ui(12.0),
                p.text3,
            );

            let fr = sk.rect(0.0, 74.0, 430.0, 52.0);
            sk.fill(fr, theme::RADIUS as f32, p.card_alt);
            let name = req
                .path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let dir = req
                .path
                .parent()
                .map(|s| s.display().to_string())
                .unwrap_or_default();
            // 文件名与目录都可能很长：按卡片内宽截断，别让文字顶出灰条
            sk.text_clip(10.0, 94.0, 410.0, &name, theme::semibold(13.0), p.text);
            sk.text_clip(10.0, 112.0, 410.0, &dir, theme::ui(11.0), p.text3);

            let apply_label = if req.compress {
                "剩余同名归档按同样方式处理"
            } else {
                "剩余同名文件按同样方式处理"
            };
            let row = sk.rect(0., 133., 260., 26.);
            sk.ui
                .scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
                    widgets::check(ui, p, &mut apply, apply_label)
                });

            // 底栏按钮统一靠右（内容区宽 430）：取消 · 跳过 · 覆盖（主键贴右缘）
            if sk
                .mbtn(
                    sk.rect(110.0, 188.0, 86.0, 32.0),
                    "取消",
                    Some(Ic::Close),
                    false,
                )
                .clicked()
            {
                act = Some(engine::ConflictAct::Cancel);
            }
            if sk
                .mbtn(
                    sk.rect(212.0, 188.0, 86.0, 32.0),
                    "跳过",
                    Some(Ic::ChevronRight),
                    false,
                )
                .clicked()
            {
                act = Some(engine::ConflictAct::Skip);
            }
            if sk
                .mbtn(
                    sk.rect(314.0, 188.0, 116.0, 32.0),
                    "覆盖",
                    Some(Ic::Check),
                    true,
                )
                .clicked()
            {
                act = Some(engine::ConflictAct::Overwrite);
            }
        },
    );
    app.task.conflict_apply = apply;
    if let Some(a) = act {
        app.answer_conflict(a);
    }
}
