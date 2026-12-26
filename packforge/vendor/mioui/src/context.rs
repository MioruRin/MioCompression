//! Each window owns one context. Applications may retain a clone to wake the UI thread.
use crate::*;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::{
        atomic::{AtomicU16, AtomicU64, Ordering},
        Arc, Mutex, RwLock, Weak,
    },
    time::{Duration, Instant},
};
#[derive(Default)]
pub struct Data(HashMap<(Id, TypeId), Box<dyn Any + Send + Sync>>);
impl Data {
    pub fn get_temp<T: Clone + 'static>(&self, id: Id) -> Option<T> {
        self.0
            .get(&(id, TypeId::of::<T>()))?
            .downcast_ref::<T>()
            .cloned()
    }
    pub fn insert_temp<T: Send + Sync + 'static>(&mut self, id: Id, v: T) {
        self.0.insert((id, TypeId::of::<T>()), Box::new(v));
    }
    pub fn remove_temp<T: 'static>(&mut self, id: Id) -> Option<T> {
        Some(
            *self
                .0
                .remove(&(id, TypeId::of::<T>()))?
                .downcast::<T>()
                .ok()?,
        )
    }
    pub fn remove<T: 'static>(&mut self, id: Id) {
        self.remove_temp::<T>(id);
    }
    pub fn get_temp_mut_or_insert_with<T: Send + Sync + 'static>(
        &mut self,
        id: Id,
        f: impl FnOnce() -> T,
    ) -> &mut T {
        self.0
            .entry((id, TypeId::of::<T>()))
            .or_insert_with(|| Box::new(f()))
            .downcast_mut()
            .expect("typed key")
    }
}
#[derive(Clone, Copy)]
struct Hit {
    id: Id,
    layer: LayerId,
    rect: Rect,
    clip: Rect,
    sense: Sense,
    flags: Signals,
}
#[derive(Default)]
pub struct Memory {
    focus: Option<Id>,
    last_focus: Option<Id>,
    popup: Option<Id>,
    filter: EventFilter,
    active: Option<Id>,
    previous: Vec<Hit>,
    hits: Vec<Hit>,
    modal: Option<LayerId>,
    next_modal: Option<LayerId>,
    pub(crate) scroll_target: Option<(Rect, Option<Align>)>,
}
impl Memory {
    pub fn has_focus(&self, id: Id) -> bool {
        self.focus == Some(id)
    }
    pub fn request_focus(&mut self, id: Id) {
        if !self.has_focus(id) {
            self.focus = Some(id);
            self.filter = Default::default()
        }
    }
    pub fn lost_focus(&self, id: Id) -> bool {
        self.last_focus == Some(id) && !self.has_focus(id)
    }
    pub fn surrender_focus(&mut self, id: Id) {
        if self.has_focus(id) {
            self.focus = None;
            self.filter = Default::default()
        }
    }
    pub fn stop_text_input(&mut self) {
        self.focus = None
    }
    pub fn set_focus_lock_filter(&mut self, id: Id, filter: EventFilter) {
        if self.has_focus(id) {
            self.filter = filter
        }
    }
    pub fn open_popup(&mut self, id: Id) {
        self.popup = Some(id)
    }
    pub fn close_popup(&mut self) {
        self.popup = None
    }
    pub fn is_popup_open(&self, id: Id) -> bool {
        self.popup == Some(id)
    }
    pub fn any_popup_open(&self) -> bool {
        self.popup.is_some()
    }
    pub fn toggle_popup(&mut self, id: Id) {
        if self.is_popup_open(id) {
            self.close_popup()
        } else {
            self.open_popup(id)
        }
    }
    pub fn modal(&mut self, l: LayerId) {
        self.next_modal = Some(l)
    }
    fn allowed(&self, l: LayerId) -> bool {
        self.modal.is_none_or(|m| l.order > m.order || l == m)
    }
    fn begin(&mut self, i: &InputState, touch: bool) {
        self.modal = self.next_modal.take();
        self.scroll_target = None;
        std::mem::swap(&mut self.hits, &mut self.previous);
        self.hits.clear();
        self.last_focus = self.focus;
        if self.focus.is_some()
            && !self
                .previous
                .iter()
                .any(|h| self.has_focus(h.id) && self.allowed(h.layer))
        {
            self.focus = None
        }
        let p = i.pointer;
        if i.events.iter().any(|e| matches!(e, Event::Activate(_))) {
            self.focus = None;
        }
        if p.pressed {
            let h = self
                .previous
                .iter()
                .filter(|h| {
                    h.flags.enabled
                        && self.allowed(h.layer)
                        && p.origin.is_some_and(|o| h.clip.contains(o))
                        && (h.sense.clickable || h.sense.draggable)
                })
                .max_by_key(|h| h.layer.order);
            self.active = h.map(|h| h.id);
            self.focus = self.focus.filter(|id| Some(*id) == self.active);
        } else if !p.down && !p.released {
            self.active = None
        }
        if i.key_pressed(Key::Tab) && !self.filter.tab {
            let ids: Vec<_> = self
                .previous
                .iter()
                .filter(|h| {
                    h.sense.focus
                        && h.flags.enabled
                        && (!touch || h.clip.is_positive())
                        && self.allowed(h.layer)
                })
                .map(|h| h.id)
                .collect();
            let n = ids.len();
            if n > 0 {
                let index = ids.iter().position(|id| Some(*id) == self.focus);
                self.request_focus(
                    ids[if i.modifiers.shift {
                        (index.unwrap_or(0) + n - 1) % n
                    } else {
                        index.map_or(0, |v| (v + 1) % n)
                    }],
                );
            }
        }
    }
}
struct Tween {
    seen: u64,
    start: f64,
    from: f32,
    to: f32,
    duration: f32,
}
impl Tween {
    fn at(&self, t: f64) -> f32 {
        if self.duration <= 0. || (t - self.start) as f32 >= self.duration {
            return self.to;
        }
        lerp(
            self.from..=self.to,
            ((t - self.start) as f32 / self.duration).clamp(0., 1.),
        )
    }
}
#[derive(Default)]
pub struct FullOutput {
    pub planes: Vec<render::Plane>,
    pub shapes: Vec<ClippedShape>,
    pub discard: bool,
    pub commands: Vec<ViewportCommand>,
    pub cursor: CursorIcon,
    pub copied_text: Option<String>,
    pub copy_id: Option<Id>,
    pub ime: Option<Rect>,
    pub semantics: Vec<(Id, Rect, WidgetInfo)>,
}
#[derive(Default)]
pub(crate) struct Child {
    pub context: Context,
    pub input: RawInput,
    pub output: Option<FullOutput>,
    pub can_retain: bool,
    pub retained: bool,
    pub builder: ViewportBuilder,
}
#[derive(Default)]
pub(crate) struct Schedule {
    pub wake: Option<Arc<dyn Fn() + Send + Sync>>,
    pub deadline: Option<Instant>,
    pub rendering: bool,
    pub invalidate_children: bool,
}
#[derive(Default)]
struct Textures(HashMap<TextureId, Weak<ColorImage>>);
#[derive(Default)]
pub(crate) struct State {
    pub compositor: std::sync::atomic::AtomicBool,
    pub copy_feedback: std::sync::atomic::AtomicBool,
    copy_report: Mutex<Option<(u64, Id, extensions::CopyResult)>>,
    input: RwLock<InputState>,
    pub schedule: Mutex<Schedule>,
    data: Mutex<Data>,
    memory: Mutex<Memory>,
    graphics: Mutex<Graphics>,
    pub icons: Mutex<crate::retain::Slots<design::icons::Geometry>>,
    pub objects: Mutex<crate::retain::Slots<()>>,
    style: RwLock<Arc<Style>>,
    fonts: RwLock<Fonts>,
    output: Mutex<FullOutput>,
    screen: Mutex<Rect>,
    available: Mutex<Rect>,
    rate: Arc<AtomicU16>,
    touch_target: Arc<AtomicU16>,
    pass: AtomicU64,
    id: ViewportId,
    animations: Mutex<HashMap<Id, Tween>>,
    textures: Arc<Mutex<Textures>>,
    pub children: Mutex<HashMap<ViewportId, Child>>,
    tip: Mutex<Option<(Id, f64, String)>>,
}
#[derive(Default, Clone)]
pub struct Context(pub(crate) Arc<State>);
impl Context {
    /// Minimum interactive height in logical points. Zero retains mouse input
    /// semantics. Touch interactions commit on tap or after gesture recognition.
    pub fn set_touch_target(&self, points: u16) {
        if self.0.touch_target.swap(points, Ordering::Relaxed) != points {
            self.request_repaint();
        }
    }
    pub fn touch_target(&self) -> f32 {
        f32::from(self.0.touch_target.load(Ordering::Relaxed))
    }
    pub fn compositor(&self) -> bool {
        self.0.compositor.load(std::sync::atomic::Ordering::Relaxed) && !motion::noanim()
    }
    pub fn run(&self, raw: RawInput, render: impl FnOnce(&Self)) -> FullOutput {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Update);
        {
            let mut s = self.0.schedule.lock().unwrap();
            s.rendering = true;
            s.deadline = None
        }
        let rect = raw
            .screen_rect
            .unwrap_or_else(|| Rect::from_min_size(Pos2::ZERO, vec2(10000., 10000.)));
        *self.0.screen.lock().unwrap() = rect;
        self.set_available(rect);
        let pass = self.0.pass.fetch_add(1, Ordering::Relaxed) + 1;
        // Long virtual lists issue IDs for every row visited. Keep recent transitions only.
        if pass.is_multiple_of(128) {
            self.0
                .animations
                .lock()
                .unwrap()
                .retain(|_, tween| pass.saturating_sub(tween.seen) <= 256);
        }
        let followup = raw.viewport.closing
            || raw.events.iter().any(|v| {
                matches!(
                    v,
                    Event::PointerButton { .. }
                        | Event::Activate(_)
                        | Event::Key { pressed: true, .. }
                        | Event::Text(_)
                        | Event::Paste(_)
                        | Event::Cut
                )
            });
        self.0.input.write().unwrap().begin(raw);
        if followup {
            self.request_repaint()
        }
        let touch = cfg!(feature = "mobile") && self.touch_target() > 0.;
        self.input(|i| self.memory_mut(|m| m.begin(i, touch)));
        if let Some(tip) = self.0.tip.lock().unwrap().as_mut() {
            tip.2.clear()
        }
        render(self);
        // System Back may be the last event. Commit the change of modal owner on the next pass.
        if touch && self.memory(|m| m.modal != m.next_modal) {
            self.request_repaint();
        }
        self.draw_tip();
        // Discard transient text (including password and IME events) after dispatch.
        self.input_mut(|i| {
            i.raw.events.clear();
            i.events.clear()
        });
        let mut output = std::mem::take(&mut *self.0.output.lock().unwrap());
        output.shapes = self.graphics_mut(|g| g.take(&mut output.planes));
        self.0.schedule.lock().unwrap().rendering = false;
        output
    }
    /// Keep a previously submitted, unchanged child surface. The host must
    /// still call show_viewport_immediate when this returns false, or when
    /// application content, styling, window commands or side effects changed.
    /// Input, restoration, font replacement and due deadlines always win.
    pub fn retain_viewport(&self, id: ViewportId) -> bool {
        let mut children = self.0.children.lock().unwrap();
        let Some(child) = children.get_mut(&id) else {
            return false;
        };
        let c = &child.context;
        if !child.can_retain
            || child.output.is_some()
            || !c
                .0
                .fonts
                .read()
                .unwrap()
                .same_book(&self.0.fonts.read().unwrap())
        {
            return false;
        }
        let due = c.0.schedule.lock().unwrap().deadline;
        if let Some(t) = due {
            let delay = t.saturating_duration_since(Instant::now());
            if delay.is_zero() {
                return false;
            }
            self.request_repaint_after(delay);
        }
        child.retained = true;
        true
    }

    pub fn show_viewport_immediate<T>(
        &self,
        id: ViewportId,
        builder: ViewportBuilder,
        draw: impl FnOnce(&Self, ViewportId) -> T,
    ) -> T {
        let mut children = self.0.children.lock().unwrap();
        let child = children.entry(id).or_insert_with(|| Child {
            context: Self(Arc::new(State {
                id,
                rate: self.0.rate.clone(),
                touch_target: self.0.touch_target.clone(),
                textures: self.0.textures.clone(),
                ..Default::default()
            })),
            ..Default::default()
        });
        child.retained = false;
        child.builder = builder;
        let c = &child.context;
        {
            // Forward an asynchronous child deadline even when the root has
            // already scheduled a later timer. Never form a reference cycle.
            let mut schedule = c.0.schedule.lock().unwrap();
            if schedule.wake.is_none() {
                let parent = Arc::downgrade(&self.0);
                let child = Arc::downgrade(&c.0);
                schedule.wake = Some(Arc::new(move || {
                    if let (Some(root), Some(child)) = (parent.upgrade(), child.upgrade()) {
                        let time = child.schedule.lock().unwrap().deadline;
                        if let Some(t) = time {
                            Context(root)
                                .request_repaint_after(t.saturating_duration_since(Instant::now()))
                        }
                    }
                }));
            }
        }
        c.set_style(self.style());
        c.0.fonts
            .write()
            .unwrap()
            .inherit(&self.0.fonts.read().unwrap());
        let mut raw = std::mem::take(&mut child.input);
        raw.time = Some(self.input(|i| i.time));
        raw.screen_rect.get_or_insert_with(|| {
            Rect::from_min_size(
                Pos2::ZERO,
                child.builder.inner_size.unwrap_or(vec2(500., 400.)),
            )
        });
        let mut ret = None;
        child.output = Some(c.run(raw, |ctx| ret = Some(draw(ctx, id))));
        if let Some(t) = c.0.schedule.lock().unwrap().deadline {
            self.request_repaint_after(t.saturating_duration_since(Instant::now()))
        }
        ret.unwrap()
    }
    pub fn viewport_id(&self) -> ViewportId {
        self.0.id
    }
    pub fn cumulative_pass_nr(&self) -> u64 {
        self.0.pass.load(Ordering::Relaxed)
    }
    pub fn input<T>(&self, f: impl FnOnce(&InputState) -> T) -> T {
        f(&self.0.input.read().unwrap())
    }
    pub fn input_mut<T>(&self, f: impl FnOnce(&mut InputState) -> T) -> T {
        f(&mut self.0.input.write().unwrap())
    }
    pub fn data<T>(&self, f: impl FnOnce(&Data) -> T) -> T {
        f(&self.0.data.lock().unwrap())
    }
    pub fn data_mut<T>(&self, f: impl FnOnce(&mut Data) -> T) -> T {
        f(&mut self.0.data.lock().unwrap())
    }
    pub fn memory<T>(&self, f: impl FnOnce(&Memory) -> T) -> T {
        f(&self.0.memory.lock().unwrap())
    }
    pub fn memory_mut<T>(&self, f: impl FnOnce(&mut Memory) -> T) -> T {
        f(&mut self.0.memory.lock().unwrap())
    }
    pub fn graphics<T>(&self, f: impl FnOnce(&Graphics) -> T) -> T {
        f(&self.0.graphics.lock().unwrap())
    }
    pub(crate) fn graphics_mut<T>(&self, f: impl FnOnce(&mut Graphics) -> T) -> T {
        f(&mut self.0.graphics.lock().unwrap())
    }
    pub fn fonts<T>(&self, f: impl FnOnce(&Fonts) -> T) -> T {
        f(&self.0.fonts.read().unwrap())
    }
    pub fn set_fonts(&self, defs: FontDefinitions) {
        self.0.fonts.write().unwrap().install(defs)
    }
    pub fn set_pixels_per_point(&self, dpi: f32) {
        self.0.fonts.write().unwrap().dpi = dpi.max(0.1)
    }
    pub fn pixels_per_point(&self) -> f32 {
        let d = self.fonts(|f| f.dpi);
        if d == 0. {
            1.
        } else {
            d
        }
    }
    pub fn style(&self) -> Arc<Style> {
        self.0.style.read().unwrap().clone()
    }
    pub fn set_style(&self, s: impl Into<Arc<Style>>) {
        *self.0.style.write().unwrap() = s.into()
    }
    pub fn style_mut(&self, f: impl FnOnce(&mut Style)) {
        f(Arc::make_mut(&mut *self.0.style.write().unwrap()))
    }
    pub fn set_visuals(&self, v: Visuals) {
        self.style_mut(|s| s.visuals = v)
    }
    pub fn system_theme(&self) -> Option<Theme> {
        self.input(|i| i.raw.system_theme)
    }
    pub fn screen_rect(&self) -> Rect {
        *self.0.screen.lock().unwrap()
    }
    pub fn available_rect(&self) -> Rect {
        *self.0.available.lock().unwrap()
    }
    pub(crate) fn set_available(&self, r: Rect) {
        *self.0.available.lock().unwrap() = r
    }
    pub fn layer_painter(&self, l: LayerId) -> Painter {
        Painter::new(self.clone(), l, self.screen_rect())
    }
    /// Shared by the root and its child viewports. Changing the cap wakes the
    /// host once. It never starts a perpetual animation loop.
    pub fn set_frame_rate(&self, rate: FrameRate) {
        if self.0.rate.swap(rate.hz(), Ordering::Relaxed) != rate.hz() {
            self.request_repaint();
        }
    }
    pub fn frame_rate(&self) -> FrameRate {
        FrameRate::from_hz(self.0.rate.load(Ordering::Relaxed))
    }
    /// Next frame requested during the last pass. None lets a native host sleep.
    pub fn repaint_delay(&self) -> Option<Duration> {
        self.0
            .schedule
            .lock()
            .unwrap()
            .deadline
            .map(|t| t.saturating_duration_since(Instant::now()))
    }
    pub fn request_repaint(&self) {
        self.request_repaint_after(Duration::ZERO)
    }
    pub fn request_repaint_of(&self, id: ViewportId) {
        // A caller can explicitly invalidate a child from outside its render
        // closure. Do not lock children here: a closure may still be running.
        if id != self.0.id && id != ViewportId::ROOT {
            self.0.schedule.lock().unwrap().invalidate_children = true;
        }
        self.request_repaint()
    }
    pub fn request_repaint_after(&self, d: Duration) {
        let mut s = self.0.schedule.lock().unwrap();
        let Some(t) = Instant::now().checked_add(d) else {
            return;
        };
        if s.deadline.is_none_or(|v| t < v) {
            s.deadline = Some(t);
            if !s.rendering {
                if let Some(wake) = s.wake.clone() {
                    drop(s);
                    wake()
                }
            }
        }
    }
    pub fn set_cursor_icon(&self, c: CursorIcon) {
        self.0.output.lock().unwrap().cursor = c
    }
    pub fn send_viewport_cmd(&self, cmd: ViewportCommand) {
        self.0.output.lock().unwrap().commands.push(cmd)
    }
    pub fn copy_text(&self, s: String) {
        self.queue_copy(None, s)
    }
    /// Request feedback for the next pass. As with copy_text, the last write in a pass wins.
    pub fn request_copy(&self, id: Id, text: String) {
        self.queue_copy(Some(id), text)
    }
    fn queue_copy(&self, id: Option<Id>, text: String) {
        let mut out = self.0.output.lock().unwrap();
        out.copy_id = id;
        out.copied_text = Some(text);
    }
    /// A host that implements feedback must report every tracked write, including failures.
    pub fn enable_copy_feedback(&self, enabled: bool) {
        self.0.copy_feedback.store(enabled, Ordering::Relaxed)
    }
    pub fn report_copy(&self, id: Id, result: extensions::CopyResult) {
        *self.0.copy_report.lock().unwrap() = Some((self.cumulative_pass_nr() + 1, id, result));
        self.request_repaint();
    }
    /// Only the originating widget can consume this receipt on the following pass.
    pub fn take_copy_result(&self, id: Id) -> Option<extensions::CopyResult> {
        let mut last = self.0.copy_report.lock().unwrap();
        let (pass, key, result) = (*last)?;
        if pass == self.cumulative_pass_nr() && id == key {
            *last = None;
            Some(result)
        } else {
            None
        }
    }
    pub(crate) fn ime(&self, r: Rect) {
        self.0.output.lock().unwrap().ime = Some(r)
    }
    pub(crate) fn semantics(&self, id: Id, r: Rect, info: WidgetInfo) {
        self.0.output.lock().unwrap().semantics.push((id, r, info))
    }
    pub fn pointer_latest_pos(&self) -> Option<Pos2> {
        self.input(|i| i.pointer.position)
    }
    pub fn wants_keyboard_input(&self) -> bool {
        self.memory(|m| m.focus.is_some())
    }
    pub fn load_texture(
        &self,
        _name: impl Into<String>,
        pixels: ColorImage,
        _opts: TextureOptions,
    ) -> TextureHandle {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = TextureId(NEXT.fetch_add(1, Ordering::Relaxed));
        let pixels = Arc::new(pixels);
        let mut t = self.0.textures.lock().unwrap();
        t.0.retain(|_, v| v.strong_count() > 0);
        t.0.insert(id, Arc::downgrade(&pixels));
        TextureHandle { id, pixels }
    }
    pub(crate) fn texture(&self, id: TextureId) -> Option<Arc<ColorImage>> {
        self.0.textures.lock().unwrap().0.get(&id)?.upgrade()
    }
    pub fn clear_animations(&self) {
        self.0.animations.lock().unwrap().clear()
    }
    pub fn animate_bool_with_time(&self, id: Id, v: bool, duration: f32) -> f32 {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Animation);
        let now = self.input(|i| i.time);
        let target = f32::from(v);
        let mut all = self.0.animations.lock().unwrap();
        let seen = self.cumulative_pass_nr();
        let a = all.entry(id).or_insert(Tween {
            seen,
            start: now,
            from: target,
            to: target,
            duration,
        });
        a.seen = seen;
        // Idle time before a state change must not skip the transition.
        let elapsed = (now - a.start).max(0.) as f32;
        let dt = if target != a.to {
            elapsed.min(1. / 30.)
        } else {
            elapsed
        };
        let step = (dt / duration.max(0.001)).clamp(0., 1.);
        a.start = now;
        a.from = if duration <= 0. || step >= (target - a.from).abs() {
            target
        } else {
            a.from + (target - a.from).clamp(-step, step)
        };
        a.to = target;
        if a.from != target {
            self.request_repaint()
        }
        a.from
    }
    pub fn animate_value_with_time(&self, id: Id, v: f32, duration: f32) -> f32 {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Animation);
        let now = self.input(|i| i.time);
        let mut all = self.0.animations.lock().unwrap();
        let seen = self.cumulative_pass_nr();
        let a = all.entry(id).or_insert(Tween {
            seen,
            start: now,
            from: v,
            to: v,
            duration,
        });
        a.seen = seen;
        if a.to != v || duration == 0. {
            *a = Tween {
                seen,
                start: now,
                from: a.at(now),
                to: v,
                duration,
            }
        }
        let shown = a.at(now);
        if shown != v {
            self.request_repaint()
        }
        shown
    }
    pub(crate) fn scroll_to(&self, r: Rect, a: Option<Align>) {
        self.memory_mut(|m| m.scroll_target = Some((r, a)))
    }
    fn response(&self, h: Hit) -> Response {
        Response {
            ctx: self.clone(),
            id: h.id,
            layer_id: h.layer,
            rect: h.rect,
            interact_rect: h.clip,
            flags: h.flags,
        }
    }
    pub fn read_response(&self, id: Id) -> Option<Response> {
        let p = self.input(|i| i.pointer);
        self.memory(|m| {
            if let Some(h) = m.hits.iter().find(|h| h.id == id) {
                return Some(self.response(*h));
            }
            let mut h = *m.previous.iter().find(|h| h.id == id)?;
            let active = m.active == Some(id);
            h.flags.drag = active && p.down && p.dragged;
            h.flags.stop = active && p.released && p.dragged;
            h.flags.start = active && p.started;
            h.flags.double = active && p.double && p.any_click();
            h.flags.active = active && p.down;
            Some(self.response(h))
        })
    }
    pub(crate) fn hit(
        &self,
        layer: LayerId,
        id: Id,
        rect: Rect,
        clip: Rect,
        sense: Sense,
        enabled: bool,
    ) -> Response {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Hit);
        let (p, enter, activate) = self.input(|i| {
            (
                i.pointer,
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Space),
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::Activate(key) if *key==id)),
            )
        });
        self.memory_mut(|m| {
            let enabled = enabled && m.allowed(layer);
            let hover = enabled
                && p.position.is_some_and(|pt| {
                    clip.contains(pt)
                        && !m
                            .previous
                            .iter()
                            .any(|h| h.layer.order > layer.order && h.clip.contains(pt))
                });
            if p.pressed && m.active.is_none() && hover && (sense.clickable || sense.draggable) {
                m.active = Some(id);
            }
            let active = enabled && m.active == Some(id);
            let click = active && hover && p.any_click() && sense.clickable;
            let drag = active && sense.draggable && (p.dragged || !sense.clickable);
            let flags = Signals {
                enabled,
                hover,
                active: active && p.down,
                click: (click && p.button == PointerButton::Primary)
                    || (activate && enabled && sense.clickable && clip.is_positive())
                    || (enabled
                        && sense.clickable
                        && enter
                        && m.has_focus(id)
                        && !m.any_popup_open()),
                middle: click && p.button == PointerButton::Middle,
                secondary: click && p.button == PointerButton::Secondary,
                double: click && p.double,
                drag: drag && p.down,
                start: drag
                    && if sense.clickable {
                        p.started
                    } else {
                        p.pressed
                    },
                stop: drag && p.released,
                button: p.button,
                changed: false,
            };
            let h = Hit {
                id,
                layer,
                rect,
                clip,
                sense,
                flags,
            };
            m.hits.push(h);
            self.response(h)
        })
    }
    pub(crate) fn tooltip(&self, id: Id, s: String) {
        let now = self.input(|i| i.time);
        let mut t = self.0.tip.lock().unwrap();
        let start = t.as_ref().filter(|v| v.0 == id).map_or(now, |v| v.1);
        *t = Some((id, start, s))
    }
    fn draw_tip(&self) {
        let mut t = self.0.tip.lock().unwrap();
        let Some((_, start, text)) = &*t else { return };
        if text.is_empty() {
            *t = None;
            return;
        }
        let elapsed = self.input(|i| i.time) - start;
        if elapsed < 0.5 {
            self.request_repaint_after(Duration::from_secs_f64(0.5 - elapsed));
            return;
        }
        let Some(pt) = self.pointer_latest_pos() else {
            return;
        };
        let painter = self.layer_painter(LayerId::new(Order::Tooltip, Id::NULL));
        let v = &self.style().visuals;
        let g = self.fonts(|f| {
            f.layout_job(text::LayoutJob::simple(
                text.clone(),
                FontId::proportional(12.),
                v.text_color(),
                320.,
            ))
        });
        let size = g.size() + vec2(16., 12.);
        let pos = (pt + vec2(8., 20.)).min(self.screen_rect().max - size);
        let r = Rect::from_min_size(pos, size);
        painter.rect_filled(r, 5, v.window_fill);
        painter.rect_stroke(r, 5, v.window_stroke, StrokeKind::Inside);
        painter.galley(pos + vec2(8., 6.), g, v.text_color())
    }
}

impl Context {
    pub fn is_being_dragged(&self, id: Id) -> bool {
        self.memory(|m| m.active == Some(id)) && self.input(|i| i.pointer.dragged && i.pointer.down)
    }
    pub fn request_discard(&self, _reason: &str) {
        self.0.output.lock().unwrap().discard = true;
        self.request_repaint()
    }
}

#[cfg(test)]
mod retention {
    use super::*;
    #[test]
    fn unseen_rows_expire_but_visible_transitions_survive() {
        let ctx = Context::default();
        for n in 0..512 {
            ctx.run(RawInput::default(), |c| {
                c.animate_bool_with_time(Id::new(n), false, 0.1);
                c.animate_value_with_time(Id::new("active"), 1., 0.1);
            });
        }
        let rows = ctx.0.animations.lock().unwrap();
        assert!(!rows.contains_key(&Id::new(0)));
        assert!(rows.contains_key(&Id::new("active")));
        assert!(rows.len() < 270);
    }
}

#[test]
fn child_wake_advances_parent_deadline_and_shares_rate() {
    let root = Context::default();
    let child = root.show_viewport_immediate(
        ViewportId::from_hash_of("test child"),
        ViewportBuilder::default(),
        |c, _| c.clone(),
    );
    root.set_frame_rate(FrameRate::from_hz(120));
    assert_eq!(child.frame_rate().hz(), 120);
    root.0.schedule.lock().unwrap().deadline = None;
    root.request_repaint_after(Duration::from_secs(10));
    let later = root.0.schedule.lock().unwrap().deadline.unwrap();
    child.request_repaint();
    assert!(root.0.schedule.lock().unwrap().deadline.unwrap() < later);
}

#[test]
fn fractional_endpoint_stops_requesting_updates() {
    let ctx = Context::default();
    for (time, target) in [(0., 1000.), (1., 0.1), (2., 0.1)] {
        ctx.run(
            RawInput {
                time: Some(time),
                ..Default::default()
            },
            |c| {
                let x = c.animate_value_with_time(Id::new("offset"), target, 0.25);
                if time == 2. {
                    assert_eq!(x, target);
                }
            },
        );
        assert_eq!(
            ctx.0.schedule.lock().unwrap().deadline.is_some(),
            time == 1.
        );
    }
}

#[test]
fn retained_child_respects_input_fonts_and_timers() {
    let root = Context::default();
    let id = ViewportId::from_hash_of("retained");
    assert!(!root.retain_viewport(id));
    let draw = || root.show_viewport_immediate(id, ViewportBuilder::default(), |c, _| c.clone());
    let child = draw();
    assert!(!root.retain_viewport(id));
    {
        let mut children = root.0.children.lock().unwrap();
        let view = children.get_mut(&id).unwrap();
        view.output.take();
        view.can_retain = true;
    }
    child.request_repaint_after(Duration::from_secs(20));
    root.0.schedule.lock().unwrap().deadline = None;
    assert!(root.retain_viewport(id));
    assert!(root.0.schedule.lock().unwrap().deadline.is_some());
    child.request_repaint();
    assert!(!root.retain_viewport(id));
    draw();
    let mut children = root.0.children.lock().unwrap();
    let view = children.get_mut(&id).unwrap();
    assert!(!view.retained);
    view.output.take();
    view.can_retain = false;
    drop(children);
    assert!(!root.retain_viewport(id));
    root.0
        .children
        .lock()
        .unwrap()
        .get_mut(&id)
        .unwrap()
        .can_retain = true;
    root.set_fonts(FontDefinitions::default());
    assert!(!root.retain_viewport(id));
}
