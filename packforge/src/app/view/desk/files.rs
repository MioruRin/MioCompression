//! 输入清单、行内操作和多选。
use super::*;

fn toolbar(app: &mut App, ui: &mut Ui, p: &Pal, ext: bool, n: usize) {
    let compact = ui.available_width() < 414.;
    ui.horizontal(|ui| {
        heading(
            ui,
            if ext && n > 1 {
                "批量解压"
            } else if ext {
                "解压文件"
            } else {
                "压缩文件"
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if n > 0 {
                if widgets::toolbar_action(ui, p, Ic::Trash, "清空", compact)
                    .on_hover_text("清空本页清单，保留源文件")
                    .clicked()
                {
                    app.dispatch(ui.ctx(), Command::Clear);
                }
                let (divider, _) = ui.allocate_exact_size(vec2(1., 14.), Sense::hover());
                ui.painter().rect_filled(divider, 0, p.border);
            }
            if !ext
                && widgets::toolbar_action(ui, p, Ic::FolderPlus, "添加文件夹", compact && n > 0)
                    .on_hover_text(format!("添加文件夹（{}）", Command::AddFolder.keys()))
                    .clicked()
            {
                app.dispatch(ui.ctx(), Command::AddFolder);
            }
            let label = if ext {
                "添加压缩包"
            } else {
                "添加文件"
            };
            if widgets::toolbar_action(ui, p, Ic::FilePlus, label, false)
                .on_hover_text(format!("{label}（{}）", Command::AddFiles.keys()))
                .clicked()
            {
                app.dispatch(ui.ctx(), Command::AddFiles);
            }
        });
    });
}

fn selection_bar(app: &mut App, ui: &mut Ui, p: &Pal, n: usize) {
    let chosen = app.edit().selected.len();
    let undo = app.edit().undo_count();
    let wide = ui.available_width() >= 460.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        ui.set_min_height(26.);
        if n == 0 {
            caption(ui, p, format!("已移除 {undo} 项"));
        } else if chosen > 0 && !wide {
            caption(ui, p, format!("已选 {chosen} / {n}"));
        } else {
            caption(ui, p, format!("{n} 项   ·   {}", app.input_total_label()));
            if chosen > 0 {
                ui.label(
                    T::new(format!("已选 {chosen} 项"))
                        .font(theme::semibold(12.))
                        .color(p.accent),
                );
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if chosen > 0 {
                if widgets::quiet_action(ui, p, "移除所选", true)
                    .on_hover_text("从清单移除所选项，保留源文件（Delete）")
                    .clicked()
                {
                    app.dispatch(ui.ctx(), Command::RemoveSelected);
                    return;
                }
                if widgets::quiet_action(ui, p, "取消选择", false)
                    .on_hover_text(Command::Escape.keys())
                    .clicked()
                {
                    app.dispatch(ui.ctx(), Command::Escape);
                }
            } else if n > 1
                && widgets::quiet_action(ui, p, "全选", false)
                    .on_hover_text(Command::SelectAll.keys())
                    .clicked()
            {
                app.dispatch(ui.ctx(), Command::SelectAll);
            }
            if undo > 0
                && widgets::inline_link(ui, p, "撤销移除")
                    .on_hover_text(format!(
                        "恢复上次移除的 {undo} 项（{}）",
                        Command::Undo.keys()
                    ))
                    .clicked()
            {
                app.dispatch(ui.ctx(), Command::Undo);
            }
        });
    });
}

pub(super) fn files(app: &mut App, ui: &mut Ui, p: &Pal, ext: bool) {
    let n = app.list().len();
    toolbar(app, ui, p, ext, n);
    if n > 0 || app.edit().undo_count() > 0 {
        selection_bar(app, ui, p, app.list().len());
    }
    let n = app.list().len();
    if n == 0 {
        ui.add_space(8.);
        if widgets::drop_zone(ui, p, ext, true) {
            app.dispatch(ui.ctx(), Command::AddFiles);
        }
        return;
    }
    ui.spacing_mut().item_spacing.y = 0.;
    if !(ext && n == 1) {
        widgets::file_head(ui, p, ROW_ACTIONS_W);
    }
    if ext && n == 1 {
        row(app, ui, p, 0);
        ui.spacing_mut().item_spacing.y = theme::GAP_2;
        if app.ui.page == Page::Extract && app.list().len() == 1 {
            super::archive::archive(app, ui, p);
        }
    } else {
        rows(app, ui, p);
        ui.add_space(14.);
        if widgets::drop_zone(ui, p, ext, false) {
            app.dispatch(ui.ctx(), Command::AddFiles);
        }
    }
}

pub(super) const ROW_ACTIONS_W: f32 = 78.;
pub(super) fn rows(app: &mut App, ui: &mut Ui, p: &Pal) {
    let n = app.list().len();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        ui.spacing_mut().scroll.floating_allocated_width = 0.;
        ScrollArea::vertical()
            .id_salt("files")
            .auto_shrink([false, true])
            .show_rows(ui, widgets::FILE_ROW_H, n, |ui, range| {
                for i in range {
                    if i < app.list().len() {
                        row(app, ui, p, i);
                    }
                }
            });
    });
}
fn row(app: &mut App, ui: &mut Ui, p: &Pal, i: usize) {
    let path = app.list()[i].clone();
    let (name, kind) = app.input_label(&path);
    let kind = if kind.is_empty() {
        "文件".to_string()
    } else {
        kind
    };
    let folder = app.ui.page != Page::Extract && path.is_dir();
    let arc = !folder
        && (app.ui.page == Page::Extract
            || matches!(preview::kind_of(&name, false), preview::Kind::Archive));

    ui.push_id(i, |ui| {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, widgets::FILE_ROW_H), Sense::hover());
        let selected = !app.quick && app.edit().selected.contains(&i);
        if selected {
            ui.painter()
                .rect_filled(rect, theme::RADIUS, theme::mix(p.bg, p.mark, 0.13));
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min + vec2(0., 7.), vec2(3., rect.height() - 14.)),
                1,
                p.mark,
            );
        }
        let hot = widgets::file_row_bg(ui, p, rect);
        let ic = if arc {
            Ic::Zip
        } else {
            widgets::file_icon(&name, folder)
        };
        let size = app.size_of(&path).map(bytes).unwrap_or_else(|| "…".into());
        widgets::file_cells(
            ui,
            p,
            rect,
            ROW_ACTIONS_W,
            widgets::FileEntry {
                icon: ic,
                name: &name,
                kind: &kind,
                size: &size,
            },
        );

        let hit = rect.with_max_x(rect.right() - ROW_ACTIONS_W);
        let action = if arc {
            "浏览归档"
        } else {
            "在资源管理器中显示"
        };
        let tip = if app.quick {
            format!("{}\n单击{action}", path.display())
        } else {
            format!("{}\n双击{action}，按 Ctrl 或 Shift 多选", path.display())
        };
        let r = ui
            .interact(hit, ui.id().with("name"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        widgets::focus_ring(ui, p, &r);
        let m = ui.input(|i| i.modifiers);
        if !app.quick && r.clicked() {
            app.dispatch(ui.ctx(), Command::Select(i, m.command, m.shift));
        }
        if (app.quick && r.clicked()) || (r.double_clicked() && !m.command && !m.shift) {
            if arc {
                previewwin::open(app, path.clone());
            } else {
                locate(&path);
            }
        }

        // 行尾动作区：固定在右侧，表头与各行的列线因此保持对齐
        let ar = Rect::from_min_max(
            Pos2::new(rect.right() - ROW_ACTIONS_W + 4., rect.top()),
            Pos2::new(rect.right() - 4., rect.bottom()),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ar)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.;
        if widgets::file_action(&mut child, p, Some(Ic::Close), "移出列表", hot, false).clicked()
        {
            app.dispatch(ui.ctx(), Command::RemoveOne(i));
            return;
        }
        if arc {
            let id = child.make_persistent_id(("actions", &path));
            let open = child.memory(|m| m.is_popup_open(id));
            let button = widgets::file_action(&mut child, p, None, "更多操作", hot, open);
            if button.clicked() || r.secondary_clicked() {
                child.memory_mut(|m| m.toggle_popup(id));
            }
            let side = if child.ctx().screen_rect().bottom() - button.rect.bottom() < 170. {
                egui::AboveOrBelow::Above
            } else {
                egui::AboveOrBelow::Below
            };
            let mut anchor = button.clone();
            anchor.rect = anchor.rect.expand2(vec2(0., 4.));
            egui::popup::popup_above_or_below_widget(
                &child,
                id,
                &anchor,
                side,
                egui::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_width(180.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    if widgets::menu_item(ui, p, "在文件夹中显示", Some(Ic::Folder), false)
                        .clicked()
                    {
                        locate(&path);
                    }
                    if widgets::menu_item(ui, p, "浏览归档", Some(Ic::Zip), false).clicked() {
                        previewwin::open(app, path.clone());
                    }
                    widgets::menu_separator(ui, p);
                    ui.add_enabled_ui(!app.busy(), |ui| {
                        if widgets::menu_item(ui, p, "校验归档", Some(Ic::Check), false).clicked()
                        {
                            app.start_verify(path.clone());
                        }
                        if widgets::menu_item(ui, p, "解压到此处", Some(Ic::Extract), false)
                            .clicked()
                        {
                            app.extract_archive_here(path.clone());
                        }
                        if widgets::menu_item(ui, p, "再次压缩", Some(Ic::Archive), false).clicked()
                        {
                            app.compress_now(ui.ctx(), vec![path.clone()]);
                        }
                    });
                },
            );
        } else if widgets::file_action(
            &mut child,
            p,
            Some(Ic::Folder),
            if folder {
                "打开文件夹"
            } else {
                "在文件夹中显示"
            },
            hot,
            false,
        )
        .clicked()
        {
            locate(&path);
        }
    });
}
fn locate(path: &std::path::Path) {
    if path.is_dir() {
        crate::sysdlg::reveal_dir(path);
    } else {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
}
