use super::*;
mod query;
#[derive(Clone, Default, PartialEq)]
pub(super) struct Filters {
    pub expanded: bool,
    pub criteria: Criteria,
}
impl std::ops::Deref for Filters {
    type Target = Criteria;
    fn deref(&self) -> &Self::Target {
        &self.criteria
    }
}
impl std::ops::DerefMut for Filters {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.criteria
    }
}
pub(super) use query::Extensions;
impl Extensions {
    // 扩展名列表由独立查询控制器加载。
    fn show(&mut self, ui: &mut mioui::Ui, p: &Pal, selected: &mut String) {
        let label = |s: &str| match s {
            "" => "全部类型".to_owned(),
            "." => "无扩展名".to_owned(),
            _ => format!(".{}", s.trim_start_matches('.')),
        };
        let title = label(selected);
        let room =
            (ui.ctx().screen_rect().bottom() - ui.next_widget_position().y - 60.).clamp(150., 360.);
        let width = (ui.available_width() - 612.).clamp(112., 164.);
        let popup = widgets::show_dropdown(
            ui,
            p,
            "archive-extension",
            width,
            &title,
            widgets::MenuBody::Search(room),
            |ui| {
                ui.spacing_mut().item_spacing.y = theme::GAP_2;
                widgets::line_edit(
                    ui,
                    p,
                    mioui::TextEdit::singleline(&mut self.search)
                        .hint_text("搜索扩展名")
                        .margin(theme::FIELD_PAD)
                        .desired_width(f32::INFINITY),
                );
                if !self.ready {
                    ui.label("正在读取文件类型…");
                }
                if self.partial {
                    ui.colored_label(p.warn, "仅显示已读取的类型");
                }
                let keys = self.matches();
                if self.ready && keys.is_empty() {
                    ui.label("未找到匹配类型");
                }
                ui.spacing_mut().item_spacing.y = 0.;
                let mut picked = None;
                mioui::ScrollArea::vertical()
                    .id_salt(("extensions", &self.search))
                    .max_height((room - 64.).min(8. * widgets::MENU_ROW))
                    .show_rows(ui, widgets::MENU_ROW, keys.len() + 1, |ui, range| {
                        for i in range {
                            let key = if i == 0 {
                                String::new()
                            } else {
                                format!(".{}", keys[i - 1])
                            };
                            let on = key == *selected;
                            let name = label(&key);
                            let short = widgets::ellipsize(ui, &name, &theme::ui(13.), 148.);
                            let row = widgets::menu_item(ui, p, &short, None, on);
                            let row = if short != name {
                                row.on_hover_text(name)
                            } else {
                                row
                            };
                            if row.clicked() {
                                picked = Some(key);
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                    });
                if let Some(key) = picked {
                    *selected = key;
                    self.search.clear();
                }
            },
        );
        if widgets::ellipsize(ui, &title, &theme::ui(13.), width - 42.) != title {
            popup.on_hover_text(title);
        }
    }
}

pub(super) fn bar(app: &mut ArchiveScreen, ctx: &mioui::Context, p: &Pal) {
    let phase = widgets::panel_motion(ctx, "archive-filter-height", app.filter_state().expanded);
    if phase <= 0. {
        return;
    }
    mioui::TopBottomPanel::top("archive-tools")
        .show_separator_line(false)
        .exact_height(48. * phase)
        .frame(
            mioui::Frame::new()
                .fill(p.sidebar)
                .inner_margin(mioui::Margin::symmetric(theme::PAGE_INSET as i8, 0)),
        )
        .show(ctx, |ui| {
            // 控件保持原高，随面板下沿滑入，裁剪区外不接收点击。
            let bounds = ui.max_rect();
            let mut row = bounds;
            row.max.y -= 8.;
            row.min.y = row.max.y - 32.;
            let ui = &mut ui.new_child(mioui::UiBuilder::new().max_rect(row));
            ui.shrink_clip_rect(bounds);
            if !app.filter_state().expanded {
                ui.disable();
            }
            ui.multiply_opacity(phase);
            let (f, extensions) = app.filters(ctx);
            let before = f.clone();
            ui.spacing_mut().item_spacing =
                mioui::vec2(if bounds.width() < 804. { 5. } else { 9. }, 6.);
            ui.horizontal(|ui| {
                extensions.show(ui, p, &mut f.ext);
                ui.add_space(6.);
                ui.label(
                    mioui::RichText::new("大小 (MiB)")
                        .font(theme::ui(12.))
                        .color(p.text2),
                );
                widgets::integer_field(ui, p, &mut f.min, 0..=100000000, 70., "最小");
                ui.label("–");
                widgets::integer_field(ui, p, &mut f.max, 0..=100000000, 70., "最大");
                ui.add_space(6.);
                ui.label(
                    mioui::RichText::new("最近")
                        .font(theme::ui(12.))
                        .color(p.text2),
                );
                widgets::integer_field(ui, p, &mut f.days, 0..=36500, 62., "不限");
                ui.label(
                    mioui::RichText::new("天")
                        .font(theme::ui(12.))
                        .color(p.text2),
                );
                ui.add_space(6.);
                let mut sorting = (f.order, f.reverse);
                ui.allocate_ui_with_layout(
                    mioui::vec2(118., theme::CONTROL_H),
                    mioui::Layout::top_down(mioui::Align::Min),
                    |ui| {
                        widgets::choice(
                            ui,
                            p,
                            "result-sort",
                            &mut sorting,
                            &[
                                ((0, false), "名称升序"),
                                ((0, true), "名称降序"),
                                ((1, true), "大文件优先"),
                                ((1, false), "小文件优先"),
                                ((2, true), "最近修改"),
                                ((2, false), "最早修改"),
                                ((3, false), "类型升序"),
                                ((3, true), "类型降序"),
                            ],
                        );
                    },
                );
                (f.order, f.reverse) = sorting;
                ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
                    if widgets::quiet_action(ui, p, "重置", false).clicked() {
                        *f = Filters {
                            expanded: true,
                            ..Default::default()
                        };
                        extensions.search.clear();
                    }
                });
            });
            if *f != before {
                app.search(ctx);
            }
        });
}
#[test]
fn scrolling_extensions_reaches_last_type() {
    let ctx = mioui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply_style(&ctx, &theme::pal(false));
    let mut ext = Extensions::default();
    ext.ready = true;
    ext.values = (0..30).map(|i| format!("type{i:02}")).collect();
    let mut selected = String::new();
    let mut frame = |events| {
        let mut labels = Vec::new();
        let out = ctx.run(
            mioui::RawInput {
                events,
                screen_rect: Some(mioui::Rect::from_min_size(
                    mioui::Pos2::ZERO,
                    mioui::vec2(800., 700.),
                )),
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    ext.show(ui, &theme::pal(false), &mut selected);
                });
            },
        );
        for s in out.shapes {
            if let mioui::Shape::Text(t) = s.shape {
                labels.push(t.galley.text().to_owned())
            }
        }
        labels
    };
    let pos = mioui::pos2(48., 20.);
    frame(vec![]);
    for pressed in [true, false] {
        frame(vec![
            mioui::Event::PointerMoved(pos),
            mioui::Event::PointerButton {
                pos,
                button: mioui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    frame(vec![]);
    let top = frame(vec![]);
    assert!(top.iter().any(|s| s.contains("type00")), "{top:?}");
    assert!(!top.iter().any(|s| s.contains("type29")));
    let mut bottom = vec![];
    for _ in 0..12 {
        bottom = frame(vec![
            mioui::Event::PointerMoved(mioui::pos2(70., 170.)),
            mioui::Event::MouseWheel {
                unit: mioui::MouseWheelUnit::Point,
                delta: mioui::vec2(0., -150.),
                modifiers: Default::default(),
            },
        ]);
    }
    assert!(bottom.iter().any(|s| s.contains("type29")), "{bottom:?}");
}

#[test]
fn recursive_filter_top() {
    let mut hits = vec![];
    let mut f = Criteria {
        ext: ".ZIP".into(),
        min: 1,
        max: 10000,
        order: 1,
        reverse: true,
        ..Default::default()
    };
    for i in 0..5000 {
        f.push(
            &mut hits,
            preview::Item {
                index: i,
                name: format!("a/b/{i}.zip"),
                is_dir: false,
                size: (i as u64) << 20,
                mtime: None,
            },
        )
    }
    f.finish(&mut hits);
    assert_eq!(hits.len(), SEARCH_CAP);
    assert_eq!(hits[0].index, 4999);
    f.days = 1;
    let it = hits.pop().unwrap();
    f.push(&mut hits, it);
    assert_eq!(hits.len(), SEARCH_CAP - 1);
}

#[test]
fn sort_column_keeps_size_and_type_filters() {
    let mut f = Criteria {
        min: 4,
        ext: ".zip".into(),
        ..Default::default()
    };
    f.sort_column(1);
    assert!(f.reverse);
    f.sort_column(1);
    assert!(!f.reverse);
    f.sort_column(2);
    assert!(f.reverse);
    f.sort_column(0);
    assert_eq!(
        (f.order, f.reverse, f.min, f.ext.as_str()),
        (0, false, 4, ".zip")
    );
}
