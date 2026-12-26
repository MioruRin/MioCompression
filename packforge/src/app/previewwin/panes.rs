use super::*;

fn pane_sizes(width: f32, both: bool) -> (f32, f32) {
    let budget = (width - 406.).max(0.);
    if both {
        let tree = SIDE_W.min((budget * 0.4).max(150.));
        (tree, PANEL_W.min((budget - tree).max(0.)))
    } else {
        (SIDE_W, PANEL_W.min(width * 0.39).min(budget))
    }
}

#[test]
fn manual_panes_fit_minimum_window() {
    for width in [760., 820., 950., 1080., 1440.] {
        let (tree, panel) = pane_sizes(width, true);
        assert!(tree >= 150. && panel >= 204.);
        assert!(tree + panel <= width - 406.);
    }
}

pub(super) fn body(app: &mut App, ui: &mut mioui::Ui, p: &Pal) {
    let spacing = mioui::design::SurfaceSpacing::DESKTOP;
    let available = ui.available_rect_before_wrap();
    let full = spacing.below_header(available);
    if let preview::Preview::Failed(reason) = &app.pv.data {
        // A failed tab has no list, filters or selectable entry. Never write
        // back a temporary pane collapse into the other tabs' preferences.
        let sheet = spacing.sheet(available);
        widgets::paint_sheet(ui, p, sheet);
        let can = app.pv.staged.is_empty()
            && app.pv.applying.is_none()
            && app.ui.pickq.is_none()
            && app.ui.pick_job.is_none();
        let exe = app
            .pv
            .path
            .as_ref()
            .and_then(|v| v.extension())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
        let [pick, retry] = ui
            .add_enabled_ui(can, |ui| {
                widgets::archive_failure(ui, p, sheet, reason, exe)
            })
            .inner;
        if pick.clicked() {
            app.pick(PendingPick::PreviewOpen);
        } else if retry.clicked() {
            retry_read(app);
        }
        return;
    }
    let is_list = matches!(app.pv.data, preview::Preview::List { .. });
    let show_panel = app.pv.panel;
    let show_tree = app.pv.side && is_list;
    let (tree_size, panel_size) = pane_sizes(full.width(), show_tree && show_panel);
    let tree_t = widgets::panel_motion(ui.ctx(), "archive-tree-width", show_tree);
    let peek_t = widgets::panel_motion(ui.ctx(), "archive-preview-width", show_panel);
    let side_w = tree_size * tree_t;
    let panel_w = (panel_size * peek_t).min((full.width() - side_w - 406.).max(0.));
    // Move full-size panes beyond the viewport instead of reflowing their text every frame.
    let side = Rect::from_min_size(
        full.min - Vec2::new(tree_size - side_w, 0.),
        Vec2::new(tree_size, full.height()),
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
    sk.fill(full, 0., p.sidebar);

    if side_w > 0. {
        let mut child = sk.ui.new_child(mioui::UiBuilder::new().max_rect(side));
        child.set_clip_rect(side.intersect(full));
        child.set_opacity(mioui::remap_clamp(tree_t, 0.4..=1., 0.0..=1.));
        let mut sk = Sk::new(&mut child, p, Pos2::ZERO, 1.);
        let head_y = side.top() + CRUMB_H * 0.5;
        sk.text(
            side.left() + theme::PAGE_INSET,
            head_y,
            Align2::LEFT_CENTER,
            "目录",
            theme::semibold(14.),
            p.text,
        );
        let tools =
            Rect::from_center_size(Pos2::new(side.right() - 47., head_y), Vec2::new(80., 30.));
        let mut actions = sk.ui.new_child(
            mioui::UiBuilder::new()
                .max_rect(tools)
                .layout(mioui::Layout::right_to_left(mioui::Align::Center)),
        );
        let collapse = app.pv.expanded.iter().any(|s| !s.is_empty());
        if !app.pv.dirs_all.is_empty()
            && (collapse || !app.pv.dir.is_empty() || !app.pv.expanded.contains(""))
            && widgets::quiet_action(
                &mut actions,
                p,
                if collapse {
                    "收起全部"
                } else {
                    "定位当前"
                },
                false,
            )
            .clicked()
        {
            app.pv.expanded.clear();
            app.pv.expanded.insert(String::new());
            if !collapse {
                app.pv.expand_current();
            }
        }
        sk.fill(
            Rect::from_min_size(
                side.min + Vec2::new(theme::PAGE_INSET, CRUMB_H - 1.),
                Vec2::new(side.width() - theme::PAGE_INSET * 2., 1.),
            ),
            0.,
            p.divider,
        );
        let tree = Rect::from_min_max(side.min + Vec2::new(0., CRUMB_H + 5.), side.max);
        sk.ui.set_clip_rect(sk.ui.clip_rect().intersect(tree));
        draw_side(app, &mut sk.sub(tree), p, tree);
    }
    if panel_w > 0. {
        let face = Rect::from_min_max(
            panel.min + Vec2::new(spacing.gap, 0.),
            panel.max - Vec2::new(spacing.edge, 0.),
        );
        let mut brush = sk.ui.painter().with_clip_rect(available);
        brush.set_opacity(mioui::remap_clamp(peek_t, 0.45..=1., 0.0..=1.));
        brush.add(
            mioui::design::Elevation::Panel
                .frame(p, p.panel(), brush.pixels_per_point())
                .corner_radius(theme::PANEL_RADIUS)
                .paint(face),
        );
        let mut child = sk.ui.new_child(mioui::UiBuilder::new().max_rect(panel));
        child.set_clip_rect(panel.intersect(full));
        child.set_opacity(mioui::remap_clamp(peek_t, 0.45..=1., 0.0..=1.));
        let mut sk = Sk::new(&mut child, p, Pos2::ZERO, 1.);
        let head_y = panel.top() + CRUMB_H * 0.5;
        sk.text(
            panel.left() + theme::PAGE_INSET,
            head_y,
            Align2::LEFT_CENTER,
            "文件预览",
            theme::semibold(14.),
            p.text,
        );
        let close = Rect::from_center_size(
            Pos2::new(panel.right() - theme::PAGE_INSET - 13., head_y),
            Vec2::splat(26.),
        );
        if sk
            .icon_action(close, mioui::Id::new("hide-peek"), Ic::Close, p.text)
            .clicked()
        {
            app.pv.panel = false;
            sk.ui.ctx().request_repaint();
        }
        sk.fill(
            Rect::from_min_size(
                Pos2::new(panel.left() + theme::PAGE_INSET, panel.top() + CRUMB_H - 1.),
                Vec2::new(panel.width() - theme::PAGE_INSET * 2., 1.),
            ),
            0.,
            p.divider,
        );
        let peek = Rect::from_min_max(panel.min + Vec2::new(0., CRUMB_H), panel.max);
        let mut body = sk.sub(peek);
        widgets::refresh_content(
            body.ui,
            "preview-entry",
            (
                &app.pv.path,
                app.pv.sel.first(),
                app.pv.sel.len(),
                app.pv.peek.is_some(),
            ),
        );
        draw_panel(app, &mut body, p, peek);
    }
    // The viewport animates, but wrapping uses the destination geometry.
    let inset_left = spacing.edge * (1. - tree_t);
    let inset_right = spacing.edge * (1. - peek_t);
    let paper = Rect::from_min_max(
        content.min + Vec2::new(inset_left, 0.),
        content.max - Vec2::new(inset_right, 0.),
    );
    widgets::paint_sheet(sk.ui, p, paper);
    let content = paper.shrink2(Vec2::new(8., 6.));
    let target_side = if show_tree { tree_size } else { 0. };
    let target_panel = if show_panel {
        panel_size.min((full.width() - target_side - 406.).max(0.))
    } else {
        0.
    };
    let target_width = full.width()
        - target_side
        - target_panel
        - if show_tree { 0. } else { spacing.edge }
        - if show_panel { 0. } else { spacing.edge }
        - 16.;
    draw_content(app, &mut sk, p, content, target_width);
}
