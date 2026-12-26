use crate::app::{queue::QueueIntent, Page, Screen};
use crate::{engine::Mode, theme, widgets};
pub(super) fn panel(app: &mut Screen, ui: &mut mioui::Ui) {
    let p = &app.pal();

    if app.current().is_none() && app.queue_len() == 0 {
        widgets::description(
            ui,
            p,
            if app.submitted() {
                "任务已提交。"
            } else {
                "所有任务已处理完毕。"
            },
        );
        ui.add_space(12.);
        if widgets::quiet_action(ui, p, "返回工作区", false).clicked() {
            app.ui_mut().page = if app.extracting() {
                Page::Extract
            } else {
                Page::Compress
            };
        }
        return;
    }
    let mut show_task = false;
    if let Some(record) = app.current() {
        widgets::section(ui, p, |ui| {
            let progress = app.current_progress();
            let paused = progress.as_ref().is_some_and(|prog| prog.paused());
            ui.horizontal(|ui| {
                widgets::section_title(
                    ui,
                    p,
                    if app.authorizing() {
                        "等待授权"
                    } else if paused {
                        "已暂停"
                    } else {
                        "正在处理"
                    },
                );
                ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                    if progress.is_some() && widgets::inline_link(ui, p, "查看进度").clicked() {
                        show_task = true;
                    }
                    if let Some(prog) = &progress {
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
            let compress = record.mode == Mode::Compress;
            let icon = if compress {
                widgets::Ic::Zip
            } else {
                widgets::Ic::Folder
            };
            let location = record.out_dir.to_string_lossy().replace('/', "\\");
            widgets::source_label(ui, p, slot, icon, record.name, &location);
            hit.on_hover_text(record.name);
            if let Some(prog) = &progress {
                widgets::progress_bar_ex(ui, p, prog.ratio(), 5., !paused);
            }
        });
    }
    if show_task {
        app.taskwin_mut().open = true;
    }
    let n = app.queue_len();
    let hold = app.queue_held();
    if n == 0 {
        return;
    }
    if app.current().is_some() {
        ui.add_space(theme::GAP_3);
    }
    ui.horizontal(|ui| {
        ui.label(mioui::RichText::new(format!("等待处理   {}", n)).font(theme::semibold(15.)));
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if widgets::inline_link(
                ui,
                p,
                if hold {
                    "继续队列"
                } else {
                    "暂缓后续任务"
                },
            )
            .clicked()
            {
                app.queue_intent(QueueIntent::Hold(!hold));
            }
            ui.label(
                mioui::RichText::new(if hold { "已暂缓" } else { "按顺序处理" })
                    .size(12.)
                    .color(if hold { p.warn } else { p.text3 }),
            );
        });
    });

    let mut action = None;
    ui.spacing_mut().item_spacing.y = 0.;
    let row_h = widgets::SOURCE_H + 6.;
    let start = ui.next_widget_position().y;
    let mut guide = None;
    for (i, r) in app.orders().enumerate() {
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
        let compress = r.mode == Mode::Compress;
        let operation = if compress {
            format!("压缩为 {}", r.format.label())
        } else {
            "解压".to_owned()
        };
        let dir = r.out_dir.to_string_lossy().replace('/', "\\");
        let slot = line
            .with_min_x(line.left() + 24.)
            .with_max_x(line.right() - 98.);
        let ic = if compress {
            widgets::Ic::Zip
        } else {
            widgets::Ic::Folder
        };
        if widgets::source_location(ui, p, slot, ic, r.name, &operation, &dir) {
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
        let id = app.orders().nth(i).map(|r| r.id);
        if let Some(id) = id {
            app.queue_intent(if d == 0 {
                QueueIntent::Remove(id)
            } else {
                QueueIntent::Shift(id, d)
            });
        }
    }
}
