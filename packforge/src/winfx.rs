//! Windows 原生外观：无边框窗口的边框补正、系统信息读取。
//!
//! 所有自绘窗口共用边框补正。主窗口可单独申请 DWM 系统背景。

use std::ffi::c_void;

use crate::material::WindowMaterial;
use raw_window_handle::RawWindowHandle;

type Hwnd = isize;

// dwmapi 属性编号（Win11 SDK）
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
/// 窗口 1px 边框色。不设的话系统在失焦时用浅灰，深色客户区外会出现一圈白边。
const DWMWA_BORDER_COLOR: u32 = 34;
// DWM_WINDOW_CORNER_PREFERENCE
const DWMWCP_ROUNDSMALL: i32 = 3; // Match the compact corners of in-app dialogs.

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
    fn FindWindowExW(parent: Hwnd, after: Hwnd, class: *const u16, title: *const u16) -> Hwnd;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn IsZoomed(hwnd: Hwnd) -> i32;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
}

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: Hwnd, pfn: SubclassProc, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(hwnd: Hwnd, pfn: SubclassProc, id: usize) -> i32;
    fn DefSubclassProc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
}

const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCACTIVATE: u32 = 0x0086;
const SM_CYSIZEFRAME: i32 = 33;
const SM_CXPADDEDBORDER: i32 = 92;

#[repr(C)]
#[derive(Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct NcParams {
    rgrc: [WinRect; 3],
    lppos: *mut c_void,
}

type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

const WM_STYLECHANGING: u32 = 0x007C;
const WM_NCDESTROY: u32 = 0x0082;
const FRAME_ID: usize = 0x4D43_4E43;

#[repr(C)]
struct StyleChange {
    old: u32,
    new: u32,
}

// 只管理应用自绘窗口。文件对话框和其他系统窗口由 Windows 自己绘制。
unsafe extern "system" fn nc_proc(
    hwnd: Hwnd,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _data: usize,
) -> isize {
    match msg {
        WM_STYLECHANGING if wp as i32 == GWL_STYLE && lp != 0 => {
            // 只修改待提交的样式，避免在窗口过程内递归调用 SetWindowLong。
            let style = &mut *(lp as *mut StyleChange);
            style.new &= !(WS_CAPTION as u32);
            0
        }
        WM_NCCALCSIZE if wp != 0 => {
            if lp != 0 && IsZoomed(hwnd) != 0 {
                let dpi = GetDpiForWindow(hwnd);
                let frame = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                    + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                (*(lp as *mut NcParams)).rgrc[0].top += frame;
            }
            0
        }
        // -1 保留激活处理，禁止默认过程重画非客户区。
        WM_NCACTIVATE => DefSubclassProc(hwnd, msg, wp, -1),
        WM_NCPAINT => 0,
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, nc_proc, id);
            DefSubclassProc(hwnd, msg, wp, lp)
        }
        _ => DefSubclassProc(hwnd, msg, wp, lp),
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(buffer: *mut MemStatusEx) -> i32;
    fn GetOEMCP() -> u32;
    fn GetCurrentProcessId() -> u32;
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
        let n = MultiByteToWideChar(
            cp,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if n <= 0 {
            return None;
        }
        let mut buf = vec![0u16; n as usize];
        if MultiByteToWideChar(
            cp,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            buf.as_mut_ptr(),
            n,
        ) != n
        {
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

/// Windows 11 22621 起的公开接口。四个边距均为 -1 时，DWM 可在整个客户区的
/// 透明像素下合成材质。任一步失败都撤销扩展，调用方继续画完整实色背景。
pub fn set_backdrop(hwnd: Hwnd, material: WindowMaterial) -> bool {
    // The window is owned by this thread and is rebound when recreated.
    unsafe { mioui::windows::set_backdrop(hwnd, material) }
}

/// 初始化自绘窗口。只有首次绑定时才重算边框，切换主题只更新 DWM 颜色。
pub fn prepare(hwnd: Hwnd, pal: &crate::theme::Pal) -> bool {
    unsafe {
        if SetWindowSubclass(hwnd, nc_proc, FRAME_ID, 0) == 0 {
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        let wanted = (style & !WS_CAPTION) | WS_THICKFRAME;
        if style != wanted {
            SetWindowLongW(hwnd, GWL_STYLE, wanted);
        }
        let corner = DWMWCP_ROUNDSMALL;
        DwmSetWindowAttribute(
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
    set_dark_title(hwnd, pal);
    true
}

pub fn bind_child(title: &str, parent: Option<Hwnd>, pal: &crate::theme::Pal) -> Option<Hwnd> {
    let h = find_window(title)?;
    if Some(h) == parent || !prepare(h, pal) {
        return None;
    }
    if let Some(owner) = parent {
        set_owner(h, owner);
    }
    Some(h)
}

/// 直接改窗口文字。走 `ViewportCommand::Title` 时 winit 会重新应用一遍窗口属性，
/// 样式（含 `WS_CAPTION`）有机会被写回来；这里绕过它，只动文字。
pub fn set_text(hwnd: Hwnd, text: &str) {
    if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let w = wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

/// 深色标题栏/边框（即使我们用自绘标题栏，任务栏预览和边框也吃这个设置）
pub fn set_dark_title(hwnd: Hwnd, pal: &crate::theme::Pal) {
    let v: i32 = pal.dark as i32;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &v as *const i32 as *const c_void,
            4,
        );
    }
    set_border(hwnd, pal);
}

/// 边框色设成窗口自身底色，等于「看不见边框」；失焦时也不会跳出系统浅灰。
///
/// COLORREF 是 0x00BBGGRR，不是 RGB 顺序。
fn set_border(hwnd: Hwnd, pal: &crate::theme::Pal) {
    let color = pal.bg;
    let c = u32::from_le_bytes([color.r(), color.g(), color.b(), 0]);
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
/// 第二 viewport（任务窗口）拿不到 MioUI 的 `Frame`，也就没有 raw handle；
/// 但它的标题是我们自己定的，只能靠标题找回来。
fn find_window(title: &str) -> Option<Hwnd> {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // 同名归档可能同时由多个进程打开，只认领自己的窗口。
    let mut h = 0;
    loop {
        h = unsafe { FindWindowExW(0, h, std::ptr::null(), wide.as_ptr()) };
        if h == 0 {
            return None;
        }
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
        }
        if pid == std::process::id() {
            return Some(h);
        }
    }
}

fn memory_status() -> Option<MemStatusEx> {
    let mut m = MemStatusEx {
        length: std::mem::size_of::<MemStatusEx>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) };
    (ok != 0 && m.total_phys > 0).then_some(m)
}

pub fn available_ram() -> Option<u64> {
    memory_status().map(|m| m.avail_phys)
}

pub fn total_ram_gb() -> Option<f64> {
    memory_status().map(|m| m.total_phys as f64 / 1024.0 / 1024.0 / 1024.0)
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

/// FLASHW_TRAY：只闪任务栏按钮。
///
/// **不能用 `FLASHW_CAPTION`（`FLASHW_ALL` 含它）**：那是让 DWM 去闪标题栏，
/// 而无边框窗口的 NC 早已被摘掉，这个调用会逼 DWM 重新绘制一遍非客户区，
/// 于是系统标题栏和右上角三个按钮凭空露出来几帧——和「抢焦点」一模一样的那种返祖。
/// 我们要的本来就是「提醒用户去看这扇窗」，任务栏按钮足够。
const FLASHW_TRAY: u32 = 0x0000_0002;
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
///
/// `owner` 写成 `Sei.hwnd`，和系统对话框一样必须挂 owner：不挂的话 UAC 提示
/// 不属于任何窗口，确认之后激活权还回来时窗口不会重新激活，DWM 会拿旧帧
/// 重画一次 NC——就是那下返祖。
pub fn elevate_process(args: &[String], owner: Hwnd) -> std::result::Result<isize, u32> {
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
        hwnd: owner,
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
///
/// **窗口已经在前台就什么都不做。** 用户正看着弹窗，闪它既没有意义，
/// 又会触发一次窗口框架重绘——无边框窗口在那一瞬会露出系统标题栏和三个按钮。
/// 「本进程的任意窗口在前台」都算，因为任务窗口挂在主窗口之上，用户看到的是同一片界面。
pub fn attention(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid != 0 && pid == GetCurrentProcessId() {
            return;
        }
    }
    let mut info = FlashwInfo {
        cb_size: std::mem::size_of::<FlashwInfo>() as u32,
        hwnd,
        dw_flags: FLASHW_TRAY | FLASHW_TIMERNOFG,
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
fn set_owner(child: Hwnd, owner: Hwnd) {
    if child == 0 || owner == 0 {
        return;
    }
    unsafe {
        SetWindowLongPtrW(child, GWL_HWNDPARENT, owner);
    }
}
