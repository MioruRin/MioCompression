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
    if app.list().is_empty() {
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                for (i, (key, label)) in [
                    (
                        Command::AddFiles.keys(),
                        if ext {
                            "添加压缩包"
                        } else {
                            "添加文件"
                        },
                    ),
                    (Command::AddFolder.keys(), "添加文件夹"),
                ]
                .iter()
                .enumerate()
                {
                    if i > 0 {
                        if ext || ui.available_width() < 200. {
                            break;
                        }
                        ui.add_space(10.);
                    }
                    widgets::keycap(ui, p, key);
                    caption(ui, p, *label);
                }
            },
        );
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
    if !per_source && blocked.is_none() {
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        actions.spacing_mut().item_spacing.x = 4.;
        if widgets::file_action(&mut actions, p, Some(Ic::Folder), "打开输出目录", 0., false)
            .clicked()
        {
            let folder = app.resolve_out();
            if folder.is_dir() {
                crate::sysdlg::reveal_dir(&folder);
            } else {
                app.toast("输出目录尚不存在或无法访问", true);
            }
        }
        if widgets::quiet_action(&mut actions, p, "复制路径", false)
            .on_hover_text(&actual_path)
            .clicked()
        {
            ui.ctx().copy_text(actual_path);
            app.toast("已复制输出路径", false);
        }
        bounds.max.x = actions.available_rect_before_wrap().right() - 8.;
    }
    let (label, line, ink, ic) = if let Some(reason) = blocked {
        ("请检查设置", reason, p.warn, Ic::Warn)
    } else {
        (
            if ext { "解压位置" } else { "输出文件" },
            display.as_str(),
            p.text3,
            Ic::FolderOutput,
        )
    };
    widgets::icon(
        ui.painter(),
        bounds.left_center() + vec2(10., 0.),
        18.,
        ic,
        ink,
        1.6,
        p.bg,
    );
    let x = bounds.left() + 28.;
    ui.painter().text(
        Pos2::new(x, bounds.center().y - 11.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(12.),
        ink,
    );
    let fit = if blocked.is_some() {
        widgets::ellipsize
    } else {
        widgets::compact_destination
    };
    let text = fit(ui, line, &theme::ui(13.), (bounds.right() - x).max(10.));
    ui.painter().text(
        Pos2::new(x, bounds.center().y + 10.),
        Align2::LEFT_CENTER,
        text,
        theme::ui(13.),
        p.text,
    );
    ui.interact(bounds, ui.id().with("result"), Sense::hover())
        .on_hover_text(line);
}
