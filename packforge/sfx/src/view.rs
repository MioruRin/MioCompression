use super::{
    controls::{self, Pal},
    fields,
    job::blocker,
    unpack::Outcome,
    App, Choice,
};
use eframe::egui::{self, Align, Color32, FontId, Label, RichText, Ui, Vec2, ViewportCommand};

fn link(ui: &mut Ui, p: &Pal, label: &str, danger: bool) -> bool {
    let color = if danger { p.err } else { p.text2 };
    let resp = ui
        .add(Label::new(RichText::new(label).size(14.).color(color)).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered() || resp.has_focus(), 0.12);
    controls::underline(ui.painter(), resp.rect, color, hot);
    resp.clicked()
}

fn primary(ui: &mut Ui, p: &Pal, text: &str) -> bool {
    ui.add_sized(
        controls::START,
        egui::Button::new(RichText::new(text).size(14.).color(p.primary_ink))
            .fill(p.primary)
            .stroke(egui::Stroke::NONE)
            .corner_radius(controls::RADIUS),
    )
    .clicked()
}

fn heading(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add(Label::new(RichText::new(text).size(20.).strong().color(p.text)).truncate())
        .on_hover_text(text);
}
fn caption(ui: &mut Ui, p: &Pal, label: &str) {
    ui.label(RichText::new(label).color(p.text2).size(13.));
}
fn path_line(ui: &mut Ui, p: &Pal, path: &str) {
    let short =
        controls::compact_destination(ui, path, &FontId::proportional(13.), ui.available_width());
    ui.add(Label::new(RichText::new(short).size(13.).color(p.text2)).truncate())
        .on_hover_text(path);
}

impl App {
    fn close(&mut self, ctx: &egui::Context) {
        if self.job.busy() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.job.cancel();
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn footer(&mut self, ui: &mut Ui, p: &Pal) {
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 20.;
            if let Some((_, replace, _)) = &self.job.pending {
                let answer = if primary(ui, p, "保留两份") {
                    Some(Choice::Both)
                } else if *replace && link(ui, p, "覆盖", true) {
                    Some(Choice::Overwrite)
                } else if link(ui, p, "跳过", false) {
                    Some(Choice::Skip)
                } else if link(ui, p, "取消任务", false) {
                    Some(Choice::Cancel)
                } else {
                    None
                };
                if let Some(choice) = answer {
                    self.job.answer(choice);
                }
            } else if matches!(self.job.outcome, Outcome::Completed(_)) {
                if primary(ui, p, "完成") {
                    self.close(ui.ctx());
                }
                if link(ui, p, "打开文件夹", false)
                    && std::process::Command::new("explorer.exe")
                        .arg(self.dest.trim())
                        .spawn()
                        .is_err()
                {
                    self.job.status = "无法打开文件夹，请复制路径后在资源管理器中打开".into();
                }
            } else if self.job.busy() {
                if self.job.stopping() {
                    caption(ui, p, "正在取消…");
                } else if self.job.progress >= 0.98 {
                    caption(ui, p, "正在保存，请稍候");
                } else if link(ui, p, "取消解压", true) {
                    self.job.cancel();
                }
            } else {
                let reason = blocker(&self.dest, self.encrypted, &self.pw);
                let enabled = reason.is_none();
                let start = controls::start_button(
                    ui,
                    enabled,
                    if enabled { p.primary } else { p.card_alt },
                    if enabled { p.primary_ink } else { p.text3 },
                    FontId::proportional(14.),
                );
                let pressed = start.clicked();
                if let Some(reason) = reason {
                    start.on_hover_text(reason);
                }
                let key = !ui.memory(|m| m.any_popup_open())
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
                if enabled && (pressed || key) {
                    self.reveal = false;
                    self.job.start(
                        self.path.clone(),
                        self.dest.trim().into(),
                        std::mem::take(&mut self.pw),
                        self.mode,
                    );
                }
                if link(ui, p, "取消", false) {
                    self.close(ui.ctx());
                }
                if enabled {
                    ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Ctrl + Enter   开始解压")
                                .size(12.)
                                .color(p.text3),
                        );
                    });
                }
            }
        });
    }

    fn body(&mut self, ui: &mut Ui, p: &Pal) {
        ui.spacing_mut().item_spacing = Vec2::new(12., 9.);
        if let Some((path, replace, _)) = &self.job.pending {
            heading(
                ui,
                p,
                if *replace {
                    "同名文件已存在"
                } else {
                    "文件和文件夹重名"
                },
            );
            ui.add_space(6.);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.add(Label::new(RichText::new(&*name).size(16.).strong()).truncate())
                .on_hover_text(&*name);
            path_line(ui, p, &path.display().to_string());
            ui.add_space(8.);
            caption(
                ui,
                p,
                if *replace {
                    "保留两份会给新文件自动编号。覆盖会替换已有文件。"
                } else {
                    "无法直接覆盖。保留两份会给新项目自动编号。"
                },
            );
            ui.checkbox(&mut self.job.all, "对后续冲突使用相同操作");
            return;
        }
        let filename = self.path.file_name().unwrap_or_default().to_string_lossy();
        if self.job.busy() || matches!(self.job.outcome, Outcome::Completed(_)) {
            let complete = matches!(self.job.outcome, Outcome::Completed(_));
            let title = match self.job.outcome {
                Outcome::Completed(0) => "解压完成".into(),
                Outcome::Completed(n) => format!("解压完成，跳过 {n} 项"),
                _ if self.job.stopping() => "正在取消…".into(),
                _ => self.job.status.clone(),
            };
            heading(ui, p, &title);
            ui.add(Label::new(RichText::new(&*filename).size(14.).color(p.text2)).truncate())
                .on_hover_text(&*filename);
            ui.add_space(6.);
            let (r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.), egui::Sense::hover());
            controls::progress(
                ui,
                r,
                p,
                if complete { 1. } else { self.job.progress },
                !complete,
            );
            ui.add_space(6.);
            ui.horizontal(|ui| {
                caption(ui, p, "保存位置");
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if link(ui, p, "复制路径", false) {
                        ui.ctx().copy_text(self.dest.trim().into());
                    }
                });
            });
            path_line(ui, p, self.dest.trim());
            if complete && !self.job.status.is_empty() {
                caption(ui, p, &self.job.status);
            }
            return;
        }
        heading(ui, p, &filename);
        caption(ui, p, "解压到");
        if controls::address(
            ui,
            p,
            &mut self.dest,
            "输入完整路径或浏览文件夹",
            false,
            FontId::proportional(13.),
        ) == controls::Address::Browse
        {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("选择解压位置")
                .pick_folder()
            {
                self.dest = dir.display().to_string();
            }
        }
        ui.horizontal(|ui| {
            caption(ui, p, "同名文件");
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                fields::conflict(ui, p, &mut self.mode);
            });
        });
        if self.encrypted {
            caption(ui, p, "解压密码");
            fields::password(ui, p, &mut self.pw, &mut self.reveal);
        }
        let reason = blocker(&self.dest, self.encrypted, &self.pw);
        let (hint, color) = match &self.job.outcome {
            Outcome::Failed(msg) => (format!("解压失败，{msg}"), p.err),
            _ if reason.is_some() => (reason.unwrap().into(), p.text3),
            Outcome::Cancelled => ("已取消，可以重新开始。".into(), p.text2),
            _ => match self.mode {
                Some(Choice::Overwrite) => ("同名文件将被覆盖，已有文件夹会合并。".into(), p.err),
                Some(Choice::Both) => ("同名文件会自动编号，已有文件夹会合并。".into(), p.text3),
                Some(Choice::Skip) => ("同名文件会跳过，已有文件夹会合并。".into(), p.text3),
                _ => ("遇到同名文件时逐项确认，已有文件夹会合并。".into(), p.text3),
            },
        };
        ui.add(Label::new(RichText::new(&hint).size(12.5).color(color)).wrap())
            .on_hover_text(&hint);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.job.poll();
        #[cfg(feature = "shot")]
        self.job.sample();
        if self.job.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
            if ctx.input(|i| i.viewport().close_requested()) {
                self.close(ctx);
            }
        }
        let dark = ctx.system_theme() == Some(egui::Theme::Dark);
        #[cfg(feature = "shot")]
        let dark = std::env::var("MIO_THEME").map_or(dark, |t| t == "dark");
        let p = controls::pal(dark);
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.override_text_color = Some(p.text);
        visuals.selection.bg_fill = p.sel;
        visuals.widgets.inactive.bg_fill = p.card;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1_f32, p.border);
        ctx.set_visuals(visuals);
        let sub = if self.job.pending.is_some() {
            "等待确认"
        } else if self.job.busy() {
            "解压中"
        } else {
            match self.job.outcome {
                Outcome::Ready => "自解压",
                Outcome::Completed(_) => "已完成",
                Outcome::Cancelled => "已取消",
                Outcome::Failed(_) => "解压失败",
            }
        };
        let title = if self.caption == "自解压任务" {
            format!("MioCompression   /   {sub}")
        } else {
            format!("{}   /   {sub}", self.caption)
        };
        if controls::task_header(
            ctx,
            self.logo.id(),
            &title,
            FontId::proportional(13.),
            [p.bg, p.text, p.divider],
            |ui, r| {
                let hit = ui.interact(r, ui.id().with("close"), egui::Sense::click());
                let h = ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.1);
                ui.painter().rect_filled(r, 0, p.err.gamma_multiply(h));
                for sign in [-1., 1.] {
                    let d = Vec2::new(4., 4. * sign);
                    ui.painter().line_segment(
                        [r.center() - d, r.center() + d],
                        egui::Stroke::new(1.2_f32, if h > 0.5 { Color32::WHITE } else { p.text }),
                    );
                }
                hit.clicked()
            },
        ) {
            self.close(ctx);
        }
        controls::task_footer(ctx, controls::FOOTER, false, p.bg, p.divider, |ui| {
            self.footer(ui, &p)
        });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(22, 17)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.body(ui, &p));
            });
    }
}
