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
    fn GetOEMCP() -> u32;
    fn MultiByteToWideChar(
        code_page: u32,
        flags: u32,
        src: *const u8,
        src_len: i32,
        dst: *mut u16,
        dst_len: i32,
    ) -> i32;
}

/// 字节流按系统 OEM 代码页解成文本。PowerShell 的输出不是 UTF-8（报错信息是 GBK），
/// 按 UTF-8 解不开时走这里。
pub fn decode_oem(bytes: &[u8]) -> Option<String> {
    // SAFETY: 纯计算，指针与长度都来自同一个切片
    unsafe {
        let cp = GetOEMCP();
        let n = MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if n <= 0 {
            return None;
        }
        let mut buf = vec![0u16; n as usize];
        if MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, buf.as_mut_ptr(), n) != n {
            return None;
        }
        String::from_utf16(&buf).ok()
    }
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

// GWL_HWNDPARENT：改它就是把一个窗口挂到另一个窗口名下（从属窗口）
const GWL_HWNDPARENT: i32 = -8;

/// `ShellExecuteExW` 的参数块
#[repr(C)]
struct Sei {
    cb_size: u32,
    f_mask: u32,
    hwnd: Hwnd,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: Hwnd,
    lp_id_list: *mut c_void,
    lp_class: *const u16,
    hkey_class: *mut c_void,
    dw_hot_key: u32,
    h_icon_or_monitor: *mut c_void,
    h_process: *mut c_void,
}

/// SEE_MASK_NOCLOSEPROCESS：返回进程句柄，调用方随后用它判断子进程是否退出
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
const WAIT_TIMEOUT: u32 = 0x0102;

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteExW(info: *mut Sei) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn FlashWindowEx(info: *mut FlashwInfo) -> i32;
}

/// `FlashWindowEx` 的参数块
#[repr(C)]
struct FlashwInfo {
    cb_size: u32,
    hwnd: Hwnd,
    dw_flags: u32,
    u_count: u32,
    dw_timeout: u32,
}

/// FLASHW_ALL：标题栏和任务栏按钮一起闪
const FLASHW_ALL: u32 = 0x0000_0003;
/// FLASHW_TIMERNOFG：闪到设定次数就停，窗口回到前台时自动复位
const FLASHW_TIMERNOFG: u32 = 0x0000_000C;

#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(handle: *mut c_void, millis: u32) -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

/// 当前进程是否已拿到管理员令牌。
pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// 带参数启动时附加到父进程的控制台：程序以 GUI 子系统链接（双击不弹黑框），
/// 但 `--selftest` / `--list` 这类命令行任务的输出要能在终端里看见。
pub fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        /// ATTACH_PARENT_PROCESS = -1
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    unsafe {
        AttachConsole(0xFFFF_FFFF);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 用 UAC 提权启动自己并带上参数，返回子进程句柄（调用方用它轮询退出、最后 `CloseHandle`）。
///
/// 用 `ShellExecuteExW` 而不是 `ShellExecuteW`：后者拿不到进程句柄，
/// 父进程就无从知道「子进程是否还在跑」，只能自己退出完事。
/// 返回 `Err(1223)` 表示用户点了「否」——调用方应提示「权限不足」。
pub fn elevate_process(args: &[String]) -> std::result::Result<isize, u32> {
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
    let mut info = Sei {
        cb_size: std::mem::size_of::<Sei>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: 0,
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: cmd.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: 1,
        h_inst_app: 0,
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        // ShellExecuteEx 的失败码走 GetLastError，但 UAC 被拒时 hInstApp 里是 SE_ERR_ACCESSDENIED
        return Err(1223);
    }
    let h = info.h_process as isize;
    if h == 0 {
        return Err(1);
    }
    Ok(h)
}

/// 提权子进程是否已经退出
pub fn process_exited(handle: isize) -> bool {
    unsafe { WaitForSingleObject(handle as *mut c_void, 0) != WAIT_TIMEOUT }
}

/// 释放 `elevate_process` 返回的进程句柄
pub fn close_process(handle: isize) {
    unsafe {
        CloseHandle(handle as *mut c_void);
    }
}

/// 提醒用户看这扇窗：任务栏按钮闪几下，窗口回到前台后停。
///
/// 任务卡住等用户拍板（同名冲突 / 补输密码）而窗口正被别的程序盖住时用。
/// 不用 `SetForegroundWindow`：系统只允许前台进程抢焦点，从后台硬抢会被静默拒绝，
/// 闪任务栏才是 Windows 认可的做法（和资源管理器复制完的提示一个机制）。
pub fn attention(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    let mut info = FlashwInfo {
        cb_size: std::mem::size_of::<FlashwInfo>() as u32,
        hwnd,
        dw_flags: FLASHW_ALL | FLASHW_TIMERNOFG,
        u_count: 4,
        dw_timeout: 0,
    };
    unsafe {
        FlashWindowEx(&mut info);
    }
}

/// 把 `child` 挂到 `owner` 名下，成为从属窗口：
/// 始终在 owner 上方、跟随 owner 最小化/还原、任务栏不再单列、关闭 owner 时一起关。
/// 它仍然可以拖到 owner 的范围之外，也保留自己的标题栏。
pub fn set_owner(child: Hwnd, owner: Hwnd) {
    if child == 0 || owner == 0 {
        return;
    }
    unsafe {
        SetWindowLongPtrW(child, GWL_HWNDPARENT, owner);
    }
}
