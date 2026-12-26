//! 输入清单、行内操作和多选。
use super::*;

fn toolbar(app: &mut Screen, ui: &mut Ui, p: &Pal, ext: bool, n: usize) {
    let compact = ui.available_width() < 440.;
    ui.horizontal(|ui| {
        heading(
            ui,
            if ext && n > 1 {
                "批量解压"
            } else if ext {
                "解压文件"
            } else {
                "新建归档"
            },
        );
        if n == 0 {
            return;
        }
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            if widgets::toolbar_action(ui, p, Ic::Trash, "清空", compact)
                .on_hover_text("清空本页清单，保留源文件")
                .clicked()
            {
                app.dispatch(ui.ctx(), Command::Clear);
            }
            let (divider, _) = ui.allocate_exact_size(vec2(1., 14.), Sense::hover());
            ui.painter().rect_filled(divider, 0, p.border);
            if !ext
                && widgets::toolbar_action(ui, p, Ic::FolderPlus, "添加文件夹", compact)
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

fn selection_bar(app: &mut Screen, ui: &mut Ui, p: &Pal, n: usize) {
    let chosen = app.edit().selected.len();
    let undo = app.edit().undo_count();
    let wide = ui.available_width() >= 460.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        ui.set_min_height(26.);
        if n == 0 {
            caption(ui, p, format!("已移除 {undo} 项"));
        } else if n == 1 && chosen == 0 {
            caption(
                ui,
                p,
                if app.ui().page == Page::Extract {
                    "源归档"
                } else {
                    "待压缩文件"
                },
            );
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
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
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

pub(super) fn files(app: &mut Screen, ui: &mut Ui, p: &Pal, ext: bool) {
    let n = app.list().len();
    ui.set_display_cache(Some(&app.ui().page_labels));
    toolbar(app, ui, p, ext, n);
    let n = app.list().len();
    let mut scene = widgets::stage(
        ui,
        "inputs",
        n == 0,
        if n == 0 {
            widgets::Route::Back
        } else {
            widgets::Route::Forward
        },
    );
    let ui = &mut scene;
    widgets::work_area(
        ui.ctx(),
        ui.available_rect_before_wrap().intersect(ui.clip_rect()),
    );
    ui.add_space(if n == 0 {
        widgets::HEADER - theme::CONTROL_H - theme::GAP_2
    } else {
        2.
    });
    if n > 0 || app.edit().undo_count() > 0 {
        selection_bar(app, ui, p, app.list().len());
    }
    let n = app.list().len();
    if n == 0 {
        if let Some(which) = widgets::empty_input(
            ui,
            p,
            ext,
            [Command::AddFiles.keys(), Command::AddFolder.keys()],
        ) {
            app.dispatch(
                ui.ctx(),
                match which {
                    widgets::AddSource::Files => Command::AddFiles,
                    widgets::AddSource::Folder => Command::AddFolder,
                },
            );
        }
        return;
    }
    ui.spacing_mut().item_spacing.y = 0.;
    widgets::hairline(ui, p);
    if n == 1 && ext {
        row(app, ui, p, 0, widgets::Placement::STILL);
        if app.list().len() == 1 {
            ui.spacing_mut().item_spacing.y = theme::GAP_2;
            super::archive::archive(app, ui, p);
        }
    } else {
        rows(app, ui, p);
    }
}

pub(super) fn action_width(width: f32) -> f32 {
    if width < 480. {
        42.
    } else {
        ROW_ACTIONS_W
    }
}
pub(super) const ROW_ACTIONS_W: f32 = 78.;
pub(super) fn rows(app: &mut Screen, ui: &mut Ui, p: &Pal) {
    // 快捷窗口会直接调用行列表，离开列表后不向表单传播。
    ui.set_display_cache(Some(&app.ui().page_labels));
    let n = app.list().len();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        ui.spacing_mut().scroll.floating_allocated_width = 0.;
        ScrollArea::vertical()
            .id_salt("files")
            .auto_shrink([false, true])
            .show_rows(
                ui,
                if app.quick() {
                    widgets::FILE_ROW_H
                } else {
                    widgets::SOURCE_H
                },
                n,
                |ui, range| {
                    let movement = widgets::flow(
                        ui,
                        "input-rows",
                        n,
                        range.clone().map(|i| (i, &app.list()[i])),
                    );
                    for (i, placement) in range.zip(movement) {
                        if i < app.list().len() {
                            row(app, ui, p, i, placement);
                        }
                    }
                },
            );
    });
}
fn row(app: &mut Screen, ui: &mut Ui, p: &Pal, i: usize, placement: widgets::Placement) {
    let path = app.list()[i].clone();
    let (name, kind) = app.input_label(&path);
    let kind = if kind.is_empty() {
        "文件".to_string()
    } else {
        kind
    };
    let folder = app.input_is_folder(&path);
    let arc = app.input_is_archive(&path, &name);

    ui.push_id(mioui::Id::new(&path), |ui| {
        let w = ui.available_width();
        let height = if app.quick() {
            widgets::FILE_ROW_H
        } else {
            widgets::SOURCE_H
        };
        let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
        let actions = action_width(w);
        let narrow = actions < ROW_ACTIONS_W;
        let rect = placement.apply(ui, rect);
        let selected = !app.quick() && app.edit().selected.contains(&i);
        let hot = if app.quick() {
            1.
        } else {
            widgets::file_surface(ui, p, rect, selected)
        };
        let ic = if arc {
            Ic::Zip
        } else {
            widgets::file_icon(&name, folder)
        };
        let size = app.size_of(&path).map(bytes).unwrap_or_else(|| "—".into());
        let entry = widgets::FileEntry {
            icon: ic,
            name: &name,
            kind: &kind,
            size: &size,
        };
        let cropped = if app.quick() {
            widgets::file_cells(ui, p, rect, actions, entry)
        } else {
            widgets::input_item(ui, p, rect.with_max_x(rect.right() - actions), entry, &path)
        };
        let hit = rect.with_max_x(rect.right() - actions);
        let r = ui
            .interact(hit, ui.id().with("name"), Sense::click())
            .on_hover_cursor(mioui::CursorIcon::PointingHand);
        let r = if cropped || !app.quick() {
            r.on_hover_text(path.display().to_string())
        } else {
            r
        };
        widgets::focus_ring(ui, p, &r);
        let m = ui.input(|i| i.modifiers);
        if !app.quick() && r.clicked() {
            app.dispatch(ui.ctx(), Command::Select(i, m.command, m.shift));
        }
        if (app.quick() && r.clicked()) || (r.double_clicked() && !m.command && !m.shift) {
            if arc {
                app.show_archive(path.clone());
            } else {
                app.file_intent(crate::app::FileIntent::Locate(path.clone()));
            }
        }

        // 行尾动作区：固定在右侧，表头与各行的列线因此保持对齐
        let ar = Rect::from_min_max(
            Pos2::new(rect.right() - actions + 4., rect.top()),
            Pos2::new(rect.right() - 4., rect.bottom()),
        );
        let mut child = ui.new_child(
            mioui::UiBuilder::new()
                .max_rect(ar)
                .layout(mioui::Layout::right_to_left(mioui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.;
        if !narrow
            && widgets::file_action(&mut child, p, Some(Ic::Close), "移出列表", hot, false)
                .clicked()
        {
            app.dispatch(ui.ctx(), Command::RemoveOne(i));
            return;
        }
        if arc || narrow {
            let button = widgets::file_action(&mut child, p, None, "更多操作", hot, false);
            #[derive(Clone, Copy)]
            enum CommandItem {
                Locate,
                Remove,
                Browse,
                Verify,
                Extract,
                Repack,
            }
            use CommandItem::*;
            let items = [
                (
                    if folder {
                        "打开文件夹"
                    } else {
                        "在文件夹中显示"
                    },
                    Ic::Folder,
                    Locate,
                ),
                ("浏览归档", Ic::Zip, Browse),
                ("校验归档", Ic::Check, Verify),
                ("解压到此处", Ic::Extract, Extract),
                ("再次压缩", Ic::Archive, Repack),
                ("移出列表", Ic::Close, Remove),
            ];
            let mut visible = items;
            let mut count = if !arc {
                1
            } else if app.busy() {
                2
            } else {
                5
            };
            if narrow {
                visible[count] = items[5];
                count += 1;
            }
            if let Some(choice) = widgets::row_menu(
                &mut child,
                p,
                &button,
                &visible[..count],
                r.secondary_clicked(),
            ) {
                match choice {
                    Locate => app.file_intent(crate::app::FileIntent::Locate(path.clone())),
                    Remove => app.dispatch(ui.ctx(), Command::RemoveOne(i)),
                    Browse => app.show_archive(path.clone()),
                    Verify => {
                        app.task_intent(ui.ctx(), crate::app::TaskIntent::VerifyPath(path.clone()))
                    }
                    Extract => {
                        app.task_intent(ui.ctx(), crate::app::TaskIntent::ExtractHere(path.clone()))
                    }
                    Repack => {
                        app.task_intent(ui.ctx(), crate::app::TaskIntent::Repack(path.clone()))
                    }
                }
            }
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
            app.file_intent(crate::app::FileIntent::Locate(path.clone()));
        }
    });
}
