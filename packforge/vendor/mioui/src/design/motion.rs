//! Shared by both executables. Only this layer owns visual clocks.
use crate::{Context, Id};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Motion {
    Hover,
    Press,
    Focus,
    Menu,
    Control,
    Expand,
    Panel,
    Page,
    Theme,
    Progress,
    Icon,
    Dialog,
    Feedback,
}
impl Motion {
    pub const fn seconds(self) -> f32 {
        match self {
            Self::Press => 0.07,
            Self::Hover => 0.10,
            Self::Focus => 0.13,
            Self::Menu | Self::Dialog => 0.15,
            Self::Control | Self::Icon => 0.16,
            Self::Progress => 0.12,
            Self::Expand | Self::Page => 0.18,
            Self::Feedback => 0.14,
            Self::Panel => 0.22,
            Self::Theme => 0.26,
        }
    }
    pub fn elapsed(self, start: Instant) -> f32 {
        if noanim() {
            1.
        } else {
            smooth(start.elapsed().as_secs_f32() / self.seconds())
        }
    }
}

static REDUCED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn system_allows_animation() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
    }
    let mut allowed = 1;
    // SPI_GETCLIENTAREAANIMATION writes one BOOL. No platform preferences are modified.
    unsafe {
        SystemParametersInfoW(0x1042, 0, &mut allowed, 0);
    }
    allowed != 0
}
#[cfg(not(windows))]
fn system_allows_animation() -> bool {
    true
}

pub fn configure(ctx: &Context, enabled: bool) {
    static PREF: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
    let changed = ctx.input(|i| i.viewport().system_changed);
    let mut cache = PREF.lock().unwrap_or_else(|e| e.into_inner());
    let allowed = match *cache {
        Some((checked, v)) if !changed && checked.elapsed() < Duration::from_secs(1) => v,
        _ => {
            let v = system_allows_animation();
            *cache = Some((Instant::now(), v));
            v
        }
    };
    drop(cache);
    let reduced = !enabled || !allowed;
    if REDUCED.swap(reduced, Ordering::Relaxed) != reduced {
        ctx.clear_animations();
        ctx.request_repaint();
    }
    let animation = if noanim() {
        0.
    } else {
        Motion::Control.seconds()
    };
    if ctx.style().animation_time != animation {
        ctx.style_mut(|s| s.animation_time = animation);
    }
}
/// Compositor timelines share the reduced-motion policy and duration tokens.
impl Motion {
    pub fn transition(
        self,
        key: Id,
        offset: crate::Vec2,
        opacity: f32,
        scale: f32,
    ) -> crate::render::Transition {
        crate::render::Transition {
            key,
            offset,
            opacity,
            scale,
            duration: self.seconds(),
            reverse: false,
        }
    }
    pub fn dialog(self, key: Id) -> crate::render::Transition {
        self.transition(key, crate::vec2(0., 4.), 0., 0.988)
    }
    pub fn scrim(self, key: Id) -> crate::render::Transition {
        self.transition(key.with("backdrop"), crate::Vec2::ZERO, 0., 1.)
    }
    pub fn menu(self, key: Id, up: bool) -> crate::render::Transition {
        self.transition(key, crate::vec2(0., if up { 3. } else { -3. }), 0.24, 0.99)
    }
}
pub fn noanim() -> bool {
    static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    REDUCED.load(Ordering::Relaxed)
        || *FORCED.get_or_init(|| std::env::var_os("MIO_NOANIM").is_some())
}
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn state(ctx: &Context, id: Id, active: bool, kind: Motion) -> f32 {
    if noanim() {
        return f32::from(active);
    }
    smooth(ctx.animate_bool_with_time(id.with(ctx.viewport_id()), active, kind.seconds()))
}

/// A one-shot, scoped to the actual visible object. New scroll rows start at rest.
pub fn change(ctx: &Context, id: Id, value: impl std::hash::Hash, kind: Motion) -> f32 {
    change_phase(ctx, id, value, kind, false)
}
pub fn change_phase(
    ctx: &Context,
    id: Id,
    value: impl std::hash::Hash,
    kind: Motion,
    independent: bool,
) -> f32 {
    if noanim() {
        return 1.;
    }
    let id = id.with(("change", ctx.viewport_id()));
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let value = Id::new(value);
    let start = ctx.data_mut(|d| {
        let last = d.get_temp::<(Id, u64, f64)>(id);
        let began = match last {
            Some((old, n, t)) if pass.saturating_sub(n) <= 1 => {
                if old == value {
                    t
                } else {
                    now
                }
            }
            _ => now - 1.,
        };
        d.insert_temp(id, (value, pass, began));
        began
    });
    let phase = smooth((now - start) as f32 / kind.seconds());
    if phase < 1. {
        if independent && ctx.compositor() {
            ctx.request_repaint_after(Duration::from_secs_f32(
                (kind.seconds() - (now - start) as f32).max(0.),
            ));
        } else {
            ctx.request_repaint();
        }
    }
    phase
}

pub fn icon_intent(response: &crate::Response) -> f32 {
    if noanim() {
        return 0.;
    }
    let ctx = &response.ctx;
    let now = ctx.input(|i| i.time);
    let id = response.id.with(("icon-intent", ctx.viewport_id()));
    let hovered = response.enabled() && response.hovered();
    let pass = ctx.cumulative_pass_nr();
    let start = ctx.data_mut(|d| {
        let then = d
            .get_temp::<(u64, f64)>(id)
            .filter(|(n, _)| pass.saturating_sub(*n) <= 1)
            .map_or(now, |v| v.1);
        if hovered {
            d.insert_temp(id, (pass, then));
        } else {
            d.remove::<(u64, f64)>(id);
        }
        then
    });
    let wait = 0.115 - (now - start);
    if hovered && wait > 0. {
        ctx.request_repaint_after(Duration::from_secs_f64(wait));
    }
    state(ctx, id.with("shape"), hovered && wait <= 0., Motion::Icon)
}

pub fn progress(ctx: &Context, id: Id, ratio: f32, running: bool) -> f32 {
    let ratio = ratio.clamp(0., 1.);
    if noanim() {
        return ratio;
    }
    // Never animate backwards through a previous phase or delay a real completion.
    let id = id.with(("progress", ctx.viewport_id()));
    let previous = ctx.data_mut(|d| {
        let old = d.get_temp::<f32>(id);
        d.insert_temp(id, ratio);
        old
    });
    let instant = !running || ratio >= 1. || previous.is_none_or(|v| v > ratio);
    let shown = ctx.animate_value_with_time(
        id,
        ratio,
        if instant {
            0.
        } else {
            Motion::Progress.seconds()
        },
    );
    if instant {
        ratio
    } else {
        shown.min(ratio)
    }
}

/// First visible pass of a transient layer; re-entry after a hidden pass gets a fresh origin.
pub fn arrival(ctx: &Context, key: Id, kind: Motion) -> f32 {
    if noanim() {
        return 1.;
    }
    let id = key.with(("arrival", ctx.viewport_id()));
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let start = ctx.data_mut(|d| {
        let start = d
            .get_temp::<(u64, f64)>(id)
            .filter(|(n, _)| pass.saturating_sub(*n) <= 1)
            .map_or(now, |v| v.1);
        d.insert_temp(id, (pass, start));
        start
    });
    let t = smooth((now - start) as f32 / kind.seconds());
    if t < 1. {
        ctx.request_repaint();
    }
    t
}

/// Keep a contextual acknowledgement next to the command. No polling while idle.
pub fn acknowledged(ui: &crate::Ui, key: Id, triggered: bool) -> bool {
    let id = key.with(("ack", ui.ctx().viewport_id()));
    if triggered {
        ui.data_mut(|d| d.insert_temp(id, Instant::now()));
    }
    let Some(start) = ui.data(|d| d.get_temp::<Instant>(id)) else {
        return false;
    };
    let left = Duration::from_millis(1300).saturating_sub(start.elapsed());
    if left.is_zero() {
        ui.data_mut(|d| d.remove::<Instant>(id));
        return false;
    }
    ui.ctx().request_repaint_after(left);
    true
}

/// The moving body is a child of the stationary header and footer. Both paint
/// and hit testing use the same local rect, clipped to the parent viewport.
pub enum Route {
    Forward,
    Back,
    Directory(usize),
}
pub fn stage(
    ui: &mut crate::Ui,
    key: &str,
    value: impl std::hash::Hash,
    route: Route,
) -> crate::Ui {
    let id = ui.make_persistent_id(("stage", key));
    let value = Id::new(value);
    let progress = change_phase(ui.ctx(), id, value, Motion::Page, true);
    let phase = if ui.ctx().compositor() { 1. } else { progress };
    let delta = match route {
        Route::Forward => crate::vec2(0., 5.),
        Route::Back => crate::vec2(0., -5.),
        Route::Directory(depth) => {
            let sign = ui.data_mut(|d| {
                let state = d.get_temp_mut_or_insert_with(id.with("depth"), || (depth, 1.));
                if state.0 != depth {
                    state.1 = if state.0 > depth { -1. } else { 1. };
                    state.0 = depth;
                }
                state.1
            });
            crate::vec2(5. * sign, 0.)
        }
    };
    let area = ui.available_rect_before_wrap();
    let mut child = ui.new_child(
        crate::UiBuilder::new()
            .id_salt(id)
            .max_rect(area.translate(delta * (1. - phase))),
    );
    if progress < 1. && ui.ctx().compositor() {
        child.set_transition(Motion::Page.transition(id.with(value), delta, 0.55, 1.));
    }
    child.shrink_clip_rect(area);
    child.multiply_opacity(0.55 + 0.45 * phase);
    child
}

/// Closing menus are paint only. Never call their item closures on the way out.
/// Cache at most the visible choices of the one open popup in this viewport.
#[derive(Clone)]
struct MenuImage {
    id: Id,
    anchor: crate::Rect,
    card: crate::Color32,
    frame: crate::Rect,
    pass: u64,
    parts: std::sync::Arc<[crate::ClippedShape]>,
}
fn menu_key(ctx: &Context) -> Id {
    Id::new(("outgoing-menu", ctx.viewport_id()))
}
pub fn remember_menu(
    ui: &crate::Ui,
    id: Id,
    anchor: crate::Rect,
    frame: crate::Rect,
    after: crate::layers::ShapeIdx,
) {
    if noanim() {
        return;
    }
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    let parts = ctx.graphics(|graphics| {
        graphics.get(layer).map(|paint| {
            paint
                .all_entries()
                .skip(after.0 + 1)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    if let Some(parts) = parts {
        let image = MenuImage {
            id,
            anchor,
            card: ui.visuals().window_fill,
            frame,
            pass: ctx.cumulative_pass_nr(),
            parts: parts.into(),
        };
        let key = menu_key(ctx);
        ctx.data_mut(|d| d.insert_temp(key, image));
    }
}
pub fn dismiss_menu(ui: &crate::Ui, id: Id, anchor: crate::Rect, phase: f32) {
    let ctx = ui.ctx();
    let key = menu_key(ctx);
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data_mut(|d| {
        let mut last = d.get_temp::<MenuImage>(key)?;
        if last.id != id {
            return None;
        }
        if phase <= 0. || pass.saturating_sub(last.pass) > 1 {
            d.remove::<MenuImage>(key);
            return None;
        }
        last.pass = pass;
        d.insert_temp(key, last.clone());
        Some(last)
    });
    let Some(last) = last else {
        return;
    };
    if !ui.is_rect_visible(anchor)
        || ui.memory(|m| m.any_popup_open())
        || (anchor.min - last.anchor.min).length() > 1.
    {
        return;
    }
    let up = last.frame.center().y < anchor.center().y;
    let edge = if up {
        last.frame.with_max_y(anchor.top())
    } else {
        last.frame.with_min_y(anchor.bottom())
    };
    let phase = if ctx.compositor() { 1. } else { phase };
    let shift = crate::vec2(0., (if up { 1. } else { -1. }) * 5. * (1. - phase));
    let mut painter = ctx
        .layer_painter(crate::LayerId::new(crate::Order::Foreground, key))
        .with_clip_rect(edge);
    if ctx.compositor() {
        let mut m = Motion::Menu.menu(id, up);
        m.reverse = true;
        m.opacity = 0.;
        painter = painter.with_transition(m);
    }
    painter.set_opacity(phase * phase);
    painter.rect_filled(last.frame.translate(shift), super::MENU_RADIUS, last.card);
    for part in last.parts.iter() {
        let mut shape = part.shape.clone();
        shape.translate(shift);
        painter
            .with_clip_rect(part.clip_rect.translate(shift))
            .add(shape);
    }
}
