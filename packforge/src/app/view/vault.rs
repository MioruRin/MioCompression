//! 密码库只按备注搜索。查看、填入、删除必须分别明确触发。
use super::*;
use crate::vault::Entry;
use egui::{RichText as T, Ui};

pub(super) enum Delete {
    One(Entry),
    All,
}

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
    app.ui.dlg_t0 = Instant::now();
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
        ui.spacing_mut().item_spacing.x = 8.;
        let width = ui.available_width();
        let (r, _) = ui.allocate_exact_size(egui::vec2(28., 46.), Sense::hover());
        widgets::icon(
            ui.painter(),
            r.center(),
            17.,
            Ic::Key,
            p.accent,
            1.6,
            p.card,
        );
        ui.allocate_ui_with_layout(
            egui::vec2(width - 338., 46.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width - 338.);
                ui.spacing_mut().item_spacing.y = 3.;
                ui.add(egui::Label::new(T::new(note).font(theme::semibold(14.))).truncate())
                    .on_hover_text(note);
                let password = if revealed {
                    entry.password.as_str()
                } else {
                    "••••••••"
                };
                let field = ui.add(
                    egui::Label::new(T::new(password).font(theme::mono(12.)).color(p.text3))
                        .truncate(),
                );
                if revealed {
                    field.on_hover_text(password);
                }
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::toolbar_action(ui, p, Ic::Trash, "删除密码", true).clicked() {
                action = Some(Action::Delete);
            }
            if widgets::quiet_action(ui, p, "编辑", false).clicked() {
                action = Some(Action::Edit);
            }
            if widgets::quiet_action(ui, p, if revealed { "隐藏" } else { "显示" }, false).clicked()
            {
                action = Some(Action::Reveal);
            }
            if widgets::inline_link(ui, p, "填入解压页").clicked() {
                action = Some(Action::Fill);
            }
            ui.add_space(8.);
            widgets::description(
                ui,
                p,
                if entry.uses == 0 {
                    "未使用".into()
                } else {
                    format!("{} 次", entry.uses)
                },
            );
        });
    });
    action
}

pub(super) fn vault(app: &mut App, ui: &mut Ui, p: &Pal) {
    if let Some(error) = app.pw.vault.error.take() {
        app.toast(error, true);
    }
    ui.horizontal(|ui| {
        ui.label(T::new("密码库").font(theme::semibold(21.)));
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
        });
    });
    ui.add_space(theme::GAP_2);
    let n = app.pw.vault.entries.len();
    if n > 0 {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 152.).min(400.);
            if widgets::search_field(ui, p, &mut app.desk.vault_query, "搜索密码备注", width)
                .changed()
            {
                app.pw.vault_reveal = None;
            }
            widgets::description(ui, p, format!("{n} 条  ·  最多 40 条"));
        });
    }
    let query = app.desk.vault_query.trim().to_lowercase();
    let mut selected = None;
    widgets::section(ui, p, |ui| {
        let mut found = false;
        for (i, entry) in app.pw.vault.entries.iter().enumerate() {
            if !entry.note.to_lowercase().contains(&query) {
                continue;
            }
            if found {
                ui.separator();
            }
            found = true;
            let visible = app.pw.vault_reveal.as_deref() == Some(entry.password.as_str());
            if let Some(action) = ui.push_id(i, |ui| row(ui, p, entry, visible)).inner {
                selected = Some((entry.clone(), action, visible));
            }
        }
        if !found {
            ui.vertical_centered(|ui| {
                ui.add_space(theme::GAP_4);
                widgets::description(
                    ui,
                    p,
                    if n == 0 {
                        "还没有密码。可直接添加，或在解压时勾选「记住密码」。"
                    } else {
                        "没有匹配的备注"
                    },
                );
                ui.add_space(theme::GAP_4);
            });
        }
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
    ui.add_space(theme::GAP_4);
    ui.horizontal(|ui| {
        widgets::section_title(ui, p, "本地存储");
        if n > 0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::quiet_action(ui, p, "清空密码库", true).clicked() {
                    app.pw.vault_reveal = None;
                    app.desk.vault_delete = Some(Delete::All);
                }
            });
        }
    });
    widgets::section(ui, p, |ui| {
        widgets::warning(ui, p, "密码仅做混淆，未加密。共用电脑请勿保存敏感密码。");
        widgets::description(
            ui,
            p,
            "勾选记住密码并解压成功后保存。同一密码只保留一条，超过 40 条时移除最久未使用的记录。",
        );
        let mut path = crate::vault::Vault::path().display().to_string();
        if let Ok(dir) = std::env::var("APPDATA") {
            path = path.replace(&dir, "%APPDATA%");
        }
        ui.label(T::new(path).font(theme::mono(12.)).color(p.text2));
    });
    confirm_delete(app, ui, p);
}
