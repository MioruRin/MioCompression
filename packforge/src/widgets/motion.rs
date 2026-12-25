//! 动效与过渡。
use super::*;

pub use controls::motion::{change, icon_intent, noanim, state as motion, Motion};

/// One painted marker per selection group. Coordinates are relative to the
/// group so scrolling never changes the destination or starts an animation.
#[derive(Clone, Copy)]
struct Slide {
    key: Id,
    offset: Vec2,
    size_delta: Vec2,
    start: f64,
    pass: u64,
}
impl Slide {
    fn rect(self, target: Rect, now: f64) -> Rect {
        let t = ((now - self.start) / f64::from(Motion::Control.seconds())).clamp(0., 1.) as f32;
        let remaining = 1. - t * t * (3. - 2. * t);
        Rect::from_min_size(
            target.min + self.offset * remaining,
            target.size() + self.size_delta * remaining,
        )
    }
}

pub fn slide_rect(
    ctx: &Context,
    group: Id,
    selection: impl std::hash::Hash,
    origin: Pos2,
    target: Rect,
) -> Rect {
    if noanim() {
        return target;
    }
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let key = Id::new(selection);
    let local = target.translate(-origin.to_vec2());
    let id = group.with(("slide", ctx.viewport_id()));
    let (rect, moving) = ctx.data_mut(|data| {
        let (mut slide, prior) = data.get_temp::<(Slide, Rect)>(id).unwrap_or((
            Slide {
                key,
                offset: Vec2::ZERO,
                size_delta: Vec2::ZERO,
                start: now - 1.,
                pass,
            },
            local,
        ));
        if pass.saturating_sub(slide.pass) > 1 {
            slide = Slide {
                key,
                offset: Vec2::ZERO,
                size_delta: Vec2::ZERO,
                start: now - 1.,
                pass,
            };
        } else if slide.key != key {
            let from = slide.rect(prior, now);
            slide = Slide {
                key,
                offset: from.min - local.min,
                size_delta: from.size() - local.size(),
                start: now,
                pass,
            };
        }
        slide.pass = pass;
        data.insert_temp(id, (slide, local));
        (
            slide.rect(local, now),
            now - slide.start < f64::from(Motion::Control.seconds()),
        )
    });
    if moving {
        ctx.request_repaint();
    }
    rect.translate(origin.to_vec2())
}

/// Queue reordering is clipped to the original slot. Long moves use a
/// short directional entrance so a row never crosses another action.
pub fn ordered_item(
    ui: &mut Ui,
    key: impl std::hash::Hash,
    index: usize,
    origin: Pos2,
    slot: Rect,
) -> Ui {
    let id = ui.id().with(("order", key));
    let next = slide_rect(ui.ctx(), id, index, origin, slot);
    let delta = (next.top() - slot.top()).clamp(-slot.height() * 0.35, slot.height() * 0.35);
    let mut row = pane(ui, id, slot.translate(egui::vec2(0., delta)));
    row.shrink_clip_rect(slot);
    refresh_content(&mut row, "position", index);
    row
}

/// Retarget vertical layout changes in local coordinates. Width, scrolling,
/// and DPI changes must not start a transition.
pub fn transition_height(ui: &Ui, key: &str, revision: impl std::hash::Hash, height: f32) -> f32 {
    let target = Rect::from_min_size(Pos2::ZERO, Vec2::new(1., height));
    slide_rect(
        ui.ctx(),
        ui.make_persistent_id(key),
        revision,
        Pos2::ZERO,
        target,
    )
    .height()
    .max(0.)
}

pub fn sliding_line(ui: &Ui, group: Id, item: usize, origin: Pos2, rect: Rect, color: Color32) {
    let line = slide_rect(ui.ctx(), group, item, origin, rect);
    ui.painter().rect_filled(line, 0, color);
}

/// Smoothstep keeps velocity at zero at both ends. The linear clock can reverse mid-flight.
pub fn panel_motion(ctx: &Context, key: &str, open: bool) -> f32 {
    let t = motion(ctx, Id::new(key), open, Motion::Panel);
    #[cfg(feature = "shot")]
    let t = std::env::var("MIO_RAIL_PHASE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(t)
        .clamp(0., 1.);
    t
}

/// 给颜色套一个 0..1 的透明度系数（保留原 alpha 比例）。
pub fn fade(c: Color32, t: f32) -> Color32 {
    c.gamma_multiply(t.clamp(0., 1.))
}

pub fn action_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("text-action"),
        resp.enabled() && (resp.hovered() || resp.has_focus()),
        Motion::Hover,
    ) * (1. - 0.28 * press_motion(resp))
}
pub fn press_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("press"),
        resp.enabled() && resp.is_pointer_button_down_on(),
        Motion::Press,
    )
}

fn page_phase(ctx: &Context, order: i32) -> f32 {
    let id = Id::new(("page-direction", ctx.viewport_id()));
    let direction = ctx.data_mut(|d| {
        let last = d.get_temp_mut_or_insert_with(id, || (order, 1.));
        if last.0 != order {
            last.1 = if order > last.0 { 1. } else { -1. };
            last.0 = order;
        }
        last.1
    });
    direction * change(ctx, id, order, Motion::Page)
}

pub use controls::motion::{stage, Route};

pub use controls::motion::{acknowledged, arrival};
/// 每帧只取一次进度，让列表、选项栏和底部操作区同步进场。
#[derive(Clone, Copy)]
pub struct PageTransition(f32);

impl PageTransition {
    pub fn new(ctx: &Context, order: i32) -> Self {
        Self(page_phase(ctx, order))
    }
    pub fn content(self, ui: &mut egui::Ui) -> egui::Ui {
        // 整体平移布局和点击区域，保持可用高度和滚动范围不变。
        let rect = ui.available_rect_before_wrap().translate(Vec2::new(
            0.,
            (1. - self.0.abs()) * 6. * if self.0.is_sign_negative() { -1. } else { 1. },
        ));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.multiply_opacity(0.45 + 0.55 * self.0.abs());
        child
    }
}

#[test]
fn page_transition_moves_content_without_resizing_the_panel() {
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let bounds = ui.available_rect_before_wrap();
            for (progress, offset) in [(0., 6.), (0.5, 3.), (1., 0.)] {
                let child = PageTransition(progress).content(ui);
                assert_eq!(child.opacity(), 0.45 + 0.55 * progress);
                assert_eq!(child.max_rect(), bounds.translate(Vec2::new(0., offset)));
                assert_eq!(ui.available_rect_before_wrap(), bounds);
                assert_eq!(ui.opacity(), 1.);
            }
        });
    });
}

pub fn refresh_content(ui: &mut Ui, key: &str, revision: impl std::hash::Hash) {
    let phase = change(
        ui.ctx(),
        ui.make_persistent_id(key),
        revision,
        Motion::Control,
    );
    ui.multiply_opacity(0.64 + 0.36 * phase);
}

/// All active viewports sample the same portion of a theme transition, with
/// separate starting palettes for their page-level overrides.
pub struct ThemeTransition {
    from: [Pal; theme::SCOPES.len()],
    start: std::time::Instant,
    phase: f32,
}
impl ThemeTransition {
    pub fn capture(ctx: &Context, get: impl Fn(&str) -> Pal) -> Option<Self> {
        ctx.request_repaint();
        (!noanim()).then(|| Self {
            from: theme::SCOPES.map(|(scope, _)| get(scope)),
            start: std::time::Instant::now(),
            phase: 0.,
        })
    }
    pub fn tick(&mut self, ctx: &Context) -> bool {
        self.phase = Motion::Theme.elapsed(self.start);
        if self.phase >= 1. {
            return false;
        }
        ctx.request_repaint();
        true
    }
    pub fn sample(&self, scope: &str, to: &Pal) -> Pal {
        let i = theme::SCOPES
            .iter()
            .position(|(name, _)| *name == scope)
            .unwrap_or(0);
        theme::blend(&self.from[i], to, self.phase)
    }
}

/// For content within a vertical scroll area the page, not its translated
/// origin, sets the vertical clip. Keep the shared route and horizontal bounds.
pub fn scroll_stage(ui: &mut Ui, key: &str, tab: usize) -> Ui {
    let clip = ui.clip_rect();
    let mut child = stage(ui, key, tab, Route::Directory(tab));
    child.set_clip_rect(
        child
            .clip_rect()
            .with_min_y(clip.top())
            .with_max_y(clip.bottom()),
    );
    child
}

#[test]
fn changing_tabs_inside_a_scrolled_page_keeps_lower_rows_interactive() {
    let ctx = Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let viewport = Rect::from_min_size(egui::pos2(10., 90.), egui::vec2(600., 396.));
            let mut page = ui.new_child(
                egui::UiBuilder::new().max_rect(viewport.translate(egui::vec2(0., -322.))),
            );
            page.set_clip_rect(viewport);
            let tab = scroll_stage(&mut page, "tools", 0);
            assert!(tab
                .clip_rect()
                .contains(viewport.center_bottom() - egui::vec2(0., 2.)));
            assert!(!tab
                .clip_rect()
                .contains(viewport.center_top() - egui::vec2(0., 2.)));
        });
    });
}

#[test]
fn horizontal_tabs_share_direction_duration_and_hit_bounds() {
    for (key, order) in [("settings", 5), ("tools", 2)] {
        let ctx = Context::default();
        for (time, tab, dx) in [
            (0., 0, 0.),
            (0.25, 2, 5.),
            (0.34, 2, 2.5),
            (0.5, 2, 0.),
            (0.6, 0, -5.),
            (0.69, 0, -2.5),
            (0.8, 0, 0.),
        ] {
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let area = ui.available_rect_before_wrap();
                        let mut parent = PageTransition::new(ctx, order).content(ui);
                        let mut moving = scroll_stage(&mut parent, key, tab);
                        let expected = area.min + egui::vec2(if noanim() { 0. } else { dx }, 0.);
                        assert!(moving.max_rect().min.distance(expected) < 0.02);
                        let (rect, hit) =
                            moving.allocate_exact_size(egui::vec2(40., 32.), egui::Sense::click());
                        assert!(rect.min.distance(expected) < 0.02);
                        assert_eq!(rect, hit.rect);
                    });
                },
            );
        }
    }
}
