//! 页脚显示实际落点，开始操作与键盘命令复用同一套校验。
use super::*;
pub(super) fn start_action(app: &App, ui: &mut Ui, p: &Pal, r: Rect, ext: bool) -> bool {
    let reason = app.start_blocker();
    let label = if app.enqueueing() {
        "加入队列"
    } else if ext {
        "开始解压"
    } else {
        "开始压缩"
    };
    let n = app.list().len();
    let title = if !app.edit().selected.is_empty() && n > 1 {
        format!("{label}（全部 {n} 项）")
    } else {
        label.to_owned()
    };
    let keys = Command::Start.keys();
    widgets::primary_action(
        ui,
        p,
        r,
        &title,
        keys,
        format!("{label}，处理清单中的全部 {n} 项（{keys}）"),
        reason,
    )
}

pub(super) fn output_status(app: &mut App, ui: &mut Ui, p: &Pal, r: Rect, ext: bool) {
    let empty = app.list().is_empty();
    let ui = &mut widgets::pane(ui, "result-line", r);
    widgets::refresh_content(ui, "output-path", (empty, app.opt.format.code(), ext));
    if empty {
        let mut tools = ui.new_child(
            mioui::UiBuilder::new()
                .id_salt("input-keys")
                .max_rect(r)
                .layout(mioui::Layout::left_to_right(mioui::Align::Center)),
        );
        tools.spacing_mut().item_spacing.x = 8.;
        let mut shortcut = |keys: &str, action: &str| {
            widgets::keycap(&mut tools, p, keys);
            tools.label(T::new(action).font(theme::ui(12.)).color(p.text3));
            tools.add_space(10.);
        };
        shortcut(
            Command::AddFiles.keys(),
            if ext {
                "添加压缩包"
            } else {
                "添加文件"
            },
        );
        if !ext && r.width() >= 300. {
            shortcut(Command::AddFolder.keys(), "添加文件夹");
        }
        return;
    }
    let blocked = app.start_blocker();
    let route = app.desk.route(app.list().len() > 1);
    let per_source = ext && route.per_source();
    let destination = destination(app);
    let display = destination.replace('/', "\\");
    let actual_path = if ext && (route.creates_folder() && app.list().len() > 1 || route.smart()) {
        app.resolve_out().display().to_string()
    } else {
        destination
    };
    let mut bounds = r;
    let compact = r.width() < 532.;
    if !per_source {
        let mut actions = ui.new_child(
            mioui::UiBuilder::new()
                .max_rect(r)
                .layout(mioui::Layout::right_to_left(mioui::Align::Center)),
        );
        actions.spacing_mut().item_spacing.x = 3.;
        if widgets::quiet_action(&mut actions, p, "浏览…", false).clicked() {
            app.pick(PendingPick::BrowseOut);
        }
        if blocked.is_none() {
            let (copy, open) = if compact {
                let button = widgets::file_action(&mut actions, p, None, "输出操作", 0., false);
                let selected = widgets::row_menu(
                    &mut actions,
                    p,
                    &button,
                    &[
                        ("复制路径", Ic::Copy, (true, false)),
                        ("打开输出目录", Ic::Folder, (false, true)),
                    ],
                    false,
                );
                selected.unwrap_or_default()
            } else {
                let open = widgets::file_action(
                    &mut actions,
                    p,
                    Some(Ic::Folder),
                    "打开输出目录",
                    0.,
                    false,
                )
                .clicked();
                let copy =
                    widgets::file_action(&mut actions, p, Some(Ic::Copy), "复制路径", 0., false)
                        .on_hover_text(&actual_path)
                        .clicked();
                (copy, open)
            };
            if open {
                let folder = app.resolve_out();
                if folder.is_dir() {
                    crate::sysdlg::reveal_dir(&folder);
                } else {
                    app.toast("输出目录尚不存在或无法访问", true);
                }
            }
            if copy {
                ui.ctx().copy_text(actual_path);
                app.toast("已复制输出路径", false);
            }
        }
        bounds.max.x = actions.available_rect_before_wrap().right() - 8.;
    }
    if let Some(reason) = blocked {
        let x = bounds.left() + 34.;
        widgets::icon(
            ui.painter(),
            bounds.left_center() + vec2(12., 0.),
            19.,
            Ic::Warn,
            p.warn,
            1.5,
            p.bg,
        );
        let text = widgets::ellipsize(ui, reason, &theme::ui(13.), (bounds.right() - x).max(1.));
        ui.painter().text(
            Pos2::new(x, bounds.center().y),
            Align2::LEFT_CENTER,
            &text,
            theme::ui(13.),
            p.warn,
        );
        if text != reason {
            ui.interact(bounds, ui.id().with("result"), Sense::hover())
                .on_hover_text(reason);
        }
        return;
    }
    let (name, location, icon) = if ext {
        let title = if route.smart() {
            "解压位置 · 智能整理"
        } else {
            "解压位置"
        };
        (title.to_string(), display.clone(), Ic::Folder)
    } else {
        (
            app.out_file_name(),
            app.resolve_out().display().to_string().replace('/', "\\"),
            Ic::Zip,
        )
    };
    widgets::source_location(
        ui,
        p,
        bounds,
        icon,
        &name,
        if ext { "" } else { "输出到" },
        &location,
    );
    ui.interact(bounds, ui.id().with("result"), Sense::hover())
        .on_hover_text(display);
}
