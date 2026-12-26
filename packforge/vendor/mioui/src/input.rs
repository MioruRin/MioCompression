use crate::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::Arc,
};
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct Id(u64);
impl Id {
    pub const NULL: Self = Self(0);
    pub fn new(key: impl Hash) -> Self {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        Self(h.finish())
    }
    pub fn with(self, key: impl Hash) -> Self {
        Self::new((self, key))
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct ViewportId(pub Id);
impl ViewportId {
    pub const ROOT: Self = Self(Id::NULL);
    pub fn from_hash_of(v: impl Hash) -> Self {
        Self(Id::new(v))
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}
#[derive(Clone, Debug)]
pub struct IconData {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
#[derive(Default, Clone)]
pub struct ViewportBuilder {
    pub title: Option<String>,
    pub app_id: Option<String>,
    pub icon: Option<Arc<IconData>>,
    pub inner_size: Option<Vec2>,
    pub min_inner_size: Option<Vec2>,
    pub position: Option<Pos2>,
    pub decorations: Option<bool>,
    pub resizable: Option<bool>,
    pub transparent: Option<bool>,
}
macro_rules! attr {
    ($name:ident,$field:ident,$ty:ty) => {
        pub fn $name(mut self, v: impl Into<$ty>) -> Self {
            self.$field = Some(v.into());
            self
        }
    };
}
impl ViewportBuilder {
    attr!(with_title, title, String);
    attr!(with_app_id, app_id, String);
    attr!(with_icon, icon, Arc<IconData>);
    attr!(with_inner_size, inner_size, Vec2);
    attr!(with_min_inner_size, min_inner_size, Vec2);
    attr!(with_position, position, Pos2);
    attr!(with_decorations, decorations, bool);
    attr!(with_resizable, resizable, bool);
    attr!(with_transparent, transparent, bool);
}
pub mod viewport {
    #[derive(Clone, Copy, Debug)]
    pub enum ResizeDirection {
        North,
        South,
        East,
        West,
        NorthEast,
        NorthWest,
        SouthEast,
        SouthWest,
    }
}
#[derive(Clone, Debug)]
pub enum ViewportCommand {
    StartDrag,
    BeginResize(viewport::ResizeDirection),
    Close,
    CancelClose,
    Focus,
    Minimized(bool),
    Maximized(bool),
    Title(String),
    Screenshot(()),
}
#[derive(Clone, Debug, Default)]
pub struct ViewportInfo {
    pub inner_rect: Option<Rect>,
    pub outer_rect: Option<Rect>,
    pub monitor_size: Option<Vec2>,
    pub refresh_millihertz: Option<u32>,
    pub system_changed: bool,
    pub maximized: Option<bool>,
    pub closing: bool,
}
impl ViewportInfo {
    pub fn close_requested(&self) -> bool {
        self.closing
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum CursorIcon {
    #[default]
    Default,
    Crosshair,
    Grab,
    Grabbing,
    PointingHand,
    ResizeEast,
    ResizeHorizontal,
    ResizeSouth,
    ResizeSouthEast,
    ResizeSouthWest,
    ResizeVertical,
    ResizeWest,
    Text,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub mac_cmd: bool,
    pub command: bool,
}
impl Modifiers {
    pub const NONE: Self = Self {
        alt: false,
        ctrl: false,
        shift: false,
        mac_cmd: false,
        command: false,
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    A,
    C,
    F,
    O,
    V,
    X,
    Y,
    Z,
    ArrowDown,
    ArrowLeft,
    ArrowUp,
    ArrowRight,
    Backspace,
    Delete,
    End,
    Enter,
    Escape,
    F2,
    F5,
    Home,
    Tab,
    Space,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseWheelUnit {
    Point,
    Line,
    Page,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    #[default]
    Primary,
    Secondary,
    Middle,
}
#[derive(Clone)]
pub enum Event {
    Key {
        key: Key,
        physical_key: Option<Key>,
        pressed: bool,
        repeat: bool,
        modifiers: Modifiers,
    },
    PointerMoved(Pos2),
    PointerGone,
    /// Native gesture interception or loss of the active contact. Never click.
    PointerCancelled,
    /// A native accessibility action addresses a widget, independent of position.
    Activate(Id),
    PointerButton {
        pos: Pos2,
        pressed: bool,
        button: PointerButton,
        modifiers: Modifiers,
    },
    MouseWheel {
        unit: MouseWheelUnit,
        delta: Vec2,
        modifiers: Modifiers,
    },
    Text(String),
    Preedit(String),
    Copy,
    Cut,
    Paste(String),
    Screenshot {
        image: Arc<ColorImage>,
    },
}
#[derive(Default, Clone)]
pub struct DroppedFile {
    pub path: Option<PathBuf>,
}
#[derive(Default, Clone)]
pub struct RawInput {
    pub time: Option<f64>,
    pub screen_rect: Option<Rect>,
    pub events: Vec<Event>,
    pub modifiers: Modifiers,
    pub viewport: ViewportInfo,
    pub hovered_files: Vec<DroppedFile>,
    pub dropped_files: Vec<DroppedFile>,
    pub system_theme: Option<Theme>,
}
#[derive(Default, Clone, Copy)]
pub struct Pointer {
    pub(crate) position: Option<Pos2>,
    pub(crate) origin: Option<Pos2>,
    pub(crate) button: PointerButton,
    pub(crate) down: bool,
    pub(crate) pressed: bool,
    pub(crate) released: bool,
    pub(crate) dragged: bool,
    pub(crate) started: bool,
    pub(crate) double: bool,
    delta: Vec2,
    last: Option<(f64, Pos2, PointerButton)>,
}
impl Pointer {
    pub fn hover_pos(&self) -> Option<Pos2> {
        self.position
    }
    pub fn press_origin(&self) -> Option<Pos2> {
        self.origin
    }
    pub fn any_click(&self) -> bool {
        self.released && !self.dragged
    }
    pub fn any_released(&self) -> bool {
        self.released
    }
    /// True for the full primary gesture, including frames without motion events.
    pub fn primary_down(&self) -> bool {
        self.down && self.button == PointerButton::Primary
    }
    pub fn primary_pressed(&self) -> bool {
        self.pressed && self.button == PointerButton::Primary
    }
    pub fn delta(&self) -> Vec2 {
        self.delta
    }
}
#[derive(Default)]
pub struct InputState {
    pub time: f64,
    pub raw: RawInput,
    pub events: Vec<Event>,
    pub modifiers: Modifiers,
    pub pointer: Pointer,
    pub smooth_scroll_delta: Vec2,
}
impl InputState {
    pub fn viewport(&self) -> &ViewportInfo {
        &self.raw.viewport
    }
    pub fn key_pressed(&self, k: Key) -> bool {
        self.events
            .iter()
            .any(|event| matches!(event,Event::Key{key,pressed:true,..} if *key==k))
    }
    pub fn num_presses(&self, k: Key) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e,Event::Key{key,pressed:true,..}if *key==k))
            .count()
    }
    pub fn consume_key(&mut self, m: Modifiers, k: Key) -> bool {
        let old = self.events.len();
        self.events.retain(|e| !matches!(e,Event::Key{key,pressed:true,modifiers:a,..}if *key==k&&a.alt==m.alt&&a.shift==m.shift&&(a.ctrl||a.command)==(m.ctrl||m.command)));
        old != self.events.len()
    }
    pub(crate) fn begin(&mut self, raw: RawInput) {
        self.time = raw.time.unwrap_or(self.time + 1. / 60.);
        self.events = raw.events.clone();
        self.modifiers = raw.modifiers;
        self.smooth_scroll_delta = Vec2::ZERO;
        let p = &mut self.pointer;
        let previous = p.position;
        p.pressed = false;
        p.released = false;
        p.double = false;
        p.started = false;
        if !p.down {
            p.origin = None;
            p.dragged = false
        }
        for e in &self.events {
            match e {
                Event::PointerCancelled => *p = Pointer::default(),
                Event::PointerGone => p.position = None,
                Event::PointerMoved(pos) => {
                    p.position = Some(*pos);
                    if p.down && !p.dragged && p.origin.is_some_and(|o| o.distance(*pos) > 4.) {
                        p.dragged = true;
                        p.started = true
                    }
                }
                Event::PointerButton {
                    pos,
                    pressed,
                    button,
                    modifiers,
                } => {
                    self.modifiers = *modifiers;
                    p.position = Some(*pos);
                    p.button = *button;
                    p.down = *pressed;
                    if *pressed {
                        p.origin = Some(*pos);
                        p.pressed = true;
                        p.dragged = false
                    } else {
                        p.released = true;
                        if !p.dragged {
                            p.double = p.last.is_some_and(|(t, pt, b)| {
                                self.time - t < 0.4 && b == *button && pt.distance(*pos) < 5.
                            });
                            p.last = if p.double {
                                None
                            } else {
                                Some((self.time, *pos, *button))
                            }
                        }
                    }
                }
                Event::MouseWheel { unit, delta, .. } => {
                    self.smooth_scroll_delta += *delta
                        * match unit {
                            MouseWheelUnit::Line => 34.,
                            MouseWheelUnit::Point => 1.,
                            MouseWheelUnit::Page => 400.,
                        }
                }
                Event::Key { modifiers, .. } => self.modifiers = *modifiers,
                _ => (),
            }
        }
        p.delta = p
            .position
            .zip(previous)
            .map(|(a, b)| a - b)
            .unwrap_or_default();
        self.raw = raw;
    }
}
#[derive(Default, Clone, Copy)]
pub struct EventFilter {
    pub horizontal_arrows: bool,
    pub vertical_arrows: bool,
    pub tab: bool,
    pub escape: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Sense {
    pub(crate) clickable: bool,
    pub(crate) draggable: bool,
    pub(crate) focus: bool,
}
impl Sense {
    pub fn hover() -> Self {
        Self::default()
    }
    pub fn pointer_click() -> Self {
        Self {
            clickable: true,
            ..Default::default()
        }
    }
    pub fn click() -> Self {
        Self {
            clickable: true,
            focus: true,
            ..Self::default()
        }
    }
    pub fn drag() -> Self {
        Self {
            draggable: true,
            ..Self::default()
        }
    }
    pub fn click_and_drag() -> Self {
        Self {
            draggable: true,
            ..Self::click()
        }
    }
    pub fn focusable_noninteractive() -> Self {
        Self {
            focus: true,
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum WidgetType {
    Button,
    Checkbox,
    ComboBox,
    RadioButton,
    SelectableLabel,
    Slider,
    TextInput,
}
#[derive(Clone, Debug)]
pub struct WidgetInfo {
    pub kind: WidgetType,
    pub enabled: bool,
    pub label: String,
    pub selected: Option<bool>,
    pub value: Option<f64>,
}
impl WidgetInfo {
    pub fn labeled(kind: WidgetType, enabled: bool, label: impl ToString) -> Self {
        Self {
            kind,
            enabled,
            label: label.to_string(),
            selected: None,
            value: None,
        }
    }
    pub fn selected(kind: WidgetType, enabled: bool, v: bool, label: impl ToString) -> Self {
        Self {
            selected: Some(v),
            ..Self::labeled(kind, enabled, label)
        }
    }
    pub fn slider(enabled: bool, v: f64, label: impl ToString) -> Self {
        Self {
            value: Some(v),
            ..Self::labeled(WidgetType::Slider, enabled, label)
        }
    }
}
#[derive(Default, Clone, Copy)]
pub(crate) struct Signals {
    pub hover: bool,
    pub active: bool,
    pub click: bool,
    pub secondary: bool,
    pub middle: bool,
    pub double: bool,
    pub drag: bool,
    pub start: bool,
    pub stop: bool,
    pub changed: bool,
    pub enabled: bool,
    pub button: PointerButton,
}
#[derive(Clone)]
pub struct Response {
    pub ctx: Context,
    pub id: Id,
    pub rect: Rect,
    pub interact_rect: Rect,
    pub layer_id: LayerId,
    pub(crate) flags: Signals,
}
impl Response {
    pub fn clicked(&self) -> bool {
        self.flags.click
    }
    pub fn secondary_clicked(&self) -> bool {
        self.flags.secondary
    }
    pub fn double_clicked(&self) -> bool {
        self.flags.double
    }
    pub fn hovered(&self) -> bool {
        self.flags.hover
    }
    pub fn enabled(&self) -> bool {
        self.flags.enabled
    }
    pub fn is_pointer_button_down_on(&self) -> bool {
        self.flags.active
    }
    pub fn dragged(&self) -> bool {
        self.flags.drag
    }
    pub fn drag_started(&self) -> bool {
        self.flags.start
    }
    pub fn drag_started_by(&self, b: PointerButton) -> bool {
        self.flags.start && self.flags.button == b
    }
    pub fn drag_stopped(&self) -> bool {
        self.flags.stop
    }
    pub fn changed(&self) -> bool {
        self.flags.changed
    }
    pub fn mark_changed(&mut self) {
        self.flags.changed = true
    }
    pub fn has_focus(&self) -> bool {
        self.ctx.memory(|m| m.has_focus(self.id))
    }
    pub fn lost_focus(&self) -> bool {
        self.ctx.memory(|m| m.lost_focus(self.id))
    }
    pub fn request_focus(&self) {
        self.ctx.memory_mut(|m| m.request_focus(self.id))
    }
    pub fn interact_pointer_pos(&self) -> Option<Pos2> {
        self.ctx.pointer_latest_pos().filter(|_| {
            (self.flags.active && self.ctx.touch_target() == 0.)
                || self.clicked()
                || self.drag_stopped()
                || self.dragged()
        })
    }
    pub fn on_hover_cursor(self, c: CursorIcon) -> Self {
        if self.hovered() {
            self.ctx.set_cursor_icon(c)
        }
        self
    }
    pub fn on_hover_text(self, s: impl ToString) -> Self {
        if self.hovered() && self.ctx.touch_target() == 0. {
            self.ctx.tooltip(self.id, s.to_string())
        }
        self
    }
    pub fn widget_info(&self, info: impl FnOnce() -> WidgetInfo) {
        if self.interact_rect.is_positive() {
            self.ctx.semantics(self.id, self.interact_rect, info())
        }
    }
    pub fn scroll_to_me(&self, align: Option<Align>) {
        self.ctx.scroll_to(self.rect, align)
    }
}

impl Pointer {
    pub fn latest_pos(&self) -> Option<Pos2> {
        self.position
    }
}
impl Modifiers {
    pub const COMMAND: Self = Self {
        command: true,
        ..Self::NONE
    };
}
impl Response {
    pub fn middle_clicked(&self) -> bool {
        self.flags.middle
    }
    pub fn hover_pos(&self) -> Option<Pos2> {
        self.ctx.pointer_latest_pos().filter(|_| self.hovered())
    }
    pub fn on_hover_and_drag_cursor(self, c: CursorIcon) -> Self {
        if self.hovered() || self.dragged() {
            self.ctx.set_cursor_icon(c)
        }
        self
    }
}

/// On-demand presentation rate. Zero follows the display. A positive limit
/// never requests more frames than the native refresh rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameRate(u16);
impl FrameRate {
    pub const DISPLAY: Self = Self(0);
    pub const fn from_hz(hz: u16) -> Self {
        Self(hz)
    }
    pub const fn hz(self) -> u16 {
        self.0
    }
    pub fn interval(self, refresh_millihertz: Option<u32>) -> std::time::Duration {
        let native = refresh_millihertz.filter(|r| *r >= 1000).unwrap_or(60_000);
        let target = if self == Self::DISPLAY {
            native
        } else {
            native.min(u32::from(self.0) * 1000)
        };
        std::time::Duration::from_secs_f64(1000. / target as f64)
    }
}
