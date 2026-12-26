use super::*;
use engine::{conflicts::Route, ConflictAct};
use std::collections::VecDeque;

#[derive(Clone)]
pub(crate) struct PendingJob {
    id: u64,
    pub opts: engine::JobOptions,
    pub route: Route,
    pub policy: Option<ConflictAct>,
    pub elevated: bool,
    pub open_after: bool,
    pub save_note: Option<String>,
    pub name: String,
}

pub(crate) struct FailedBatch {
    pub record: PendingJob,
    pub items: Vec<(usize, engine::Fail)>,
}

impl FailedBatch {
    pub fn retry(&self, only: Option<usize>) -> Option<PendingJob> {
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
        let mut record = PendingJob::new(opts, self.record.route, self.record.policy);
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

impl PendingJob {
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
        static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            opts,
            route,
            policy,
            open_after: false,
            save_note: None,
            elevated: false,
            name,
        }
    }

    pub fn with_password(mut self, password: String) -> Self {
        self.opts.password = Some(password);
        self
    }
}

#[derive(Default)]
pub(crate) struct Queue {
    pub waiting: VecDeque<PendingJob>,
    pub hold: bool,
}

impl Queue {
    fn next(&mut self, busy: bool) -> Option<PendingJob> {
        if busy || self.hold {
            return None;
        }
        self.waiting.pop_front()
    }
    fn shift(&mut self, index: usize, delta: isize) {
        if let Some(to) = index.checked_add_signed(delta) {
            if index < self.waiting.len() && to < self.waiting.len() {
                let job = self.waiting.remove(index).unwrap();
                self.waiting.insert(to, job);
            }
        }
    }
}

impl App {
    pub(super) fn enqueueing(&self) -> bool {
        !self.quick && (self.busy() || !self.desk.queue.waiting.is_empty())
    }
    pub(super) fn advance_queue(&mut self, ctx: &mioui::Context) {
        let busy = self.busy() || self.ui.confirm_close || self.task.elev_pending.is_some();
        if let Some(mut record) = self.desk.queue.next(busy) {
            self.desk.failed = None;
            record.elevated = !winfx::is_admin() && Self::out_needs_admin(&record);
            self.launch_job(ctx, record);
            ctx.request_repaint();
        }
    }
}

pub(super) fn panel(app: &mut App, ui: &mut mioui::Ui) {
    let p = &app.pal();

    if app.desk.current.is_none() && app.desk.queue.waiting.is_empty() {
        app.desk.queue.hold = false;
        widgets::description(ui, p, "所有任务已处理完毕。");
        ui.add_space(12.);
        if widgets::quiet_action(ui, p, "返回工作区", false).clicked() {
            app.ui.page = if app.task.run_is_extract {
                Page::Extract
            } else {
                Page::Compress
            };
        }
        return;
    }
    if let Some(record) = &app.desk.current {
        widgets::section(ui, p, |ui| {
            let paused = app.task.prog.as_ref().is_some_and(|prog| prog.paused());
            ui.horizontal(|ui| {
                widgets::section_title(ui, p, if paused { "已暂停" } else { "正在处理" });
                ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                    if widgets::inline_link(ui, p, "查看进度").clicked() {
                        app.taskwin.open = true;
                    }
                    if let Some(prog) = &app.task.prog {
                        ui.label(
                            mioui::RichText::new(format!("{:.0}%", prog.ratio() * 100.))
                                .font(theme::semibold(14.)),
                        );
                    }
                });
            });
            let (slot, hit) = ui.allocate_exact_size(
                mioui::vec2(ui.available_width(), widgets::SOURCE_H),
                mioui::Sense::hover(),
            );
            let compress = record.opts.mode == Mode::Compress;
            let icon = if compress {
                widgets::Ic::Zip
            } else {
                widgets::Ic::Folder
            };
            let location = record.opts.out_dir.to_string_lossy().replace('/', "\\");
            widgets::source_label(ui, p, slot, icon, &record.name, &location);
            hit.on_hover_text(&record.name);
            if let Some(prog) = &app.task.prog {
                widgets::progress_bar_ex(ui, p, prog.ratio(), 5., !paused);
            }
        });
    }
    let queue = &mut app.desk.queue;
    if queue.waiting.is_empty() {
        queue.hold = false;
        return;
    }
    if app.desk.current.is_some() {
        ui.add_space(theme::GAP_3);
    }
    ui.horizontal(|ui| {
        ui.label(
            mioui::RichText::new(format!("等待处理   {}", queue.waiting.len()))
                .font(theme::semibold(15.)),
        );
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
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
                mioui::RichText::new(if queue.hold {
                    "已暂缓"
                } else {
                    "按顺序处理"
                })
                .size(12.)
                .color(if queue.hold { p.warn } else { p.text3 }),
            );
        });
    });

    let mut action = None;
    ui.spacing_mut().item_spacing.y = 0.;
    let n = queue.waiting.len();
    let row_h = widgets::SOURCE_H + 6.;
    let start = ui.next_widget_position().y;
    let mut guide = None;
    for (i, r) in queue.waiting.iter().enumerate() {
        let rect = ui
            .allocate_exact_size(
                mioui::vec2(ui.available_width(), row_h),
                mioui::Sense::hover(),
            )
            .0;
        let origin = mioui::pos2(rect.left(), start);
        let mut row = widgets::ordered_item(ui, r.id, i, origin, rect);
        let ui = &mut row;
        let rect = ui.max_rect();
        let line = rect.shrink2(mioui::vec2(0., 3.));
        let drag = ui.interact(
            line.with_max_x(rect.right() - 48.),
            ui.id().with("sort"),
            mioui::Sense::drag(),
        );
        if n > 1 {
            let grab = drag.dragged();
            let pos = ui.input(|input| input.pointer.latest_pos());
            if let Some(y) = pos.filter(|_| grab || drag.drag_stopped()).map(|p| p.y) {
                let dest =
                    (((y - start) / row_h).floor() as isize).clamp(0, n as isize - 1) as usize;
                if dest != i {
                    if grab {
                        guide = Some(start + row_h * (dest + usize::from(dest > i)) as f32);
                    }
                    if drag.drag_stopped() && ui.ctx().input(|i| i.pointer.any_released()) {
                        action = Some((i, dest as isize - i as isize));
                    }
                }
                if grab {
                    ui.scroll_to_rect(
                        mioui::Rect::from_center_size(
                            mioui::pos2(rect.center().x, y),
                            mioui::vec2(1., 58.),
                        ),
                        None,
                    );
                }
            }
            drag.on_hover_cursor(mioui::CursorIcon::Grab);
            if grab {
                ui.ctx().set_cursor_icon(mioui::CursorIcon::Grabbing);
            }
        }
        let moving = ui.ctx().is_being_dragged(ui.id().with("sort"));
        let t = widgets::motion(
            ui.ctx(),
            ui.id().with("queue-drag"),
            moving,
            widgets::Motion::Press,
        );
        let paint = ui.painter();
        if t > 0. {
            paint.rect_filled(line, theme::RADIUS, widgets::fade(p.sel, t));
        }
        let y = line.center().y;
        widgets::file_row_bg(ui, p, line);
        let grip = theme::mix(
            p.divider,
            p.text2,
            if moving || ui.rect_contains_pointer(line) {
                0.86
            } else {
                0.38
            },
        );
        if n > 1 {
            for dx in [7., 11.] {
                for dy in [-4., 0., 4.] {
                    paint.circle_filled(mioui::pos2(line.left() + dx, y + dy), 1., grip);
                }
            }
        }
        let compress = r.opts.mode == Mode::Compress;
        let operation = if compress {
            format!("压缩为 {}", r.opts.format.label())
        } else {
            "解压".to_owned()
        };
        let dir = r.opts.out_dir.to_string_lossy().replace('/', "\\");
        let slot = line
            .with_min_x(line.left() + 24.)
            .with_max_x(line.right() - 98.);
        let ic = if compress {
            widgets::Ic::Zip
        } else {
            widgets::Ic::Folder
        };
        if widgets::source_location(ui, p, slot, ic, &r.name, &operation, &dir) {
            ui.interact(slot, ui.id().with("queue-name"), mioui::Sense::hover())
                .on_hover_text(format!("{}\n{dir}", r.name));
        }
        paint.text(
            mioui::pos2(line.right() - 54., y),
            mioui::Align2::RIGHT_CENTER,
            format!("{:02}", i + 1),
            theme::mono(11.5),
            p.text3,
        );
        let mut buttons = widgets::pane(
            ui,
            "order",
            mioui::Rect::from_center_size(
                rect.right_center() - mioui::vec2(20., 0.),
                mioui::Vec2::splat(30.),
            ),
        );
        let more = widgets::file_action(&mut buttons, p, None, "排序与移除", 0., false);
        let items = [
            ("上移", widgets::Ic::ChevronUp, -1),
            ("下移", widgets::Ic::ChevronDown, 1),
            ("移除", widgets::Ic::Close, 0),
        ];
        let last = [items[0], items[2]];
        let valid = if n == 1 {
            &items[2..]
        } else if i == 0 {
            &items[1..]
        } else if i + 1 == n {
            &last[..]
        } else {
            &items[..]
        };
        if let Some(delta) = widgets::row_menu(&mut buttons, p, &more, valid, false) {
            action = Some((i, delta));
        }
    }
    if let Some(y) = guide {
        ui.painter()
            .hline(ui.max_rect().x_range(), y, mioui::Stroke::new(2., p.mark));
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
    q.shift(0, 2);
    assert_eq!(
        q.waiting.iter().map(|r| r.opts.level).collect::<Vec<_>>(),
        vec![3, 4, 2]
    );
    q.shift(2, -2);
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
