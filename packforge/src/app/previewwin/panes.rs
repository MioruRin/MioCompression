use super::*;

pub(super) fn body(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let full = ui.available_rect_before_wrap();
    let is_list = matches!(app.pv.data, preview::Preview::List { .. });
    let panel_size = PANEL_W.min(full.width() * 0.39);
    let show_panel = app.pv.panel
        && app.pv.sel.len() == 1
        && is_list
        && app
            .pv
            .visible_items()
            .iter()
            .any(|it| !it.is_dir && it.name == app.pv.sel[0]);
    let show_tree = app.pv.side && is_list && (!show_panel || full.width() - panel_size >= 636.);
    let tree_t = widgets::sidebar_motion(ui.ctx(), "archive-tree-width", show_tree);
    let peek_t = widgets::sidebar_motion(ui.ctx(), "archive-preview-width", show_panel);
    let side_w = SIDE_W * tree_t;
    let panel_w = (panel_size * peek_t).min((full.width() - side_w - 406.).max(0.));
    // Move full-size panes beyond the viewport instead of reflowing their text every frame.
    let side = Rect::from_min_size(
        full.min - Vec2::new(SIDE_W - side_w, 0.),
        Vec2::new(SIDE_W, full.height()),
    );
    let panel = Rect::from_min_size(
        Pos2::new(full.right() - panel_w, full.top()),
        Vec2::new(panel_size, full.height()),
    );
    let content = Rect::from_min_max(
        Pos2::new(full.left() + side_w, full.top()),
        Pos2::new(full.right() - panel_w, full.bottom()),
    );

    let mut sk = Sk::new(ui, p, Pos2::ZERO, 1.0);
    sk.fill(full, 0.0, p.bg);

    if side_w > 0. {
        sk.fill(side, 0., p.surface);
        let mut child = sk.ui.new_child(egui::UiBuilder::new().max_rect(side));
        child.set_clip_rect(side.intersect(full));
        child.set_opacity(egui::remap_clamp(tree_t, 0.4..=1., 0.0..=1.));
        let mut sk = Sk::new(&mut child, p, Pos2::ZERO, 1.);
        sk.text(
            side.left() + 18.,
            side.top() + 27.,
            Align2::LEFT_CENTER,
            "目录",
            theme::semibold(14.),
            p.text,
        );
        sk.text(
            side.right() - 16.,
            side.top() + 27.,
            Align2::RIGHT_CENTER,
            "TREE",
            theme::mono(10.),
            p.text3,
        );
        sk.fill(
            Rect::from_min_size(
                side.min + Vec2::new(18., 48.),
                Vec2::new(side.width() - 34., 1.),
            ),
            0.,
            p.divider,
        );
        let tree = Rect::from_min_max(side.min + Vec2::new(0., 57.), side.max);
        draw_side(app, &mut sk.sub(tree), p, tree);
    }
    if panel_w > 0. {
        sk.fill(panel, 0., p.card);
        let mut child = sk.ui.new_child(egui::UiBuilder::new().max_rect(panel));
        child.set_clip_rect(panel.intersect(full));
        child.set_opacity(egui::remap_clamp(peek_t, 0.45..=1., 0.0..=1.));
        let mut sk = Sk::new(&mut child, p, Pos2::ZERO, 1.);
        sk.text(
            panel.left() + 16.,
            panel.top() + 27.,
            Align2::LEFT_CENTER,
            "文件预览",
            theme::semibold(14.),
            p.text,
        );
        let close = Rect::from_center_size(
            Pos2::new(panel.right() - 24., panel.top() + 27.),
            Vec2::splat(26.),
        );
        if sk
            .icon_action(close, egui::Id::new("hide-peek"), Ic::Close, p.text)
            .clicked()
        {
            app.pv.panel = false;
            sk.ui.ctx().request_repaint();
        }
        let peek = Rect::from_min_max(panel.min + Vec2::new(0., 40.), panel.max);
        draw_panel(app, &mut sk.sub(peek), p, peek);
    }
    // The viewport animates, but wrapping uses the destination geometry.
    let target_side = if show_tree { SIDE_W } else { 0. };
    let target_panel = if show_panel {
        panel_size.min((full.width() - target_side - 406.).max(0.))
    } else {
        0.
    };
    let target_width = full.width() - target_side - target_panel;
    draw_content(app, &mut sk, p, content, target_width);

    // 分界线最后画，压在两边底色上
    if side_w > 0. {
        sk.ui.painter().line_segment(
            [
                Pos2::new(side.right() - 0.5, side.top()),
                Pos2::new(side.right() - 0.5, side.bottom()),
            ],
            Stroke::new(1.0, p.divider),
        );
    }
    if panel_w > 0. {
        sk.ui.painter().line_segment(
            [
                Pos2::new(panel.left() + 0.5, panel.top()),
                Pos2::new(panel.left() + 0.5, panel.bottom()),
            ],
            Stroke::new(1.0, p.divider),
        );
    }
}
