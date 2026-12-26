//! Windows event and presentation adapter. No product state is held in the host.
use crate::*;
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
pub use render::Result;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key as NativeKey, NamedKey},
    window::{CursorIcon as Cursor, Icon, ResizeDirection as Resize, Window, WindowId},
};
pub type NativeWindow = Arc<dyn HasWindowHandle>;
pub type Backend = std::rc::Rc<dyn render::Backend<NativeWindow>>;
pub struct NativeOptions {
    pub viewport: ViewportBuilder,
    pub vsync: bool,
}
impl Default for NativeOptions {
    fn default() -> Self {
        Self {
            viewport: ViewportBuilder::default(),
            vsync: true,
        }
    }
}
pub struct CreationContext<'a> {
    pub context: Context,
    window: &'a Window,
}
pub struct Frame {
    window: Arc<Window>,
    graphics: Backend,
}
impl Frame {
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
fn hwnd(window: &Window) -> HWND {
    if let Ok(h) = window.window_handle() {
        if let RawWindowHandle::Win32(h) = h.as_raw() {
            return h.hwnd.get() as HWND;
        }
    }
    std::ptr::null_mut()
}
static SYSTEM_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
unsafe extern "system" fn observe_settings(
    window: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::*};
    match msg {
        WM_SETTINGCHANGE
        | WM_THEMECHANGED
        | WM_DISPLAYCHANGE
        | WM_DWMCOLORIZATIONCOLORCHANGED
        | WM_DWMCOMPOSITIONCHANGED => {
            SYSTEM_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, std::ptr::null(), 0);
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(window, Some(observe_settings), id);
        }
        _ => (),
    }
    DefSubclassProc(window, msg, w, l)
}
fn clipboard(window: &Window, write: Option<&str>) -> Option<String> {
    // CF_UNICODETEXT transfers global memory to the system only on successful SetClipboardData.
    unsafe {
        if OpenClipboard(hwnd(window)) == 0 {
            return None;
        }
        let mut read = None;
        if let Some(text) = write {
            let v: Vec<_> = text.encode_utf16().chain([0]).collect();
            let h = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2);
            if !h.is_null() {
                let dst = GlobalLock(h).cast::<u16>();
                let mut ok = false;
                if !dst.is_null() {
                    std::ptr::copy_nonoverlapping(v.as_ptr(), dst, v.len());
                    GlobalUnlock(h);
                    ok = EmptyClipboard() != 0 && !SetClipboardData(13, h).is_null()
                }
                if !ok {
                    GlobalFree(h);
                }
            }
        } else {
            let h = GetClipboardData(13);
            if !h.is_null() {
                let len = GlobalSize(h) / 2;
                let p = GlobalLock(h).cast::<u16>();
                if !p.is_null() {
                    let s = std::slice::from_raw_parts(p, len);
                    let end = s.iter().position(|c| *c == 0).unwrap_or(len);
                    read = Some(String::from_utf16_lossy(&s[..end]));
                    GlobalUnlock(h);
                }
            }
        }
        CloseClipboard();
        read
    }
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
    epoch: u64,
    last_cursor: Option<Cursor>,
    ime: bool,
    shown: bool,
    dirty: bool,
    restore: bool,
    ctx: Context,
    scale: f32,
}
impl HostWindow {
    fn new(
        events: &ActiveEventLoop,
        b: &ViewportBuilder,
        ctx: Context,
        worker: &Backend,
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
        // Observe system notifications on the owning UI thread. No timer or
        // application pointer is retained by the native subclass.
        unsafe {
            windows_sys::Win32::UI::Shell::SetWindowSubclass(
                hwnd(&window),
                Some(observe_settings),
                1,
                0,
            );
        }
        let scale = window.scale_factor() as f32;
        ctx.set_pixels_per_point(scale);
        let monitor = window.current_monitor();
        let refresh_millihertz = monitor.as_ref().and_then(|m| m.refresh_rate_millihertz());
        let renderer = worker.attach(window.clone())?;
        ctx.0.compositor.store(
            renderer.supports_composition(),
            std::sync::atomic::Ordering::Relaxed,
        );
        Ok(Self {
            metrics: None,
            monitor,
            refresh_millihertz,
            refresh_checked: Instant::now(),
            renderer,
            window,
            input: RawInput::default(),
            position: Pos2::ZERO,
            occluded: false,
            epoch: 0,
            last_cursor: None,
            ime: false,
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
        let epoch = SYSTEM_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
        // Geometry queries cross the OS boundary. Reuse them while animating
        // in a stationary window. A dormant host never wakes just to refresh.
        if let Some(metrics) = &self.metrics {
            if self.epoch == epoch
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
        raw.viewport.system_changed = self.epoch != epoch;
        self.epoch = epoch;
        let monitor = w.current_monitor();
        if raw.viewport.system_changed
            || self.monitor != monitor
            || self.refresh_checked.elapsed() >= Duration::from_secs(2)
        {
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
        let input = &mut self.input;
        let modifiers = input.modifiers;
        let d = self.ctx.pixels_per_point();
        match event {
            WindowEvent::CloseRequested => input.viewport.closing = true,
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale = scale_factor as f32;
                self.ctx.set_pixels_per_point(self.scale)
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.position = pos2(position.x as f32, position.y as f32) / d;
                if matches!(input.events.last(), Some(Event::PointerMoved(_))) {
                    input.events.pop();
                }
                input.events.push(Event::PointerMoved(self.position))
            }
            WindowEvent::CursorLeft { .. } => input.events.push(Event::PointerGone),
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
                                if let Some(t) = clipboard(&self.window, None) {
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
            WindowEvent::Ime(Ime::Disabled) | WindowEvent::Focused(false) => {
                input.events.push(Event::Preedit(String::new()));
            }
            WindowEvent::Ime(Ime::Commit(t)) => input.events.push(Event::Text(t)),
            WindowEvent::Ime(Ime::Preedit(t, _)) => input.events.push(Event::Preedit(t)),
            WindowEvent::HoveredFile(path) => {
                input.hovered_files.push(DroppedFile { path: Some(path) })
            }
            WindowEvent::HoveredFileCancelled => input.hovered_files.clear(),
            WindowEvent::DroppedFile(path) => {
                input.hovered_files.clear();
                input.dropped_files.push(DroppedFile { path: Some(path) })
            }
            WindowEvent::Resized(_) => self.restore = true,
            WindowEvent::Occluded(v) => {
                self.occluded = v;
                self.restore = !v;
            }
            WindowEvent::Focused(true) | WindowEvent::ThemeChanged(_) => self.epoch = 0,
            WindowEvent::Moved(_) => self.metrics = None,
            _ => return false,
        }
        true
    }
    fn finish(&mut self, output: FullOutput, clear: [f32; 4], mut close: bool) -> Result<bool> {
        let w = &self.window;
        if let Some(t) = output.copied_text {
            clipboard(w, Some(&t));
        }
        let icon = cursor(output.cursor);
        if self.last_cursor != Some(icon) {
            w.set_cursor(icon);
            self.last_cursor = Some(icon);
        }
        if self.ime != output.ime.is_some() {
            self.ime = output.ime.is_some();
            w.set_ime_allowed(self.ime)
        }
        if let Some(r) = output.ime {
            w.set_ime_cursor_area(
                LogicalPosition::new(r.left(), r.top()),
                LogicalSize::new(r.width(), r.height()),
            )
        }
        let mut capture = false;
        for cmd in output.commands {
            match cmd {
                ViewportCommand::Close => close = true,
                ViewportCommand::CancelClose => close = false,
                ViewportCommand::Focus => w.focus_window(),
                ViewportCommand::Title(t) => w.set_title(&t),
                ViewportCommand::StartDrag => {
                    let _ = w.drag_window();
                }
                ViewportCommand::Minimized(v) => w.set_minimized(v),
                ViewportCommand::Maximized(v) => w.set_maximized(v),
                ViewportCommand::BeginResize(dir) => {
                    use viewport::ResizeDirection as D;
                    let _ = w.drag_resize_window(match dir {
                        D::East => Resize::East,
                        D::West => Resize::West,
                        D::North => Resize::North,
                        D::South => Resize::South,
                        D::NorthEast => Resize::NorthEast,
                        D::NorthWest => Resize::NorthWest,
                        D::SouthEast => Resize::SouthEast,
                        D::SouthWest => Resize::SouthWest,
                    });
                }
                ViewportCommand::Screenshot(_) => capture = true,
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
        let root = HostWindow::new(e, &self.opts.viewport, self.ctx.clone(), &self.worker)?;
        self.app = Some(factory(&CreationContext {
            context: self.ctx.clone(),
            window: &root.window,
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
        let Some(root) = self.windows.get_mut(&ViewportId::ROOT) else {
            return Ok(());
        };
        let mut raw = root.raw(time);
        let close = raw.viewport.closing;
        app.raw_input_hook(ctx, &mut raw);
        let mut frame = Frame {
            window: root.window.clone(),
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
        // A background request may be delayed. Let about_to_wait honor its deadline.
        // Child requests use their own scheduler and must also reach the root.
        if self.ctx.0.schedule.lock().unwrap().deadline.is_none() {
            self.pending = true
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some((&key, win)) = self.windows.iter_mut().find(|(_, w)| w.window.id() == id) else {
            return;
        };
        if matches!(event, WindowEvent::RedrawRequested) {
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
        } else if win.event(event) {
            win.dirty = true;
            self.pending = true;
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
        proxy: events.create_proxy(),
        error: None,
    };
    events.run_app(&mut host)?;
    if let Some(err) = host.error {
        return Err(err);
    }
    Ok(())
}
