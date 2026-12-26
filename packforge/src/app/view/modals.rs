//! 弹窗

use super::*;
const ROW_H: f32 = 44.;

/// 统一模态外壳。`body` 的坐标原点 = 卡片内容区左上角（已扣掉 20 内边距）。
///
/// 点遮罩 = **完全忽略**：不关弹窗，也不当作任何一种选择。弹窗要么等用户点按钮，
/// 要么（能取消的那几种）按 Esc 关掉。遮罩只负责吞掉点击，底下的页面不该被误触。
pub(super) fn modal<R>(
    ctx: &mioui::Context,
    p: &Pal,
    id: &str,
    size: Vec2,
    body: impl FnOnce(&mut Sk) -> R,
) -> R {
    let (mut ui, card) = widgets::modal_layer(ctx, p, id, size);
    let inner = card.shrink(20.0);
    let out = {
        let mut sk = Sk::new(&mut ui, p, inner.min, 1.0);
        body(&mut sk)
    };

    out
}

pub(super) fn pw_add_modal(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    let Some(mut ed) = app.pw.pw_edit.take() else {
        return;
    };
    let mut save = false;
    let mut close = false;
    let footer = if ed.error.is_some() { 214. } else { 188. };
    modal(ctx, p, "pw_add", Vec2::new(420., footer + 72.), |sk| {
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
        let mut fields = widgets::pane(sk.ui, "vault-entry", sk.rect(0., 42., 380., 142.));
        widgets::controls::form_spacing(&mut fields);
        widgets::form_field(&mut fields, p, "密码", "", |ui| {
            widgets::password_field(ui, p, &mut ed.pw, &mut ed.reveal, "输入密码")
        });
        widgets::form_field(&mut fields, p, "备注（必填）", "", |ui| {
            widgets::sized_edit(
                ui,
                p,
                ui.available_width(),
                mioui::TextEdit::singleline(&mut ed.note).hint_text("例如，工作资料备份"),
            )
        });
        if let Some(e) = &ed.error {
            widgets::icon(
                &sk.painter(),
                Pos2::new(sk.x(7.0), sk.y(188.0)),
                13.0,
                Ic::Warn,
                p.err,
                1.8,
                p.card,
            );
            sk.text(
                20.0,
                188.0,
                Align2::LEFT_CENTER,
                e.clone(),
                theme::ui(12.0),
                p.err,
            );
        }

        // 底栏按钮统一靠右：主键贴卡片右缘（内容区宽 380），次键在它左边
        if sk
            .mbtn(sk.rect(172.0, footer, 76.0, 32.0), "取消", None, false)
            .clicked()
        {
            close = true;
        }
        if sk
            .mbtn(
                sk.rect(264.0, footer, 116.0, 32.0),
                "保存",
                Some(Ic::Check),
                true,
            )
            .clicked()
        {
            save = true;
        }
    });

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
pub(super) fn pw_ask_modal(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    let Some(mut ask) = app.pw.pw_ask.take() else {
        return;
    };
    let vault = picker_entries(app);
    let list_h = vault.len().min(4) as f32 * ROW_H;
    let dialog_id = app.ui.pw_session;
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
    modal(ctx, p, "pw_ask", Vec2::new(420.0, btn_y + 72.0), |sk| {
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

        let area = sk.rect(0., 65., 380., theme::CONTROL_H);
        let mut field = widgets::pane(sk.ui, "pw_ask_field", area);
        let resp =
            widgets::password_field(&mut field, p, &mut ask.pw, &mut ask.reveal, "输入解压密码");
        if ask.focus {
            resp.request_focus();
            ask.focus = false;
        }
        let pick_area = sk.rect(306., 110., 74., 28.);
        let mut pick = widgets::pane(sk.ui, "ask-vault", pick_area);
        if widgets::quiet_sized(
            &mut pick,
            p,
            if ask.pick {
                "收起列表"
            } else {
                "密码库"
            },
            false,
            26.,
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
            .scope_builder(mioui::UiBuilder::new().max_rect(row), |ui| {
                widgets::check(ui, p, &mut ask.save, "记住密码")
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
            let nte = mioui::TextEdit::singleline(&mut ask.note)
                .id(mioui::Id::new("pw_ask_note"))
                .frame(false)
                .font(theme::ui(13.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY)
                .margin(mioui::Margin::same(0));
            widgets::fixed_edit(sk.ui, p, nr, nr.shrink2(Vec2::new(10.0, 6.0)), nte);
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
                "密码库还是空的。勾选「记住密码」解压一次即可收录。",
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
    });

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
                app.launch_job(ctx, record.with_password(app.pw.password.clone()));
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
    opened: u64,
) -> Option<usize> {
    let p = sk.pal;
    let key = mioui::Id::new((id, "visible"));
    let mut visible = sk.ui.data(|d| d.get_temp::<u64>(key) == Some(opened));
    let eye = Rect::from_min_size(list.min - Vec2::new(0., 34.), Vec2::new(list.width(), 34.));
    widgets::reveal(sk.ui, p, eye, &mut visible);
    sk.ui.data_mut(|d| {
        if visible {
            d.insert_temp(key, opened);
        } else {
            d.remove::<u64>(key);
        }
    });
    let painter = sk
        .painter()
        .with_clip_rect(list.intersect(sk.ui.clip_rect()));
    let mut picked = None;
    for (i, r) in sk.scroll_rows(list, entries.len(), ROW_H, id, None) {
        let e = &entries[i];
        let resp = sk
            .ui
            .interact(r.intersect(list), mioui::Id::new((id, i)), Sense::click())
            .on_hover_cursor(mioui::CursorIcon::PointingHand);
        let hot = resp.hovered() || resp.has_focus();
        widgets::Feedback::for_response(&resp, false).paint(
            &painter,
            p,
            r,
            widgets::SurfaceRole::Action,
        );
        painter.hline(r.x_range(), r.top(), mioui::Stroke::new(1., p.divider));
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

pub(super) fn pw_pick_modal(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    if !app.pw.picker {
        return;
    }
    let rows = picker_entries(app);
    let list_h = rows.len().min(5) as f32 * ROW_H;
    let size = Vec2::new(420., if rows.is_empty() { 132. } else { 98. + list_h });
    let mut chosen = None;
    let mut close = false;
    modal(ctx, p, "pw_pick", size, |sk| {
        sk.icon(mioui::pos2(9., 11.), 18., Ic::Lock, p.text, 1.6, p.card);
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
        chosen = password_rows(sk, rows, list, "pw-pick", app.ui.pw_session);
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
pub(super) fn close_confirm_modal(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    if !app.ui.confirm_close {
        return;
    }
    let mut quit = false;
    modal(ctx, p, "close_confirm", Vec2::new(440.0, 152.0), |sk| {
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
        let r = sk.rect(0., 78., 400., 34.);
        let mut row = widgets::pane(sk.ui, "cancel-actions", r);
        row.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if widgets::button(ui, p, "继续运行", Some(Ic::Play), true, true, 34.).clicked() {
                app.ui.confirm_close = false;
            }
            if widgets::quiet_sized(ui, p, "取消任务并退出", true, 34.).clicked() {
                quit = true;
            }
        });
    });
    if quit {
        app.ui.confirm_close = false;
        app.task.quit_confirmed = true;
    }
}

pub(super) fn conflict_modal(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    let Some(req) = app.task.conflict.clone() else {
        return;
    };
    let mut act: Option<engine::ConflictAct> = None;
    let mut apply = app.task.conflict_apply;
    modal(ctx, p, "conflict", Vec2::new(470.0, 260.0), |sk| {
        sk.text(
            0.0,
            11.0,
            Align2::LEFT_CENTER,
            if req.compress {
                "同名归档已存在"
            } else {
                "同名文件已存在"
            },
            theme::semibold(16.0),
            p.text,
        );
        let fr = sk.rect(0., 72., 430., widgets::SOURCE_H);
        sk.text(
            0.,
            44.,
            Align2::LEFT_CENTER,
            if req.compress {
                "覆盖会替换原归档。跳过将保留原归档。"
            } else {
                "覆盖会替换已有文件。跳过将保留原文件。"
            },
            theme::ui(13.),
            p.text2,
        );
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
        if widgets::source_label(sk.ui, p, fr, widgets::file_icon(&name, false), &name, &dir) {
            sk.ui
                .interact(fr, sk.ui.id().with("conflict-file"), mioui::Sense::hover())
                .on_hover_text(req.path.display().to_string());
        }
        let apply_label = if req.compress {
            "剩余同名归档按同样方式处理"
        } else {
            "剩余同名文件按同样方式处理"
        };
        let row = sk.rect(0., 133., 260., 26.);
        sk.ui
            .scope_builder(mioui::UiBuilder::new().max_rect(row), |ui| {
                widgets::check(ui, p, &mut apply, apply_label)
            });

        // 底栏按钮统一靠右（内容区宽 430）：取消 · 跳过 · 覆盖（主键贴右缘）
        let area = sk.rect(0., 184., 430., 36.);
        let mut buttons = widgets::pane(sk.ui, "conflict-actions", area);
        buttons.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if widgets::button(ui, p, "跳过", None, true, true, 34.).clicked() {
                act = Some(engine::ConflictAct::Skip);
            }
            if widgets::button_ex(ui, p, "覆盖", None, widgets::BtnKind::Danger, true, 34.)
                .clicked()
            {
                act = Some(engine::ConflictAct::Overwrite);
            }
            if widgets::quiet_sized(ui, p, "取消任务", false, 34.).clicked() {
                act = Some(engine::ConflictAct::Cancel);
            }
        });
    });
    app.task.conflict_apply = apply;
    if let Some(a) = act {
        app.answer_conflict(a);
    }
}
