//! 页面宽度、分组、说明文字与折叠面板。
use super::*;

pub fn heading(ui: &mut Ui, s: &str) {
    let font = theme::semibold(theme::TITLE_SIZE);
    let galley = ui
        .painter()
        .layout_no_wrap(s.to_owned(), font, ui.visuals().text_color());
    let (r, _) = ui.allocate_exact_size(
        mioui::vec2(galley.size().x, theme::CONTROL_H),
        Sense::hover(),
    );
    ui.painter().galley(
        r.left_center() - mioui::vec2(0., galley.size().y * 0.5),
        galley,
        ui.visuals().text_color(),
    );
}
/// One physical rule with equal space above and below, excluding the surrounding row gaps.
pub fn inspector_title(ui: &mut Ui, p: &Pal, title: &str) {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), theme::CONTROL_H),
        Sense::hover(),
    );
    ui.painter().text(
        row.left_center(),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(16.),
        p.text,
    );
}
/// Fixed label metrics avoid the implicit 32 point interaction height of a form row.
pub fn field_caption(ui: &mut Ui, p: &Pal, label: &str) -> Response {
    controls::field_title(ui, p, label, theme::ui(13.))
}

/// Place an optional context action on the label baseline. It never
/// adds a row or changes the input's origin when a suggestion appears.
pub fn field_action(ui: &mut Ui, p: &Pal, label: &str, action: &str, hint: &str) -> bool {
    let caption = field_caption(ui, p, label);
    let f = theme::ui(12.);
    let width = ui.painter().text_width(action, &f) + 6.;
    let r = caption
        .rect
        .with_min_x(caption.rect.right() - width)
        .expand2(Vec2::new(0., 2.));
    let resp = ui.interact(r, caption.id.with("action"), Sense::click());
    resp.widget_info(|| {
        mioui::WidgetInfo::labeled(mioui::WidgetType::Button, ui.is_enabled(), action)
    });
    let t = action_motion(&resp);
    let ink = theme::mix(p.text2, p.accent, t);
    let text = ui.painter().text(
        caption.rect.right_center(),
        Align2::RIGHT_CENTER,
        action,
        f,
        ink,
    );
    underline(ui.painter(), text, fade(ink, 0.20 + 0.58 * t), 1.);
    focus_ring(ui, p, &resp);
    resp.on_hover_text(hint)
        .on_hover_cursor(mioui::CursorIcon::PointingHand)
        .clicked()
}

pub fn form_field<R>(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    help: &str,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let title = field_caption(ui, p, label);
    if !help.is_empty() {
        title.on_hover_text(help);
    }
    control(ui)
}

pub fn field_note(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add_space(controls::NOTE_GAP - ui.spacing().item_spacing.y);
    description(ui, p, text);
}

pub fn form_section(ui: &mut Ui, p: &Pal, label: &str) {
    form_divider(ui, p);
    let (r, _) = ui.allocate_exact_size(mioui::vec2(ui.available_width(), 20.), Sense::hover());
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::semibold(14.),
        p.text,
    );
    ui.add_space(-2.);
}

pub fn form_divider(ui: &mut Ui, p: &Pal) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), Sense::hover());
    ui.painter().hline(
        r.x_range(),
        r.center().y,
        Stroke::new(controls::hairline_width(ui), p.divider),
    );
}

/// 卡片内的一条发丝分隔线，撑满当前可用宽度。
pub fn hairline(ui: &mut Ui, p: &Pal) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.), Sense::hover());
    ui.painter().rect_filled(r, 0, p.divider);
}

pub const PAGE_TOP: i8 = 22;
/// Secondary pages share a measure so the title, tabs, and content never
/// slide sideways when navigating between settings, tools and lists.
pub const CONTENT_WIDTH: f32 = 820.;

pub fn readings<const N: usize>(
    ui: &mut Ui,
    p: &Pal,
    items: [(&str, String); N],
    height: f32,
    positive: Option<usize>,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let key = mioui::Id::new((
        "readings",
        p,
        positive,
        &items,
        [r.left(), r.top(), r.right(), r.bottom()].map(f32::to_bits),
    ));
    ui.painter().cached_drawing(key, |paint| {
        paint.add(
            controls::Elevation::Card
                .frame(p, p.panel(), ui.ctx().pixels_per_point())
                .corner_radius(theme::PANEL_RADIUS)
                .paint(r),
        );
        let width = r.width() / N as f32;
        for (i, (label, value)) in items.iter().enumerate() {
            let x = r.left() + width * i as f32;
            if i > 0 {
                paint.vline(
                    x,
                    r.shrink(15.).y_range(),
                    Stroke::new(controls::hairline_width(ui), p.divider),
                );
            }
            let c = Pos2::new(x + width * 0.5, r.center().y);
            paint.text(
                c - Vec2::new(0., 13.),
                Align2::CENTER_CENTER,
                *label,
                theme::ui(12.),
                p.text3,
            );
            let font = theme::semibold(if height < 66. || value.chars().count() > 9 {
                16.
            } else {
                18.
            });
            paint.text(
                c + Vec2::new(0., 11.),
                Align2::CENTER_CENTER,
                value,
                font,
                if positive == Some(i) { p.ok } else { p.text },
            );
        }
    });
}

pub fn description(ui: &mut Ui, p: &Pal, text: impl Into<String>) -> Response {
    ui.add(
        mioui::Label::new(
            mioui::RichText::new(text.into())
                .font(theme::ui(12.))
                .color(p.text3),
        )
        .wrap(),
    )
}
pub fn warning(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add(
        mioui::Label::new(
            mioui::RichText::new(text)
                .font(theme::ui(12.))
                .color(p.warn),
        )
        .wrap(),
    );
}

pub fn keycap(ui: &mut Ui, p: &Pal, keys: &str) {
    let font = theme::ui(11.5);
    let width = ui.painter().text_width(keys, &font);
    let (r, _) = ui.allocate_exact_size(Vec2::new(width + 14., 22.), Sense::hover());
    ui.painter().rect_filled(r, theme::RADIUS, p.surface);
    ui.painter().rect_stroke(
        r,
        theme::RADIUS,
        Stroke::new(1., p.border),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, keys, font, p.text2);
}

pub fn disclosure(ui: &mut Ui, p: &Pal, label: &str, open: &mut bool, body: impl FnOnce(&mut Ui)) {
    disclosure_with_note(ui, p, label, open, (0., ""), body);
}
pub fn disclosure_with_note(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    open: &mut bool,
    (column, note): (f32, &str),
    body: impl FnOnce(&mut Ui),
) {
    let id = ui.make_persistent_id(("disclosure", label));
    let (hit, r) = ui.allocate_space(mioui::vec2(ui.available_width(), 36.));
    let response = Row::field_hit(ui, hit, r);
    let reveal = response.clicked() && !*open;
    let phase = disclosure_header(ui, p, id, response, label, open);
    if !note.is_empty() {
        let font = theme::ui(12.);
        let text = ellipsize(ui, note, &font, (r.width() - column - 34.).max(1.));
        ui.painter().text(
            r.left_center() + mioui::vec2(column, 0.),
            Align2::LEFT_CENTER,
            text,
            font,
            p.text3,
        );
    }
    expand_body(ui, id, *open, phase, body);
    let target = r.with_max_y(ui.min_rect().bottom().min(r.bottom() + 190.));
    follow_reveal(ui, id, reveal, *open, phase, target);
}

/// 开启时只跟随一次，加载已保存的展开状态、换页或手动滚动时不抢位置。
pub fn follow_reveal(ui: &Ui, id: Id, reveal: bool, open: bool, phase: f32, target: Rect) {
    let follow = id.with("follow");
    let pending = ui.data_mut(|d| {
        if reveal {
            d.insert_temp(follow, true);
        }
        let pending = d.get_temp::<bool>(follow).unwrap_or(false);
        if !open || phase >= 1. {
            d.remove::<bool>(follow);
        }
        pending
    });
    let clip = ui.clip_rect();
    if pending
        && open
        && phase >= 1.
        && target.bottom() > clip.bottom()
        && target.height() <= clip.height()
    {
        ui.scroll_to_rect(target, None);
    }
}
pub fn disclosure_header(
    ui: &Ui,
    p: &Pal,
    id: Id,
    response: Response,
    label: &str,
    open: &mut bool,
) -> f32 {
    let r = response.rect;
    if response.clicked() {
        *open = !*open;
        ui.ctx().request_repaint();
    }
    let phase = motion(ui.ctx(), id, *open, Motion::Expand);
    let row = Row::field(ui, r);
    let hover = row.feedback(ui, p, &response);
    let ink = theme::mix(p.text2, p.text, hover.max(phase));
    chevron(
        ui,
        row.content.right_center() - mioui::vec2(16., 0.),
        ink,
        phase,
    );
    let font = theme::semibold(13.);
    let name = ellipsize(ui, label, &font, (row.content.width() - 24.).max(1.));
    ui.painter().text(
        row.content.left_center(),
        Align2::LEFT_CENTER,
        &name,
        font,
        p.text,
    );
    response.widget_info(|| {
        mioui::WidgetInfo::selected(mioui::WidgetType::Button, ui.is_enabled(), *open, label)
    });
    let response = response.on_hover_cursor(mioui::CursorIcon::PointingHand);
    if name != label {
        response.on_hover_text(label);
    }
    phase
}
pub fn reveal_area(ui: &mut Ui, key: &str, open: bool, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("reveal", key));
    let phase = motion(ui.ctx(), id, open, Motion::Expand);
    expand_body(ui, id, open, phase, body);
}
fn expand_body(ui: &mut Ui, id: Id, open: bool, phase: f32, body: impl FnOnce(&mut Ui)) {
    let gap = ui.spacing().item_spacing.y;
    let area = ui.available_rect_before_wrap();
    let mut child = ui.new_child(mioui::UiBuilder::new().id_salt(id).max_rect(area));
    if phase <= 0. {
        return;
    }
    if !open {
        child.disable();
    }
    child.multiply_opacity(phase.sqrt());
    let key = id.with("full-height");
    let old = ui.data(|d| d.get_temp::<f32>(key));
    if phase < 1. {
        child.set_clip_rect(
            child
                .clip_rect()
                .intersect(area.with_max_y(area.top() + old.unwrap_or(0.) * phase)),
        );
    }
    body(&mut child);
    let full = (child.min_rect().bottom() - area.top()).max(0.) + gap;
    ui.data_mut(|d| d.insert_temp(key, full));
    if old.is_none() && phase < 1. {
        ui.ctx().request_discard("measure disclosure");
    }
    ui.add_space(full * phase);
}

pub fn collapsible(ui: &mut Ui, p: &Pal, label: &str, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("open", label));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    disclosure(ui, p, label, &mut open, body);
    ui.data_mut(|d| d.insert_temp(id, open));
}

pub fn page_column(ui: &mut Ui, limit: f32, contents: impl FnOnce(&mut Ui)) {
    let mut area = ui.available_rect_before_wrap();
    let inset = ((area.width() - limit) * 0.5).max(0.);
    area = area.shrink2(mioui::vec2(inset, 0.));
    ui.scope_builder(mioui::UiBuilder::new().max_rect(area), contents);
}

pub fn section_title(ui: &mut Ui, p: &Pal, title: &str) {
    ui.label(
        mioui::RichText::new(title)
            .font(theme::semibold(15.))
            .color(p.text),
    );
}

pub fn section(ui: &mut Ui, p: &Pal, contents: impl FnOnce(&mut Ui)) {
    mioui::Frame::new()
        .fill(p.section())
        .corner_radius(theme::PANEL_RADIUS)
        .inner_margin(mioui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui);
        });
}

/// 右栏边界。先读取上一帧注册的交互，再布局，避免拖动时内容滞后一帧。
pub struct RightSplitter {
    id: Id,
    pub width: f32,
    hit: Rect,
}
impl RightSplitter {
    pub fn new(
        ctx: &Context,
        key: &str,
        saved: &mut u16,
        auto: f32,
        limits: std::ops::RangeInclusive<f32>,
        keep: f32,
    ) -> Self {
        let id = Id::new((ctx.viewport_id(), key));
        let area = ctx.available_rect();
        let min = *limits.start();
        let max = (area.width() - keep).clamp(min, *limits.end());
        if let Some(r) = ctx.read_response(id) {
            if r.double_clicked() {
                *saved = 0;
            } else if r.dragged() || r.drag_stopped() {
                // 保存抓取点与线的偏移，越过边界再拖回也能跟手。
                let origin = ctx.input(|i| i.pointer.press_origin());
                let offset = ctx.data_mut(|d| {
                    if r.drag_started() {
                        d.insert_temp(id, origin.map_or(0., |p| p.x - r.rect.center().x));
                    }
                    d.get_temp::<f32>(id).unwrap_or_default()
                });
                if let Some(pos) = r.interact_pointer_pos() {
                    *saved = (area.right() - pos.x + offset).clamp(min, max).round() as u16;
                }
            }
        }
        // 窗口暂时缩小时只限制显示宽度，不覆盖用户选择。
        let width = if *saved == 0 { auto } else { f32::from(*saved) }.clamp(min, max);
        let center = Pos2::new(area.right() - width, area.center().y);
        Self {
            id,
            width,
            hit: Rect::from_center_size(center, Vec2::new(10., area.height())),
        }
    }

    pub fn within(mut self, bounds: Rect) -> Self {
        self.hit.min.y = bounds.top();
        self.hit.max.y = bounds.bottom();
        self
    }
    pub fn show(&self, ui: &mut Ui, p: &Pal) {
        let mut strip = ui.new_child(mioui::UiBuilder::new().max_rect(self.hit));
        strip.set_clip_rect(self.hit);
        let r = strip
            .interact(self.hit, self.id, Sense::click_and_drag())
            .on_hover_and_drag_cursor(mioui::CursorIcon::ResizeHorizontal);
        let hot = r.hovered() || r.dragged();
        let x = self.hit.center().x;
        let t = motion(ui.ctx(), self.id.with("hot"), hot, Motion::Hover);
        let paint = strip.painter();
        paint.vline(
            x,
            self.hit.y_range(),
            Stroke::new(
                controls::hairline_width(ui),
                theme::mix(p.divider, p.mark, 0.55 * t),
            ),
        );
        let handle = Rect::from_center_size(self.hit.center(), Vec2::new(3. + t, 26. + t * 8.));
        paint.rect_filled(handle, 2, theme::mix(p.border, p.accent, t));
        r.on_hover_text("拖动调整设置栏宽度，双击恢复默认宽度");
    }
}

/// One current work area per viewport. Overlays follow the resizable content,
/// never the title bar, fixed inspector or the primary command strip.
pub fn work_area(ctx: &Context, area: Rect) {
    let key = Id::new(("work-area", ctx.viewport_id()));
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(key, (pass, area)));
}
pub(super) fn current_area(ctx: &Context) -> Option<Rect> {
    let key = Id::new(("work-area", ctx.viewport_id()));
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Rect)>(key))
        .filter(|(frame, area)| *frame == pass && area.width() > 145. && area.height() > 128.)
        .map(|(_, area)| area.intersect(ctx.screen_rect()))
}

pub fn symbol(ui: &Ui, p: &Pal, at: Pos2, ic: Ic) {
    icon(ui.painter(), at, 19., ic, p.text2, 1.5, p.bg);
}

#[derive(Clone, Copy)]
pub enum FieldPair {
    FormatPreset,
    FormatPassword,
    Equal,
}
/// Keep short values next to their companion. Narrow panels fall back to full rows.
pub fn field_pair<L, R>(
    ui: &mut Ui,
    pair: FieldPair,
    left: impl FnOnce(&mut Ui) -> L,
    right: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    let gap = theme::GAP_3;
    let space = ui.available_width() - gap;
    let (fraction, lmin, rmin, max) = match pair {
        FieldPair::FormatPreset => (0.36, 108., 150., 202.),
        FieldPair::FormatPassword => (0.28, 108., 150., 202.),
        FieldPair::Equal => (0.5, 136., 136., space),
    };
    if space < lmin + rmin {
        return (left(ui), right(ui));
    }
    let col = (space * fraction).clamp(lmin, (space - rmin).min(max));
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let layout = mioui::Layout::top_down(mioui::Align::Min);
        let size = |w| Vec2::new(w, 18. + controls::LABEL_GAP + theme::CONTROL_H);
        let l = ui.allocate_ui_with_layout(size(col), layout, left).inner;
        let r = ui
            .allocate_ui_with_layout(size(space - col), layout, right)
            .inner;
        (l, r)
    })
    .inner
}

/// Measured text block shared by one- and two-line action summaries.
pub fn action_summary(ui: &mut Ui, p: &Pal, detail: &str, note: &str) {
    let width = ui.available_width().max(1.);
    let layout = |text: &str| {
        ui.painter()
            .layout(text.to_owned(), theme::ui(12.), p.text3, width)
    };
    let main = layout(detail);
    let secondary = (!note.is_empty()).then(|| layout(note));
    let height = main.size().y + secondary.as_ref().map_or(0., |g| 2. + g.size().y);
    let r = ui
        .allocate_exact_size(Vec2::new(width, height), Sense::hover())
        .0;
    let y = r.top() + main.size().y + 2.;
    ui.painter().galley(r.min, main, p.text3);
    if let Some(note) = secondary {
        ui.painter().galley(mioui::pos2(r.left(), y), note, p.text3);
    }
}
