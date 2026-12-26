//! 单个归档的内嵌浏览、搜索和按项解压。
use super::*;
pub(super) fn archive(app: &mut App, ui: &mut Ui, p: &Pal) {
    if app.desk.source != app.list()[0] {
        app.desk.source = app.list()[0].clone();
        app.desk.folder.clear();
        app.desk.query.clear();
    }
    ui.add_space(theme::GAP_3);
    let wide = ui.available_width() >= 488.;
    ui.horizontal(|ui| {
        widgets::section_title(ui, p, "归档内容");
        if wide {
            if let Some((
                _,
                preview::Preview::List {
                    files,
                    bytes: total,
                    more: false,
                    ..
                },
            )) = &app.files.preview
            {
                caption(
                    ui,
                    p,
                    format!("  {files} 项   ·   展开后 {}", bytes(*total)),
                );
            }
        }
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let src = app.desk.source.clone();
            ui.add_enabled_ui(!app.busy(), |ui| {
                if widgets::toolbar_action(ui, p, Ic::Check, "校验", ui.available_width() < 272.)
                    .on_hover_text("校验归档完整性，不解压到磁盘")
                    .clicked()
                {
                    app.start_verify(src.clone());
                }
            });
            if widgets::toolbar_action(
                ui,
                p,
                Ic::OpenArchive,
                "浏览归档",
                ui.available_width() < 156.,
            )
            .on_hover_text("在独立窗口查看文件、预览和解压所选项")
            .clicked()
            {
                previewwin::open(app, src);
            }
        });
    });
    match &app.files.preview {
        Some((
            _,
            preview::Preview::List {
                items,
                files,
                bytes: total,
                more,
            },
        )) => {
            if items.is_empty() && app.files.preview_rx.is_some() {
                reading(ui, p);
                return;
            }
            if !wide || *more {
                caption(
                    ui,
                    p,
                    format!(
                        "{} 项   ·   展开后 {}{}",
                        files,
                        bytes(*total),
                        if *more {
                            "   ·   仅显示前 5000 项"
                        } else {
                            ""
                        }
                    ),
                );
            }
            widgets::search_field(
                ui,
                p,
                &mut app.desk.query,
                "搜索归档内的文件和文件夹",
                ui.available_width(),
            );
            let dir = &mut app.desk.folder;
            let q = app.desk.query.trim().to_lowercase();
            if q.is_empty() && !dir.is_empty() {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
                if let Some(path) = widgets::breadcrumbs(ui, p, r, "根目录", dir) {
                    *dir = if path.is_empty() {
                        path
                    } else {
                        format!("{path}/")
                    };
                }
            }
            let cache = &mut app.desk.directory_cache;
            if cache
                .as_ref()
                .is_some_and(|v| v.folder != *dir || v.query != q)
            {
                *cache = None;
            }
            let nodes = &cache
                .get_or_insert_with(|| {
                    let mut map = std::collections::BTreeMap::new();
                    for item in items {
                        let name = item.name.replace('\\', "/");
                        let (s, folder) = if q.is_empty() {
                            let Some(tail) = name.strip_prefix(dir.as_str()) else {
                                continue;
                            };
                            let s = tail.split('/').next().unwrap_or("");
                            (s, item.is_dir || tail.contains('/'))
                        } else {
                            if !name.to_lowercase().contains(&q) {
                                continue;
                            }
                            (name.trim_end_matches('/'), item.is_dir)
                        };
                        if !s.is_empty() {
                            map.insert((!folder, s.to_owned()), item.size);
                        }
                    }
                    DirectoryCache {
                        folder: dir.clone(),
                        query: q.clone(),
                        nodes: map.into_iter().collect(),
                    }
                })
                .nodes;
            let mut selected = None;
            let mut extract = None;
            if nodes.is_empty() {
                caption(
                    ui,
                    p,
                    if q.is_empty() {
                        "目录为空"
                    } else {
                        "未找到匹配项"
                    },
                );
            }
            ui.spacing_mut().item_spacing.y = 0.;
            if !nodes.is_empty() {
                widgets::file_head(ui, p, 46.);
            }
            ScrollArea::vertical()
                .id_salt(("tree", dir.clone(), &q))
                .show_rows(ui, widgets::FILE_ROW_H, nodes.len(), |ui, range| {
                    for i in range {
                        let ((file, name), size) = &nodes[i];
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), widgets::FILE_ROW_H),
                            Sense::hover(),
                        );
                        let hot = widgets::file_row_bg(ui, p, rect);
                        let size = if *file { bytes(*size) } else { String::new() };
                        let cropped = widgets::file_cells(
                            ui,
                            p,
                            rect,
                            46.,
                            widgets::FileEntry {
                                icon: widgets::file_icon(name, !file),
                                name,
                                kind: &widgets::file_kind(name, !file),
                                size: &size,
                            },
                        );
                        let path = if q.is_empty() {
                            format!("{dir}{name}")
                        } else {
                            name.clone()
                        };
                        let hit = rect.with_max_x(rect.right() - 46.);
                        let open = ui
                            .interact(hit, ui.id().with(("entry", i)), Sense::click())
                            .on_hover_cursor(mioui::CursorIcon::PointingHand);
                        let open = if cropped {
                            open.on_hover_text(&path)
                        } else {
                            open
                        }
                        .clicked();
                        if *file {
                            let mut actions = ui.new_child(
                                mioui::UiBuilder::new()
                                    .max_rect(
                                        rect.with_min_x(rect.right() - 46.)
                                            .with_max_x(rect.right() - 4.),
                                    )
                                    .layout(mioui::Layout::right_to_left(mioui::Align::Center)),
                            );
                            if widgets::file_action(
                                &mut actions,
                                p,
                                Some(Ic::FolderOutput),
                                "解压到…",
                                hot,
                                false,
                            )
                            .clicked()
                            {
                                extract = Some(path);
                            } else if open {
                                selected = Some(path);
                            }
                        } else if open {
                            app.desk.query.clear();
                            *dir = format!("{path}/");
                        }
                    }
                });
            if let Some(name) = extract {
                if !app.busy() && app.ui.pick_job.is_none() {
                    app.desk.single = Some((app.desk.source.clone(), name));
                    app.pick(PendingPick::SingleExtract);
                } else {
                    app.toast("请先完成当前操作", true);
                }
            }
            if let Some(name) = selected {
                previewwin::open_entry(app, app.desk.source.clone(), name);
            }
        }
        Some((_, preview::Preview::Locked { wrong })) => {
            caption(
                ui,
                p,
                if *wrong {
                    "密码不正确，请重新输入"
                } else {
                    "目录已加密，请填写解压密码"
                },
            );
            if widgets::button_ex(
                ui,
                p,
                "解锁目录",
                None,
                widgets::BtnKind::Secondary,
                !app.pw.password.is_empty(),
                30.,
            )
            .clicked()
            {
                app.desk.directory_cache = None;
                app.files.preview = None;
                app.files.preview_rx = None;
            }
        }
        Some((_, preview::Preview::Info { lines, note })) => {
            for (a, b) in lines {
                caption(ui, p, format!("{a}   {b}"));
            }
            caption(ui, p, note);
        }
        Some((_, preview::Preview::Failed(e))) => {
            ui.colored_label(p.err, e);
        }
        None => reading(ui, p),
    }
}
/// 归档目录读取中的占位：14 号转圈与说明同一行、垂直居中，左对齐到内容左缘。
fn reading(ui: &mut Ui, p: &Pal) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.add(mioui::Spinner::new().size(14.));
        caption(ui, p, "正在读取目录…");
    });
}
