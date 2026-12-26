//! Independent Windows extension for MioUI applications. No backend selection.
#![cfg(windows)]
use mioui::extensions::*;
#[cfg(feature = "backdrop")]
use mioui::WindowMaterial;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::rc::Rc;
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
};
type Native = dyn HasWindowHandle;
#[cfg(feature = "file-drop")]
use winit::event::WindowEvent;
use winit::{
    event::Ime,
    window::{ResizeDirection as Resize, Window},
};
struct Windows;
#[cfg(feature = "file-drag")]
mod drag;
/// Hosts can remove or replace individual providers before opening a window.
pub fn extensions() -> Extensions {
    let mut set = Extensions::default();
    let p = Rc::new(Windows);
    set.install::<dyn WindowEvents<Native>>(p.clone());
    #[cfg(feature = "file-drag")]
    set.install::<dyn FileDrag<isize>>(p.clone());
    #[cfg(feature = "file-drag")]
    set.install::<dyn FileDrag<Native>>(p.clone());
    set.install::<dyn Clipboard<Native>>(p.clone());
    #[cfg(feature = "backdrop")]
    set.install::<dyn Backdrop<Native>>(p.clone());
    set.install::<dyn SystemAppearance>(p.clone());
    set.install::<dyn InputMethod<Window, Ime>>(p.clone());
    #[cfg(feature = "file-drop")]
    set.install::<dyn FileDrop<Window, WindowEvent>>(p.clone());
    set.install::<dyn WindowActions<Window>>(p.clone());
    set.install::<dyn SystemFonts>(p);
    set
}
impl WindowEvents<Native> for Windows {
    fn observe(&self, window: &Native) -> bool {
        let owner = hwnd(window);
        if owner.is_null() {
            return false;
        }
        // No host pointer is retained. WM_NCDESTROY removes the subclass.
        unsafe {
            windows_sys::Win32::UI::Shell::SetWindowSubclass(owner, Some(observe_settings), 1, 0)
                != 0
        }
    }
    fn revision(&self) -> u64 {
        SYSTEM_EPOCH.load(std::sync::atomic::Ordering::Relaxed)
    }
}
impl Clipboard<Native> for Windows {
    fn read(&self, window: &Native) -> Option<String> {
        clipboard(window, None)
    }
    fn write(&self, window: &Native, text: &str) -> bool {
        clipboard(window, Some(text)).is_some()
    }
}
impl SystemAppearance for Windows {
    fn read(&self) -> Appearance {
        Appearance {
            dark: dark(),
            accent: accent(),
            effects: effects_enabled(),
            reduce_motion: !system_allows_animation(),
        }
    }
}
impl SystemFonts for Windows {
    fn install(&self, fonts: &mut mioui::FontDefinitions) {
        system_body(fonts)
    }
}
#[cfg(feature = "backdrop")]
impl Backdrop<Native> for Windows {
    fn apply(&self, window: &Native, intent: WindowMaterial) -> MaterialResult {
        let owner = hwnd(window);
        if owner.is_null() {
            return MaterialResult::Unsupported;
        }
        let requested = if intent == WindowMaterial::Solid || effects_enabled() {
            intent
        } else {
            WindowMaterial::Solid
        };
        // Window access is borrowed for this call on the owning thread.
        if unsafe { material::set_backdrop(owner as isize, requested) } {
            MaterialResult::Applied
        } else if requested == WindowMaterial::Solid {
            MaterialResult::Opaque
        } else {
            MaterialResult::Rejected
        }
    }
}

fn hwnd(window: &Native) -> HWND {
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
struct ClipboardLock;
impl ClipboardLock {
    fn acquire(owner: HWND) -> Option<Self> {
        if owner.is_null() || unsafe { OpenClipboard(owner) } == 0 {
            None
        } else {
            Some(Self)
        }
    }
}
impl Drop for ClipboardLock {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

fn clipboard(window: &Native, write: Option<&str>) -> Option<String> {
    // CF_UNICODETEXT transfers global memory to the system only on successful SetClipboardData.
    unsafe {
        let _lock = ClipboardLock::acquire(hwnd(window))?;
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
                if ok {
                    read = Some(String::new());
                } else {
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
        read
    }
}

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

fn dword(sub: &str, name: &str) -> Option<u32> {
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    let k = cu.open_subkey(sub).ok()?;
    k.get_value::<u32, _>(name).ok()
}

/// 系统是不是深色（专指「应用」模式，不是任务栏）。
/// 读不到就返回 None，由调用方保持现状。
fn dark() -> Option<bool> {
    const SUB: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    dword(SUB, "AppsUseLightTheme").map(|v| v == 0)
}

/// Windows 应用强调色。只读取应用样式，系统设置和窗口边框保持不变。
fn accent() -> Option<mioui::Color32> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let c = UISettings::new()
        .ok()?
        .GetColorValue(UIColorType::Accent)
        .ok()?;
    Some(mioui::Color32::from_rgb(c.R, c.G, c.B))
}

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

/// Prefer the regular Windows text faces. Keep bundled families as fallbacks.
fn system_body(fonts: &mut mioui::FontDefinitions) {
    use std::sync::{Arc, OnceLock};
    static FACES: OnceLock<Vec<(&str, Arc<mioui::FontData>)>> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        let Some(root) = std::env::var_os("WINDIR") else {
            return Vec::new();
        };
        let dir = std::path::PathBuf::from(root).join("Fonts");
        ["msyh.ttc", "segoeui.ttf", "seguisb.ttf", "msyhbd.ttc"]
            .into_iter()
            .filter_map(|file| {
                let bytes = std::fs::read(dir.join(file)).ok()?;
                // Centre Han strokes and Latin capitals on the same optical axis as icons.
                let font = mioui::FontData::from_owned(bytes).tweak(mioui::FontTweak {
                    y_offset_factor: if file.starts_with("msyh") {
                        -0.074
                    } else {
                        -0.043
                    },
                    ..Default::default()
                });
                Some((file, Arc::new(font)))
            })
            .collect()
    });
    for (name, data) in faces {
        fonts.font_data.insert((*name).into(), Arc::clone(data));
        if matches!(*name, "seguisb.ttf" | "msyhbd.ttc") {
            continue;
        }
        fonts
            .families
            .entry(mioui::FontFamily::Proportional)
            .or_default()
            .insert(0, (*name).into());
    }
    let mut heading = fonts.families[&mioui::FontFamily::Proportional].clone();
    for name in ["msyhbd.ttc", "seguisb.ttf"] {
        if fonts.font_data.contains_key(name) {
            heading.insert(0, name.into());
        }
    }
    fonts
        .families
        .entry(mioui::FontFamily::Name("heading".into()))
        .or_insert(heading);
}

fn effects_enabled() -> bool {
    material::effects_enabled()
}
mod material;

impl WindowActions<Window> for Windows {
    fn execute(&self, w: &Window, action: &mioui::ViewportCommand) -> Delivery {
        use mioui::ViewportCommand;
        match action {
            ViewportCommand::Focus => w.focus_window(),
            ViewportCommand::Title(t) => w.set_title(t),
            ViewportCommand::StartDrag => {
                if w.drag_window().is_err() {
                    return Delivery::Rejected;
                }
            }
            ViewportCommand::Minimized(v) => w.set_minimized(*v),
            ViewportCommand::Maximized(v) => w.set_maximized(*v),
            ViewportCommand::BeginResize(dir) => {
                use mioui::viewport::ResizeDirection as D;
                if w.drag_resize_window(match dir {
                    D::East => Resize::East,
                    D::West => Resize::West,
                    D::North => Resize::North,
                    D::South => Resize::South,
                    D::NorthEast => Resize::NorthEast,
                    D::NorthWest => Resize::NorthWest,
                    D::SouthEast => Resize::SouthEast,
                    D::SouthWest => Resize::SouthWest,
                })
                .is_err()
                {
                    return Delivery::Rejected;
                }
            }

            _ => return Delivery::Unsupported,
        }
        Delivery::Delivered
    }
}
impl InputMethod<Window, Ime> for Windows {
    fn caret(&self, w: &Window, area: Option<mioui::Rect>) -> Delivery {
        use winit::dpi::{LogicalPosition, LogicalSize};
        w.set_ime_allowed(area.is_some());
        if let Some(r) = area {
            w.set_ime_cursor_area(
                LogicalPosition::new(r.left(), r.top()),
                LogicalSize::new(r.width(), r.height()),
            );
        }
        Delivery::Delivered
    }
    fn translate(&self, event: Ime) -> Option<Composition> {
        Some(match event {
            Ime::Disabled => Composition::End,
            Ime::Commit(t) => Composition::Commit(t),
            Ime::Preedit(t, _) => Composition::Preedit(t),
            Ime::Enabled => return None,
        })
    }
}
#[cfg(feature = "file-drop")]
impl FileDrop<Window, WindowEvent> for Windows {
    fn translate(&self, _: &Window, event: WindowEvent) -> Option<DropInput> {
        let file = |path| mioui::DroppedFile { path: Some(path) };
        Some(match event {
            WindowEvent::HoveredFile(path) => DropInput::Hover(file(path)),
            WindowEvent::DroppedFile(path) => DropInput::Drop(file(path)),
            WindowEvent::HoveredFileCancelled => DropInput::Leave,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preedit_commit_and_end_have_distinct_semantics() {
        assert!(
            matches!(InputMethod::translate(&Windows,Ime::Preedit("ni".into(),Some((2,2)))),Some(Composition::Preedit(s)) if s=="ni")
        );
        assert!(
            matches!(InputMethod::translate(&Windows,Ime::Commit("你".into())),Some(Composition::Commit(s)) if s=="你")
        );
        assert!(matches!(
            InputMethod::translate(&Windows, Ime::Disabled),
            Some(Composition::End)
        ));
    }

    // Both processes only open and close the clipboard, never read or replace its data.
    #[test]
    fn clipboard_contention() {
        use std::{
            io::{BufRead, Read, Write},
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE,
        };
        let owner = unsafe {
            CreateWindowExW(
                0,
                windows_sys::core::w!("STATIC"),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!owner.is_null());
        struct Owner(HWND);
        impl Drop for Owner {
            fn drop(&mut self) {
                unsafe {
                    DestroyWindow(self.0);
                }
            }
        }
        let _owner = Owner(owner);
        let lock = || {
            let start = Instant::now();
            loop {
                if let Some(guard) = ClipboardLock::acquire(owner) {
                    return guard;
                }
                assert!(start.elapsed() < Duration::from_secs(2));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        if std::env::var_os("MIOUI_TEST_CLIPBOARD_LOCK").is_some() {
            let _guard = lock();
            println!("clipboard acquired");
            std::io::stdout().flush().unwrap();
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
            return;
        }
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::clipboard_contention", "--nocapture"])
            .env("MIOUI_TEST_CLIPBOARD_LOCK", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
        assert!(output
            .by_ref()
            .lines()
            .map_while(std::result::Result::ok)
            .any(|s| s.contains("clipboard acquired")));
        let blocked = ClipboardLock::acquire(owner).is_none();
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
        assert!(blocked);
        drop(lock());
    }
}

#[test]
fn service_registry_tracks_optional_providers() {
    let set = extensions();
    assert_eq!(
        set.get::<dyn FileDrag<isize>>().is_some(),
        cfg!(feature = "file-drag")
    );
    assert_eq!(
        set.get::<dyn FileDrop<Window, winit::event::WindowEvent>>()
            .is_some(),
        cfg!(feature = "file-drop")
    );
    assert_eq!(
        set.get::<dyn Backdrop<Native>>().is_some(),
        cfg!(feature = "backdrop")
    );
    assert!(set.get::<dyn Clipboard<Native>>().is_some());
}
