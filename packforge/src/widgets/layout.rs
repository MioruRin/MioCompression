//! 页面宽度、分组、说明文字与折叠面板。
use super::*;

/// 卡片内的一条发丝分隔线，撑满当前可用宽度。
pub fn hairline(ui: &mut Ui, p: &Pal) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.), Sense::hover());
    ui.painter().rect_filled(r, 0, p.divider);
}

pub fn column_label(ui: &mut Ui, p: &Pal, label: &str) {
    ui.spacing_mut().item_spacing.x = 12.;
    let (r, _) = ui.allocate_exact_size(egui::vec2(76., theme::CONTROL_H), Sense::hover());
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        p.text2,
    );
}

pub const PAGE_TOP: i8 = 22;
pub fn description(ui: &mut Ui, p: &Pal, text: impl Into<String>) -> Response {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text.into())
                .font(theme::ui(12.))
                .color(p.text3),
        )
        .wrap(),
    )
}
pub fn warning(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(theme::ui(12.5))
                .color(p.warn),
        )
        .wrap(),
    );
}

pub fn keycap(ui: &mut Ui, p: &Pal, keys: &str) {
    let font = theme::mono(11.);
    let width = ui
        .painter()
        .layout_no_wrap(keys.to_owned(), font.clone(), p.text2)
        .size()
        .x;
    let (r, _) = ui.allocate_exact_size(Vec2::new(width + 14., 23.), Sense::hover());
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
    let id = ui.make_persistent_id(("disclosure", label));
    let font = theme::semibold(13.);
    let (r, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), theme::CONTROL_H),
        Sense::click(),
    );
    if response.clicked() {
        *open = !*open;
        ui.ctx().request_repaint();
    }
    let phase = motion(ui.ctx(), id, *open, 0.18);
    let hover = action_motion(&response);
    let ink = theme::mix(p.text, p.accent, hover);
    ui.painter()
        .rect_filled(r, theme::RADIUS, fade(p.hover, hover));
    chevron(ui, r.right_center() - Vec2::new(16., 0.), ink, phase);
    ui.painter().text(
        r.left_center() + Vec2::new(1., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        ink,
    );
    focus_ring(ui, p, &response);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let gap = ui.spacing().item_spacing.y;
    let area = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(area));
    if phase <= 0. {
        return;
    }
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
    let full = child.min_rect().height() + gap;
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

pub fn page_column(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let mut area = ui.available_rect_before_wrap();
    let inset = ((area.width() - crate::layout::DW) * 0.5).max(0.);
    area = area.shrink2(egui::vec2(inset, 0.));
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), contents);
}

pub fn section_title(ui: &mut Ui, p: &Pal, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(theme::semibold(16.))
            .color(p.text),
    );
}

pub fn section(ui: &mut Ui, p: &Pal, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(p.section())
        .corner_radius(theme::PANEL_RADIUS)
        .inner_margin(egui::Margin::symmetric(16, 14))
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

    pub fn show(&self, ui: &mut Ui, p: &Pal) {
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(self.hit));
        strip.set_clip_rect(self.hit);
        let r = strip
            .interact(self.hit, self.id, Sense::click_and_drag())
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
        let hot = r.hovered() || r.dragged();
        let x = self.hit.center().x;
        let stroke = if hot {
            Stroke::new(2., p.accent)
        } else {
            Stroke::new(1., p.divider)
        };
        strip.painter().vline(x, self.hit.y_range(), stroke);
        if !hot {
            strip.painter().vline(
                x,
                self.hit.center().y - 13. ..=self.hit.center().y + 13.,
                Stroke::new(2., p.text3),
            );
        }
        r.on_hover_text("拖动调整设置栏宽度，双击恢复默认宽度");
    }
}
