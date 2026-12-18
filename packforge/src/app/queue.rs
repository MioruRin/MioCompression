use super::*;
use std::collections::VecDeque;
use view::desk::Record;

#[derive(Default)]
pub(crate) struct Queue {
    pub waiting: VecDeque<Record>,
    pub hold: bool,
    pub persist: bool,
}

impl Queue {
    fn next(&mut self, busy: bool) -> Option<Record> {
        if busy || self.hold {
            return None;
        }
        self.waiting.pop_front()
    }
    fn shift(&mut self, index: usize, delta: isize) {
        if let Some(to) = index.checked_add_signed(delta) {
            if index < self.waiting.len() && to < self.waiting.len() {
                self.waiting.swap(index, to);
            }
        }
    }
}

fn history_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|s| PathBuf::from(s).join("MioCompression/tasks.json"))
}

fn read_history(path: &std::path::Path) -> anyhow::Result<Vec<Record>> {
    let mut records: Vec<Record> = serde_json::from_slice(&std::fs::read(path)?)?;
    records.truncate(50);
    records.retain(|r| {
        !r.opts.inputs.is_empty()
            && r.opts.threads > 0
            && r.opts.threads <= 4096
            && r.opts.block_mb <= 16
            && r.opts.block_mb > 0
            && (1..=1536).contains(&r.opts.dict_mb)
    });
    Ok(records)
}

fn write_history(path: &std::path::Path, records: &[Record]) -> anyhow::Result<()> {
    engine::fsutil::write_atomic(path, &serde_json::to_vec(records)?)?;
    Ok(())
}

impl App {
    pub(super) fn restore_history(&mut self) {
        if self.quick || cfg!(feature = "shot") {
            return;
        }
        if let Some(path) = history_path().filter(|p| p.is_file()) {
            match read_history(&path) {
                Ok(records) => {
                    self.desk.history = records;
                    self.desk.queue.persist = true;
                }
                Err(e) => self.toast(format!("读取历史记录失败：{e}"), true),
            }
        }
    }

    pub(super) fn persist_history(&mut self) {
        if self.quick || !self.desk.queue.persist {
            return;
        }
        let result = history_path()
            .ok_or_else(|| anyhow::anyhow!("找不到应用数据目录"))
            .and_then(|path| write_history(&path, &self.desk.history));
        if let Err(e) = result {
            self.toast(format!("保存历史记录失败：{e}"), true);
        }
    }

    pub(super) fn disable_history(&mut self) {
        if let Some(path) = history_path() {
            if let Err(e) = std::fs::remove_file(path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    self.desk.queue.persist = true;
                    self.toast(format!("清除磁盘历史失败：{e}"), true);
                }
            }
        }
    }
}

#[test]
fn history_roundtrip_excludes_credentials_and_elevation() {
    let file = engine::fsutil::TempFile::new("queue-history");
    let mut record = super::job::tests::extraction(vec!["a.zip".into()], "dest".into())
        .with_password("secret".into());
    record.save_note = Some("private-note".into());
    record.elevated = true;
    write_history(file.path(), &[record]).unwrap();
    let json = std::fs::read_to_string(file.path()).unwrap();
    assert!(!json.contains("secret") && !json.contains("private-note"));
    let restored = read_history(file.path()).unwrap();
    assert_eq!(restored[0].opts.inputs, [PathBuf::from("a.zip")]);
    assert!(!restored[0].elevated && restored[0].opts.password.is_none());
    write_history(file.path(), &[]).unwrap();
    assert!(read_history(file.path()).unwrap().is_empty());
}

impl App {
    pub(super) fn enqueueing(&self) -> bool {
        !self.quick && (self.busy() || !self.desk.queue.waiting.is_empty())
    }
    pub(super) fn advance_queue(&mut self, ctx: &egui::Context) {
        let busy = self.busy() || self.ui.confirm_close || self.task.elev_pending.is_some();
        if let Some(mut record) = self.desk.queue.next(busy) {
            self.desk.failed = None;
            record.elevated = !winfx::is_admin() && Self::out_needs_admin(&record);
            self.launch_record(ctx, record);
            ctx.request_repaint();
        }
    }
}

pub(super) fn panel(app: &mut App, ui: &mut egui::Ui) {
    let p = &app.pal();
    if let Some(record) = &app.desk.current {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("正在处理").color(p.accent));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::inline_link(ui, p, "查看进度").clicked() {
                    app.taskwin.open = true;
                }
                if let Some(prog) = &app.task.prog {
                    ui.label(format!("{:.0}%", prog.ratio() * 100.));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(&record.name).truncate())
                        .on_hover_text(&record.name);
                });
            });
        });
        if let Some(prog) = &app.task.prog {
            widgets::progress_bar_ex(ui, p, prog.ratio(), 6., !prog.paused());
        }
    }
    let queue = &mut app.desk.queue;
    if queue.waiting.is_empty() {
        queue.hold = false;
        return;
    }
    if app.desk.current.is_some() {
        ui.separator();
    }
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("等待队列   {}", queue.waiting.len()))
                .font(theme::semibold(15.)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::inline_link(
                ui,
                p,
                if queue.hold {
                    "继续队列"
                } else {
                    "暂缓后续任务"
                },
            )
            .clicked()
            {
                queue.hold = !queue.hold;
            }
            ui.label(
                egui::RichText::new(if queue.hold {
                    "已暂缓"
                } else {
                    "仅本次会话"
                })
                .size(12.)
                .color(if queue.hold { p.warn } else { p.text3 }),
            );
        });
    });
    let mut action = None;
    for (i, r) in queue.waiting.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{:02}", i + 1))
                    .font(theme::mono(12.))
                    .color(p.text3),
            );
            let kind = if r.opts.mode == Mode::Compress {
                r.opts.format.label()
            } else {
                "解压"
            };
            ui.add_sized(
                [45., 28.],
                egui::Label::new(egui::RichText::new(kind).size(13.).color(p.text2)).truncate(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (label, d, enabled) in [
                    ("移除", 0, true),
                    ("下移", 1, i + 1 < queue.waiting.len()),
                    ("上移", -1, i > 0),
                ] {
                    if ui
                        .add_enabled(
                            enabled,
                            egui::Button::new(egui::RichText::new(label).size(13.)).frame(false),
                        )
                        .clicked()
                    {
                        action = Some((i, d));
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(&r.name).truncate())
                        .on_hover_text(format!("{}\n{}", r.name, r.opts.out_dir.display()));
                });
            });
        });
    }
    if let Some((i, d)) = action {
        if d == 0 {
            queue.waiting.remove(i);
            if queue.waiting.is_empty() {
                queue.hold = false;
            }
        } else {
            queue.shift(i, d);
        }
    }
}
#[test]
fn queue_order_hold_remove_and_snapshot() {
    let mut q = Queue::default();
    for level in [2, 3, 4] {
        let mut record = super::job::tests::extraction(vec!["a.zip".into()], "dest".into());
        record.opts.level = level;
        q.waiting.push_back(record);
    }
    q.shift(2, -1);
    q.waiting.remove(0);
    assert!(q.next(true).is_none());
    q.hold = true;
    assert!(q.next(false).is_none());
    q.hold = false;
    assert_eq!(q.next(false).unwrap().opts.level, 4);
    assert_eq!(q.next(false).unwrap().opts.level, 3);
    assert!(q.next(false).is_none());
}
