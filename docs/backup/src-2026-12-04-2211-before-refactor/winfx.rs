//! Windows 原生外观：无边框窗口的边框补正、系统信息读取。
//!
//! 不做任何背景材质/毛玻璃——纯不透明界面，配合自绘标题栏就是完整的无边框外观。
//! 只保留两件事：清掉系统标题栏按钮（圆角 + 阴影依赖 WS_THICKFRAME）、
//! 以及深色标题栏标记（任务栏预览和边框颜色吃这个设置）。

use std::ffi::c_void;

use raw_window_handle::RawWindowHandle;

type Hwnd = isize;

// dwmapi 属性编号（Win11 SDK）
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
/// 窗口 1px 边框色。不设的话系统在失焦时用浅灰，深色客户区外会出现一圈白边。
const DWMWA_BORDER_COLOR: u32 = 34;

// DWM_WINDOW_CORNER_PREFERENCE
const DWMWCP_ROUND: i32 = 2;

// 窗口样式位
const GWL_STYLE: i32 = -16;
const WS_THICKFRAME: i32 = 0x0004_0000;
/// `WS_BORDER | WS_DLGFRAME`：有它就等于「有标题栏」，DWM 会在右上角补画
/// 系统的最小化/最大化/关闭三个按钮——这正是自绘标题栏上「套娃」的来源。
const WS_CAPTION: i32 = 0x00C0_0000;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;

#[repr(C)]
#[derive(Default)]
struct MemStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, value: *const c_void, size: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
    fn SetWindowLongW(hwnd: Hwnd, index: i32, value: i32) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn SetWindowPos(
        hwnd: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(buffer: *mut MemStatusEx) -> i32;
}

/// 从 raw-window-handle 取 HWND。调用方拿到的是 `WindowHandle<'_>`，这里只处理裸句柄，
/// 免去把生命周期绑进模块。
pub fn hwnd_from_raw(handle: RawWindowHandle) -> Option<Hwnd> {
    match handle {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

/// 每帧兜底：winit 在焦点/缩放/DPI 事件后会按自己的窗口属性重写样式，
/// 把 `WS_CAPTION` 带回来，系统的那套按钮就又冒出来了。只在真的被带回来时改。
/// 返回 true 表示这一次确实动过样式。
pub fn ensure_no_caption(hwnd: Hwnd) -> bool {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        if style & WS_CAPTION == 0 {
            return false;
        }
        let want = (style & !WS_CAPTION) | WS_THICKFRAME;
        SetWindowLongW(hwnd, GWL_STYLE, want);
        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        true
    }
}

/// 无边框窗口的一次性修正：清掉系统标题栏按钮、补回圆角。
///
/// `WS_THICKFRAME` 必须保留：DWM 的圆角、外阴影都依赖它，贴边缩放的命中区也靠它。
pub fn prepare(hwnd: Hwnd, dark: bool) -> Result<(), String> {
    let _ = ensure_no_caption(hwnd);
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const i32 as *const c_void,
            4,
        );
    }
    set_dark_title(hwnd, dark);
    Ok(())
}

/// 系统对话框开/关的前后时刻，把 NC 状态整个刷一遍。
///
/// 现象：点「选择文件」时，自绘窗口会**闪一下系统标题栏**再变回来。
/// 原因是系统对话框抢走激活权的那一瞬间，DWM 可能拿窗口重定向表面里的旧帧
/// （建窗时带 caption 的那一版）重画一次 NC，缓存帧不刷新就一直存在。
///
/// 做法：把样式、边框色、圆角重新写一遍，并强制 `SWP_FRAMECHANGED` 让 DWM
/// 丢掉旧帧重算。只在开/关两个时刻调用，不在每帧调用——每帧重算反而会闪。
pub fn refresh(hwnd: Hwnd, dark: bool) {
    if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let _ = ensure_no_caption(hwnd);
    set_dark_title(hwnd, dark);
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const i32 as *const c_void,
            4,
        );
        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// 深色标题栏/边框（即使我们用自绘标题栏，任务栏预览和边框也吃这个设置）
pub fn set_dark_title(hwnd: Hwnd, dark: bool) {
    let v: i32 = dark as i32;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &v as *const i32 as *const c_void,
            4,
        );
    }
    set_border(hwnd, dark);
}

/// 边框色设成窗口自身底色，等于「看不见边框」；失焦时也不会跳出系统浅灰。
///
/// COLORREF 是 0x00BBGGRR，不是 RGB 顺序。
fn set_border(hwnd: Hwnd, dark: bool) {
    let c: u32 = if dark { 0x0017_110F } else { 0x00FA_F6F4 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &c as *const u32 as *const c_void,
            4,
        );
    }
}

/// 按窗口标题找本进程自己开的窗口。
///
/// 第二 viewport（任务窗口）拿不到 eframe 的 `Frame`，也就没有 raw handle；
/// 但它的标题是我们自己定的，只能靠标题找回来。
pub fn find_window(title: &str) -> Option<Hwnd> {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let h = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    (h != 0 && unsafe { IsWindow(h) } != 0).then_some(h)
}

/// 物理内存总量（GB）。用于「实际硬件」那一栏。
pub fn total_ram_gb() -> Option<f64> {
    let mut m = MemStatusEx {
        length: std::mem::size_of::<MemStatusEx>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) };
    (ok != 0 && m.total_phys > 0).then(|| m.total_phys as f64 / 1024.0 / 1024.0 / 1024.0)
}

/// 系统名称 + 版本号，从注册表读（这是唯一稳定来源，GetVersionEx 早已会骗人）。
pub fn os_label() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
        .ok();
    let read = |name: &str| -> Option<String> { key.as_ref()?.get_value::<String, _>(name).ok() };
    let product = read("ProductName").unwrap_or_else(|| "Windows".into());
    let build = read("CurrentBuildNumber").unwrap_or_default();
    let display = read("DisplayVersion").unwrap_or_default();
    // 注册表里 Win11 仍写着 Windows 10，按内部版本号纠正
    let build_no: u32 = build.parse().unwrap_or(0);
    let name = if build_no >= 22000 {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    match (display.is_empty(), build.is_empty()) {
        (false, false) => format!("{name} {display} · {build}"),
        (_, false) => format!("{name} · {build}"),
        _ => name,
    }
}

// ---- UAC 提权 -------------------------------------------------------------

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: Hwnd,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> *mut c_void;
}

/// 当前进程是否已拿到管理员令牌。
pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 用 UAC 提权重启自己并带上参数。
///
/// 返回 `Err(1223)` 表示用户点了「否」——调用方应提示「权限不足」。
pub fn elevate(args: &[String]) -> std::result::Result<(), u32> {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return Err(1),
    };
    let quote = |s: &str| {
        if s.contains(' ') || s.contains('\t') {
            format!("\"{}\"", s.replace('"', "\\\""))
        } else {
            s.to_string()
        }
    };
    let params = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let cmd = wide(&params);
    let r = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            cmd.as_ptr(),
            std::ptr::null(),
            1,
        )
    } as usize;
    if r > 32 {
        Ok(())
    } else {
        Err(r as u32)
    }
}

/// 提权后的命令行任务没有界面，用系统消息框给出结果。
pub fn message_box(text: &str, title: &str, error: bool) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: Hwnd, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    let t = wide(text);
    let c = wide(title);
    unsafe {
        MessageBoxW(0, t.as_ptr(), c.as_ptr(), if error { 0x10 } else { 0x40 });
    }
}
