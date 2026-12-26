//! Row tracks live in list coordinates, so scrolling and window motion are free.
//! Only opaque identities and visible geometry are retained, never row content.
use super::motion::{noanim, smooth, Motion};
use crate::{Id, Rect, Ui, Vec2};
use std::collections::HashMap;
use std::hash::Hash;

#[derive(Clone, Copy)]
struct Track {
    from: f32,
    to: usize,
    born: f64,
    insert: bool,
}
impl Track {
    fn sample(self, now: f64) -> Placement {
        let t = smooth((now - self.born) as f32 / Motion::Expand.seconds());
        Placement {
            offset: (self.from - self.to as f32) * (1. - t),
            fraction: if self.insert { t } else { 1. },
        }
    }
}
#[derive(Default, Clone)]
struct Tracks {
    pass: u64,
    count: usize,
    rows: HashMap<Id, Track>,
    active: bool,
    visible: Vec<(usize, Id)>,
}

#[derive(Clone, Copy)]
pub struct Placement {
    offset: f32,
    fraction: f32,
}
impl Placement {
    pub const STILL: Self = Self {
        offset: 0.,
        fraction: 1.,
    };
    pub fn rect(self, r: Rect) -> Rect {
        r.translate(Vec2::new(0., self.offset * r.height()))
    }
    pub fn apply(self, ui: &mut Ui, r: Rect) -> Rect {
        let row = self.rect(r);
        if self.fraction < 1. {
            ui.shrink_clip_rect(row.with_max_y(row.top() + row.height() * self.fraction));
            ui.multiply_opacity(self.fraction);
            if self.fraction < 0.5 {
                ui.disable();
            }
        }
        row
    }
}

/// Call once for the visible range. Rows entering through scrolling don't animate.
/// A replaced search result or directory uses a distinct group. Updates can be reversed.
pub fn flow<K: Hash>(
    ui: &Ui,
    group: impl Hash,
    count: usize,
    visible: impl Iterator<Item = (usize, K)>,
) -> Vec<Placement> {
    if noanim() {
        return visible.map(|_| Placement::STILL).collect();
    }
    let id = ui.id().with(("flow", ui.ctx().viewport_id(), group));
    let pass = ui.ctx().cumulative_pass_nr();
    let now = ui.input(|i| i.time);
    // Evaluate caller code before locking widget data. A virtual view only
    // tracks visible identities. Dropped directories cannot grow this store.
    let visible: Vec<_> = visible.map(|(i, k)| (i, Id::new(k))).collect();
    let mut moving = false;
    let result = ui.data_mut(|data| {
        let store = data
            .get_temp_mut_or_insert_with(Id::new("mioui-row-tracks"), HashMap::<Id, Tracks>::new);
        store.retain(|_, v| pass.saturating_sub(v.pass) <= 1);
        let previous = store.entry(id).or_default();
        previous.pass = pass;
        if !previous.active && count == previous.count && visible == previous.visible {
            return vec![Placement::STILL; visible.len()];
        }
        let mut rows = HashMap::with_capacity(visible.len());

        let mut before = None;
        let mut bottom = f32::NEG_INFINITY;
        let mut result = Vec::with_capacity(visible.len());
        for &(i, key) in &visible {
            let goal = i as f32;
            let track = match previous.rows.get(&key).copied() {
                Some(t) if t.to == i => t,
                Some(t) if count != previous.count => {
                    let old_y = t.to as f32 + t.sample(now).offset;
                    Track {
                        from: old_y.clamp(goal - 10., goal + 10.),
                        to: i,
                        born: now,
                        insert: false,
                    }
                }
                None if count > previous.count && !previous.rows.is_empty() && before.is_some() => {
                    Track {
                        from: before.unwrap_or(goal),
                        to: i,
                        born: now,
                        insert: true,
                    }
                }
                _ => Track {
                    from: goal,
                    to: i,
                    born: now - 1.,
                    insert: false,
                },
            };
            let mut pos = track.sample(now);
            // Honour the preceding row's actual bottom through rapid undo/reorder.
            let y = (goal + pos.offset).max(bottom);
            pos.offset = y - goal;
            bottom = y + pos.fraction;
            before = Some(bottom);
            moving |= pos.fraction < 1. || pos.offset.abs() > 0.001;
            rows.insert(key, track);
            result.push(pos);
        }
        *previous = Tracks {
            pass,
            count,
            active: moving,
            visible,
            rows,
        };
        result
    });
    if moving {
        ui.ctx().request_repaint();
    }
    result
}

#[test]
fn removed_rows_reflow_and_undo_without_scroll_drift() {
    let ctx = crate::Context::default();
    let draw = |time, items: &str| {
        let mut result = Vec::new();
        let _ = ctx.run(
            crate::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                crate::CentralPanel::default().show(ctx, |ui| {
                    result = flow(ui, "test", items.len(), items.chars().enumerate());
                });
            },
        );
        result
    };
    draw(0., "ABCD");
    let start = draw(0.03, "ACD");
    if !noanim() {
        assert_eq!(start[1].offset, 1.);
        let half = draw(0.12, "ACD");
        assert!((half[1].offset - 0.5).abs() < 0.01);
        let restore = draw(0.12, "ABCD");
        assert!((2. + restore[2].offset - 1.5).abs() < 0.01);
    }
    assert_eq!(draw(0.5, "ABCD")[2].offset, 0.);
}

#[test]
fn scrolling_and_returning_after_inactivity_do_not_animate_stale_rows() {
    use crate::{CentralPanel, Context};
    let ctx = Context::default();
    let draw = |time, count, first| {
        let mut positions = Vec::new();
        let _ = ctx.run(
            crate::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    positions = flow(ui, "virtual", count, (first..first + 3).map(|i| (i, i)));
                });
            },
        );
        assert_eq!(positions.len(), 3);
        assert!(positions.iter().all(|p| p.offset == 0. && p.fraction == 1.));
    };
    draw(0., 5000, 0);
    draw(0.01, 5000, 1);
    draw(0.02, 5000, 4400);
    draw(0.03, 5000, 4400);
    let _ = ctx.run(
        crate::RawInput {
            time: Some(0.04),
            ..Default::default()
        },
        |_| {},
    );
    // The old document is gone. A new, larger list should open fully visible.
    draw(0.05, 5001, 1000);
}
