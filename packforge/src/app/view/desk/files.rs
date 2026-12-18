//! 拖放区、文件列表和归档目录。
use super::*;
fn hero(app: &mut App, ui: &mut Ui, p: &Pal, ext: bool) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter();
    let compact = rect.height() < 350.;
    let top = rect.top() + if compact { 0. } else { 7. };
    painter.text(
        Pos2::new(rect.left(), top),
        Align2::LEFT_TOP,
        if ext {
            "02   /   ARCHIVE INDEX"
        } else {
            "01   /   FILE INDEX"
        },
        theme::mono(11.),
        p.text2,
    );
    painter.text(
        Pos2::new(rect.right(), top),
        Align2::RIGHT_TOP,
        "000   ITEMS",
        theme::mono(11.),
        p.text3,
    );
    let area = Rect::from_min_max(
        rect.min + vec2(0., if compact { 32. } else { 47. }),
        rect.max - vec2(0., if compact { 49. } else { 64. }),
    );
    let resp = ui
        .interact(area, ui.id().with("drop-area"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        app.pick(PendingPick::AddInputs);
    }
    let t = widgets::motion(ui.ctx(), resp.id, resp.hovered(), 0.16);
    let grid = theme::mix(p.bg, theme::dash(p), 0.65 + 0.2 * t);
    painter.rect_filled(
        area,
        theme::RADIUS,
        theme::mix(p.bg, p.card, 0.19 + 0.48 * t),
    );
    let cx = area.center().x;
    let cy = area.center().y;
    let nx = (area.width() / 48.) as i32;
    let ny = (area.height() / 48.) as i32;
    for x in -nx..=nx {
        for y in -ny..=ny {
            if x.abs() < 6 && y.abs() < 3 {
                continue;
            }
            painter.circle_filled(
                Pos2::new(cx + 24. * x as f32, cy + 24. * y as f32),
                0.82,
                grid,
            );
        }
    }
    for (pt, x, y) in [
        (area.left_top(), 1., 1.),
        (area.left_bottom(), 1., -1.),
        (area.right_top(), -1., 1.),
        (area.right_bottom(), -1., -1.),
    ] {
        for delta in [vec2(x, 0.), vec2(0., y)] {
            painter.line_segment([pt, pt + delta * (14. + 7. * t)], Stroke::new(1.3, p.text2));
        }
    }
    let c = area.center();
    widgets::icon(
        painter,
        c - vec2(0., 44. + 3. * t),
        28.,
        if ext { Ic::Extract } else { Ic::FolderPlus },
        p.accent,
        1.6,
        p.bg,
    );
    painter.text(
        c,
        Align2::CENTER_CENTER,
        if ext {
            "将压缩包拖到这里"
        } else {
            "将文件或文件夹拖到这里"
        },
        theme::semibold(if compact { 19. } else { 23. }),
        p.text,
    );
    painter.text(
        c + vec2(0., 34.),
        Align2::CENTER_CENTER,
        if ext {
            "点击选择归档，预览文件内容"
        } else {
            "点击选择文件，支持多选"
        },
        theme::ui(13.),
        p.text3,
    );
    let bottom = area.bottom() + 9.;
    for (i, title) in (if ext {
        vec!["选择压缩包"]
    } else {
        vec!["选择文件", "选择文件夹"]
    })
    .iter()
    .enumerate()
    {
        let r = Rect::from_min_size(
            Pos2::new(rect.left() + 125. * i as f32, bottom),
            vec2(116., 36.),
        );
        let hit = ui
            .interact(r, ui.id().with(("add", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if hit.hovered() {
            p.accent_hover
        } else {
            p.text
        };
        widgets::icon(
            painter,
            r.left_center() + vec2(8., 0.),
            15.,
            Ic::Plus,
            color,
            1.5,
            p.bg,
        );
        painter.text(
            r.left_center() + vec2(23., 0.),
            Align2::LEFT_CENTER,
            title,
            theme::semibold(14.),
            color,
        );
        if hit.clicked() {
            app.pick(if i == 0 {
                PendingPick::AddInputs
            } else {
                PendingPick::AddFolders
            });
        }
    }
    if rect.width() > 400. {
        painter.text(
            Pos2::new(rect.right(), bottom + 18.),
            Align2::RIGHT_CENTER,
            "CTRL + O",
            theme::mono(11.),
            p.text3,
        );
    }
    ui.advance_cursor_after_rect(rect);
}
pub(super) fn files(app: &mut App, ui: &mut Ui, p: &Pal, ext: bool) {
    let n = app.list().len();
    if n == 0 {
        hero(app, ui, p, ext);
        return;
    }
    let title = match (ext, n) {
        (false, _) => "压缩文件",
        (true, 1) => "解压文件",
        _ => "批量解压",
    };
    let compact = ui.available_width() < if ext { 270. } else { 390. };
    ui.horizontal(|ui| {
        heading(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if widgets::toolbar_action(ui, p, Ic::Trash, "清空", compact).clicked() {
                app.clear_inputs();
            }
            let (divider, _) = ui.allocate_exact_size(vec2(1., 14.), Sense::hover());
            ui.painter().rect_filled(divider, 0, p.border);
            if !ext
                && widgets::toolbar_action(ui, p, Ic::FolderPlus, "添加文件夹", compact).clicked()
            {
                app.pick(PendingPick::AddFolders);
            }
            if widgets::toolbar_action(ui, p, Ic::Plus, "添加", compact).clicked() {
                app.pick(PendingPick::AddInputs);
            }
        });
    });
    if app.list().is_empty() {
        return;
    }
    caption(
        ui,
        p,
        format!(
            "{} 项    ·    {}",
            app.list().len(),
            bytes(app.total_input())
        ),
    );
    // 表头与行共用归档管理列表的列位：名称 / 类型 / 大小
    widgets::file_head(ui, p, ROW_ACTIONS_W);
    if ext && app.list().len() == 1 {
        row(app, ui, p, 0);
        if !app.list().is_empty() {
            archive(app, ui, p);
        }
    } else {
        rows(app, ui, p);
    }
}
/// 行尾动作区宽度：三枚 30px 图标按钮（打开位置 / 更多操作 / 移出列表）加间距。
pub(super) const ROW_ACTIONS_W: f32 = 102.;
pub(super) fn rows(app: &mut App, ui: &mut Ui, p: &Pal) {
    let n = app.list().len();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("files").show_rows(
            ui,
            widgets::FILE_ROW_H,
            n,
            |ui, range| {
                for i in range {
                    if i < app.list().len() {
                        row(app, ui, p, i);
                    }
                }
            },
        );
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
    let folder = path.is_dir();
    let arc = !folder
        && (app.ui.page == Page::Extract
            || matches!(preview::kind_of(&name, false), preview::Kind::Archive));

    ui.push_id(i, |ui| {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, widgets::FILE_ROW_H), Sense::hover());
        let hot = widgets::file_row_bg(ui, p, rect);
        let (kind_x, _) = widgets::file_cols(rect.right(), ROW_ACTIONS_W);
        let ic = if arc {
            Ic::Zip
        } else {
            widgets::file_icon(&name, folder)
        };
        let size = widgets::human_bytes(app.size_of(&path));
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

        // 名称热区：归档点击打开归档管理，其余在资源管理器中定位
        let hit = Rect::from_min_max(
            Pos2::new(rect.left() + 36., rect.top()),
            Pos2::new(kind_x - 8., rect.bottom()),
        );
        let r = ui
            .interact(hit, ui.id().with("name"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(path.display().to_string());
        if r.clicked() {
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
            app.remove_input(i);
            return;
        }
        if arc {
            let id = child.make_persistent_id(("actions", &path));
            let open = child.memory(|m| m.is_popup_open(id));
            let button = widgets::file_action(&mut child, p, None, "更多操作", hot, open);
            if button.clicked() {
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
fn archive(app: &mut App, ui: &mut Ui, p: &Pal) {
    if app.desk.source != app.list()[0] {
        app.desk.source = app.list()[0].clone();
        app.desk.folder.clear();
        app.desk.query.clear();
    }
    // 文件表行底已有发丝线，不再叠第二条分隔线
    ui.add_space(theme::GAP_2);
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
            widgets::line_edit(
                ui,
                p,
                TextEdit::singleline(&mut app.desk.query)
                    .hint_text("搜索归档内容")
                    .margin(theme::FIELD_PAD)
                    .desired_width(f32::INFINITY),
            );
            let dir = &mut app.desk.folder;
            let q = app.desk.query.trim().to_lowercase();
            if q.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let mut jump = None;
                    if widgets::inline_link(ui, p, "根目录").clicked() {
                        jump = Some(String::new());
                    }
                    let mut part = String::new();
                    for seg in dir.split('/').filter(|s| !s.is_empty()) {
                        part.push_str(seg);
                        part.push('/');
                        ui.label("/");
                        if widgets::inline_link(ui, p, seg).clicked() {
                            jump = Some(part.clone());
                        }
                    }
                    if let Some(s) = jump {
                        *dir = s;
                    }
                });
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
            if !nodes.is_empty() {
                widgets::file_head(ui, p, ROW_ACTIONS_W);
            }
            ui.spacing_mut().item_spacing.y = 0.;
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
                        let size = if *file { bytes(*size) } else { "—".into() };
                        widgets::file_cells(
                            ui,
                            p,
                            rect,
                            ROW_ACTIONS_W,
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
                        let hit = rect.with_max_x(rect.right() - ROW_ACTIONS_W);
                        let open = ui
                            .interact(hit, ui.id().with(("entry", i)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(&path)
                            .clicked();
                        if *file {
                            let mut actions = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(
                                        rect.with_min_x(rect.right() - ROW_ACTIONS_W)
                                            .with_max_x(rect.right() - 4.),
                                    )
                                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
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
        ui.add(egui::Spinner::new().size(14.));
        caption(ui, p, "正在读取目录…");
    });
}
