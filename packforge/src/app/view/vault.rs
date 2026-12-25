//! 密码库只按备注搜索。查看、填入、删除必须分别明确触发。
use super::*;
use crate::vault::Entry;
use egui::{RichText as T, Ui};

pub(super) enum Delete {
    One(Entry),
    All,
}

#[derive(Clone, Copy)]
enum Action {
    Fill,
    Reveal,
    Edit,
    Delete,
}

fn editor(app: &mut App, original: Option<Entry>) {
    app.pw.vault_reveal = None;
    app.pw.pw_edit = Some(PwEdit {
        pw: original
            .as_ref()
            .map(|e| e.password.clone())
            .unwrap_or_default(),
        note: original
            .as_ref()
            .map(|e| e.note.clone())
            .unwrap_or_default(),
        original,
        reveal: false,
        error: None,
    });
}

fn confirm_delete(app: &mut App, ui: &Ui, p: &Pal) {
    let Some(request) = &app.desk.vault_delete else {
        return;
    };
    let (title, detail, action) = match request {
        Delete::One(e) => (
            "删除这条密码？",
            format!("将永久删除「{}」的密码和备注。", e.note),
            "删除密码",
        ),
        Delete::All => (
            "清空密码库？",
            format!(
                "将永久删除全部 {} 条密码及备注，此操作无法撤销。",
                app.pw.vault.entries.len()
            ),
            "全部清空",
        ),
    };
    if let Some(yes) = widgets::confirm_danger(ui.ctx(), p, "vault-delete", title, &detail, action)
    {
        if yes {
            let outcome = match request {
                Delete::One(e) => app.pw.vault.remove(&e.password),
                Delete::All => app.pw.vault.clear(),
            };
            match outcome {
                Ok(()) => {
                    app.pw.vault_reveal = None;
                    if app.pw.vault.entries.is_empty() {
                        app.desk.vault_query.clear();
                    }
                    app.toast("已更新密码库", false);
                }
                Err(error) => app.toast(error, true),
            }
        }
        app.desk.vault_delete = None;
    }
}

fn row(ui: &mut Ui, p: &Pal, entry: &Entry, revealed: bool) -> Option<Action> {
    let mut action = None;
    let note = if entry.note.is_empty() {
        "未备注"
    } else {
        &entry.note
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let width = ui.available_width();
        let (r, _) =
            ui.allocate_exact_size(egui::vec2(width - 210., widgets::SOURCE_H), Sense::hover());
        let line_rect = r.with_max_x(r.left() + width);
        let hovering = ui.rect_contains_pointer(line_rect);
        let at = r.left_center();
        let hot = widgets::motion(
            ui.ctx(),
            ui.id().with("vault-line"),
            hovering || revealed,
            widgets::Motion::Hover,
        );
        ui.painter().rect_filled(
            line_rect.expand2(egui::vec2(6., 0.)),
            theme::RADIUS,
            widgets::fade(p.hover, hot),
        );
        let left = at + egui::vec2(widgets::controls::LABEL_START, 0.);
        let center = at + egui::vec2(20., 0.);
        widgets::object(ui.painter(), p, center, 30., Ic::Lock);

        let name = widgets::ellipsize(ui, note, &theme::semibold(14.), r.width() - 54.);
        ui.painter().text(
            left - egui::vec2(0., 10.),
            egui::Align2::LEFT_CENTER,
            name,
            theme::semibold(14.),
            p.text,
        );
        let usage = if entry.uses == 0 {
            "尚未使用".into()
        } else {
            format!("已使用 {} 次", entry.uses)
        };
        let font = if revealed {
            theme::mono(12.5)
        } else {
            theme::ui(12.)
        };
        let line = widgets::ellipsize(
            ui,
            if revealed { &entry.password } else { &usage },
            &font,
            r.width() - 54.,
        );
        ui.painter().text(
            left + egui::vec2(0., 11.),
            egui::Align2::LEFT_CENTER,
            line,
            font,
            if revealed { p.text } else { p.text3 },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let more = widgets::file_action(ui, p, None, "更多操作", 0., false);
            action = widgets::row_menu(
                ui,
                p,
                &more,
                &[
                    (
                        if revealed {
                            "隐藏密码"
                        } else {
                            "显示密码"
                        },
                        if revealed { Ic::EyeOff } else { Ic::Eye },
                        Action::Reveal,
                    ),
                    ("编辑密码", Ic::Pencil, Action::Edit),
                    ("删除密码", Ic::Trash, Action::Delete),
                ],
                false,
            );
            if widgets::toolbar_action(ui, p, Ic::Extract, "填入解压", false).clicked() {
                action = Some(Action::Fill);
            }
            ui.scope(|ui| {
                let key = ui.id().with("vault-options");
                let visible =
                    hovering || revealed || ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
                let alpha = widgets::motion(
                    ui.ctx(),
                    key.with("visible"),
                    visible,
                    widgets::Motion::Hover,
                );
                ui.multiply_opacity(alpha);
                let edit = widgets::toolbar_action(ui, p, Ic::Pencil, "编辑密码", true);
                if edit.clicked() {
                    action = Some(Action::Edit);
                }
                let eye = widgets::toolbar_action(
                    ui,
                    p,
                    if revealed { Ic::EyeOff } else { Ic::Eye },
                    if revealed {
                        "隐藏密码"
                    } else {
                        "显示密码"
                    },
                    true,
                );
                if eye.clicked() {
                    action = Some(Action::Reveal);
                }
                let focus = edit.has_focus() || eye.has_focus();
                ui.data_mut(|d| d.insert_temp(key, focus));
            });
        });
    });
    action
}

pub(super) fn vault_header(app: &mut App, ui: &mut Ui, p: &Pal) {
    let n = app.pw.vault.entries.len();
    ui.horizontal(|ui| {
        widgets::heading(ui, "密码库");
        if n == 0 {
            return;
        }
        widgets::description(ui, p, format!("{n} / 40 条"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(
                ui,
                p,
                "添加密码",
                Some(Ic::Plus),
                true,
                true,
                theme::CONTROL_H,
            )
            .clicked()
            {
                editor(app, None);
            }
            {
                let width = (ui.available_width() - 12.).clamp(125., 284.);
                let slot = ui
                    .allocate_exact_size(egui::vec2(width, theme::CONTROL_H), Sense::hover())
                    .0;
                let mut search = widgets::pane(ui, "search", slot);
                if widgets::search_field(
                    &mut search,
                    p,
                    &mut app.desk.vault_query,
                    "搜索密码备注",
                    width,
                )
                .changed()
                {
                    app.pw.vault_reveal = None;
                }
            }
        });
    });
}
pub(super) fn vault(app: &mut App, ui: &mut Ui, p: &Pal) {
    if let Some(error) = app.pw.vault.error.take() {
        app.toast(error, true);
    }
    let n = app.pw.vault.entries.len();
    let query = app.desk.vault_query.trim().to_lowercase();
    let mut selected = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        widgets::refresh_content(ui, "vault-rows", n);
        let mut found = false;
        for (i, entry) in app.pw.vault.entries.iter().enumerate() {
            if !entry.note.to_lowercase().contains(&query) {
                continue;
            }
            if found {
                widgets::row_divider(ui, p);
            }
            found = true;
            let visible = app.pw.vault_reveal.as_deref() == Some(entry.password.as_str());
            if let Some(action) = ui.push_id(i, |ui| row(ui, p, entry, visible)).inner {
                selected = Some((entry.clone(), action, visible));
            }
        }
        if !found {
            if n == 0 {
                if widgets::empty_action(
                    ui,
                    p,
                    widgets::Paper::Vault,
                    "添加密码",
                    "保存常用解压密码",
                    "也可以在解压时勾选「记住密码」",
                )
                .clicked()
                {
                    editor(app, None);
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(theme::GAP_4);
                    widgets::description(ui, p, "没有匹配的备注");
                    ui.add_space(theme::GAP_4);
                });
            }
        }
        // 末尾分隔线仍属于列表，沿用每一行的上下间距。
        widgets::row_divider(ui, p);
    });
    if let Some((entry, action, visible)) = selected {
        app.pw.vault_reveal = None;
        match action {
            Action::Fill => match app.pw.vault.touch(&entry.password) {
                Ok(()) => {
                    app.pw.password = entry.password;
                    app.pw.save_note = entry.note;
                    app.pw.show_pw = false;
                    app.ui.page = Page::Extract;
                    app.toast("已填入解压密码", false);
                }
                Err(e) => app.toast(e, true),
            },
            Action::Reveal => app.pw.vault_reveal = (!visible).then_some(entry.password),
            Action::Edit => editor(app, Some(entry)),
            Action::Delete => app.desk.vault_delete = Some(Delete::One(entry)),
        }
    }
    storage(app, ui, p, n);
    confirm_delete(app, ui, p);
}

fn storage(app: &mut App, ui: &mut Ui, p: &Pal, n: usize) {
    let id = ui.make_persistent_id("vault-storage");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    #[cfg(feature = "shot")]
    if crate::app::hooks::env_os("MIO_VAULT_STORAGE") {
        open = true;
    }
    #[derive(Clone, Copy)]
    enum StorageAction {
        CopyPath,
        Clear,
    }
    let col = 112.;
    let note = "密码保存在本机，仅做混淆，未加密。请勿在共用电脑上保存。";
    widgets::disclosure_with_note(
        ui,
        p,
        "本地存储与管理",
        &mut open,
        (col, note),
        |ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            let path = crate::vault::Vault::path();
            let display = std::env::var_os("APPDATA")
                .and_then(|base| path.strip_prefix(base).ok())
                .map(|part| std::path::Path::new("%APPDATA%").join(part))
                .unwrap_or_else(|| path.clone());
            let location = display.display().to_string();
            let usage = format!("已保存 {n} 条，超过 40 条时移除最久未使用的记录。");
            for (label, detail, action) in [
                (
                    "保存规则",
                    "勾选「记住密码」并成功解压后保存。同一密码只保留一条。",
                    None,
                ),
                ("存储位置", location.as_str(), Some(StorageAction::CopyPath)),
                (
                    "密码记录",
                    usage.as_str(),
                    (n > 0).then_some(StorageAction::Clear),
                ),
            ] {
                ui.horizontal(|ui| {
                    let start = ui.next_widget_position().x;
                    ui.label(T::new(label).font(theme::ui(13.)).color(p.text2));
                    ui.add_space((start + col - ui.next_widget_position().x).max(0.));
                    if matches!(action, Some(StorageAction::CopyPath)) {
                        let font = theme::mono(12.);
                        let text =
                            widgets::ellipsize(ui, detail, &font, ui.available_width() - 110.);
                        ui.label(T::new(text).font(font).color(p.text3));
                    } else {
                        widgets::description(ui, p, detail);
                    }
                    if let Some(action) = action {
                        let (name, clear) = match action {
                            StorageAction::CopyPath => ("复制路径", false),
                            StorageAction::Clear => ("清空密码库", true),
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::quiet_action(ui, p, name, clear).clicked() {
                                if clear {
                                    app.pw.vault_reveal = None;
                                    app.desk.vault_delete = Some(Delete::All);
                                } else {
                                    ui.ctx().copy_text(path.display().to_string());
                                    app.toast("已复制密码库路径", false);
                                }
                            }
                        });
                    }
                });
            }
        },
    );
    ui.data_mut(|d| d.insert_temp(id, open));
}
