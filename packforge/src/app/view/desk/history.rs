use super::*;
pub(super) fn show(app: &mut App, ui: &mut Ui, p: &Pal) {
    let n = app.desk.history.len();
    let waiting = app.desk.queue.waiting.len();
    let active = app.desk.current.is_some();
    ui.horizontal(|ui| {
        heading(ui, "任务中心");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if app.tools.busy() {
                "工具运行中"
            } else if active {
                "正在处理"
            } else if waiting > 0 {
                "等待继续"
            } else {
                "暂无运行任务"
            };
            ui.label(
                T::new(label)
                    .size(13.)
                    .color(if active || app.tools.busy() {
                        p.accent
                    } else {
                        p.text3
                    }),
            );
        });
    });
    ui.add_space(theme::GAP_2);
    if active || waiting > 0 {
        widgets::section(ui, p, |ui| {
            ui.set_min_width(ui.available_width());
            crate::app::queue::panel(app, ui);
        });
        ui.add_space(theme::GAP_3);
    }
    crate::app::tools::panel(app, ui, p);
    if app.tools.expanded {
        return;
    }
    ui.add_space(theme::GROUP_GAP);
    ui.horizontal(|ui| {
        ui.label(T::new("最近任务").font(theme::semibold(16.)));
        if n > 0 {
            caption(ui, p, format!("{n} 条"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if n > 0 && widgets::quiet_action(ui, p, "清空记录", true).clicked() {
                app.desk.confirm_clear = true;
            }
            ui.add_space(4.);
            let keep = &mut app.desk.queue.persist;
            let previous = *keep;
            widgets::check_cell(ui, p, keep, "保留历史记录", 126.).on_hover_text(
                "关闭应用后保留最近 50 条任务，不保存密码。关闭此选项会移除已保存的历史记录。",
            );
            if previous != *keep {
                if *keep {
                    app.persist_history()
                } else {
                    app.disable_history()
                }
            }
        });
    });
    if app.desk.confirm_clear {
        let modal = widgets::dialog(ui.ctx(), p, "clear-records", "清空任务记录？", |ui| {
            ui.label("将清空当前和已保存的历史记录，文件和等待中的任务会保留。");
            widgets::dialog_actions(ui, |ui| {
                if widgets::button_ex(ui, p, "确认清空", None, widgets::BtnKind::Danger, true, 32.)
                    .clicked()
                {
                    app.desk.history.clear();
                    app.persist_history();
                    app.desk.confirm_clear = false;
                }
                if widgets::button_ex(ui, p, "取消", None, widgets::BtnKind::Secondary, true, 32.)
                    .clicked()
                {
                    app.desk.confirm_clear = false
                }
            });
        });
        if modal.should_close() {
            app.desk.confirm_clear = false;
        }
    }
    let mut reload = None;
    widgets::section(ui, p, |ui| {
        ui.set_min_width(ui.available_width());
        if n == 0 {
            ui.vertical_centered(|ui| {
                ui.add_space(20.);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(46.), Sense::hover());
                widgets::icon(ui.painter(), r.center(), 22., Ic::List, p.accent, 1.6, p.bg);
                ui.add_space(2.);
                ui.label(T::new("还没有任务记录").font(theme::semibold(15.)));
                caption(
                    ui,
                    p,
                    "压缩、解压或校验后，可在这里查看结果和重新载入任务。",
                );
                ui.add_space(20.);
            });
        }
        for (i, r) in app.desk.history.iter().enumerate() {
            if i > 0 {
                ui.add_space(theme::GAP_2);
            }
            let (ic, kind) = match r.opts.mode {
                engine::Mode::Compress => (Ic::Archive, "压缩"),
                engine::Mode::Verify => (Ic::Check, "校验"),
                _ => (Ic::Extract, "解压"),
            };
            let failed = r.result.starts_with("失败");
            let color = if failed {
                p.err
            } else if r.result.starts_with("已取消") {
                p.text3
            } else {
                p.ok
            };
            let reason = if failed {
                r.result
                    .split_once('·')
                    .map_or(r.result.as_str(), |(_, reason)| reason.trim())
            } else {
                ""
            };
            // 失败原因直接放在文件名下方同一列里跟着排，行高随内容收紧，不再单独占一行留大白。
            let row_h = if failed { 64. } else { 42. };
            ui.horizontal(|ui| {
                let w = ui.available_width();
                let (slot, _) = ui.allocate_exact_size(vec2(32., 42.), Sense::hover());
                widgets::icon(ui.painter(), slot.center(), 19., ic, p.accent, 1.65, p.card);
                ui.allocate_ui_with_layout(
                    vec2((w - 308.).max(95.), row_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width((w - 308.).max(95.));
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.add(
                            egui::Label::new(T::new(&r.name).font(theme::semibold(14.))).truncate(),
                        )
                        .on_hover_text(&r.name);
                        let path = r.opts.out_dir.display().to_string();
                        ui.add(
                            egui::Label::new(
                                T::new(format!("{kind}   ·   {path}"))
                                    .size(12.)
                                    .color(p.text3),
                            )
                            .truncate(),
                        )
                        .on_hover_text(path);
                        if failed {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.;
                                let (ir, _) =
                                    ui.allocate_exact_size(vec2(14., 18.), Sense::hover());
                                widgets::icon(
                                    ui.painter(),
                                    ir.center(),
                                    13.,
                                    Ic::Warn,
                                    p.err,
                                    1.6,
                                    p.card,
                                );
                                ui.add(
                                    egui::Label::new(T::new(reason).size(12.5).color(p.err))
                                        .truncate(),
                                )
                                .on_hover_text(&r.result);
                            });
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if r.opts.entries.is_some() {
                        ui.add_space(64.);
                    } else if widgets::link_action(
                        ui,
                        p,
                        if failed {
                            "载入重试"
                        } else {
                            "重新载入"
                        },
                        !app.busy(),
                    )
                    .on_hover_text("恢复文件列表和任务参数，密码需重新输入")
                    .clicked()
                    {
                        reload = Some(i);
                    }
                    let (folder, hit) = ui.allocate_exact_size(Vec2::splat(28.), Sense::click());
                    let hover = widgets::action_motion(&hit);
                    if hover > 0. {
                        ui.painter().rect_filled(
                            folder,
                            theme::RADIUS,
                            p.hover.gamma_multiply(hover),
                        );
                    }
                    widgets::icon(
                        ui.painter(),
                        folder.center(),
                        17.,
                        Ic::Folder,
                        p.text2,
                        1.6,
                        p.card,
                    );
                    if hit
                        .on_hover_text("打开输出目录")
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        crate::sysdlg::reveal_dir(&r.opts.out_dir);
                    }
                    ui.add(
                        egui::Label::new(
                            T::new(if failed { "失败" } else { &r.result })
                                .size(12.)
                                .color(color),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&r.result);
                });
            });
        }
    });
    if let Some(i) = reload {
        let r = app.desk.history[i].clone();
        let paths = r.opts.inputs.clone();
        if paths.iter().any(|x| !x.exists()) {
            app.toast("部分源文件已移动或删除", true);
            return;
        }
        if r.opts.mode == engine::Mode::Verify {
            app.start_verify(paths[0].clone());
            return;
        }
        if r.opts.mode == engine::Mode::Compress {
            app.ui.page = Page::Compress;
            clear_pw(app);
            app.opt = r.restore_compression(app.opt.open_after);
            app.sync_volume();
            app.desk.encrypt = r.encrypted;
        } else {
            app.ui.page = Page::Extract;
            app.pw.password.clear();
            app.pw.save_note.clear();
            app.opt.same_dir = r.same_dir;
            app.opt.out_dir = r.opts.out_dir.display().to_string();
            r.restore_extraction(&mut app.desk);
        }
        app.clear_inputs();
        app.add_inputs(paths);
        if r.encrypted {
            app.toast("已恢复任务参数，请重新输入密码", false);
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Record {
    pub opts: engine::JobOptions,
    pub route: Route,
    pub policy: Option<ConflictAct>,
    #[serde(skip)]
    pub elevated: bool,
    pub encrypted: bool,
    #[serde(skip)]
    pub open_after: bool,
    #[serde(skip)]
    pub save_note: Option<String>,
    pub same_dir: bool,
    pub result: String,
    pub name: String,
}

pub(crate) struct FailedBatch {
    pub record: Record,
    pub items: Vec<(usize, engine::Fail)>,
}

impl FailedBatch {
    pub fn retry(&self, only: Option<usize>) -> Option<Record> {
        let mut opts = self.record.opts.clone();
        opts.inputs = self
            .items
            .iter()
            .filter(|(i, _)| only.is_none_or(|index| *i == index))
            .filter_map(|(i, _)| self.record.opts.inputs.get(*i).cloned())
            .collect();
        if opts.inputs.is_empty() {
            return None;
        }
        if self.record.route.per_source() {
            opts.out_dir = opts.inputs[0].parent()?.to_path_buf();
        }
        let mut record = Record::new(opts, self.record.route, self.record.policy);
        record.elevated = self.record.elevated;
        record.open_after = self.record.open_after;
        record.save_note = self.record.save_note.clone();
        Some(record)
    }

    pub fn resolve(&mut self, inputs: &[PathBuf]) {
        self.items
            .retain(|(i, _)| !inputs.contains(&self.record.opts.inputs[*i]));
    }
}

impl Record {
    pub fn new(opts: engine::JobOptions, route: Route, policy: Option<ConflictAct>) -> Self {
        let name = opts
            .out_name
            .clone()
            .unwrap_or_else(|| match opts.inputs.as_slice() {
                [src] => src
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                inputs => format!("{} 个归档", inputs.len()),
            });
        let encrypted = opts.password.is_some();
        Self {
            opts,
            route,
            policy,
            open_after: false,
            save_note: None,
            elevated: false,
            encrypted,
            same_dir: false,
            result: String::new(),
            name,
        }
    }

    pub(crate) fn restore_compression(&self, open_after: bool) -> crate::app::Opt {
        let o = &self.opts;
        crate::app::Opt {
            format: o.format,
            algo: o.algo,
            level: o.level,
            block_mb: o.block_mb,
            sfx_icon: o.sfx_icon.clone(),
            sfx_title: o.sfx_title.clone(),
            sfx_desktop: o.sfx_desktop,
            codec: o.codec,
            vol_mb: o.volume_mb,
            head_encrypt: o.head_encrypt,
            solid: o.solid,
            dict_mb: o.dict_mb,
            threads: o.threads,
            verify: o.verify,
            same_dir: self.same_dir,
            out_dir: o.out_dir.display().to_string(),
            out_name: o.out_name.clone().unwrap_or_default(),
            open_after,
        }
    }

    pub(crate) fn restore_extraction(&self, desk: &mut Desk) {
        desk.extraction = self.route.with_source(false);
        desk.per_source = self.route.per_source();
        desk.conflict = self
            .policy
            .filter(|act| *act != ConflictAct::Overwrite || desk.remember_overwrite);
        desk.remember_overwrite &= desk.conflict == Some(ConflictAct::Overwrite);
    }

    pub fn with_password(mut self, password: String) -> Self {
        self.opts.password = Some(password);
        self.encrypted = true;
        self
    }
}

impl Desk {
    pub fn finish(&mut self, status: String) {
        if let Some(mut rec) = self.current.take() {
            rec.opts.password = None;
            rec.save_note = None;
            rec.result = status;
            self.history.insert(0, rec);
            self.history.truncate(50);
        }
    }
}
