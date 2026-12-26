use super::*;
pub(in crate::app) fn show(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    if !app.open() {
        return;
    }
    let view = mioui::ViewportId::from_hash_of("mio-preview");
    let style = (*p, app.animations());
    let settled = app.settled() && !app.close_prompt() && !app.pick_pending();
    if settled && app.settled_style() == Some(style) && ctx.retain_viewport(view) {
        return;
    }
    *app.settled_style_mut() = settled.then_some(style);
    // 小屏上 1060×668 会超出显示器，底部按钮被切成两半：
    // 按显示器尺寸收一收，但别破 760×480 的下限
    let (w0, h0) = ctx
        .input(|i| i.viewport().monitor_size)
        .map(|m| {
            (
                (m.x - 80.0).clamp(760.0, 1060.0),
                (m.y - 80.0).clamp(480.0, 668.0),
            )
        })
        .unwrap_or((1060.0, 668.0));
    let mut builder = mioui::ViewportBuilder::default()
        .with_title(app.native_title())
        .with_app_id("MioCompression.Preview")
        .with_inner_size([w0, h0])
        .with_min_inner_size([760.0, 480.0])
        .with_resizable(true)
        .with_icon(crate::app::taskwin::app_icon())
        .with_decorations(false);
    // 只在建窗那一帧套用上次的几何：之后系统回报的尺寸总慢一拍
    if !app.placed() {
        if let Some([x, y, w, h]) = app.geom() {
            let mon = ctx.input(|i| i.viewport().monitor_size);
            let (cw, ch) = mon
                .map(|m| ((m.x - 80.0).max(760.0), (m.y - 80.0).max(480.0)))
                .unwrap_or((w, h));
            let size = Vec2::new(w.min(cw).max(760.), h.min(ch).max(480.));
            let mut pos = Pos2::new(x, y);
            if let Some(main) = ctx.input(|i| i.viewport().outer_rect) {
                if !Rect::from_min_size(pos, size).intersects(main) {
                    pos = main.center() - size * 0.5;
                }
            }
            builder = builder.with_position(pos).with_inner_size(size);
        } else if let Some(main) = ctx.input(|i| i.viewport().outer_rect) {
            let size = Vec2::new(
                w0.min(main.width()).max(760.),
                h0.min(main.height()).max(480.),
            );
            builder = builder
                .with_inner_size(size)
                .with_position(main.center() - size * 0.5);
        }
    }

    ctx.show_viewport_immediate(view, builder, |ctx, _| {
        if std::mem::take(app.focus_requested_mut()) {
            ctx.send_viewport_cmd(mioui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(mioui::ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(mioui::ViewportCommand::CancelClose);
            app.close();
        }
        theme::apply_style(ctx, p);
        render(app, ctx, p);
        if app.pick_pending() {
            ctx.request_repaint_of(mioui::ViewportId::ROOT);
        }
    });
}

fn confirm_changes(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    if app.close_prompt() {
        ctx.send_viewport_cmd(mioui::ViewportCommand::Focus);
        let modal = widgets::dialog(
            ctx,
            p,
            "save_changes",
            "还有未保存的归档改动",
            |ui| {
                ui.label(format!("{} 项改动尚未写入。", app.staged().len()));
                widgets::check(ui, p, app.backup(), "写回前保留 .bak 备份");
                widgets::dialog_actions(ui, |ui| {
                    if widgets::button(ui, p, "保存并关闭", None, true, true, 34.).clicked() {
                        app.close_intent(CloseIntent::Save, ctx);
                    }
                    if widgets::quiet_action(ui, p, "放弃改动", true).clicked() {
                        app.close_intent(CloseIntent::Discard, ctx);
                    }
                    if widgets::button(ui, p, "继续编辑", None, false, true, 34.).clicked() {
                        app.close_intent(CloseIntent::Resume, ctx);
                    }
                });
            },
        );
        if modal.should_close() && app.close_prompt() {
            app.close_intent(CloseIntent::Resume, ctx);
        }
    }
}

fn render(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    *app.placed_mut() = true;
    remember_geom(app, ctx);
    app.chrome(ctx);
    app.poll(ctx);
    render_contents(app, ctx, p);

    // 拖入：文件直接进当前目录的暂存区，点了「应用改动」才写进归档
    let dropped: Vec<PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    if !dropped.is_empty() {
        app.stage_files(dropped);
    }

    // 正常完成由后台唤醒。保留低频断线检查，以便异常退出的任务也能恢复。
    if app.pending() {
        ctx.request_repaint_after(Duration::from_secs(2));
    }
}

/// 视觉检查专用（仅 shot 版）：把操作窗口画在根窗口上，让 MioUI 的截图能截到。
pub(in crate::app) fn render_root(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    #[cfg(feature = "shot")]
    app.prepare(ctx);
    *app.placed_mut() = true;
    remember_geom(app, ctx);
    app.poll(ctx);
    render_contents(app, ctx, p);
}

fn render_contents(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    selection::shortcuts(app, ctx);

    titlebar(app, ctx, p);
    if !app.failed() {
        toolbar(app, ctx, p);
        filters::bar(app, ctx, p);
        footer(app, ctx, p);
    }
    // Keep staged changes accessible even if a later directory read fails.
    actions(app, ctx, p);
    mioui::CentralPanel::default()
        .frame(mioui::Frame::new().fill(p.sidebar))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            body(app, ui, p);
        });
    menu(app, ctx, p);
    rename_dialog(app, ctx, p);
    confirm_changes(app, ctx, p);
    toast(app, ctx, p);
    crate::app::commands::remember_focus(ctx);
}

fn remember_geom(app: &mut ArchiveScreen, ctx: &mioui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else { return };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    if app.geom().is_none_or(|o| o != g) {
        *app.geom_mut() = Some(g);
    }
}
