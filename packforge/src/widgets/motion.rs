//! 动效与过渡。
use super::*;

/// 视觉回归截图跑在第二帧，等不到动画结束：统一在这里退化成「终态」。
pub(crate) fn noanim() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var_os("MIO_NOANIM").is_some())
}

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
        let t = ((now - self.start) / 0.16).clamp(0., 1.) as f32;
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
        (slide.rect(local, now), now - slide.start < 0.16)
    });
    if moving {
        ctx.request_repaint();
    }
    rect.translate(origin.to_vec2())
}

pub fn sliding_line(ui: &Ui, group: Id, item: usize, origin: Pos2, rect: Rect, color: Color32) {
    let line = slide_rect(ui.ctx(), group, item, origin, rect);
    ui.painter().rect_filled(line, 0, color);
}

/// 布尔状态 → 0..1 动画值。所有悬停 / 选中 / 展开过渡都必须走这里，
/// 这样深色浅色、截图模式的节奏才一致。
pub fn anim_bool(ctx: &Context, id: Id, on: bool, secs: f32) -> f32 {
    if noanim() {
        return if on { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time(id, on, secs)
}

/// Smoothstep keeps velocity at zero at both ends. The linear clock can reverse mid-flight.
pub fn panel_motion(ctx: &Context, key: &str, open: bool) -> f32 {
    let t = anim_bool(ctx, Id::new(key), open, 0.22);
    #[cfg(feature = "shot")]
    let t = std::env::var("MIO_RAIL_PHASE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(t)
        .clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// 连续值 → 平滑后的值（进度条、滑动指示器用）。
pub fn anim_f32(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    if noanim() {
        return target;
    }
    ctx.animate_value_with_time(id, target, secs)
}

/// 给颜色套一个 0..1 的透明度系数（保留原 alpha 比例）。
pub fn fade(c: Color32, t: f32) -> Color32 {
    let a = (c.a() as f32 * t.clamp(0.0, 1.0)) as u8;
    theme::alpha(c, a)
}

pub fn action_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("text-action"),
        resp.enabled() && (resp.hovered() || resp.has_focus()),
        if resp.hovered() || resp.has_focus() {
            0.12
        } else {
            0.15
        },
    ) * (1. - 0.28 * press_motion(resp))
}
pub fn press_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("press"),
        resp.enabled() && resp.is_pointer_button_down_on(),
        0.07,
    )
}

/// Shared easing for feedback that must not affect layout.
pub fn motion(ctx: &Context, id: Id, active: bool, duration: f32) -> f32 {
    let t = anim_bool(ctx, id, active, duration);
    t * t * (3. - 2. * t)
}
