use super::*;
pub(super) fn bar(app: &mut ArchiveScreen, ui: &mut mioui::Ui) -> f32 {
    let can = app.can_switch();
    if app.nested_loading() {
        ui.label("正在打开内层归档…");
        app.poll_nested();
    }
    let pal = app.scoped_pal("archive");
    ui.horizontal(|ui| {
        let mut activate = None;
        let mut remove = None;
        let strip = mioui::ScrollArea::horizontal()
            .id_salt("tabs")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(68., 30.), Sense::hover());
                    let clicked =
                        widgets::ghost_action_at(ui, r, &pal, Ic::Plus, "打开", false, can)
                            .clicked();
                    if clicked {
                        app.pick(PendingPick::PreviewOpen);
                    }
                    ui.add_enabled_ui(can, |ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        let active = app.active();
                        let count = app.inactive_count();
                        for slot in 0..=count {
                            let on = slot == active;
                            let (name, inner, path) = app.tab(slot);
                            let (hit, close) =
                                widgets::archive_tab(ui, &pal, name, slot, on, count > 0);
                            if on
                                && ui.data(|d| {
                                    d.get_temp::<usize>(mioui::Id::new("archive-active"))
                                        != Some(slot)
                                })
                            {
                                ui.data_mut(|d| {
                                    d.insert_temp(mioui::Id::new("archive-active"), slot)
                                });
                                hit.scroll_to_me(None);
                            }
                            let hit = if inner {
                                hit.on_hover_text("内层归档 · 只读")
                            } else if let Some(path) = path {
                                hit.on_hover_text(path.display().to_string())
                            } else {
                                hit
                            };
                            if hit.clicked() && !on {
                                activate = Some(slot - usize::from(slot > active));
                            }
                            if close || (count > 0 && hit.middle_clicked()) {
                                remove = Some(slot);
                            }
                        }
                    });
                });
            });
        app.select_tab(activate, remove);
        strip.content_size.x
    })
    .inner
}
