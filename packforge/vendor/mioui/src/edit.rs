//! Single-line editor. Persist positions and scroll only, never a copy of the edited value.
use crate::*;
/// Pending IME display text. A concealed field keeps only its mask.
struct Composition {
    pass: u64,
    masked: bool,
    display: String,
}
#[derive(Clone, Copy, Default)]
struct Cursor {
    anchor: usize,
    at: usize,
    scroll: f32,
}
impl Cursor {
    fn range(&self) -> std::ops::Range<usize> {
        self.at.min(self.anchor)..self.at.max(self.anchor)
    }
    fn move_to(&mut self, i: usize, extend: bool) {
        self.at = i;
        if !extend {
            self.anchor = i
        }
    }
    fn replace(&mut self, s: &mut String, text: &str, limit: usize) -> bool {
        let r = self.range();
        let available = limit.saturating_sub(s.chars().count() - s[r.clone()].chars().count());
        let clean: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(available)
            .collect();
        if r.is_empty() && clean.is_empty() {
            return false;
        }
        self.move_to(r.start + clean.len(), false);
        s.replace_range(r, &clean);
        true
    }
}
impl From<f32> for Margin {
    fn from(n: f32) -> Self {
        Self::same(n as i8)
    }
}
pub struct TextEdit<'a> {
    value: &'a mut String,
    id: Option<Id>,
    salt: Option<Id>,
    font: Option<FontId>,
    color: Option<Color32>,
    margin: Margin,
    hint: RichText,
    password: bool,
    width: f32,
    min: Vec2,
    frame: bool,
    align: Align,
    limit: usize,
    clip: bool,
}
impl<'a> TextEdit<'a> {
    pub fn singleline(value: &'a mut String) -> Self {
        Self {
            value,
            id: None,
            salt: None,
            font: None,
            color: None,
            margin: Margin::symmetric(4, 2),
            hint: RichText::default(),
            password: false,
            width: 280.,
            min: Vec2::ZERO,
            frame: true,
            align: Align::Center,
            limit: usize::MAX,
            clip: true,
        }
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = Some(f);
        self
    }
    pub fn text_color(mut self, c: Color32) -> Self {
        self.color = Some(c);
        self
    }
    pub fn margin(mut self, m: impl Into<Margin>) -> Self {
        self.margin = m.into();
        self
    }
    pub fn hint_text(mut self, t: impl Into<RichText>) -> Self {
        self.hint = t.into();
        self
    }
    pub fn password(mut self, v: bool) -> Self {
        self.password = v;
        self
    }
    pub fn desired_width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    pub fn min_size(mut self, v: Vec2) -> Self {
        self.min = v;
        self
    }
    pub fn frame(mut self, b: bool) -> Self {
        self.frame = b;
        self
    }
    pub fn vertical_align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
    pub fn clip_text(mut self, v: bool) -> Self {
        self.clip = v;
        self
    }
    pub fn char_limit(mut self, n: usize) -> Self {
        self.limit = n;
        self
    }
}
impl Widget for TextEdit<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = self
            .font
            .unwrap_or_else(|| ui.style().text_styles[&TextStyle::Body].clone());
        let color = self.color.unwrap_or_else(|| ui.visuals().text_color());
        let size = (vec2(self.width, font.size * 1.26) + self.margin.sum()).max(self.min);
        let (auto, r) = ui.allocate_space(vec2(size.x.min(ui.available_width()), size.y));
        let id = self
            .id
            .or_else(|| self.salt.map(|v| ui.id().with(v)))
            .unwrap_or(auto);
        let mut resp = ui
            .interact(r, id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Text);
        resp.widget_info(|| {
            WidgetInfo::labeled(WidgetType::TextInput, resp.enabled(), &self.hint.text)
        });
        let touch = ui.ctx().touch_target() > 0.;
        if (!touch && resp.is_pointer_button_down_on()) || resp.clicked() {
            resp.request_focus()
        }
        let inner = r - self.margin;
        resp.rect = inner;
        let mut cursor = ui.data(|d| d.get_temp::<Cursor>(id)).unwrap_or(Cursor {
            anchor: self.value.len(),
            at: self.value.len(),
            scroll: 0.,
        });
        cursor.at = self
            .value
            .floor_char_boundary(cursor.at.min(self.value.len()));
        cursor.anchor = self
            .value
            .floor_char_boundary(cursor.anchor.min(self.value.len()));
        let mask = |s: &str| {
            if self.password {
                "•".repeat(s.chars().count())
            } else {
                s.to_owned()
            }
        };
        let s = self.value;
        let pass = ui.ctx().cumulative_pass_nr();
        let pending = ui.data_mut(|d| d.remove_temp::<Composition>(id));
        let mut composing = String::new();
        let cut_id = id.with("cut");
        let pending_cut = ui.data_mut(|d| d.remove_temp::<Id>(cut_id));
        if resp.has_focus() && resp.enabled() {
            if let Some(fingerprint) = pending_cut {
                if !self.password
                    && ui.ctx().take_copy_result(cut_id) == Some(extensions::CopyResult::Written)
                    && fingerprint == id.with((s.as_str(), cursor.at, cursor.anchor))
                    && cursor.replace(s, "", self.limit)
                {
                    resp.mark_changed();
                }
            }
            if let Some(preedit) =
                pending.filter(|p| p.pass + 1 == pass && p.masked == self.password)
            {
                composing = preedit.display;
            }
            if resp.double_clicked() {
                cursor.anchor = 0;
                cursor.at = s.len()
            } else if (!touch && resp.is_pointer_button_down_on())
                || resp.dragged()
                || (touch && resp.clicked())
            {
                if let Some(pt) = ui.ctx().pointer_latest_pos() {
                    let g = ui.painter().layout_no_wrap(mask(s), font.clone(), color);
                    let n = g.rows[0]
                        .glyphs
                        .iter()
                        .take_while(|v| {
                            v.pos.x + v.width * 0.5 < pt.x - inner.left() + cursor.scroll
                        })
                        .count();
                    cursor.move_to(
                        s.char_indices().nth(n).map_or(s.len(), |p| p.0),
                        resp.dragged() || ui.input(|i| i.modifiers.shift),
                    )
                }
            }
            let events = ui.input(|i| i.events.clone());
            for event in events {
                let mut changed = false;
                match event {
                    Event::Text(t) | Event::Paste(t) => {
                        composing.clear();
                        changed = cursor.replace(s, &t, self.limit);
                    }
                    Event::Preedit(t) => composing = mask(&t),
                    Event::Cut | Event::Copy if !self.password => {
                        if !cursor.range().is_empty() {
                            let cut = matches!(event, Event::Cut);
                            let text = s[cursor.range()].to_owned();
                            if cut
                                && ui
                                    .ctx()
                                    .0
                                    .copy_feedback
                                    .load(std::sync::atomic::Ordering::Relaxed)
                            {
                                // A denied write must not delete the selection. Store only a fingerprint.
                                ui.ctx().request_copy(cut_id, text);
                                ui.data_mut(|d| {
                                    d.insert_temp(
                                        cut_id,
                                        id.with((s.as_str(), cursor.at, cursor.anchor)),
                                    )
                                });
                            } else {
                                ui.ctx().copy_text(text);
                                if cut {
                                    changed = cursor.replace(s, "", self.limit)
                                }
                            }
                        }
                    }
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers: m,
                        ..
                    } => {
                        let prev = s[..cursor.at].char_indices().next_back().map_or(0, |p| p.0);
                        let next = s[cursor.at..]
                            .char_indices()
                            .nth(1)
                            .map_or(s.len(), |p| p.0 + cursor.at);
                        match key {
                            Key::A if m.ctrl || m.command => {
                                cursor.anchor = 0;
                                cursor.at = s.len()
                            }
                            Key::ArrowLeft => cursor.move_to(
                                if !m.shift && cursor.at != cursor.anchor {
                                    cursor.range().start
                                } else {
                                    prev
                                },
                                m.shift,
                            ),
                            Key::ArrowRight => cursor.move_to(
                                if !m.shift && cursor.at != cursor.anchor {
                                    cursor.range().end
                                } else {
                                    next
                                },
                                m.shift,
                            ),
                            Key::Home => cursor.move_to(0, m.shift),
                            Key::End => cursor.move_to(s.len(), m.shift),
                            Key::Delete | Key::Backspace => {
                                if cursor.anchor == cursor.at {
                                    cursor.anchor = if key == Key::Delete { next } else { prev }
                                }
                                changed = cursor.replace(s, "", self.limit)
                            }
                            Key::Enter | Key::Escape => {
                                ui.memory_mut(|m| m.surrender_focus(id));
                                break;
                            }
                            _ => (),
                        }
                    }
                    _ => (),
                }
                if changed {
                    resp.mark_changed()
                }
            }
        }
        if self.frame {
            ui.painter()
                .rect_filled(r, 3, ui.visuals().extreme_bg_color);
        }
        let paint = if self.clip {
            ui.painter().with_clip_rect(inner)
        } else {
            ui.painter().clone()
        };
        let mut display = mask(s);
        if !resp.has_focus() || !resp.enabled() {
            composing.clear()
        }
        let insertion = cursor.range();
        let preedit_start = s[..insertion.start].chars().count();
        let preedit_end = preedit_start + composing.chars().count();
        if !composing.is_empty() {
            let range = if self.password {
                preedit_start * '•'.len_utf8()..s[..insertion.end].chars().count() * '•'.len_utf8()
            } else {
                insertion.clone()
            };
            display.replace_range(range, &composing);
        }
        let g = paint.layout_no_wrap(display, font.clone(), color);
        let x_at = |char_index: usize| {
            g.rows[0]
                .glyphs
                .get(char_index)
                .map_or(g.size().x, |v| v.pos.x)
        };
        let x = x_at(if composing.is_empty() {
            s[..cursor.at].chars().count()
        } else {
            preedit_end
        });
        if !resp.has_focus() {
            cursor.scroll = 0.
        } else {
            cursor.scroll = cursor.scroll.max(x - inner.width() + 2.).min(x).max(0.)
        }
        let pos = inner.min
            + vec2(
                -cursor.scroll,
                (inner.height() - g.size().y) * self.align.factor(),
            );
        if resp.has_focus() {
            let caret = Rect::from_min_size(pos + vec2(x, 0.), vec2(1., g.size().y));
            ui.ctx().ime(caret);
            if composing.is_empty() && !cursor.range().is_empty() {
                let a = x_at(s[..cursor.anchor].chars().count());
                paint.rect_filled(
                    Rect::from_min_size(pos + vec2(a.min(x), 0.), vec2((a - x).abs(), g.size().y)),
                    0,
                    ui.visuals().selection.bg_fill,
                );
            }
            paint.rect_filled(caret, 0, color);
            if !composing.is_empty() {
                paint.line_segment(
                    [
                        pos2(pos.x + x_at(preedit_start), caret.bottom() - 1.),
                        caret.left_bottom() - vec2(0., 1.),
                    ],
                    Stroke::new(1., color),
                );
                ui.data_mut(|d| {
                    d.insert_temp(
                        id,
                        Composition {
                            pass,
                            masked: self.password,
                            display: composing.clone(),
                        },
                    )
                });
            }
        }
        if s.is_empty() && composing.is_empty() {
            paint.text(
                pos,
                Align2::LEFT_TOP,
                self.hint.text,
                self.hint.font.unwrap_or(font),
                self.hint.color.unwrap_or(color.gamma_multiply(0.55)),
            );
        } else {
            paint.galley(pos, g, color);
        }
        ui.data_mut(|d| d.insert_temp(id, cursor));
        resp
    }
}

impl TextEdit<'_> {
    pub fn id_salt(mut self, k: impl std::hash::Hash) -> Self {
        self.salt = Some(Id::new(k));
        self
    }
}
