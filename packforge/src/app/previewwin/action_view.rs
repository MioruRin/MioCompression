use super::*;
pub(super) fn menu(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    let Some(pos) = app.menu_position() else {
        return;
    };
    let count = app.sel().len();
    let folder = app.has_selected_dir();
    if count == 0 || (folder && count != 1) {
        *app.menu_mut() = None;
        if count != 0 {
            app.toast_mut()
                .post("请单独选择文件夹，或只选择文件".into(), false);
        }
        return;
    }
    let header = if count == 1 {
        preview::base_of(&app.sel()[0]).to_owned()
    } else {
        format!("已选择 {count} 项")
    };
    let mut items = Vec::new();
    if folder {
        items.push((Action::Open, ("进入目录", Some(Ic::Folder), "Enter")));
    } else {
        items.push((Action::ExtractHere, ("解压到此处", Some(Ic::Extract), "")));
        items.push((Action::Extract, ("解压到…", Some(Ic::Folder), "")));
        if count == 1 {
            items.push((Action::Open, ("打开文件", Some(Ic::Play), "Enter")));
        }
        if app.editable() {
            if count == 1 {
                items.push((Action::Rename, ("重命名…", Some(Ic::Pencil), "F2")));
            }
            items.push((Action::Delete, ("暂存删除", Some(Ic::Trash), "")));
        }
    }
    let labels: Vec<_> = items.iter().map(|it| it.1).collect();
    let (open, choice) = widgets::popup_menu(ctx, p, pos, &header, &labels);
    if !open {
        *app.menu_mut() = None;
    }
    if let Some(i) = choice {
        app.run(items[i].0, ctx);
    }
}

pub(super) fn rename_dialog(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    let Some(mut rn) = app.rename_mut().take() else {
        return;
    };
    let mut cancel = false;
    let mut accept = false;
    let response = widgets::dialog(ctx, p, "archive-rename", "重命名", |ui| {
        ui.add(mioui::Label::new(&rn.from).truncate())
            .on_hover_text(&rn.from);
        let field = widgets::line_edit(
            ui,
            p,
            mioui::TextEdit::singleline(&mut rn.text)
                .margin(theme::FIELD_PAD)
                .desired_width(f32::INFINITY),
        );
        if field.changed() {
            rn.bad = false;
        }
        if rn.bad {
            ui.colored_label(p.err, "请输入有效文件名，不含路径或特殊字符。");
        } else {
            widgets::description(ui, p, "确认后暂存改名，应用改动时写入归档。");
        }
        accept = field.lost_focus() && ui.input(|i| i.key_pressed(mioui::Key::Enter));
        widgets::dialog_actions(ui, |ui| {
            accept |= widgets::button(ui, p, "确认改名", None, true, true, 34.).clicked();
            cancel = widgets::button(ui, p, "取消", None, false, true, 34.).clicked();
        });
    });
    if cancel || response.should_close() {
        return;
    }
    app.rename(rn, accept);
}
pub(super) fn toast(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    app.toast_mut().show(ctx, p);
}
