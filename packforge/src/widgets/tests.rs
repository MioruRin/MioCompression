//! 共享控件交互与布局回归测试。
use super::*;

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    }
}

fn pointer(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn tree_disclosure_and_name_act_independently() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let row = Rect::from_min_size(egui::pos2(12., 12.), Vec2::new(226., TREE_ROW_H));
    let frame = |events| {
        let mut result = None;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    result = tree_item(
                        ui,
                        &theme::pal(false),
                        row,
                        TreeNode {
                            path: "docs",
                            label: "资料",
                            depth: 1,
                            expanded: Some(false),
                            current: false,
                            focused: false,
                        },
                    );
                });
            },
        );
        result
    };
    frame(vec![]);
    for (x, action) in [(38., TreeAction::Toggle), (99., TreeAction::Open)] {
        let at = row.left_center() + Vec2::new(x, 0.);
        frame(vec![egui::Event::PointerMoved(at), pointer(at, true)]);
        assert_eq!(frame(vec![pointer(at, false)]), Some(action));
    }
}

#[test]
fn path_edit_is_reversible_and_browse_is_separate() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut path = String::from(r"D:\工作");
    let mut frame = |events| {
        let mut response = Address::Idle;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(396., 120.))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!((ui.available_width() - 380.).abs() < 1.);
                    response = address(
                        ui,
                        &theme::pal(false),
                        &mut path,
                        "选择目录",
                        false,
                        theme::ui(13.),
                    );
                });
            },
        );
        (response, path.clone())
    };
    frame(vec![]);
    let a = Pos2::new(48., 25.);
    frame(vec![egui::Event::PointerMoved(a), pointer(a, true)]);
    assert_eq!(frame(vec![pointer(a, false)]).0, Address::Editing);
    frame(vec![]);
    let edited = frame(vec![egui::Event::Text("abc".into())]);
    assert!(edited.1.contains("abc"));
    assert_eq!(
        frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]),
        (Address::Cancelled, r"D:\工作".into())
    );
    let b = Pos2::new(362., 25.);
    frame(vec![egui::Event::PointerMoved(b), pointer(b, true)]);
    assert_eq!(frame(vec![pointer(b, false)]).0, Address::Browse);
}

#[test]
fn search_has_focus_shortcut_and_clear_action() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut query = String::from("abc");
    let mut frame = |events| {
        let mut area = Rect::NOTHING;
        let mut focus = false;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = search_field(ui, &theme::pal(false), &mut query, "搜索", 268.);
                    area = r.interact_rect;
                    focus = r.has_focus();
                });
            },
        );
        (area, focus, query.clone())
    };
    let area = frame(vec![]).0;
    assert!(frame(vec![key_event(egui::Key::F, egui::Modifiers::CTRL)]).1);
    let clear = area.right_center() - Vec2::new(17., 0.);
    frame(vec![egui::Event::PointerMoved(clear), pointer(clear, true)]);
    assert_eq!(frame(vec![pointer(clear, false)]).2, "");
}

#[test]
fn compact_path_retains_output_extension() {
    egui::__run_test_ui(|ui| {
        let font = theme::ui(13.);
        let line = "2 项   ·   30 MB    →    C:/very/long/directory/文件.zip.exe";
        assert_eq!(compact_destination(ui, line, &font, 900.), line);
        let short = compact_destination(ui, line, &font, 120.);
        assert!(short.ends_with("文件.zip.exe"));
        assert!(
            ui.painter()
                .layout_no_wrap(short, font, Color32::WHITE)
                .size()
                .x
                <= 120.
        );
    });
}

#[test]
fn segmented_options_share_available_width() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    for width in [228., 320., 502.] {
        let frame = |events| {
            let mut pos = Pos2::ZERO;
            let mut picked = None;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                            Rect::from_min_size(ui.next_widget_position(), Vec2::new(width, 40.)),
                        ));
                        let ui = &mut child;
                        pos = ui.next_widget_position();
                        picked = segmented_ex(
                            ui,
                            &theme::pal(false),
                            "level",
                            &["快速", "平衡", "极限"],
                            usize::MAX,
                            None,
                        );
                        assert!(ui.min_rect().width() <= width + 0.5);
                    });
                },
            );
            (pos, picked)
        };
        let origin = frame(vec![]).0;
        for i in 0..3 {
            let pos = origin + Vec2::new(width * (i as f32 + 0.5) / 3., 17.);
            let click = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(pos), click(true)]);
            assert_eq!(frame(vec![click(false)]).1, Some(i));
        }
    }
}

#[test]
fn dropdown_selects_and_closes_without_moving() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut selected = 0;
    let mut frame = |events| {
        let mut open = false;
        let mut origin = Pos2::ZERO;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    origin = ui.next_widget_position();
                    let id = ui.make_persistent_id("formats-test").with("popup");
                    choice(
                        ui,
                        &theme::pal(false),
                        "formats-test",
                        &mut selected,
                        &[(0, "ZIP   ·   通用兼容"), (1, "7z   ·   高压缩率")],
                    );
                    open = ui.memory(|m| m.is_popup_open(id));
                });
            },
        );
        (origin, open, selected)
    };
    let origin = frame(vec![]).0;
    let click = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let button = origin + Vec2::new(40., 16.);
    frame(vec![egui::Event::PointerMoved(button), click(button, true)]);
    assert!(frame(vec![click(button, false)]).1);
    frame(vec![]);
    let option = button + Vec2::new(0., theme::CONTROL_H + 9. + MENU_ROW);
    frame(vec![egui::Event::PointerMoved(option), click(option, true)]);
    assert_eq!(frame(vec![click(option, false)]), (origin, false, 1));
    frame(vec![egui::Event::PointerMoved(button), click(button, true)]);
    assert!(frame(vec![click(button, false)]).1);
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    assert_eq!(frame(vec![escape]), (origin, false, 1));
    frame(vec![egui::Event::PointerMoved(button), click(button, true)]);
    assert!(frame(vec![click(button, false)]).1);
    assert_eq!(
        frame(vec![key_event(egui::Key::ArrowUp, egui::Modifiers::NONE)]),
        (origin, true, 1)
    );
    assert_eq!(
        frame(vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)]),
        (origin, false, 0)
    );
}

#[test]
fn numeric_edit_stays_fixed_and_uses_text_cursor() {
    let ctx = Context::default();
    let mut n = 0u32;
    let mut frame = |events, focus| {
        let mut rect = Rect::NOTHING;
        let out = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let field = integer_field(ui, &theme::pal(false), &mut n, 0..=100, 64., "不限");
                    rect = field.rect;
                    if focus {
                        field.request_focus();
                    }
                });
            },
        );
        (rect, n, out.platform_output.cursor_icon)
    };
    let (rect, _, _) = frame(vec![], true);
    for (input, expected) in [("1", 1), ("0", 10), ("0", 100), ("5", 100)] {
        let (bounds, value, cursor) = frame(
            vec![
                egui::Event::PointerMoved(rect.center()),
                egui::Event::Text(input.into()),
            ],
            false,
        );
        assert_eq!(bounds, rect);
        assert_eq!(value, expected);
        assert_eq!(cursor, egui::CursorIcon::Text);
    }
    ctx.memory_mut(|m| m.stop_text_input());
    assert_eq!(frame(vec![], false).1, 100);
}

#[cfg(test)]
#[test]
fn sidebar_reverses_without_jumping() {
    if noanim() {
        return;
    }
    let ctx = Context::default();
    let frame = |tick: u32, open: bool| {
        let mut t = 0.;
        let _ = ctx.run(
            egui::RawInput {
                time: Some(tick as f64 / 60.),
                ..Default::default()
            },
            |ctx| {
                t = panel_motion(ctx, "test-sidebar", open);
            },
        );
        t
    };
    assert_eq!(frame(0, false), 0.);
    let mut last = 0.;
    for tick in 1..=7 {
        let t = frame(tick, true);
        assert!(t > last && t - last < 0.15);
        last = t;
    }
    for tick in 8..=16 {
        let t = frame(tick, false);
        assert!(t <= last && last - t < 0.15);
        last = t;
    }
    assert_eq!(last, 0.);
    for tick in 17..=33 {
        last = frame(tick, true);
    }
    assert_eq!(last, 1.);
}

#[cfg(test)]
#[test]
fn checkbox_label_toggles_and_disabled_row_is_inert() {
    let ctx = Context::default();
    let mut checked = false;
    let mut pos = Pos2::ZERO;
    for (frame, enabled) in [true, true, true, false, false, false]
        .into_iter()
        .enumerate()
    {
        let mut input = egui::RawInput::default();
        if frame % 3 != 0 {
            input.events.push(egui::Event::PointerMoved(pos));
            input.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: frame % 3 == 1,
                modifiers: Default::default(),
            });
        }
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let r = check(
                        ui,
                        &theme::palette(false, theme::Preset::Warm),
                        &mut checked,
                        "ZIP",
                    );
                    pos = r.rect.left_center() + Vec2::new(35., 0.);
                    assert_eq!(r.changed(), frame == 2);
                });
            });
        });
    }
    assert!(checked);
}

#[test]
fn input_hover_preserves_fill_and_line() {
    for dark in [false, true] {
        for pink in [
            theme::Preset::Warm,
            theme::Preset::Pink,
            theme::Preset::Mint,
        ] {
            let p = theme::palette(dark, pink);
            let ctx = egui::Context::default();
            let frame = |events, focus| {
                let mut r = Rect::NOTHING;
                let mut hovered = false;
                let out = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let mut text = String::new();
                            let resp = line_edit(
                                ui,
                                &p,
                                egui::TextEdit::singleline(&mut text).margin(theme::FIELD_PAD),
                            );
                            r = resp.interact_rect;
                            hovered = resp.hovered();
                            if focus {
                                resp.request_focus();
                            }
                        });
                    },
                );
                let mut fill = None;
                let mut line = None;
                for clipped in out.shapes {
                    match clipped.shape {
                        egui::Shape::Rect(rect) if rect.rect == r => {
                            if rect.fill != Color32::TRANSPARENT {
                                fill = Some(rect.fill);
                            }
                            if rect.stroke.width > 0. {
                                line = Some(rect.stroke);
                            }
                        }
                        _ => {}
                    }
                }
                (r, hovered, fill, line)
            };
            let (r, _, fill, line) = frame(vec![], false);
            assert_eq!(fill, Some(p.card));
            assert_ne!(fill, Some(p.form_surface()));
            assert_eq!(
                line,
                Some(Stroke::new(1., theme::mix(p.card, p.field, 0.64)))
            );
            assert_eq!(
                frame(vec![egui::Event::PointerMoved(r.center())], true),
                (r, true, fill, line)
            );
            for _ in 0..5 {
                frame(vec![], false);
            }
            let mid = frame(vec![], false).3.unwrap();
            if !noanim() {
                assert!(mid.width > 1. && mid.width < 2.);
            }
            for _ in 0..12 {
                frame(vec![], false);
            }
            assert_eq!(frame(vec![], false).3, Some(Stroke::new(2., p.accent)));
        }
    }
}

#[test]
fn segment_moves_and_reverses_without_moving_labels() {
    if noanim() {
        return;
    }
    for (key, labels) in [
        ("level", vec!["快速", "平衡", "极限"]),
        ("tool-format", vec!["ZIP", "7z", "tar.zst", "CSA"]),
    ] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let p = theme::palette(false, theme::Preset::Mint);
        let frame = |time, selected| {
            let out = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        segmented_ex(ui, &p, key, &labels, selected, Some(68.));
                    });
                },
            );
            out.shapes.into_iter().find_map(|item| match item.shape {
                egui::Shape::Rect(r) if r.fill == p.mark && r.rect.width() < 4. => {
                    Some(r.rect.left())
                }
                _ => None,
            })
        };
        let first = frame(0., 0).unwrap();
        let last = labels.len() - 1;
        let end = first + 68. * last as f32;
        assert_eq!(frame(0.1, last), Some(first));
        let mid = frame(0.17, last).unwrap();
        assert!(mid > first && mid < end);
        assert!((frame(0.17, 0).unwrap() - mid).abs() < 0.01);
        assert!(frame(0.23, 0).unwrap() < mid);
        assert_eq!(frame(0.40, 0), Some(first));
        assert_eq!(frame(0.41, usize::MAX), None);
        assert_eq!(frame(0.42, last), Some(end));
        assert_eq!(frame(0.43, last), Some(end));
    }
}

#[test]
fn slide_tracks_scrolling_and_resizes_without_lag() {
    if noanim() {
        return;
    }
    let ctx = Context::default();
    let frame = |time, key, y: f32, width| {
        let mut actual = Rect::NOTHING;
        let _ = ctx.run(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                let origin = egui::pos2(0., y);
                actual = slide_rect(
                    ctx,
                    Id::new("rail-test"),
                    key,
                    origin,
                    Rect::from_min_size(
                        origin + Vec2::new(0., key as f32 * 80.),
                        Vec2::new(width, 30.),
                    ),
                );
            },
        );
        actual
    };
    assert_eq!(frame(0., 0, 0., 120.).top(), 0.);
    assert_eq!(frame(0.1, 1, 0., 120.).top(), 0.);
    let mid = frame(0.18, 1, -20., 120.);
    assert!((mid.top() - 20.).abs() < 0.01);
    assert_eq!(frame(0.18, 0, -20., 120.), mid);
    assert_eq!(frame(0.4, 0, -20., 48.).width(), 48.);
}

#[test]
fn disclosure_keeps_following_control_stable() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut clock = 0.;
    let mut frame = |mut open: bool| {
        clock += 1. / 60.;
        let mut result = (Id::NULL, 0.);
        let _ = ctx.run(
            egui::RawInput {
                time: Some(clock),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    disclosure(ui, &theme::pal(false), "高级设置", &mut open, |ui| {
                        ui.allocate_space(Vec2::new(100., 180.));
                    });
                    result = (ui.next_auto_id(), ui.next_widget_position().y);
                });
            },
        );
        result
    };
    let (id, base) = frame(false);
    let mut last = base;
    for state in [true, false] {
        for _ in 0..18 {
            let (next, y) = frame(state);
            assert_eq!(id, next);
            assert!(if state { y >= last } else { y <= last });
            if !noanim() {
                assert!((y - last).abs() < 45., "{last} -> {y}");
            }
            last = y;
        }
        if state {
            assert!(last >= base + 180.);
        } else {
            assert_eq!(last, base);
        }
    }
}

#[test]
fn right_splitter_tracks_drag_and_resets_without_losing_width_on_resize() {
    use egui::{pos2, Event::PointerMoved, RawInput};
    let ctx = Context::default();
    let mut saved = 0;
    let mut frame = |screen: f32, events| {
        let mut width = 0.;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(screen, 600.))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("nav")
                    .exact_width(64.)
                    .resizable(false)
                    .show(ctx, |_| {});
                let divider =
                    RightSplitter::new(ctx, "split", &mut saved, 360., 326. ..=600., 360.);
                width = divider.width;
                egui::SidePanel::right("test")
                    .exact_width(width)
                    .resizable(false)
                    .show(ctx, |ui| divider.show(ui, &theme::pal(false)));
                egui::CentralPanel::default().show(ctx, |_| {});
            },
        );
        (width, saved)
    };
    assert_eq!(frame(1100., vec![]), (360., 0));
    let start = pos2(738., 200.);
    let end = pos2(618., 200.);
    frame(1100., vec![PointerMoved(start), pointer(start, true)]);
    assert_eq!(frame(1100., vec![PointerMoved(end)]), (480., 480));
    frame(1100., vec![pointer(end, false)]);
    assert_eq!(frame(760., vec![]), (336., 480));
    assert_eq!(frame(1100., vec![]), (480., 480));
    for _ in 0..2 {
        frame(1100., vec![PointerMoved(end), pointer(end, true)]);
        frame(1100., vec![pointer(end, false)]);
    }
    assert_eq!(frame(1100., vec![]), (360., 0));
}
