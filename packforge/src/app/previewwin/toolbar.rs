use super::*;

// ---------------------------------------------------------------------------
// 窗口骨架
// ---------------------------------------------------------------------------

pub(super) fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("pv-title")
        .show_separator_line(false)
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.sidebar))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TITLE_H));
            let painter = ui.painter().clone();

            let area = Rect::from_min_max(
                bar.min + Vec2::new(168., 7.),
                bar.max - Vec2::new(if app.pv.editable { 158. } else { 206. }, 6.),
            );
            let logo = Rect::from_center_size(
                Pos2::new(bar.left() + 24.0, bar.center().y),
                Vec2::splat(22.0),
            );
            super::super::paint_logo(&painter, &app.sys.logo, logo);

            painter.text(
                Pos2::new(bar.left() + 43., bar.center().y),
                Align2::LEFT_CENTER,
                "MioCompression",
                theme::semibold(14.),
                p.text,
            );
            // 标签页和窗口共用标题栏，右侧留出拖动区。
            if !app.pv.editable {
                painter.text(
                    bar.right_center() - Vec2::new(173., 0.),
                    Align2::CENTER_CENTER,
                    "只读",
                    theme::ui(12.),
                    p.text3,
                );
            }
            let mut tabs_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
            tabs_ui.set_clip_rect(area);
            let used = tabs::bar(app, &mut tabs_ui);
            let occupied = area.with_max_x(area.right().min(area.left() + used + 4.));
            if super::super::window_controls(ui, p, bar, &[occupied]) {
                close(app);
                if !app.pv.open {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
}

pub(super) fn toolbar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("pv-tool")
        .show_separator_line(false)
        .exact_height(TOOL_H)
        .frame(egui::Frame::new().fill(p.sidebar))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), TOOL_H));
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
            if icon_button(
                &mut sk,
                at(theme::PAGE_INSET, 32.),
                Ic::PanelLeft,
                app.pv.side,
                "目录栏",
            ) {
                app.pv.side = !app.pv.side;
                ctx.request_repaint();
            }
            let right = bar.right() - theme::PAGE_INSET;
            if icon_button(
                &mut sk,
                at(right - 32., 32.),
                Ic::PanelRight,
                app.pv.panel,
                "文件预览栏",
            ) {
                app.pv.panel = !app.pv.panel;
                ctx.request_repaint();
            }
            let mut edge = right - 52.;
            let compact = bar.width() < 924.;
            let divide = |x: f32| {
                sk.painter().vline(
                    x,
                    cy - 8. ..=cy + 8.,
                    Stroke::new(
                        widgets::controls::hairline_width(sk.ui),
                        theme::mix(p.sidebar, p.text, 0.14),
                    ),
                );
            };
            divide(right - 42.);
            let files_only = !app.pv.sel.is_empty() && !app.pv.has_selected_dir();
            let one_folder = app.pv.sel.len() == 1 && !files_only;
            let mut hit = None;
            for (id, label, icon, width) in [
                (Action::Verify, "校验", Ic::Check, 74.),
                (Action::Add, "添加", Ic::Plus, 74.),
                (Action::Delete, "暂存删除", Ic::Trash, 96.),
                (
                    if one_folder {
                        Action::Open
                    } else {
                        Action::Extract
                    },
                    if one_folder {
                        "进入目录"
                    } else {
                        "解压所选"
                    },
                    if one_folder { Ic::Folder } else { Ic::Extract },
                    106.,
                ),
            ] {
                if (id == Action::Add || id == Action::Delete) && !app.pv.editable
                    || id == Action::Delete && !files_only
                    || matches!(id, Action::Open | Action::Extract) && !one_folder && !files_only
                {
                    continue;
                }
                let icon_only =
                    compact && matches!(id, Action::Add | Action::Verify | Action::Delete);
                let width = if icon_only { 34. } else { width };
                if matches!(id, Action::Open | Action::Extract) {
                    edge -= 6.;
                }
                edge -= width;
                let btn = at(edge, width);
                let clicked = if icon_only {
                    let mut child = widgets::pane(sk.ui, ("archive-short", label), btn);
                    widgets::toolbar_action(&mut child, p, icon, label, true).clicked()
                } else if matches!(id, Action::Open | Action::Extract) {
                    sk.button(btn, label, Some(icon), Btn::Primary).clicked()
                } else {
                    widgets::ghost_action_at(sk.ui, btn, p, icon, label, id == Action::Delete, true)
                        .clicked()
                };
                if clicked {
                    hit = Some(id);
                }
                edge -= 4.;
            }
            if let Some(action) = hit {
                action.run(app, ctx);
            }
            let before = app.pv.query.clone();
            // Reserve room for the largest selection toolbar. Selecting a row
            // should never move the search box or filter under the pointer.
            let start = theme::PAGE_INSET + 44.;
            let reserved = if compact { 76. } else { 156. }
                + if !app.pv.editable {
                    0.
                } else if compact {
                    38.
                } else {
                    100.
                }
                + 116.;
            let sr = at(
                start,
                (right - 52. - reserved - start - 112.)
                    .clamp(112., (bar.width() * 0.34).clamp(314., 488.)),
            );
            let f = &mut app.pv.filters;
            let label = if f.expanded {
                "收起筛选"
            } else if f.active() {
                "已筛选"
            } else {
                "筛选"
            };
            let filter = at(
                sr.right() + 8.,
                if f.expanded {
                    84.
                } else if f.active() {
                    72.
                } else {
                    60.
                },
            );
            if f.expanded || f.active() {
                sk.fill(
                    filter,
                    theme::RADIUS as f32,
                    theme::mix(p.sidebar, p.text, 0.09),
                );
            }
            if sk.button(filter, label, None, Btn::Ghost).clicked() {
                f.expanded = !f.expanded;
            }
            let mut search = sk.ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(sr)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            widgets::search_field(
                &mut search,
                p,
                &mut app.pv.query,
                if sr.width() > 196. {
                    "搜索整个归档   Ctrl + F"
                } else {
                    "搜索归档"
                },
                sr.width(),
            );
            if app.pv.query != before {
                start_search(app, ctx);
            }
        });
}

pub(super) fn footer(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::bottom("pv-foot")
        .exact_height(FOOT_H)
        .frame(egui::Frame::new().fill(p.sidebar))
        .show(ctx, |ui| {
            let bar =
                Rect::from_min_size(ui.min_rect().min, Vec2::new(ui.available_width(), FOOT_H));
            let painter = ui.painter().clone();

            let chosen: HashSet<_> = app.pv.sel.iter().map(String::as_str).collect();
            let sel: u64 = if chosen.is_empty() {
                0
            } else {
                app.pv
                    .visible_items()
                    .iter()
                    .filter(|item| chosen.contains(item.name.as_str()))
                    .fold(0u64, |total, v| total.saturating_add(v.size))
            };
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
                Pos2::new(bar.left() + theme::PAGE_INSET, bar.center().y),
                Align2::LEFT_CENTER,
                left,
                theme::ui(11.5),
                p.text3,
            );

            // 状态栏只读：改动数和按钮在它上面的独立操作条里，不再挤进 30 px
            let right = match &app.pv.data {
                preview::Preview::List { .. } => if app.pv.panel {
                    "单击预览 · 双击打开"
                } else {
                    "双击打开 · 右键更多操作"
                }
                .to_string(),
                preview::Preview::Info { .. } => "这类归档没有逐文件目录".to_string(),
                preview::Preview::Locked { .. } => "目录已加密 · 输入密码后查看".to_string(),
                preview::Preview::Failed(e) => e.clone(),
            };
            painter.text(
                Pos2::new(bar.right() - theme::PAGE_INSET, bar.center().y),
                Align2::RIGHT_CENTER,
                widgets::ellipsize(ui, &right, &theme::ui(11.5), bar.width() - 240.0),
                theme::ui(11.5),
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
                Stroke::new(1.0, theme::mix(p.bg, p.divider, 0.7)),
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
                Pos2::new(bar.left() + theme::PAGE_INSET, bar.center().y),
                Align2::LEFT_CENTER,
                summary,
                theme::ui(11.5),
                p.warn,
            );

            let bh = 30.0;
            let sk = Sk::new(ui, p, Pos2::ZERO, 1.0);
            if let Some(msg) = app.pv.applying.clone() {
                painter.text(
                    Pos2::new(bar.right() - theme::PAGE_INSET, bar.center().y),
                    Align2::RIGHT_CENTER,
                    msg,
                    theme::ui(11.5),
                    p.accent,
                );
                return;
            }
            let apply_r = Rect::from_min_size(
                Pos2::new(
                    bar.right() - theme::PAGE_INSET - 92.0,
                    bar.center().y - bh * 0.5,
                ),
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
