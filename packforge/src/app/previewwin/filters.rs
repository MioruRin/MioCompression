use super::*;
#[derive(Clone, Default, PartialEq)]
pub(super) struct Filters {
    pub expanded: bool,
    min: u32,
    max: u32,
    days: u32,
    ext: String,
    pub(super) order: usize,
    pub(super) reverse: bool,
}
fn suffix(s: &str) -> &str {
    preview::base_of(s)
        .rsplit_once('.')
        .map_or("", |(_, ext)| ext)
}
impl Filters {
    pub(super) fn sort_column(&mut self, column: usize) {
        self.reverse = if self.order == column {
            !self.reverse
        } else {
            matches!(column, 1 | 2)
        };
        self.order = column;
    }

    pub fn active(&self) -> bool {
        self.min + self.max + self.days > 0
            || !self.ext.is_empty()
            || self.order != 0
            || self.reverse
    }
    pub fn push(&self, hits: &mut Vec<preview::Item>, it: preview::Item) {
        if it.is_dir
            || it.size < u64::from(self.min) << 20
            || (self.max != 0 && it.size > u64::from(self.max) << 20)
        {
            return;
        }
        let ext = self.ext.trim().trim_start_matches('.');
        if !self.ext.is_empty() && suffix(&it.name).to_lowercase() != ext.to_lowercase() {
            return;
        }
        if self.days != 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            if it
                .mtime
                .is_none_or(|t| t < now - i64::from(self.days) * 86400)
            {
                return;
            }
        }
        hits.push(it);
        if hits.len() >= SEARCH_CAP * 2 {
            self.finish(hits)
        }
    }
    pub fn finish(&self, hits: &mut Vec<preview::Item>) {
        hits.sort_by(|a, b| {
            let c = match self.order {
                1 => a.size.cmp(&b.size),
                2 => a.mtime.cmp(&b.mtime),
                3 => suffix(&a.name)
                    .to_lowercase()
                    .cmp(&suffix(&b.name).to_lowercase()),
                _ => a.name.cmp(&b.name),
            };
            (if self.reverse { c.reverse() } else { c }).then(a.name.cmp(&b.name))
        });
        hits.truncate(SEARCH_CAP)
    }
}
#[derive(Default)]
pub(super) struct Extensions {
    values: Vec<String>,
    search: String,
    ready: bool,
    partial: bool,
    token: std::sync::Arc<()>,
    rx: Option<Receiver<(Vec<String>, bool)>>,
}

impl Extensions {
    fn update(&mut self, path: PathBuf, pw: Option<String>, ctx: &mioui::Context) {
        if self.ready {
            return;
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok((values, complete)) => {
                    self.values = values;
                    self.partial = !complete;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => self.partial = true,
            }
            self.ready = true;
            self.rx = None;
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let token = std::sync::Arc::downgrade(&self.token);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut names = std::collections::BTreeSet::new();
            let complete = loader::scan(path, pw, "", token, |item| {
                names.insert(suffix(&item.name).to_lowercase());
            });
            let _ = tx.send((names.into_iter().collect(), complete));
            ctx.request_repaint();
        });
    }

    fn matches(&self) -> Vec<&String> {
        let q = self.search.trim().trim_start_matches('.').to_lowercase();
        self.values
            .iter()
            .filter(|s| s.contains(&q) || (s.is_empty() && "无扩展名".contains(&q)))
            .collect()
    }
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

pub(super) fn bar(app: &mut App, ctx: &mioui::Context, p: &Pal) {
    let phase = widgets::panel_motion(ctx, "archive-filter-height", app.pv.filters.expanded);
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
            if !app.pv.filters.expanded {
                ui.disable();
            }
            ui.multiply_opacity(phase);
            if let Some(path) = app.pv.path.clone() {
                app.pv.extensions.update(
                    path,
                    (!app.pw.password.is_empty()).then(|| app.pw.password.clone()),
                    ctx,
                );
            }
            let f = &mut app.pv.filters;
            let before = f.clone();
            ui.spacing_mut().item_spacing =
                mioui::vec2(if bounds.width() < 804. { 5. } else { 9. }, 6.);
            ui.horizontal(|ui| {
                app.pv.extensions.show(ui, p, &mut f.ext);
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
                        app.pv.extensions.search.clear();
                    }
                });
            });
            if *f != before {
                start_search(app, ctx);
            }
        });
}
#[test]
fn archive_extensions_include_nested_files_and_ignore_case() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("files.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for ext in [
        "txt", "TXT", "zip", "doc", "csv", "wav", "mp3", "png", "pdf", "7z", "rs", "gz",
    ] {
        zip.start_file(
            format!("nested/{ext}/file.{ext}"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"x").unwrap();
    }
    zip.start_file("README", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    let mut catalog = Extensions::default();
    catalog.update(path.clone(), None, &mioui::Context::default());
    let (values, complete) = catalog
        .rx
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert!(complete);
    assert_eq!(values.len(), 12);
    assert_eq!(values[0], "");
    catalog.values = values;
    catalog.search = ".TX".into();
    assert_eq!(catalog.matches().len(), 1);
    for (key, n) in [(".txt", 2), (".", 1), ("", 13)] {
        let f = Filters {
            ext: key.to_owned(),
            ..Default::default()
        };
        let mut hits = Vec::new();
        assert!(loader::scan(
            path.clone(),
            None,
            "",
            std::sync::Arc::downgrade(&catalog.token),
            |it| f.push(&mut hits, it)
        ));
        assert_eq!(hits.len(), n);
    }
}

#[test]
fn scrolling_extensions_reaches_last_type() {
    let ctx = mioui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply_style(&ctx, &theme::pal(false));
    let mut ext = Extensions {
        ready: true,
        values: (0..30).map(|i| format!("type{i:02}")).collect(),
        ..Default::default()
    };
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
    let mut f = Filters {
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
    let mut f = Filters {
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
