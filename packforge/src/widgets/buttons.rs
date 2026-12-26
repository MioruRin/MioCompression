//! 归档工具栏操作。
use super::*;
pub use controls::buttons::*;
pub fn archive_action_bounds(bar: Rect, system_width: f32) -> Rect {
    let size = mioui::vec2(112., 30.);
    Rect::from_center_size(
        bar.right_center() - mioui::vec2(system_width + 18. + size.x * 0.5, 0.),
        size,
    )
}

pub fn archive_action(ui: &mut Ui, p: &Pal, bounds: Rect) -> bool {
    let label = "打开归档";
    let res = ui.interact(bounds, ui.id().with("open-archive"), Sense::click());
    res.widget_info(|| {
        mioui::WidgetInfo::labeled(mioui::WidgetType::Button, ui.is_enabled(), label)
    });
    paint_button(
        ui.painter(),
        bounds,
        p,
        label,
        Some(Ic::OpenArchive),
        BtnKind::Secondary,
        ButtonState {
            enabled: ui.is_enabled(),
            hover: action_motion(&res),
            press: press_motion(&res),
            intent: icon_intent(&res),
        },
    );
    focus_ring(ui, p, &res);
    res.on_hover_cursor(mioui::CursorIcon::PointingHand)
        .clicked()
}
