//! A single, non-interactive notification slot per workspace.
use super::*;
use std::time::{Duration, Instant};
#[derive(Default, Clone, Debug)]
pub struct Toast(Option<Notice>);
#[derive(Clone, Debug)]
struct Notice {
    text: String,
    error: bool,
    entered: Instant,
    expires: Instant,
}
impl Toast {
    pub(crate) fn active(&self) -> bool {
        self.0.is_some()
    }
    pub fn post(&mut self, text: String, error: bool) {
        let now = Instant::now();
        let life = Duration::from_millis(if error { 4200 } else { 2500 });
        // Identical feedback extends the current dwell without replaying its entrance.
        if let Some(last) = self.0.as_mut() {
            if last.error == error && last.text == text && last.expires > now {
                last.expires = now + life;
                return;
            }
        }
        self.0 = Some(Notice {
            text,
            error,
            entered: now,
            expires: now + life,
        });
    }
    #[cfg(any(test, feature = "shot"))]
    pub fn settled(&mut self) {
        if let Some(n) = &mut self.0 {
            n.entered -= Duration::from_secs(1);
        }
    }
    pub fn show(&mut self, ctx: &Context, p: &Pal) {
        let Some(n) = &self.0 else { return };
        let left = n.expires.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.0 = None;
            return;
        }
        let ramp = Duration::from_secs_f32(Motion::Feedback.seconds());
        let alpha = if ctx.compositor() {
            ctx.request_repaint_after(if left > ramp { left - ramp } else { left });
            1.
        } else if noanim() {
            ctx.request_repaint_after(left);
            1.
        } else {
            let t = Motion::Feedback
                .elapsed(n.entered)
                .min(controls::motion::smooth(
                    left.as_secs_f32() / ramp.as_secs_f32(),
                ));
            if t < 1. {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(left.saturating_sub(ramp));
            }
            t
        };
        if alpha <= 0. {
            return;
        }
        let screen = ctx.screen_rect();
        let area = current_area(ctx).unwrap_or(screen);
        let w = (area.width() - 72.).clamp(48., 392.);
        let mut job = mioui::text::LayoutJob::simple(n.text.clone(), theme::ui(13.), p.text, w);
        job.wrap.max_rows = 3;
        let galley = ctx.fonts(|fonts| fonts.layout_job(job));
        let size = Vec2::new(galley.size().x + 56., (galley.size().y + 16.).max(38.));
        let y = ((screen.bottom() - 86.).min(area.bottom() - 8.) - size.y + 4. * (1. - alpha))
            .max(area.top() + 8.);
        let r = Rect::from_min_size(Pos2::new((area.center().x - size.x * 0.5).round(), y), size);
        let mut paint = ctx.layer_painter(mioui::LayerId::new(
            mioui::Order::Foreground,
            Id::new(("feedback", ctx.viewport_id())),
        ));
        if ctx.compositor() {
            let mut m = Motion::Feedback.transition(
                Id::new(("toast", n.entered)),
                Vec2::new(0., 4.),
                0.,
                0.988,
            );
            m.reverse = left <= ramp;
            paint = paint.with_transition(m);
        }
        paint.set_opacity(alpha);
        let surface = theme::mix(p.card, p.text, 0.035 * controls::surface_shade(p.card));
        let frame = controls::Elevation::Floating
            .frame(p, surface, ctx.pixels_per_point())
            .corner_radius(theme::PANEL_RADIUS);
        paint.add(frame.paint(r));
        let c = r.left_center() + Vec2::new(21., 0.);
        let (ic, fg) = if n.error {
            (Ic::Warn, p.err)
        } else {
            (Ic::Check, p.ok)
        };
        paint.circle_filled(c, 10., theme::mix(surface, fg, 0.11));
        icon(
            &paint,
            c,
            if n.error { 16. } else { 14. },
            ic,
            fg,
            1.6,
            surface,
        );
        paint.galley(
            r.left_center() + Vec2::new(40., -galley.size().y * 0.5),
            galley,
            p.text,
        );
    }
}
#[test]
fn repeated_feedback_keeps_its_entrance() {
    let mut slot = Toast::default();
    slot.post("已复制".into(), false);
    let first = slot.0.clone().unwrap();
    slot.post("已复制".into(), false);
    assert_eq!(slot.0.as_ref().unwrap().entered, first.entered);
    slot.post("读取失败".into(), true);
    assert!(slot.0.unwrap().error);
}
