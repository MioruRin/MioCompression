//! Stable identity and motion tracks are managed by MioUI.
pub use mioui::design::{flow, Placement};

#[test]
fn removed_rows_reflow_and_undo_without_scroll_drift() {
    use super::*;
    let ctx = Context::default();
    let draw = |time, items: &str| {
        let mut result = Vec::new();
        let _ = ctx.run(
            mioui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                mioui::CentralPanel::default().show(ctx, |ui| {
                    result = flow(ui, "test", items.len(), items.chars().enumerate());
                });
            },
        );
        result
            .into_iter()
            .map(|p| {
                p.rect(mioui::Rect::from_min_size(
                    mioui::Pos2::ZERO,
                    mioui::vec2(10., 1.),
                ))
                .top()
            })
            .collect::<Vec<_>>()
    };
    draw(0., "ABCD");
    let start = draw(0.03, "ACD");
    if !noanim() {
        assert_eq!(start[1], 1.);
        let half = draw(0.12, "ACD");
        assert!((half[1] - 0.5).abs() < 0.01);
        let restore = draw(0.12, "ABCD");
        assert!((2. + restore[2] - 1.5).abs() < 0.01);
    }
    assert_eq!(draw(0.5, "ABCD")[2], 0.);
}
