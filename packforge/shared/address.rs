//! 目标路径编辑器。折叠路径只用于显示，编辑与复制始终使用完整值。
use super::{compact_destination, field_content, field_outline, mix, underline, Pal, RADIUS};
use eframe::egui::{self, Align2, FontId, Sense, Ui, Vec2};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Address {
    Idle,
    Editing,
    Cancelled,
    Browse,
}

pub fn address(
    ui: &mut Ui,
    p: &Pal,
    text: &mut String,
    hint: &str,
    dim: bool,
    font: FontId,
) -> Address {
    let (rect, slot) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), super::CONTROL_H),
        Sense::hover(),
    );
    let id = slot.id.with("path");
    let original = id.with("original");
    let action = rect.with_min_x(rect.right() - 58.);
    let inner = field_content(rect, super::TEXT_INSET, action.left() - 4.);
    let focused = ui.memory(|m| m.has_focus(id));
    let was_editing = ui.data(|d| d.get_temp::<String>(original)).is_some();
    let cancel = was_editing && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if cancel {
        if let Some(old) = ui.data_mut(|d| d.remove_temp::<String>(original)) {
            *text = old;
        }
        ui.memory_mut(|m| m.surrender_focus(id));
    } else if was_editing && !focused {
        *text = normalize(text);
        ui.data_mut(|d| d.remove::<String>(original));
    }
    let before = text.clone();
    let ink = if dim { p.text2 } else { p.text };
    ui.painter().rect_filled(rect, RADIUS, p.card);
    if focused && !cancel {
        let resp = ui.put(
            inner,
            egui::TextEdit::singleline(text)
                .id(id)
                .frame(false)
                .margin(0.)
                .vertical_align(egui::Align::Center)
                .font(font.clone())
                .text_color(ink)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        );
        if resp.changed() {
            text.retain(|c| c != '"');
        }
        if resp.lost_focus() {
            *text = normalize(text);
        }
    } else {
        let label = if text.is_empty() {
            hint.to_string()
        } else {
            text.replace('/', "\\")
        };
        let short = compact_destination(ui, &label, &font, inner.width());
        ui.painter().with_clip_rect(inner).text(
            inner.left_center(),
            Align2::LEFT_CENTER,
            short,
            font.clone(),
            if text.is_empty() { p.text3 } else { ink },
        );
        let hit = ui
            .interact(rect.with_max_x(action.left()), id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::Text)
            .on_hover_text(label);
        if hit.clicked() {
            hit.request_focus();
        }
    }
    let editing = ui.memory(|m| m.has_focus(id));
    if editing && !was_editing {
        ui.data_mut(|d| d.insert_temp(original, before));
    }
    let hit = ui
        .interact(action, id.with("browse"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = super::motion::state(
        ui.ctx(),
        hit.id,
        hit.hovered() || hit.has_focus(),
        super::motion::Motion::Hover,
    );
    ui.painter()
        .rect_filled(action.shrink(3.), RADIUS, p.hover.gamma_multiply(hot));
    let label = ui.painter().text(
        action.center(),
        Align2::CENTER_CENTER,
        "浏览",
        font,
        p.accent,
    );
    underline(ui.painter(), label, p.accent, hot);
    let t = super::motion::state(
        ui.ctx(),
        id.with("outline"),
        editing,
        super::motion::Motion::Focus,
    );
    let idle = if text.trim().is_empty() || std::path::Path::new(text.trim()).is_absolute() {
        super::idle_outline(p)
    } else {
        p.warn
    };
    field_outline(ui, rect, t, mix(idle, p.accent, t));
    if hit.clicked() {
        Address::Browse
    } else if cancel {
        Address::Cancelled
    } else if editing {
        Address::Editing
    } else {
        Address::Idle
    }
}

fn normalize(s: &str) -> String {
    let mut path = s.trim().to_owned();
    while path.len() > 3 && path.ends_with(['\\', '/']) {
        path.pop();
    }
    path
}

#[test]
fn keeps_drive_roots_and_shares() {
    assert_eq!(normalize(" C:\\\\  "), "C:\\");
    assert_eq!(normalize(r"\\nas\shared\"), r"\\nas\shared");
    assert_eq!(normalize("D:/工作区///"), "D:/工作区");
}
