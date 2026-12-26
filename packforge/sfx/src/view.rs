use super::{
    controls::{self, Pal},
    fields,
    job::blocker,
    unpack::Outcome,
    App, Choice,
};
use mioui::{Align, Color32, FontId, Label, RichText, Ui, Vec2, ViewportCommand};

fn link(ui: &mut Ui, p: &Pal, label: &str, danger: bool) -> bool {
    let color = if danger { p.err } else { p.text2 };
    let resp = ui
        .add(Label::new(RichText::new(label).size(13.).color(color)).sense(mioui::Sense::click()))
        .on_hover_cursor(mioui::CursorIcon::PointingHand);
    let hot = controls::motion::state(
        ui.ctx(),
        resp.id,
        resp.hovered() || resp.has_focus(),
        controls::motion::Motion::Hover,
    );
    controls::underline(ui.painter(), resp.rect, color, hot);
    resp.clicked()
}

fn primary(ui: &mut Ui, p: &Pal, text: &str) -> bool {
    let (r, hit) = ui.allocate_exact_size(controls::START, mioui::Sense::click());
    let t = controls::motion::state(
        ui.ctx(),
        hit.id.with("primary"),
        hit.hovered(),
        controls::motion::Motion::Hover,
    );
    let down = controls::motion::state(
        ui.ctx(),
        hit.id.with("pressed"),
        hit.is_pointer_button_down_on(),
        controls::motion::Motion::Press,
    );
    ui.painter().rect_filled(
        r,
        controls::RADIUS,
        controls::mix(p.primary, p.primary_ink, t * 0.055 + down * 0.075),
    );
    ui.painter().text(
        r.center(),
        mioui::Align2::CENTER_CENTER,
        text,
        FontId::new(14., mioui::FontFamily::Name("heading".into())),
        p.primary_ink,
    );
    hit.widget_info(|| mioui::WidgetInfo::labeled(mioui::WidgetType::Button, true, text));
    if hit.has_focus() {
        ui.painter().rect_stroke(
            r.shrink(2.),
            controls::RADIUS,
            mioui::Stroke::new(1_f32, p.primary_ink),
            mioui::StrokeKind::Inside,
        );
    }
    hit.on_hover_cursor(mioui::CursorIcon::PointingHand)
        .clicked()
}

fn task_title(
    ui: &mut Ui,
    p: &Pal,
    icon: controls::icons::Ic,
    color: Color32,
    text: &str,
    detail: Option<&str>,
    ratio: Option<f32>,
) {
    controls::task_heading(
        ui,
        p,
        if detail.is_some() { 50. } else { 42. },
        controls::TaskHeading {
            icon,
            color,
            title: text,
            detail,
            ratio,
            font: FontId::new(
                if ratio.is_some() { 16. } else { 17. },
                mioui::FontFamily::Name("heading".into()),
            ),
        },
    );
}
fn caption(ui: &mut Ui, p: &Pal, label: &str) {
    ui.label(RichText::new(label).color(p.text2).size(13.));
}
fn file_row(ui: &mut Ui, p: &Pal, ic: controls::icons::Ic, name: &str, path: &str) {
    let (r, hit) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), controls::SOURCE_H),
        mioui::Sense::hover(),
    );
    let w = (r.width() - controls::LABEL_START - 8.).max(1.);
    let font = FontId::new(14., mioui::FontFamily::Name("heading".into()));
    let title = controls::compact_destination(ui, name, &font, w);
    let location = controls::compact_destination(ui, path, &FontId::proportional(12.), w);
    controls::object_row(ui, p, r, ic, &title, &location, font);
    if title != name || location != path {
        hit.on_hover_text(format!("{name}\n{path}"));
    }
}
fn option(ui: &mut Ui, p: &Pal, label: &str, field: impl FnOnce(&mut Ui)) {
    controls::field_title(ui, p, label, FontId::proportional(13.));
    field(ui);
}

impl App {
    fn close(&mut self, ctx: &mioui::Context) {
        if self.job.busy() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.job.cancel();
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn footer(&mut self, ui: &mut Ui, p: &Pal) {
        ui.with_layout(mioui::Layout::right_to_left(Align::Center), |ui| {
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
                    if enabled { p.primary } else { p.accent_dim },
                    if enabled { p.primary_ink } else { p.text3 },
                    FontId::proportional(14.),
                );
                let pressed = start.clicked();
                if let Some(reason) = reason {
                    start.on_hover_text(reason);
                }
                let key = !ui.memory(|m| m.any_popup_open())
                    && ui.input_mut(|i| i.consume_key(mioui::Modifiers::CTRL, mioui::Key::Enter));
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
                    ui.with_layout(mioui::Layout::left_to_right(Align::Center), |ui| {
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
        ui.spacing_mut().item_spacing = Vec2::new(12., 8.);
        ui.spacing_mut().interact_size.y = controls::CONTROL_H;
        let room = ui.clip_rect().height();
        if let Some((path, replace, _)) = &self.job.pending {
            ui.add_space(((room - 196.) * 0.36).clamp(0., 36.));
            task_title(
                ui,
                p,
                controls::icons::Ic::Warn,
                p.warn,
                if *replace {
                    "同名文件已存在"
                } else {
                    "文件和文件夹重名"
                },
                None,
                None,
            );
            ui.add_space(6.);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let parent = path
                .parent()
                .map(|dir| dir.display().to_string())
                .unwrap_or_default();
            file_row(ui, p, controls::icons::Ic::File, &name, &parent);
            caption(
                ui,
                p,
                if *replace {
                    "保留两份会给新文件自动编号。覆盖会替换已有文件。"
                } else {
                    "无法直接覆盖。保留两份会给新项目自动编号。"
                },
            );
            controls::check_cell(
                ui,
                p,
                &mut self.job.all,
                "剩余同名文件按同样方式处理",
                206.,
                FontId::proportional(13.),
            );
            return;
        }
        let filename = self.path.file_name().unwrap_or_default().to_string_lossy();
        if self.job.busy() || matches!(self.job.outcome, Outcome::Completed(_)) {
            ui.add_space(((room - 196.) * 0.46).clamp(0., 64.));
            let complete = matches!(self.job.outcome, Outcome::Completed(_));
            let title = match self.job.outcome {
                Outcome::Completed(0) => "解压完成".into(),
                Outcome::Completed(n) => format!("解压完成，跳过 {n} 项"),
                _ if self.job.stopping() => "正在取消…".into(),
                _ => self.job.status.clone(),
            };
            let (ic, color) = if complete {
                (controls::icons::Ic::Check, p.ok)
            } else {
                (controls::icons::Ic::Folder, p.accent)
            };
            task_title(
                ui,
                p,
                ic,
                color,
                &title,
                Some(&filename),
                (!complete).then_some(self.job.progress),
            );
            ui.add_space(6.);
            if complete {
                let (line, _) = ui.allocate_exact_size(
                    mioui::vec2(ui.available_width(), 1.),
                    mioui::Sense::hover(),
                );
                ui.painter().hline(
                    line.x_range(),
                    line.center().y,
                    mioui::Stroke::new(controls::hairline_width(ui), p.divider),
                );
            } else {
                let (r, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 6.),
                    mioui::Sense::hover(),
                );
                controls::progress(ui, r, p, self.job.progress, true);
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                let width = ui.available_width() - 76.;
                ui.allocate_ui(Vec2::new(width, controls::SOURCE_H), |ui| {
                    file_row(
                        ui,
                        p,
                        controls::icons::Ic::Folder,
                        "解压位置",
                        self.dest.trim(),
                    );
                });
                ui.with_layout(mioui::Layout::right_to_left(Align::Center), |ui| {
                    let key = ui.id().with("copy-destination");
                    let copied = controls::motion::acknowledged(ui, key, false);
                    if link(ui, p, if copied { "已复制" } else { "复制路径" }, false) {
                        controls::motion::acknowledged(ui, key, true);
                        ui.ctx().copy_text(self.dest.trim().into());
                    }
                });
            });
            if complete && !self.job.status.is_empty() {
                caption(ui, p, &self.job.status);
            }
            return;
        }
        task_title(
            ui,
            p,
            controls::icons::Ic::Zip,
            p.accent,
            &filename,
            None,
            None,
        );
        ui.add_space(8.);
        controls::form_spacing(ui);
        option(ui, p, "解压到", |ui| {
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
        });
        if let Some(message) = blocker(&self.dest, false, "") {
            ui.add_space(controls::NOTE_GAP - ui.spacing().item_spacing.y);
            ui.add(Label::new(RichText::new(message).size(12.).color(p.warn)).wrap());
        }
        option(ui, p, "同名文件", |ui| {
            fields::conflict(ui, p, &mut self.mode)
        });
        let note = match self.mode {
            Some(Choice::Overwrite) => Some(("同名文件将被覆盖，已有文件夹会合并。", p.warn)),
            Some(Choice::Both) => Some(("同名文件会自动编号，已有文件夹会合并。", p.text3)),
            Some(Choice::Skip) => Some(("跳过同名文件，已有文件夹会合并。", p.text3)),
            None | Some(Choice::Cancel) => None,
        };
        if let Some((text, c)) = note {
            ui.add_space(controls::NOTE_GAP - ui.spacing().item_spacing.y);
            ui.add(Label::new(RichText::new(text).size(12.).color(c)).wrap());
        }
        if self.encrypted {
            option(ui, p, "解压密码", |ui| {
                controls::password(
                    ui,
                    p,
                    &mut self.pw,
                    &mut self.reveal,
                    "输入解压密码",
                    FontId::proportional(13.),
                );
            });
        }
        let (hint, color) = match &self.job.outcome {
            Outcome::Failed(msg) => (format!("解压失败，{msg}"), p.err),
            Outcome::Cancelled => ("已取消，可以重新开始。".into(), p.text2),
            _ => return,
        };
        ui.add_space(6. - ui.spacing().item_spacing.y);
        ui.add(Label::new(RichText::new(&hint).size(12.).color(color)).wrap());
    }
}

impl mioui::desktop::App for App {
    fn update(&mut self, ctx: &mioui::Context, _: &mut mioui::desktop::Frame) {
        #[cfg(feature = "shot")]
        if crate::capture::capture(ctx) {
            return;
        }
        controls::motion::configure(ctx, true);
        self.job.poll();
        #[cfg(feature = "shot")]
        self.job.sample();
        if self.job.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
            if ctx.input(|i| i.viewport().close_requested()) {
                self.close(ctx);
            }
        }
        let dark = ctx.system_theme() == Some(mioui::Theme::Dark);
        #[cfg(feature = "shot")]
        let dark = std::env::var("MIO_THEME").map_or(dark, |t| t == "dark");
        let p = controls::pal(dark);
        let mut visuals = if dark {
            mioui::Visuals::dark()
        } else {
            mioui::Visuals::light()
        };
        visuals.override_text_color = Some(p.text);
        visuals.selection.bg_fill = p.sel;
        visuals.widgets.inactive.bg_fill = p.card;
        visuals.widgets.inactive.bg_stroke = mioui::Stroke::new(1_f32, p.border);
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
            &p,
            |ui, r| {
                let hit = ui.interact(r, ui.id().with("close"), mioui::Sense::click());
                let h = controls::motion::state(
                    ui.ctx(),
                    hit.id,
                    hit.hovered(),
                    controls::motion::Motion::Hover,
                );
                ui.painter().rect_filled(r, 0, p.err.gamma_multiply(h));
                controls::icons::icon(
                    ui.painter(),
                    r.center(),
                    16.,
                    controls::icons::Ic::Close,
                    if h > 0.5 { Color32::WHITE } else { p.text },
                    1.2,
                    p.bg,
                );
                hit.clicked()
            },
        ) {
            self.close(ctx);
        }
        controls::task_footer(ctx, controls::FOOTER, &p, |ui| self.footer(ui, &p));
        controls::task_panel(ctx, &p, |ui| {
            let mut body =
                controls::motion::stage(ui, "task-body", sub, controls::motion::Route::Forward);
            let ui = &mut body;
            mioui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .show(ui, |ui| self.body(ui, &p));
        });
    }
}
