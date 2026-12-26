//! 共享控件交互与布局回归测试。
use super::*;

fn key_event(key: mioui::Key, modifiers: mioui::Modifiers) -> mioui::Event {
    mioui::Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    }
}

fn pointer(pos: Pos2, pressed: bool) -> mioui::Event {
    mioui::Event::PointerButton {
        pos,
        button: mioui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn tree_disclosure_and_name_act_independently() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let row = Rect::from_min_size(mioui::pos2(12., 12.), Vec2::new(226., TREE_ROW_H));
    let frame = |events| {
        let mut result = None;
        let _ = ctx.run(
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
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
        frame(vec![mioui::Event::PointerMoved(at), pointer(at, true)]);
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
            mioui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(396., 120.))),
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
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
    frame(vec![mioui::Event::PointerMoved(a), pointer(a, true)]);
    assert_eq!(frame(vec![pointer(a, false)]).0, Address::Editing);
    frame(vec![]);
    let edited = frame(vec![mioui::Event::Text("abc".into())]);
    assert!(edited.1.contains("abc"));
    assert_eq!(
        frame(vec![key_event(mioui::Key::Escape, mioui::Modifiers::NONE)]),
        (Address::Cancelled, r"D:\工作".into())
    );
    let b = Pos2::new(362., 25.);
    frame(vec![mioui::Event::PointerMoved(b), pointer(b, true)]);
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
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let r = search_field(ui, &theme::pal(false), &mut query, "搜索", 268.);
                    area = r.interact_rect;
                    focus = r.has_focus();
                });
            },
        );
        (area, focus, query.clone())
    };
    let area = frame(vec![]).0;
    assert!(frame(vec![key_event(mioui::Key::F, mioui::Modifiers::CTRL)]).1);
    let clear = area.right_center() - Vec2::new(17., 0.);
    frame(vec![
        mioui::Event::PointerMoved(clear),
        pointer(clear, true),
    ]);
    assert_eq!(frame(vec![pointer(clear, false)]).2, "");
}

#[test]
fn compact_path_retains_output_extension() {
    mioui::run_test_ui(|ui| {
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
                mioui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        let mut child = ui.new_child(mioui::UiBuilder::new().max_rect(
                            Rect::from_min_size(ui.next_widget_position(), Vec2::new(width, 40.)),
                        ));
                        let ui = &mut child;
                        pos = ui.next_widget_position();
                        picked = segmented_choice(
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
            let click = |pressed| mioui::Event::PointerButton {
                pos,
                pressed,
                button: mioui::PointerButton::Primary,
                modifiers: Default::default(),
            };
            frame(vec![mioui::Event::PointerMoved(pos), click(true)]);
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
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    origin = ui.next_widget_position();
                    let id = ui.make_persistent_id("formats-test").with("popup");
                    choice(
                        ui,
                        &theme::pal(false),
                        "formats-test",
                        &mut selected,
                        &[(0, "ZIP"), (1, "7z")],
                    );
                    open = ui.memory(|m| m.is_popup_open(id));
                });
            },
        );
        (origin, open, selected)
    };
    let origin = frame(vec![]).0;
    let click = |pos, pressed| mioui::Event::PointerButton {
        pos,
        button: mioui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let button = origin + Vec2::new(40., 16.);
    frame(vec![
        mioui::Event::PointerMoved(button),
        click(button, true),
    ]);
    assert!(frame(vec![click(button, false)]).1);
    frame(vec![]);
    let option = button + Vec2::new(0., theme::CONTROL_H + 9. + MENU_ROW);
    frame(vec![
        mioui::Event::PointerMoved(option),
        click(option, true),
    ]);
    assert_eq!(frame(vec![click(option, false)]), (origin, false, 1));
    frame(vec![
        mioui::Event::PointerMoved(button),
        click(button, true),
    ]);
    assert!(frame(vec![click(button, false)]).1);
    let escape = mioui::Event::Key {
        key: mioui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    assert_eq!(frame(vec![escape]), (origin, false, 1));
    frame(vec![
        mioui::Event::PointerMoved(button),
        click(button, true),
    ]);
    assert!(frame(vec![click(button, false)]).1);
    assert_eq!(
        frame(vec![key_event(mioui::Key::ArrowUp, mioui::Modifiers::NONE)]),
        (origin, true, 1)
    );
    assert_eq!(
        frame(vec![key_event(mioui::Key::Enter, mioui::Modifiers::NONE)]),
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
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let field = integer_field(ui, &theme::pal(false), &mut n, 0..=100, 64., "不限");
                    rect = field.rect;
                    if focus {
                        field.request_focus();
                    }
                });
            },
        );
        (rect, n, out.cursor)
    };
    let (rect, _, _) = frame(vec![], true);
    for (input, expected) in [("1", 1), ("0", 10), ("0", 100), ("5", 100)] {
        let (bounds, value, cursor) = frame(
            vec![
                mioui::Event::PointerMoved(rect.center()),
                mioui::Event::Text(input.into()),
            ],
            false,
        );
        assert_eq!(bounds, rect);
        assert_eq!(value, expected);
        assert_eq!(cursor, mioui::CursorIcon::Text);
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
            mioui::RawInput {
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
        let mut input = mioui::RawInput::default();
        if frame % 3 != 0 {
            input.events.push(mioui::Event::PointerMoved(pos));
            input.events.push(mioui::Event::PointerButton {
                pos,
                button: mioui::PointerButton::Primary,
                pressed: frame % 3 == 1,
                modifiers: Default::default(),
            });
        }
        let _ = ctx.run(input, |ctx| {
            mioui::CentralPanel::default().show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let r = check(ui, &theme::pal(false), &mut checked, "ZIP");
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
        for p in [
            theme::pal(dark),
            theme::Colors {
                system_accent: true,
                ..Default::default()
            }
            .effective(dark, "global", Some(Color32::from_rgb(0x10, 0x74, 0xc5))),
        ] {
            let ctx = mioui::Context::default();
            let frame = |events, focus| {
                let mut r = Rect::NOTHING;
                let mut hovered = false;
                let out = ctx.run(
                    mioui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        mioui::CentralPanel::default().show(ctx, |ui| {
                            let mut text = String::new();
                            let resp = line_edit(
                                ui,
                                &p,
                                mioui::TextEdit::singleline(&mut text).margin(theme::FIELD_PAD),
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
                        mioui::Shape::Rect(rect) if rect.rect == r => {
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
                Some(Stroke::new(1., theme::mix(p.card, p.field, 0.86)))
            );
            assert_eq!(
                frame(vec![mioui::Event::PointerMoved(r.center())], true),
                (r, true, fill, line)
            );
            for _ in 0..5 {
                frame(vec![], false);
            }
            let mid = frame(vec![], false).3.unwrap();
            if !noanim() {
                assert!(mid.width > 1. && mid.width < 1.45);
            }
            for _ in 0..12 {
                frame(vec![], false);
            }
            assert_eq!(
                frame(vec![], false).3,
                Some(Stroke::new(1.45, p.accent.gamma_multiply(0.82)))
            );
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
        ("other-choice", vec!["ZIP", "7z", "tar.zst", "CSA"]),
    ] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let p = theme::pal(false);
        let frame = |time, selected| {
            let out = ctx.run(
                mioui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        segmented_choice(ui, &p, key, &labels, selected, Some(68.));
                    });
                },
            );
            let face = mioui::design::selected_face(&p, p.panel());
            out.shapes.iter().find_map(|item| {
                let mioui::Shape::Vec(group) = &item.shape else {
                    return None;
                };
                group.iter().find_map(|shape| match shape {
                    mioui::Shape::Rect(r)
                        if r.fill == face
                            && (r.rect.width() - 62.).abs() < 0.01
                            && r.rect.height() == theme::CONTROL_H - 6. =>
                    {
                        assert!(group
                            .iter()
                            .any(|s| matches!(s,mioui::Shape::Shadow(rect,..) if *rect==r.rect)));
                        Some(r.rect.left())
                    }
                    _ => None,
                })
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
            mioui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                let origin = mioui::pos2(0., y);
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
            mioui::RawInput {
                time: Some(clock),
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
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
    use mioui::{pos2, Event::PointerMoved, RawInput};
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
                mioui::SidePanel::left("nav")
                    .exact_width(64.)
                    .show(ctx, |_| {});
                let divider =
                    RightSplitter::new(ctx, "split", &mut saved, 360., 326. ..=600., 360.);
                width = divider.width;
                mioui::SidePanel::right("test")
                    .exact_width(width)
                    .show(ctx, |ui| divider.show(ui, &theme::pal(false)));
                mioui::CentralPanel::default().show(ctx, |_| {});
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

#[test]
fn form_controls_share_height_and_edges_at_fractional_scales() {
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        ctx.set_pixels_per_point(scale);
        let p = theme::pal(false);
        theme::apply_style(&ctx, &p);
        let mut pass = false;
        for _ in 0..2 {
            let _ = ctx.run(mioui::RawInput::default(), |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let mut form = ui.new_child(
                        mioui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(ui.cursor().min, Vec2::new(288., 480.))),
                    );
                    form.spacing_mut().item_spacing.y = theme::GAP_2;
                    let mut text = "归档.zip".to_string();
                    let mut visible = false;
                    let mut row = |show: &mut dyn FnMut(&mut Ui)| {
                        let start = form.next_widget_position();
                        show(&mut form);
                        let height = form.next_widget_position().y - start.y - theme::GAP_2;
                        assert!(
                            (height - theme::CONTROL_H).abs() < 0.01,
                            "scale {scale}, height {height}"
                        );
                        assert!((form.min_rect().right() - start.x - 288.).abs() < 0.01);
                    };
                    row(&mut |ui| {
                        show_dropdown(
                            ui,
                            &p,
                            "format",
                            288.,
                            "ZIP",
                            MenuBody::Choices(100.),
                            |_| {},
                        );
                    });
                    row(&mut |ui| {
                        sized_edit(ui, &p, 288., mioui::TextEdit::singleline(&mut text));
                    });
                    row(&mut |ui| {
                        segmented_choice(ui, &p, "level", &["快速", "平衡", "极限"], 1, None);
                    });
                    row(&mut |ui| {
                        password_field(ui, &p, &mut text, &mut visible, "密码");
                    });
                    row(&mut |ui| {
                        address(ui, &p, &mut text, "路径", false, theme::ui(13.));
                    });
                    row(&mut |ui| {
                        switch_row(ui, &p, &mut visible, "自动打开");
                    });
                    pass = true;
                });
            });
        }
        assert!(pass);
    }
}

#[test]
fn empty_input_targets_are_separate_and_blank_space_is_inert() {
    for (extract, width, height) in [
        (false, 320., 300.),
        (true, 320., 300.),
        (false, 600., 190.),
        (true, 600., 190.),
    ] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let bounds = Rect::from_min_size(mioui::pos2(10., 10.), Vec2::new(width, height));
        let frame = |events| {
            let mut action = None;
            let _ = ctx.run(
                mioui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        let mut inside = ui.new_child(mioui::UiBuilder::new().max_rect(bounds));
                        action = empty_input(
                            &mut inside,
                            &theme::pal(false),
                            extract,
                            ["Ctrl+O", "Ctrl+Shift+O"],
                        );
                    });
                },
            );
            action
        };
        frame(vec![]);
        let click = |pos| {
            frame(vec![mioui::Event::PointerMoved(pos), pointer(pos, true)]);
            frame(vec![pointer(pos, false)])
        };
        let buttons = bounds.center() + Vec2::new(0., if height > 248. { 68. } else { 16. });
        assert_eq!(click(bounds.min + Vec2::splat(3.)), None);
        if extract {
            assert_eq!(click(buttons), Some(AddSource::Files));
        } else {
            assert_eq!(click(buttons), None);
            assert_eq!(click(buttons + Vec2::new(65., 0.)), Some(AddSource::Folder));
            assert_eq!(click(buttons - Vec2::new(65., 0.)), Some(AddSource::Files));
        }
        assert_eq!(click(buttons - Vec2::new(0., 48.)), Some(AddSource::Files));
    }
}

#[test]
fn mixed_width_names_never_exceed_column() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let _ = ctx.run(Default::default(), |ctx| {
        mioui::CentralPanel::default().show(ctx, |ui| {
            let font = theme::ui(13.);
            for name in [
                "项目归档备份资料iiiiiiiiiiiiiiii.7z",
                "iii-AvWW-设计稿-2026.zip",
                "WWWWWWW.7z",
                "目录/子目录/资料整理/备份目录.txt",
            ] {
                for width in [0., 8., 24., 48., 64., 104., 142., 480.] {
                    let shown = ellipsize(ui, name, &font, width);
                    let w = ui
                        .painter()
                        .layout_no_wrap(shown.clone(), font.clone(), Color32::WHITE)
                        .size()
                        .x;
                    assert!(w <= width, "{shown}: {w} > {width}");
                    if width == 480. {
                        assert_eq!(shown, name);
                    }
                }
            }
        });
    });
}

#[test]
fn narrow_file_columns_distinguish_similar_volumes() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let _ = ctx.run(Default::default(), |ctx| {
        mioui::CentralPanel::default().show(ctx, |ui| {
            let font = theme::ui(13.);
            for end in [
                ".part17.rar",
                ".part18.rar",
                ".7z.003",
                "预览版.zip",
                ".tar.gz",
            ] {
                let name = format!("备份资料-Project Documents-2026-12-31{end}");
                for n in 0..=400 {
                    let width = n as f32;
                    let shown = compact_filename(ui, &name, &font, width);
                    let actual = ui
                        .painter()
                        .layout_no_wrap(shown.clone(), font.clone(), Color32::WHITE)
                        .size()
                        .x;
                    assert!(actual <= width, "{shown}: {actual} > {width}");
                    if width >= 180. {
                        assert!(shown.starts_with("备份") && shown.ends_with(end), "{shown}");
                    }
                    if width == 400. {
                        assert_eq!(shown, name);
                    }
                }
            }
        });
    });
}

#[test]
fn rapid_navigation_keeps_click_targets_fixed() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    for opacity in [1., 0.] {
        let mut page = 0;
        let mut frame = |events| {
            let _ = ctx.run(
                mioui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        let p = theme::pal(false);
                        let group = |i| {
                            if i == 2 {
                                RailRole::Library
                            } else {
                                RailRole::Work
                            }
                        };
                        let nav = NavRail::new(ui, &p, opacity, group(page));
                        let active = page;
                        for (index, (label, icon)) in [
                            ("压缩", Ic::Archive),
                            ("解压", Ic::Extract),
                            ("任务队列", Ic::List),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if nav.item(ui, group(index), label, icon, active == index, 3) {
                                page = index;
                            }
                        }
                    });
                },
            );
            page
        };
        frame(vec![]);
        for target in [2, 0, 1, 2, 1, 0] {
            let pos = mioui::pos2(28., 28. + 44. * target as f32);
            frame(vec![mioui::Event::PointerMoved(pos), pointer(pos, true)]);
            assert_eq!(frame(vec![pointer(pos, false)]), target);
        }
    }
}

#[test]
fn empty_input_tab_order_matches_buttons() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let frame = |events| {
        let mut focus = None;
        let _ = ctx.run(
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    empty_input(ui, &theme::pal(false), false, ["Ctrl+O", "Ctrl+Shift+O"]);
                    for source in [AddSource::Files, AddSource::Folder] {
                        if ui.memory(|m| {
                            m.has_focus(ui.id().with(("add", source == AddSource::Files)))
                        }) {
                            focus = Some(source);
                        }
                    }
                });
            },
        );
        focus
    };
    frame(vec![]);
    for target in [AddSource::Files, AddSource::Folder] {
        frame(vec![key_event(mioui::Key::Tab, mioui::Modifiers::NONE)]);
        assert_eq!(frame(vec![]), Some(target));
    }
}

#[test]
fn notification_does_not_block_input_or_move_layout() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut slot = Toast::default();
    slot.post("已复制输出路径".into(), false);
    slot.settled();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 414.));
    let center = mioui::pos2(260., 308.);
    let mut frame = |events| {
        let mut clicked = false;
        let _ = ctx.run(
            mioui::RawInput {
                events,
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let hit = ui.interact(
                        Rect::from_center_size(center, Vec2::new(80., 34.)),
                        Id::new("under-toast"),
                        Sense::click(),
                    );
                    let before = ui.next_widget_position();
                    slot.show(ctx, &theme::pal(false));
                    assert_eq!(ui.next_widget_position(), before);
                    clicked = hit.clicked();
                });
            },
        );
        clicked
    };
    frame(vec![]);
    frame(vec![
        mioui::Event::PointerMoved(center),
        pointer(center, true),
    ]);
    assert!(frame(vec![pointer(center, false)]));
}

#[test]
fn progress_never_leads_and_resets_on_next_file() {
    let ctx = Context::default();
    let id = Id::new("work");
    let sample = |time, value, running| {
        let mut shown = 0.;
        let _ = ctx.run(
            mioui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                shown = controls::motion::progress(ctx, id, value, running);
            },
        );
        assert!((0.0..=value).contains(&shown));
        shown
    };
    assert_eq!(sample(0., 0.2, true), 0.2);
    sample(0.02, 0.6, true);
    let half = sample(0.08, 0.6, true);
    assert!(half > 0.2);
    assert_eq!(sample(0.09, 0.1, true), 0.1);
    sample(0.10, 0.5, true);
    assert_eq!(sample(0.12, 1., false), 1.);
}

#[test]
fn modal_arrival_and_scope_changes_use_one_clock() {
    if noanim() {
        return;
    }
    let ctx = Context::default();
    let sample = |time, id: Option<i32>| {
        let mut phase = 1.;
        let _ = ctx.run(
            mioui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                if let Some(value) = id {
                    phase = arrival(ctx, Id::new(value), Motion::Dialog);
                }
            },
        );
        phase
    };
    assert_eq!(sample(0., Some(1)), 0.);
    assert!(sample(0.06, Some(1)) < 0.6);
    assert_eq!(sample(0.18, Some(1)), 1.);
    sample(0.2, None);
    assert_eq!(sample(0.3, Some(1)), 0.);
    assert_eq!(sample(0.35, Some(2)), 0.);
}

#[test]
fn list_viewport_does_not_replay_entries_on_scroll() {
    let ctx = Context::default();
    for first in [0, 17, 100, 10, 0] {
        let _ = ctx.run(Default::default(), |ctx| {
            mioui::CentralPanel::default().show(ctx, |ui| {
                let placed = flow(ui, "scroll", 10000, (first..first + 8).map(|i| (i, i)));
                let target = Rect::from_min_size(Pos2::ZERO, mioui::vec2(400., 34.));
                for item in placed {
                    assert_eq!(item.rect(target), target);
                }
            });
        });
    }
}

#[test]
fn feedback_stays_inside_the_current_column_and_forgets_hidden_layouts() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(760., 580.));
    let input = || mioui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let area = Rect::from_min_max(mioui::pos2(82., 70.), mioui::pos2(395., 480.));
    let mut slot = Toast::default();
    slot.post("输出目录不可写，请选择其他文件夹".repeat(8), true);
    slot.settled();
    let output = ctx.run(input(), |ctx| {
        work_area(ctx, area);
        slot.show(ctx, &theme::pal(false));
        assert_eq!(current_area(ctx), Some(area));
    });
    let mut found = false;
    for item in output.shapes {
        if let mioui::Shape::Text(text) = item.shape {
            found = true;
            assert!(text.pos.x >= area.left());
            assert!(text.pos.x + text.galley.size().x <= area.right());
            assert!(text.pos.y + text.galley.size().y <= area.bottom());
            assert!(text.galley.rows.len() <= 3);
        }
    }
    assert!(found);
    let _ = ctx.run(input(), |ctx| assert!(current_area(ctx).is_none()));
}

#[test]
fn rail_theme_and_settings_have_distinct_targets_and_no_shared_slide() {
    for width in [44., 78., 96., 120., 144.] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let frame = |role, events| {
            let mut clicks = (false, false);
            let output = ctx.run(
                mioui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        let bounds =
                            Rect::from_min_size(mioui::pos2(10., 12.), mioui::vec2(width, 500.));
                        let mut rail = pane(ui, "test-rail", bounds);
                        let pal = theme::pal(false);
                        let nav =
                            NavRail::new(&rail, &pal, if width > 100. { 1. } else { 0. }, role);
                        nav.item(
                            &mut rail,
                            RailRole::Work,
                            "压缩",
                            Ic::Archive,
                            role == RailRole::Work,
                            0,
                        );
                        rail.with_layout(mioui::Layout::bottom_up(mioui::Align::Min), |ui| {
                            clicks = nav.footer(ui, role == RailRole::Settings);
                        });
                    });
                },
            );
            for shape in output.shapes {
                let r = shape.shape.visual_bounding_rect();
                if (r.width() - width).abs() < 2. && (r.height() - 40.).abs() < 2. {
                    assert!(
                        r.center().y < 55. || r.center().y > 463.,
                        "marker crossed groups: {r:?}"
                    );
                }
            }
            clicks
        };
        frame(RailRole::Work, vec![]);
        let travel = mioui::remap_clamp(width, 90.0..=144.0, 0.0..=1.0);
        let moon = mioui::pos2(10. + width - 21., 492. - 46. * (1. - travel));
        for (at, expect) in [
            (mioui::pos2(32., 492.), (true, false)),
            (moon, (false, true)),
        ] {
            let role = if expect.0 {
                RailRole::Work
            } else {
                RailRole::Settings
            };
            frame(
                role,
                vec![mioui::Event::PointerMoved(at), pointer(at, true)],
            );
            assert_eq!(frame(role, vec![pointer(at, false)]), expect);
        }
        for i in 0..24 {
            frame(
                if i < 12 {
                    RailRole::Settings
                } else {
                    RailRole::Work
                },
                vec![],
            );
        }
    }
}

#[test]
fn preference_and_disclosure_hit_full_rows_without_stealing_adjacent_clicks() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let p = theme::pal(false);
    let mut open = false;
    let mut frame = |events| {
        let mut changed = false;
        let _ = ctx.run(
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let bounds =
                        Rect::from_min_size(mioui::pos2(12., 12.), mioui::vec2(314., 116.));
                    let mut child = pane(ui, "rows", bounds);
                    child.spacing_mut().item_spacing.y = 0.;
                    let (r, _) = child.allocate_exact_size(mioui::vec2(314., 64.), Sense::hover());
                    changed = preference(
                        &child,
                        &p,
                        r,
                        Preference {
                            icon: Ic::Palette,
                            label: "自定义配色",
                            note: Some(("分别保存", p.text3)),
                            on: false,
                            swatch: None,
                        },
                    );
                    disclosure(&mut child, &p, "高级设置", &mut open, |_| {});
                });
            },
        );
        (changed, open)
    };
    frame(vec![]);
    for (x, y, expected) in [
        (14., 44., (true, false)),
        (317., 44., (true, false)),
        (14., 96., (false, true)),
        (318., 96., (false, false)),
    ] {
        let pt = mioui::pos2(x, y);
        frame(vec![mioui::Event::PointerMoved(pt), pointer(pt, true)]);
        assert_eq!(frame(vec![pointer(pt, false)]), expected);
    }
}

#[test]
fn row_commands_open_on_click_and_confirm_with_keyboard() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let frame = |events| {
        let mut out = None;
        let mut open = false;
        let mut pos = Pos2::ZERO;
        let _ = ctx.run(
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let p = theme::pal(false);
                    let more = file_action(ui, &p, None, "排序", 0., false);
                    pos = more.rect.center();
                    out = row_menu(
                        ui,
                        &p,
                        &more,
                        &[("上移", Ic::ChevronUp, -1), ("下移", Ic::ChevronDown, 1)],
                        false,
                    );
                    open = ui.memory(|m| m.any_popup_open());
                });
            },
        );
        (pos, open, out)
    };
    let at = frame(vec![]).0;
    frame(vec![mioui::Event::PointerMoved(at), pointer(at, true)]);
    assert!(frame(vec![pointer(at, false)]).1);
    frame(vec![]);
    frame(vec![key_event(mioui::Key::End, mioui::Modifiers::NONE)]);
    assert_eq!(
        frame(vec![key_event(mioui::Key::Enter, mioui::Modifiers::NONE)]),
        (at, false, Some(1))
    );
}

#[test]
fn paired_fields_share_baselines_and_wrap_as_a_unit() {
    for scale in [1., 1.25, 1.5, 1.75] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        ctx.set_pixels_per_point(scale);
        for width in [248., 278., 330., 514.] {
            let _ = ctx.run(Default::default(), |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let ui = &mut pane(
                        ui,
                        "pair",
                        Rect::from_min_size(ui.min_rect().min, Vec2::new(width, 260.)),
                    );
                    controls::form_spacing(ui);
                    let p = theme::pal(false);
                    let render = |ui: &mut Ui| {
                        form_field(ui, &p, "格式", "", |ui| {
                            ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), theme::CONTROL_H),
                                Sense::hover(),
                            )
                            .0
                        })
                    };
                    let (a, b) = field_pair(ui, FieldPair::FormatPreset, render, render);
                    assert!(a.width() >= 107. && b.width() >= 149.);
                    assert!(!a.intersects(b));
                    if width > 260. {
                        assert!((a.top() - b.top()).abs() < 1.);
                        assert!((b.right() - a.left() - width).abs() < 1.);
                    } else {
                        assert!(
                            b.top() > a.bottom(),
                            "width={width} actual={} a={a:?} b={b:?}",
                            ui.available_width()
                        );
                    }
                });
            });
        }
    }
}

#[test]
fn password_text_and_reveal_are_distinct_at_each_scale() {
    for dpi in [1., 1.25, 1.5, 1.75, 2.] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        ctx.set_pixels_per_point(dpi);
        let p = theme::pal(false);
        theme::apply_style(&ctx, &p);
        let mut shown = false;
        let mut value = String::new();
        let mut frame = |events| {
            let mut start = Pos2::ZERO;
            let _ = ctx.run(
                mioui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        let ui =
                            &mut ui.new_child(mioui::UiBuilder::new().max_rect(
                                Rect::from_min_size(ui.cursor().min, Vec2::new(272., 112.)),
                            ));
                        assert_eq!(ui.available_width(), 272.);
                        start = ui.next_widget_position();
                        password_field(ui, &p, &mut value, &mut shown, "输入密码");
                    });
                },
            );
            (start, value.clone(), shown)
        };
        let origin = frame(vec![]).0;
        let at = |dx| origin + Vec2::new(dx, theme::CONTROL_H / 2.);
        frame(vec![
            mioui::Event::PointerMoved(at(40.)),
            pointer(at(40.), true),
        ]);
        frame(vec![pointer(at(40.), false)]);
        let entered = frame(vec![mioui::Event::Text("示例abc".into())]);
        assert_eq!(entered.1, "示例abc");
        assert!(!entered.2);
        for visible in [true, false] {
            frame(vec![
                mioui::Event::PointerMoved(at(255.)),
                pointer(at(255.), true),
            ]);
            let toggled = frame(vec![pointer(at(255.), false)]);
            assert_eq!(toggled.1, entered.1);
            assert_eq!(toggled.2, visible);
        }
    }
}

#[test]
fn contextual_caption_does_not_shift_field_or_select_on_label_click() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let p = theme::pal(false);
    let frame = |show, events| {
        let mut clicked = false;
        let mut top = Pos2::ZERO;
        let mut field = Pos2::ZERO;
        let _ = ctx.run(
            mioui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    let ui = &mut ui.new_child(
                        mioui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(ui.cursor().min, Vec2::new(188., 110.))),
                    );
                    assert_eq!(ui.available_width(), 188.);
                    top = ui.next_widget_position();
                    if show {
                        clicked = field_action(ui, &p, "压缩偏好", "改用快速", "文件已压缩");
                    } else {
                        field_caption(ui, &p, "压缩偏好");
                    }
                    field = ui.next_widget_position();
                });
            },
        );
        (clicked, top, field)
    };
    let (_, origin, baseline) = frame(false, vec![]);
    assert_eq!(frame(true, vec![]).2, baseline);
    for (x, expected) in [(28., false), (170., true)] {
        let at = origin + Vec2::new(x, 9.);
        frame(
            true,
            vec![mioui::Event::PointerMoved(at), pointer(at, true)],
        );
        assert_eq!(frame(true, vec![pointer(at, false)]).0, expected);
    }
}

#[test]
fn tool_source_height_retargets_without_jumping() {
    let ctx = Context::default();
    let frame = |time, full| {
        let mut h = 0.;
        let _ = ctx.run(
            mioui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    h = transition_height(ui, "source", full, if full { 258. } else { SOURCE_H });
                });
            },
        );
        h
    };
    assert_eq!(frame(0., true), 258.);
    if !noanim() {
        assert_eq!(frame(0.03, false), 258.);
        let mid = frame(0.11, false);
        assert!((mid - 158.).abs() < 0.01);
        assert!((frame(0.11, true) - mid).abs() < 0.01);
    }
    assert_eq!(frame(1., true), 258.);
}

#[test]
fn archive_failure_preserves_button_order_and_ignores_blank_space() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(740., 420.));
    let frame = |events| {
        let mut result = None;
        ctx.run(
            mioui::RawInput {
                events,
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |c| {
                mioui::CentralPanel::default().show(c, |ui| {
                    result = Some(
                        archive_failure(
                            ui,
                            &theme::pal(true),
                            bounds,
                            crate::preview::UNKNOWN_FORMAT,
                            true,
                        )
                        .map(|r| (r.rect, r.clicked(), r.has_focus())),
                    );
                });
            },
        );
        result.unwrap()
    };
    let initial = frame(vec![]);
    assert!(initial[0].0.right() < initial[1].0.left());
    for i in 0..2 {
        frame(vec![key_event(mioui::Key::Tab, mioui::Modifiers::NONE)]);
        assert!(frame(vec![])[i].2);
    }
    assert!(frame(vec![key_event(mioui::Key::Enter, mioui::Modifiers::NONE)])[1].1);
    let click = |pos| {
        frame(vec![mioui::Event::PointerMoved(pos), pointer(pos, true)]);
        frame(vec![pointer(pos, false)]).map(|v| v.1)
    };
    assert_eq!(click(bounds.center()), [false, false]);
    assert_eq!(click(initial[0].0.center()), [true, false]);
    assert_eq!(click(initial[1].0.center()), [false, true]);
}
