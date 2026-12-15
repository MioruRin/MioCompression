use super::*;

// ---------------------------------------------------------------------------
// 窗口骨架
// ---------------------------------------------------------------------------

pub(super) fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("pv-title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let painter = ui.painter().clone();

            let drag = ui.interact(bar, egui::Id::new("pv-title-drag"), Sense::click_and_drag());
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            let logo = Rect::from_center_size(
                Pos2::new(bar.left() + 22.0, bar.center().y),
                Vec2::splat(18.0),
            );
            super::super::paint_logo(&painter, &app.sys.logo, logo);

            // 「归档管理 · 归档名」：中间的点是固定分隔，不是文件名的一部分
            let title = format!("MioCompression    /    {}", app.pv.name);
            let font = theme::semibold(12.5);
            let shown = widgets::ellipsize(ui, &title, &font, bar.width() - 110.0);
            painter.text(
                Pos2::new(bar.left() + 38.0, bar.center().y),
                Align2::LEFT_CENTER,
                shown,
                font,
                p.text2,
            );

            let r = Rect::from_min_size(
                Pos2::new(bar.right() - 46.0, bar.top()),
                Vec2::new(46.0, TITLE_H),
            );
            if super::super::window_button(ui, p, r, Ic::Close, true, "pv-close") {
                close(app);
                if !app.pv.open {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }

            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.bottom() - 0.5),
                    Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );
        });
}

pub(super) fn toolbar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("pv-tool")
        .exact_height(TOOL_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TOOL_H));
            let painter = ui.painter().clone();
            let mut sk = Sk::new(ui, p, Pos2::ZERO, 1.0);

            if !matches!(app.pv.data, preview::Preview::List { .. }) {
                let title = match app.pv.data {
                    preview::Preview::Locked { .. } => "解锁归档",
                    preview::Preview::Failed(_) => "无法浏览归档",
                    _ => "归档信息",
                };
                sk.text(
                    bar.left() + 18.,
                    bar.center().y,
                    Align2::LEFT_CENTER,
                    title,
                    theme::semibold(14.),
                    p.text,
                );
                if matches!(app.pv.data, preview::Preview::Failed(_)) {
                    let r = Rect::from_center_size(
                        bar.right_center() - Vec2::new(60., 0.),
                        Vec2::new(88., 30.),
                    );
                    if sk.button(r, "重新读取", None, Btn::Ghost).clicked() {
                        if let Some(path) = app.pv.path.clone() {
                            open(app, path);
                        }
                    }
                }
                return;
            }
            let cy = bar.center().y;
            let at = |x: f32, w: f32| {
                Rect::from_center_size(Pos2::new(x + w * 0.5, cy), Vec2::new(w, 32.))
            };
            let auto_hidden = bar.width() - PANEL_W.min(bar.width() * 0.39) < 636.
                && app.pv.panel
                && app.pv.sel.len() == 1
                && !app.pv.subdirs.contains(&app.pv.sel[0]);
            if icon_button(
                &mut sk,
                at(14., 32.),
                Ic::PanelLeft,
                app.pv.side && !auto_hidden,
                "pv-side",
            ) {
                if auto_hidden {
                    app.pv.panel = false;
                    app.pv.side = true;
                } else {
                    app.pv.side = !app.pv.side;
                }
                ctx.request_repaint();
            }
            sk.text(
                58.,
                cy,
                Align2::LEFT_CENTER,
                "归档管理",
                theme::semibold(19.),
                p.text,
            );
            sk.text(
                148.,
                cy,
                Align2::LEFT_CENTER,
                if app.pv.editable {
                    "可编辑"
                } else {
                    "只读"
                },
                theme::ui(11.),
                p.text3,
            );
            let right = bar.right() - 16.;
            if icon_button(
                &mut sk,
                at(right - 32., 32.),
                Ic::PanelRight,
                app.pv.panel,
                "pv-panel",
            ) {
                app.pv.panel = !app.pv.panel;
            }
            let mut edge = right - 46.;
            let files_only =
                !app.pv.sel.is_empty() && !app.pv.sel.iter().any(|n| app.pv.subdirs.contains(n));
            let one_folder = app.pv.sel.len() == 1 && !files_only;
            let mut hit = None;
            for (id, label, icon, width) in [
                (0, "校验", Ic::Check, 74.),
                (1, "添加", Ic::Plus, 74.),
                (2, "暂存删除", Ic::Trash, 96.),
                (
                    3,
                    if one_folder {
                        "进入目录"
                    } else {
                        "解压所选"
                    },
                    if one_folder { Ic::Folder } else { Ic::Extract },
                    106.,
                ),
            ] {
                if (id == 1 || id == 2) && !app.pv.editable
                    || id == 2 && !files_only
                    || id == 3 && !one_folder && !files_only
                {
                    continue;
                }
                edge -= width;
                let btn = at(edge, width);
                let clicked = if id == 3 {
                    sk.button(btn, label, Some(icon), Btn::Primary).clicked()
                } else {
                    let resp = sk
                        .ui
                        .interact(btn, egui::Id::new(("pv-act", id)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.hovered() {
                        sk.fill(btn, theme::RADIUS as f32, p.hover);
                    }
                    let fg = if id == 2 && resp.hovered() {
                        p.err
                    } else {
                        p.text2
                    };
                    sk.icon(edge + 16., cy, 15., icon, fg, 1.6, p.bg);
                    sk.text(
                        edge + 30.,
                        cy,
                        Align2::LEFT_CENTER,
                        label,
                        theme::ui(13.),
                        fg,
                    );
                    resp.clicked()
                };
                if clicked {
                    hit = Some(id);
                }
                edge -= 4.;
            }
            match hit {
                Some(0) => {
                    if let Some(src) = app.pv.path.clone() {
                        app.start_verify(src)
                    }
                }
                Some(1) => app.ui.pickq = Some(PendingPick::PreviewAdd),
                Some(2) => stage_selected_delete(app),
                Some(3) if one_folder => {
                    let dir = app.pv.sel[0].clone();
                    enter_dir(app, dir);
                }
                Some(3) => app.ui.pickq = Some(PendingPick::PreviewExtract),
                _ => {}
            }
            let before = app.pv.query.clone();
            let start = if bar.width() < 850. {
                194.
            } else {
                SIDE_W + 16.
            };
            let sr = at(start, (edge - start - 14.).clamp(96., 368.));
            sk.edit_field(
                sr.left(),
                sr.top(),
                sr.width(),
                sr.height(),
                &mut app.pv.query,
                "搜索整个归档",
                true,
                &[],
            );
            if app.pv.query != before {
                start_search(app, ctx);
            }
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.bottom() - 0.5),
                    Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );
        });
}

pub(super) fn footer(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::bottom("pv-foot")
        .exact_height(FOOT_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), FOOT_H));
            let painter = ui.painter().clone();
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.top() + 0.5),
                    Pos2::new(bar.right(), bar.top() + 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );

            let sel: u64 = app
                .pv
                .sel
                .iter()
                .filter_map(|n| app.pv.visible_items().iter().find(|it| &it.name == n))
                .map(|it| it.size)
                .sum();
            let left = if app.pv.sel.is_empty() {
                match &app.pv.data {
                    preview::Preview::Failed(_) => "打开失败",
                    preview::Preview::Locked { .. } => "等待密码",
                    _ if app.pv.dir_rx.is_some() => "读取中…",
                    _ if app.pv.editable => "可编辑",
                    _ => "只读",
                }
                .to_string()
            } else {
                format!(
                    "已选 {} 项 · {}",
                    app.pv.sel.len(),
                    widgets::human_bytes(sel)
                )
            };
            let left = if app.pv.sel.is_empty()
                && app.pv.dir_rx.is_none()
                && matches!(app.pv.data, preview::Preview::List { .. })
            {
                if let Some(hits) = &app.pv.hits {
                    format!("找到 {} 项", hits.len())
                } else if app.pv.dir_files == 0 {
                    format!("{} 个文件夹", app.pv.subdirs.len())
                } else {
                    format!(
                        "{} 个文件夹   /   {} 个文件   ·   {}",
                        app.pv.subdirs.len(),
                        app.pv.dir_files,
                        widgets::human_bytes(app.pv.dir_bytes)
                    )
                }
            } else {
                left
            };
            painter.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                left,
                theme::ui(11.0),
                p.text3,
            );

            // 状态栏只读：改动数和按钮在它上面的独立操作条里，不再挤进 30 px
            let right = match &app.pv.data {
                preview::Preview::List { .. } => "单击预览 · 双击打开 · 右键更多操作".to_string(),
                preview::Preview::Info { .. } => "这类归档没有逐文件目录".to_string(),
                preview::Preview::Locked { .. } => "目录已加密 · 输入密码后查看".to_string(),
                preview::Preview::Failed(e) => e.clone(),
            };
            painter.text(
                Pos2::new(bar.right() - 16.0, bar.center().y),
                Align2::RIGHT_CENTER,
                widgets::ellipsize(ui, &right, &theme::ui(11.0), bar.width() - 240.0),
                theme::ui(11.0),
                p.text3,
            );
        });
}

/// 暂存操作条：列表底部独立一条，只在有改动 / 正在写入时出现。
/// 高度、按钮字号与主界面按钮规范一致（30 高、8 间距、圆角 9）。
pub(super) fn actions(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let n = app.pv.staged().len();
    if n == 0 && app.pv.applying.is_none() {
        return;
    }
    egui::TopBottomPanel::bottom("pv-actions")
        .exact_height(ACTION_H)
        .frame(egui::Frame::new().fill(p.surface))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), ACTION_H));
            let painter = ui.painter().clone();
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.top() + 0.5),
                    Pos2::new(bar.right(), bar.top() + 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );

            let mut del = 0;
            let mut ren = 0;
            let mut add = 0;
            for c in app.pv.staged() {
                match c {
                    Change::Delete(_) => del += 1,
                    Change::Rename { .. } => ren += 1,
                    Change::Add { .. } => add += 1,
                }
            }
            let mut summary = format!("{n} 个待应用改动");
            if del + ren + add > 0 {
                summary.push_str(&format!(" · 删除 {del} · 改名 {ren} · 添加 {add}"));
            }
            painter.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                summary,
                theme::ui(11.5),
                p.warn,
            );

            let bh = 30.0;
            let sk = Sk::new(ui, p, Pos2::ZERO, 1.0);
            if let Some(msg) = app.pv.applying.clone() {
                painter.text(
                    Pos2::new(bar.right() - 16.0, bar.center().y),
                    Align2::RIGHT_CENTER,
                    msg,
                    theme::ui(11.5),
                    p.accent,
                );
                return;
            }
            let apply_r = Rect::from_min_size(
                Pos2::new(bar.right() - 16.0 - 92.0, bar.center().y - bh * 0.5),
                Vec2::new(92.0, bh),
            );
            let drop_r = Rect::from_min_size(
                Pos2::new(apply_r.left() - 8.0 - 60.0, bar.center().y - bh * 0.5),
                Vec2::new(60.0, bh),
            );
            if sk.button(apply_r, "应用改动", None, Btn::Primary).clicked() {
                apply_changes(app, ctx);
            }
            if sk.button(drop_r, "放弃", None, Btn::Ghost).clicked() {
                app.pv.unstage_all();
            }
        });
}
