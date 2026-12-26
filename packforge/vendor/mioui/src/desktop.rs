//! Desktop event and presentation adapter. No product state is held in the host.
use crate::extensions::*;
use crate::*;
type Native = dyn HasWindowHandle;
use raw_window_handle::{HandleError, HasWindowHandle, WindowHandle};
pub use render::Result;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key as NativeKey, NamedKey},
    window::{CursorIcon as Cursor, Icon, Window, WindowId},
};
pub type NativeWindow = Arc<dyn HasWindowHandle>;
pub type Backend = std::rc::Rc<dyn render::Backend<NativeWindow>>;
pub struct NativeOptions {
    pub extensions: Extensions,
    pub viewport: ViewportBuilder,
    pub vsync: bool,
}
impl Default for NativeOptions {
    fn default() -> Self {
        Self {
            extensions: Extensions::default(),
            viewport: ViewportBuilder::default(),
            vsync: true,
        }
    }
}
pub struct CreationContext<'a> {
    pub extensions: &'a Extensions,
    pub context: Context,
    window: &'a Window,
}
impl CreationContext<'_> {
    pub fn apply_material(&self, intent: WindowMaterial) -> MaterialResult {
        self.extensions.apply::<Native>(self.window, intent)
    }
}
/// Coalesced causes of the current pass, including input in child windows.
/// No coordinates, key values, payloads or window identifiers are collected.
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct WakeSources {
    pub pointer: bool,
    pub motion: bool,
    pub leave: bool,
    pub keyboard: bool,
    pub files: bool,
    pub window: bool,
    pub focus: bool,
    pub geometry: bool,
    pub visibility: bool,
    pub system: bool,
    pub redraw: bool,
    pub scheduled: bool,
    pub feedback: bool,
}
impl WakeSources {
    fn record(&mut self, event: &WindowEvent) {
        self.focus |= matches!(event, WindowEvent::Focused(_));
        self.geometry |= matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_));
        self.visibility |= matches!(event, WindowEvent::Occluded(_));
        self.system |= matches!(
            event,
            WindowEvent::ThemeChanged(_) | WindowEvent::ScaleFactorChanged { .. }
        );
        self.motion |= matches!(event, WindowEvent::CursorMoved { .. });
        self.leave |= matches!(event, WindowEvent::CursorLeft { .. });
        match event {
            WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. } => self.pointer = true,
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::Ime(_)
            | WindowEvent::ModifiersChanged(_) => self.keyboard = true,
            WindowEvent::HoveredFile(_)
            | WindowEvent::HoveredFileCancelled
            | WindowEvent::DroppedFile(_) => self.files = true,
            WindowEvent::RedrawRequested => self.redraw = true,
            _ => self.window = true,
        }
    }
}
pub struct Frame {
    pub wake_sources: WakeSources,
    /// Last native delivery on the root window. None until an operation is sent.
    pub window_status: Option<Delivery>,
    pub ime_status: Option<Delivery>,
    pub suppressed_input: u64,
    extensions: std::rc::Rc<Extensions>,
    pub appearance: Appearance,
    window: Arc<Window>,
    graphics: Backend,
}
impl Frame {
    pub fn apply_material(&self, intent: WindowMaterial) -> MaterialResult {
        self.extensions
            .apply::<Native>(self.window.as_ref(), intent)
    }
    pub fn graphics(&self) -> Arc<render::DeviceInfo> {
        self.graphics.info()
    }
    pub fn adapters(&self) -> Result<Vec<render::Adapter>> {
        self.graphics.adapters()
    }
    pub fn statistics(&self) -> render::Statistics {
        self.graphics.stats()
    }
}
impl HasWindowHandle for CreationContext<'_> {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}
impl HasWindowHandle for Frame {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}
pub trait App {
    fn raw_input_hook(&mut self, _ctx: &Context, _raw: &mut RawInput) {}
    fn update(&mut self, ctx: &Context, frame: &mut Frame);
    fn clear_color(&self, v: &Visuals) -> [f32; 4] {
        v.panel_fill.to_normalized_gamma_f32()
    }
    fn on_exit(&mut self) {}
}
fn cursor(v: CursorIcon) -> Cursor {
    match v {
        CursorIcon::Default => Cursor::Default,
        CursorIcon::Crosshair => Cursor::Crosshair,
        CursorIcon::Grab => Cursor::Grab,
        CursorIcon::Grabbing => Cursor::Grabbing,
        CursorIcon::PointingHand => Cursor::Pointer,
        CursorIcon::ResizeEast => Cursor::EResize,
        CursorIcon::ResizeWest => Cursor::WResize,
        CursorIcon::ResizeHorizontal => Cursor::EwResize,
        CursorIcon::ResizeSouth => Cursor::SResize,
        CursorIcon::ResizeVertical => Cursor::NsResize,
        CursorIcon::ResizeSouthWest => Cursor::SwResize,
        CursorIcon::ResizeSouthEast => Cursor::SeResize,
        CursorIcon::Text => Cursor::Text,
    }
}
fn key(k: &NativeKey) -> Option<Key> {
    use NamedKey as N;
    Some(match k {
        NativeKey::Named(n) => match n {
            N::ArrowDown => Key::ArrowDown,
            N::ArrowUp => Key::ArrowUp,
            N::ArrowLeft => Key::ArrowLeft,
            N::ArrowRight => Key::ArrowRight,
            N::Backspace => Key::Backspace,
            N::Delete => Key::Delete,
            N::Enter => Key::Enter,
            N::Escape => Key::Escape,
            N::F2 => Key::F2,
            N::F5 => Key::F5,
            N::Home => Key::Home,
            N::End => Key::End,
            N::Tab => Key::Tab,
            N::Space => Key::Space,
            _ => return None,
        },
        NativeKey::Character(s) => match s.to_ascii_lowercase().as_str() {
            "a" => Key::A,
            "c" => Key::C,
            "f" => Key::F,
            "o" => Key::O,
            "v" => Key::V,
            "x" => Key::X,
            "y" => Key::Y,
            "z" => Key::Z,
            _ => return None,
        },
        _ => return None,
    })
}
struct WindowMetrics {
    dpi: f32,
    viewport: ViewportInfo,
    screen: Rect,
    theme: Option<Theme>,
}

struct HostWindow {
    extensions: std::rc::Rc<Extensions>,
    appearance: Appearance,
    // Retire GPU resources before dropping the HWND.
    renderer: Box<dyn render::Target>,
    metrics: Option<WindowMetrics>,
    monitor: Option<winit::monitor::MonitorHandle>,
    refresh_checked: Instant,
    refresh_millihertz: Option<u32>,
    window: Arc<Window>,
    input: RawInput,
    position: Pos2,
    occluded: bool,
    epoch: Option<u64>,
    observing: bool,
    last_cursor: Option<Cursor>,
    ime: Option<Rect>,
    delivery: Option<Delivery>,
    ime_status: Option<Delivery>,
    pointer: PointerSample,
    suppressed: u64,
    shown: bool,
    dirty: bool,
    restore: bool,
    ctx: Context,
    scale: f32,
}
impl Drop for HostWindow {
    fn drop(&mut self) {
        if let Some(actions) = self.extensions.get::<dyn WindowActions<Window>>() {
            actions.closed(self.window.as_ref());
        }
    }
}

#[derive(Default)]
struct PointerSample(Option<Pos2>);
impl PointerSample {
    fn changed(&mut self, position: Pos2) -> bool {
        self.0.replace(position) != Some(position)
    }
    fn leave(&mut self) -> bool {
        self.0.take().is_some()
    }
}
fn apply_drop(input: &mut RawInput, value: DropInput) -> bool {
    match value {
        DropInput::Hover(file) => {
            if input.hovered_files.iter().any(|v| v.path == file.path) {
                return false;
            }
            input.hovered_files.push(file);
        }
        DropInput::Leave => {
            if input.hovered_files.is_empty() {
                return false;
            }
            input.hovered_files.clear();
        }
        DropInput::Drop(file) => {
            input.hovered_files.clear();
            input.dropped_files.push(file);
        }
    }
    true
}
impl HostWindow {
    fn new(
        events: &ActiveEventLoop,
        b: &ViewportBuilder,
        ctx: Context,
        worker: &Backend,
        extensions: &Extensions,
    ) -> Result<Self> {
        let size = b.inner_size.unwrap_or(vec2(800., 600.));
        let mut attrs = Window::default_attributes()
            .with_title(b.title.clone().unwrap_or_default())
            .with_visible(false)
            .with_inner_size(LogicalSize::new(size.x, size.y))
            .with_decorations(b.decorations.unwrap_or(true))
            .with_resizable(b.resizable.unwrap_or(true))
            .with_transparent(b.transparent.unwrap_or(false));
        if let Some(s) = b.min_inner_size {
            attrs = attrs.with_min_inner_size(LogicalSize::new(s.x, s.y))
        }
        if let Some(o) = b.position {
            attrs = attrs.with_position(LogicalPosition::new(o.x, o.y))
        }
        if let Some(icon) = &b.icon {
            attrs = attrs
                .with_window_icon(Icon::from_rgba(icon.rgba.clone(), icon.width, icon.height).ok())
        }
        let window = Arc::new(events.create_window(attrs)?);
        let observing = extensions
            .get::<dyn WindowEvents<Native>>()
            .is_some_and(|events| events.observe(window.as_ref()));
        ctx.enable_copy_feedback(true);
        let scale = window.scale_factor() as f32;
        ctx.set_pixels_per_point(scale);
        let monitor = window.current_monitor();
        let refresh_millihertz = monitor.as_ref().and_then(|m| m.refresh_rate_millihertz());
        let renderer = worker.attach(window.clone())?;
        if let Some(actions) = extensions.get::<dyn WindowActions<Window>>() {
            actions.opened(window.as_ref());
        }
        ctx.0.compositor.store(
            renderer.supports_composition(),
            std::sync::atomic::Ordering::Relaxed,
        );
        Ok(Self {
            extensions: std::rc::Rc::new(extensions.clone()),
            appearance: Default::default(),
            metrics: None,
            monitor,
            refresh_millihertz,
            refresh_checked: Instant::now(),
            renderer,
            window,
            input: RawInput::default(),
            position: Pos2::ZERO,
            occluded: false,
            epoch: None,
            observing,
            last_cursor: None,
            ime: None,
            delivery: None,
            ime_status: None,
            pointer: Default::default(),
            suppressed: 0,
            shown: false,
            dirty: true,
            restore: true,
            ctx,
            scale,
        })
    }
    fn raw(&mut self, time: f64) -> RawInput {
        let w = &self.window;
        let dpi = self.ctx.pixels_per_point();
        let mut raw = std::mem::take(&mut self.input);
        self.input.modifiers = raw.modifiers;
        self.input.hovered_files = raw.hovered_files.clone();
        raw.time = Some(time);
        let epoch = self
            .extensions
            .get::<dyn WindowEvents<Native>>()
            .filter(|_| self.observing)
            .map_or(0, |events| events.revision());
        // Geometry queries cross the OS boundary. Reuse them while animating
        // in a stationary window. A dormant host never wakes just to refresh.
        if let Some(metrics) = &self.metrics {
            if self.epoch == Some(epoch)
                && !self.restore
                && metrics.dpi == dpi
                && self.refresh_checked.elapsed() < Duration::from_secs(2)
            {
                let closing = raw.viewport.closing;
                raw.viewport = metrics.viewport.clone();
                raw.viewport.closing = closing;
                raw.viewport.system_changed = false;
                raw.screen_rect = Some(metrics.screen);
                raw.system_theme = metrics.theme;
                return raw;
            }
        }
        let size = |s: winit::dpi::PhysicalSize<u32>| vec2(s.width as f32, s.height as f32) / dpi;
        let position = |p: winit::dpi::PhysicalPosition<i32>| pos2(p.x as f32, p.y as f32) / dpi;
        let inner = size(w.inner_size());
        let screen = Rect::from_min_size(Pos2::ZERO, inner);
        raw.screen_rect = Some(screen);
        raw.viewport.inner_rect = w
            .inner_position()
            .ok()
            .map(|p| Rect::from_min_size(position(p), inner));
        raw.viewport.outer_rect = w
            .outer_position()
            .ok()
            .map(|p| Rect::from_min_size(position(p), size(w.outer_size())));
        raw.viewport.system_changed = self.epoch != Some(epoch);
        self.epoch = Some(epoch);
        if raw.viewport.system_changed || self.refresh_checked.elapsed() >= Duration::from_secs(2) {
            let next = self.extensions.appearance();
            raw.viewport.system_changed |= self.appearance != next;
            self.appearance = next;
        }
        let monitor = w.current_monitor();
        if refresh_needed(
            &self.monitor,
            &monitor,
            raw.viewport.system_changed,
            self.refresh_checked.elapsed(),
        ) {
            self.refresh_millihertz = monitor.as_ref().and_then(|m| m.refresh_rate_millihertz());
            self.refresh_checked = Instant::now();
            self.monitor = monitor;
        }
        raw.viewport.refresh_millihertz = self.refresh_millihertz;
        raw.viewport.monitor_size = self.monitor.as_ref().map(|m| size(m.size()));
        raw.viewport.maximized = Some(w.is_maximized());
        raw.system_theme = w.theme().map(|v| match v {
            winit::window::Theme::Dark => Theme::Dark,
            _ => Theme::Light,
        });
        self.metrics = Some(WindowMetrics {
            dpi,
            viewport: raw.viewport.clone(),
            screen,
            theme: raw.system_theme,
        });
        raw
    }
    fn event(&mut self, event: WindowEvent) -> bool {
        let channel = match event {
            WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. } => Some(InputChannel::Pointer),
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::ModifiersChanged(_)
            | WindowEvent::Ime(_) => Some(InputChannel::Keyboard),
            WindowEvent::HoveredFile(_)
            | WindowEvent::HoveredFileCancelled
            | WindowEvent::DroppedFile(_) => Some(InputChannel::Files),
            _ => None,
        };
        if channel.is_some_and(|kind| !self.extensions.accepts(kind)) {
            self.suppressed += 1;
            return false;
        }
        let input = &mut self.input;
        let modifiers = input.modifiers;
        let d = self.ctx.pixels_per_point();
        match event {
            WindowEvent::CloseRequested => input.viewport.closing = true,
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if self.pointer.leave() {
                    input.events.push(Event::PointerGone);
                }
                self.scale = scale_factor as f32;
                self.ctx.set_pixels_per_point(self.scale)
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.position = pos2(position.x as f32, position.y as f32) / d;
                if !self.pointer.changed(self.position) {
                    return false;
                }
                if matches!(input.events.last(), Some(Event::PointerMoved(_))) {
                    input.events.pop();
                }
                input.events.push(Event::PointerMoved(self.position))
            }
            WindowEvent::CursorLeft { .. } => {
                if !self.pointer.leave() {
                    return false;
                }
                input.events.push(Event::PointerGone)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => PointerButton::Primary,
                    MouseButton::Right => PointerButton::Secondary,
                    MouseButton::Middle => PointerButton::Middle,
                    _ => return false,
                };
                input.events.push(Event::PointerButton {
                    pos: self.position,
                    pressed: state.is_pressed(),
                    button,
                    modifiers,
                })
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (unit, delta) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (MouseWheelUnit::Line, vec2(x, y)),
                    MouseScrollDelta::PixelDelta(p) => {
                        (MouseWheelUnit::Point, vec2(p.x as f32, p.y as f32) / d)
                    }
                };
                input.events.push(Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                })
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                input.modifiers = Modifiers {
                    alt: s.alt_key(),
                    ctrl: s.control_key(),
                    command: s.control_key(),
                    shift: s.shift_key(),
                    mac_cmd: false,
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let pressed = event.state.is_pressed();
                if let Some(key) = key(&event.logical_key) {
                    if pressed && modifiers.ctrl {
                        match key {
                            Key::C => input.events.push(Event::Copy),
                            Key::X => input.events.push(Event::Cut),
                            Key::V => {
                                if let Some(t) = self
                                    .extensions
                                    .get::<dyn Clipboard<Native>>()
                                    .and_then(|cb| cb.read(self.window.as_ref()))
                                {
                                    input.events.push(Event::Paste(t))
                                }
                            }
                            _ => (),
                        }
                    }
                    input.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: event.repeat,
                        modifiers,
                    })
                }
                if pressed && !modifiers.ctrl && !modifiers.alt {
                    if let Some(t) = event.text.filter(|s| s.chars().all(|c| !c.is_control())) {
                        input.events.push(Event::Text(t.to_string()))
                    }
                }
            }
            WindowEvent::Focused(false) => {
                if self.pointer.leave() {
                    input.events.push(Event::PointerGone);
                }
                input.events.push(Event::Preedit(String::new()));
            }
            WindowEvent::Ime(message) => {
                let Some(value) = self
                    .extensions
                    .get::<dyn InputMethod<Window, Ime>>()
                    .and_then(|ime| ime.translate(message))
                else {
                    return false;
                };
                input.events.push(match value {
                    Composition::Commit(s) => Event::Text(s),
                    Composition::Preedit(s) => Event::Preedit(s),
                    Composition::End => Event::Preedit(String::new()),
                });
            }
            WindowEvent::HoveredFile(_)
            | WindowEvent::HoveredFileCancelled
            | WindowEvent::DroppedFile(_) => {
                let Some(value) = self
                    .extensions
                    .get::<dyn FileDrop<Window, WindowEvent>>()
                    .and_then(|provider| provider.translate(self.window.as_ref(), event))
                else {
                    return false;
                };
                if !apply_drop(input, value) {
                    return false;
                }
            }
            WindowEvent::Resized(_) => self.restore = true,
            WindowEvent::Occluded(v) => {
                self.occluded = v;
                self.restore = !v;
            }
            WindowEvent::Focused(true) | WindowEvent::ThemeChanged(_) => self.epoch = None,
            WindowEvent::Moved(_) => self.metrics = None,
            _ => return false,
        }
        true
    }
    fn finish(&mut self, output: FullOutput, clear: [f32; 4], mut close: bool) -> Result<bool> {
        let w = &self.window;
        if let Some(t) = output.copied_text {
            let result = self.extensions.write_clipboard::<Native>(w.as_ref(), &t);
            if let Some(id) = output.copy_id {
                self.dirty = true;
                self.ctx.report_copy(id, result);
            }
        }
        let icon = cursor(output.cursor);
        if self.last_cursor != Some(icon) {
            w.set_cursor(icon);
            self.last_cursor = Some(icon);
        }
        if self.ime != output.ime {
            self.ime = output.ime;
            self.ime_status = Some(
                self.extensions
                    .get::<dyn InputMethod<Window, Ime>>()
                    .map_or(Delivery::Unsupported, |ime| ime.caret(w.as_ref(), self.ime)),
            );
        }
        let mut capture = false;
        for cmd in output.commands {
            match cmd {
                ViewportCommand::Close => close = true,
                ViewportCommand::CancelClose => close = false,
                ViewportCommand::Screenshot(_) => capture = true,
                action => {
                    self.delivery = Some(self.extensions.window_action(w.as_ref(), &action));
                }
            }
        }
        if output.discard && self.shown {
            return Ok(close);
        }
        let size = w.inner_size();
        let dims = [size.width, size.height];
        if !capture && (self.occluded || w.is_minimized() == Some(true)) || dims.contains(&0) {
            self.restore = true;
            return Ok(close);
        }
        let force = std::mem::take(&mut self.restore);
        let result = self.renderer.submit(render::Frame {
            size: dims,
            dpi: self.ctx.pixels_per_point(),
            clear,
            list: output.shapes,
            planes: output.planes,
            capture,
            force,
        })?;
        if let Some(rgba) = result {
            let pixels = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3]))
                .collect();
            self.input.events.push(Event::Screenshot {
                image: Arc::new(ColorImage {
                    size: dims.map(|v| v as usize),
                    pixels,
                }),
            });
            self.ctx.request_repaint()
        }
        if !self.shown {
            self.shown = true;
            w.set_visible(true)
        }
        Ok(close)
    }
}
type Factory = Box<dyn FnOnce(&CreationContext<'_>) -> Result<Box<dyn App>>>;
struct Host {
    factory: Option<Factory>,
    app: Option<Box<dyn App>>,
    opts: NativeOptions,
    worker: Backend,
    ctx: Context,
    windows: HashMap<ViewportId, HostWindow>,
    start: Instant,
    last_frame: Instant,
    slot: Option<Instant>,
    rebuilds: u64,
    pending: bool,
    requested: bool,
    sources: WakeSources,
    proxy: EventLoopProxy<()>,
    error: Option<Box<dyn std::error::Error>>,
}
impl Host {
    fn init(&mut self, e: &ActiveEventLoop) -> Result<()> {
        let Some(factory) = self.factory.take() else {
            return Ok(());
        };
        let proxy = self.proxy.clone();
        self.ctx.0.schedule.lock().unwrap().wake = Some(Arc::new(move || {
            let _ = proxy.send_event(());
        }));
        let root = HostWindow::new(
            e,
            &self.opts.viewport,
            self.ctx.clone(),
            &self.worker,
            &self.opts.extensions,
        )?;
        self.app = Some(factory(&CreationContext {
            context: self.ctx.clone(),
            window: &root.window,
            extensions: &self.opts.extensions,
        })?);
        self.windows.insert(ViewportId::ROOT, root);
        self.redraw(e)
    }
    fn redraw(&mut self, e: &ActiveEventLoop) -> Result<()> {
        self.pending = false;
        if !self.requested {
            // An OS redraw starts a new cadence.
            self.slot = None;
        }
        self.requested = false;
        self.last_frame = Instant::now();
        let time = self.start.elapsed().as_secs_f64();
        let Some(app) = self.app.as_mut() else {
            return Ok(());
        };
        let ctx = &self.ctx;
        {
            let mut children = ctx.0.children.lock().unwrap();
            let invalidate =
                std::mem::take(&mut ctx.0.schedule.lock().unwrap().invalidate_children);
            let rebuilds = if children.is_empty() {
                self.rebuilds
            } else {
                self.worker.stats().rebuilds
            };
            let rebuilt = self.rebuilds != rebuilds;
            self.rebuilds = rebuilds;
            for (id, child) in children.iter_mut() {
                child.can_retain = false;
                if let Some(win) = self.windows.get_mut(id) {
                    let input = win.raw(time);
                    let dirty = std::mem::take(&mut win.dirty);
                    child.can_retain = !invalidate
                        && !dirty
                        && !rebuilt
                        && win.shown
                        && !win.restore
                        && !input.viewport.system_changed
                        && !input.viewport.closing
                        && input.events.is_empty()
                        && input.dropped_files.is_empty()
                        && input.hovered_files.is_empty();
                    child.input = input;
                }
            }
        }
        let suppressed_input = self
            .windows
            .values_mut()
            .map(|w| std::mem::take(&mut w.suppressed))
            .sum();
        let Some(root) = self.windows.get_mut(&ViewportId::ROOT) else {
            return Ok(());
        };
        let mut raw = root.raw(time);
        let close = raw.viewport.closing;
        app.raw_input_hook(ctx, &mut raw);
        let mut frame = Frame {
            wake_sources: std::mem::take(&mut self.sources),
            suppressed_input,
            window_status: root.delivery,
            ime_status: root.ime_status,
            window: root.window.clone(),
            extensions: root.extensions.clone(),
            appearance: root.appearance,
            graphics: self.worker.clone(),
        };
        let out = ctx.run(raw, |c| app.update(c, &mut frame));
        let clear = app.clear_color(&ctx.style().visuals);
        if root.finish(out, clear, close)? {
            e.exit();
            return Ok(());
        }
        let mut children = ctx.0.children.lock().unwrap();
        children.retain(|_, c| c.output.is_some() || c.retained);
        self.windows
            .retain(|id, _| *id == ViewportId::ROOT || children.contains_key(id));
        for (&id, c) in children.iter_mut() {
            if std::mem::take(&mut c.retained) {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = self.windows.entry(id) {
                slot.insert(HostWindow::new(
                    e,
                    &c.builder,
                    c.context.clone(),
                    &self.worker,
                    &self.opts.extensions,
                )?);
                ctx.request_repaint()
            }
            let win = self.windows.get_mut(&id).unwrap();
            if win.finish(
                c.output.take().unwrap(),
                c.context
                    .style()
                    .visuals
                    .panel_fill
                    .to_normalized_gamma_f32(),
                false,
            )? {
                self.windows.remove(&id);
            }
        }
        Ok(())
    }
    fn wake(&self) {
        if let Some(root) = self.windows.get(&ViewportId::ROOT) {
            root.window.request_redraw()
        }
    }
}
// Keep the time grid across small wake-up delays. Never schedule multiple
// catch-up frames after an idle period, a stall or a slow redraw callback.
fn next_slot(last: Instant, slot: Option<Instant>, interval: Duration) -> Instant {
    let tolerance = (interval / 8).min(Duration::from_millis(1));
    slot.filter(|&t| t <= last && last - t <= tolerance)
        .unwrap_or(last)
        + interval
}

#[test]
fn cadence_absorbs_timer_slip_but_resets_after_a_stall() {
    let t = Instant::now();
    let dt = Duration::from_micros(6250);
    let mut slot = Some(t);
    for i in 1..=160 {
        let actual = slot.unwrap() + Duration::from_micros(260);
        slot = Some(next_slot(actual, slot, dt));
        assert_eq!(slot, Some(t + i * dt));
    }
    let late = t + Duration::from_secs(3);
    assert_eq!(next_slot(late, slot, dt), late + dt);
    assert_eq!(next_slot(late, None, dt), late + dt);
    assert_eq!(next_slot(late, slot, Duration::ZERO), late);
}

impl ApplicationHandler<()> for Host {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if let Err(err) = self.init(e) {
            self.error = Some(err);
            e.exit()
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        // The proxy is only a notification. Both root and child requests set
        // a deadline before posting. Late notifications cannot create work.
        if self.ctx.0.schedule.lock().unwrap().deadline.is_some() {
            self.sources.feedback = true;
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some((&key, win)) = self.windows.iter_mut().find(|(_, w)| w.window.id() == id) else {
            return;
        };
        if matches!(event, WindowEvent::RedrawRequested) {
            if key != ViewportId::ROOT || !self.requested {
                self.sources.record(&event);
            }
            if key == ViewportId::ROOT {
                if !self.requested {
                    win.restore = true;
                }
                if let Err(err) = self.redraw(e) {
                    self.error = Some(err);
                    e.exit()
                }
            } else {
                win.restore = true;
                self.pending = true;
            }
        } else {
            let mut sources = self.sources;
            sources.record(&event);
            if win.event(event) {
                self.sources = sources;
                win.dirty = true;
                self.pending = true;
            }
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        let mut s = self.ctx.0.schedule.lock().unwrap();
        let now = Instant::now();
        let mut next = if self.pending { Some(now) } else { s.deadline };
        // Keep background task delivery alive without playing invisible animations.
        if next.is_some()
            && !self.pending
            && self
                .windows
                .values()
                .all(|w| w.occluded || w.window.is_minimized() == Some(true))
        {
            next = next.map(|t| t.max(self.last_frame + Duration::from_millis(200)));
        }
        if let Some(mut t) = next.filter(|_| !self.requested) {
            let rate = self.ctx.frame_rate();
            let mut slot = None;
            if self.opts.vsync || rate != FrameRate::DISPLAY {
                // A single update drives all viewports. Idle windows have no deadline.
                let interval = self
                    .windows
                    .values()
                    .filter(|w| !w.occluded && w.window.is_minimized() != Some(true))
                    .map(|w| rate.interval(w.refresh_millihertz))
                    .min()
                    .unwrap_or_default();
                let target = next_slot(self.last_frame, self.slot, interval);
                t = t.max(target);
                slot = Some(target);
            }
            if t <= now {
                self.sources.scheduled = s.deadline.is_some_and(|deadline| deadline <= now);
                s.deadline = None;
                self.slot = slot;
                self.requested = true;
                self.wake();
                e.set_control_flow(ControlFlow::Wait)
            } else {
                e.set_control_flow(ControlFlow::WaitUntil(t))
            }
        } else {
            e.set_control_flow(ControlFlow::Wait)
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(app) = self.app.as_mut() {
            app.on_exit()
        }
    }
}
#[derive(Debug)]
pub struct GraphicsStartupError(pub Box<dyn std::error::Error>);
impl std::fmt::Display for GraphicsStartupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}
impl std::error::Error for GraphicsStartupError {}
pub fn run_native(
    title: &str,
    mut opts: NativeOptions,
    start: impl FnOnce(Context) -> Result<Backend>,
    factory: Factory,
) -> Result<()> {
    opts.viewport.title.get_or_insert_with(|| title.to_owned());
    let ctx = Context::default();
    let worker = start(ctx.clone()).map_err(GraphicsStartupError)?;
    let events = EventLoop::with_user_event().build()?;
    let mut host = Host {
        factory: Some(factory),
        app: None,
        opts,
        ctx,
        worker,
        windows: HashMap::new(),
        start: Instant::now(),
        last_frame: Instant::now(),
        slot: None,
        rebuilds: 0,
        pending: false,
        requested: false,
        sources: WakeSources::default(),
        proxy: events.create_proxy(),
        error: None,
    };
    events.run_app(&mut host)?;
    if let Some(err) = host.error {
        return Err(err);
    }
    Ok(())
}

#[test]
fn stationary_motion_is_quiet_but_reentry_and_real_changes_are_not() {
    let mut cursor = PointerSample::default();
    assert!(cursor.changed(Pos2::ZERO));
    for _ in 0..39 {
        assert!(!cursor.changed(Pos2::ZERO));
    }
    assert!(cursor.changed(pos2(0.125, 0.)));
    assert!(cursor.leave());
    for _ in 0..39 {
        assert!(!cursor.leave());
    }
    assert!(cursor.changed(pos2(0.125, 0.)));
}
#[test]
fn file_hover_is_idempotent_and_drop_is_preserved() {
    let mut input = RawInput::default();
    let file = || DroppedFile {
        path: Some("sample".into()),
    };
    assert!(apply_drop(&mut input, DropInput::Hover(file())));
    assert!(!apply_drop(&mut input, DropInput::Hover(file())));
    assert!(apply_drop(&mut input, DropInput::Drop(file())));
    assert!(input.hovered_files.is_empty());
    assert_eq!(input.dropped_files.len(), 1);
    assert!(!apply_drop(&mut input, DropInput::Leave));
}

fn refresh_needed<T: Eq>(old: &Option<T>, new: &Option<T>, settings: bool, age: Duration) -> bool {
    old != new || settings || age >= Duration::from_secs(2)
}
#[test]
fn monitor_transition_invalidates_immediately_even_before_next_refresh() {
    let a = Some(1);
    let b = Some(2);
    assert!(!refresh_needed(&a, &a, false, Duration::ZERO));
    assert!(refresh_needed(&a, &b, false, Duration::ZERO));
    assert!(refresh_needed(&b, &None, false, Duration::ZERO));
    assert!(refresh_needed(&None, &a, false, Duration::ZERO));
    assert!(refresh_needed(&a, &a, true, Duration::ZERO));
    assert!(refresh_needed(&a, &a, false, Duration::from_secs(2)));
    assert!(FrameRate::DISPLAY.interval(Some(160000)) < FrameRate::DISPLAY.interval(Some(60000)));
}

#[test]
fn wake_labels_distinguish_focus_from_visibility_and_repaint() {
    let mut wake = WakeSources::default();
    wake.record(&WindowEvent::Focused(false));
    assert!(wake.window && wake.focus && !wake.visibility && !wake.redraw);
    wake.record(&WindowEvent::Occluded(true));
    wake.record(&WindowEvent::RedrawRequested);
    assert!(wake.focus && wake.visibility && wake.redraw);
    assert!(!wake.system && !wake.geometry && !wake.scheduled && !wake.pointer);
}
