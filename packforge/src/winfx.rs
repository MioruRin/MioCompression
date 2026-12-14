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
// 注：不再设 `DWMWA_NCRENDERING_POLICY = DWMNCRP_DISABLED`。
// 它确实能止住标题栏，但同时会废掉 DWM 对窗口的圆角与阴影（那两项依赖 NC），
// 每次重绘都变成「直角 + 白边」，看上去比标题栏更像返祖。正解是 `refresh()`：
// 在激活权被系统拿走/还回来的两个时刻丢一次 DWM 旧帧，平时不碰。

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
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn IsZoomed(hwnd: Hwnd) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: Hwnd, pfn: SubclassProc, id: usize, data: usize) -> i32;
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

/// 窗口过程的子类钩子：把非客户区高度固定为 0。
///
/// 这是「不再返祖」的结构性保证。以前的做法是每帧检查 `WS_CAPTION`，一旦被系统或
/// winit 写回来就改掉并 `SWP_FRAMECHANGED`——但重算 NC 的那一帧 DWM 已经把标题栏画
/// 出来了，用户看到的就是闪一下。只要有「重算 NC」这个动作，闪就一定会出现。
///
/// 这里在 `WM_NCCALCSIZE` 里直接返回 0（客户区 = 整个窗口矩形），
/// **无论谁把 `WS_CAPTION` 写回来、DWM 何时重算，非客户区的高度永远是 0**，
/// 标题栏和系统按钮没有地方可以画。UAC 安全桌面切换、全屏遮罩这类会强制整窗重算
/// 的场景也因此彻底失效。
///
/// 最大化时窗口会外扩一个边框宽（否则内容溢出屏幕），这里把客户区顶部收回来。
unsafe extern "system" fn nc_proc(
    hwnd: Hwnd,
    msg: u32,
    wp: usize,
    lp: isize,
    _id: usize,
    _data: usize,
) -> isize {
    if msg == WM_NCCALCSIZE && wp != 0 {
        if lp != 0 && IsZoomed(hwnd) != 0 {
            let frame = GetSystemMetrics(SM_CYSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
            let p = lp as *mut NcParams;
            (*p).rgrc[0].top += frame;
        }
        // 0 = 用（可能刚调整过的）rgrc[0] 作为客户区，非客户区宽度为 0
        return 0;
    }
    // 激活状态变化（点窗口、别的窗口关掉后焦点回来）是**另一条**路径：
    // 系统会在这里重画一次非客户区，那一瞬间就是「点勾选框 / 关掉资源管理器」
    // 时看到的返祖。返回 TRUE = 「NC 我已处理好，别再画」。
    // 顺手把样式位擦干净（只改位、不 SetWindowPos，所以不引发重排/重绘）。
    if msg == WM_NCACTIVATE {
        let _ = ensure_no_caption(hwnd);
        // 先让 winit 收到这条消息（它靠激活变化维护内部焦点状态），
        // 再把返回值改成 TRUE，告诉系统「NC 已处理，不要再画」。
        DefSubclassProc(hwnd, msg, wp, lp);
        return 1;
    }
    // 非客户区不画：高度本来就是 0，这条是保险（有些路径会绕过 NCCALCSIZE 直接要图）
    if msg == WM_NCPAINT {
        return 0;
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// 给窗口装上「非客户区恒为 0」的子类钩子。同一个 HWND 重复调用是安全的
/// （同 id 会替换旧过程），所以跟着 `prepare()` 走即可。
pub fn kill_nc(hwnd: Hwnd) {
    if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    unsafe {
        SetWindowSubclass(hwnd, nc_proc, 0x4D43_4E43, 0);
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

/// 每帧兜底：`WS_CAPTION` 被系统 / winit 写回来时改掉。
///
/// **只改样式位，绝不调 `SetWindowPos(SWP_FRAMECHANGED)`**：那个标志会让 DWM
/// 重新计算并绘制一遍非客户区，改一次就闪一次（UAC 前后、全屏遮罩弹出时最容易撞上）。
/// 视觉上已经由 `kill_nc()` 的非客户区高度 0 保证，这里只是把样式位保持干净——
/// DWM 的圆角与边框色判断吃它。
/// 返回 true 表示这一次确实动过样式（供诊断日志用）。
pub fn ensure_no_caption(hwnd: Hwnd) -> bool {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        if style & WS_CAPTION == 0 {
            return false;
        }
        let want = (style & !WS_CAPTION) | WS_THICKFRAME;
        SetWindowLongW(hwnd, GWL_STYLE, want);
        log_nc(hwnd, style);
        true
    }
}

/// 记一次「标题栏被写回来」的事件，落在 `%TEMP%\mio-nc.log`。
///
/// 只在真被写回时写（正常运行时文件为空）。返祖若还有残留，这份日志能直接回答
/// 「到底是谁、在什么时候把 `WS_CAPTION` 写回来的」，不必再靠猜。
fn log_nc(hwnd: Hwnd, style: i32) {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    let path = std::env::temp_dir().join("mio-nc.log");
    // 本次进程第一次写：先清掉上一次运行的旧内容，免得把两轮混在一起读
    if !STARTED.swap(true, Ordering::Relaxed) {
        let _ = std::fs::remove_file(&path);
    }
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    else {
        return;
    };
    // 限流：异常情况下别把磁盘刷爆
    if f.metadata().map(|m| m.len()).unwrap_or(0) > 200_000 {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let _ = writeln!(f, "{now} hwnd={hwnd} style={style:#010x}");
}

/// 无边框窗口的一次性修正：清掉系统标题栏按钮、补回圆角。
///
/// `WS_THICKFRAME` 必须保留：DWM 的圆角、外阴影都依赖它，贴边缩放的命中区也靠它。
pub fn prepare(hwnd: Hwnd, dark: bool) -> Result<(), String> {
    // 先把非客户区锁成 0 高：之后不管系统怎么重算框架，标题栏都没地方画。
    kill_nc(hwnd);
    let _ = ensure_no_caption(hwnd);
    unsafe {
        let corner = DWMWCP_ROUNDSMALL;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const i32 as *const c_void,
            4,
        );
    }
    set_dark_title(hwnd, dark);
    // 建窗那一帧 DWM 的窗口表面里还留着「带 caption 的版本」，不清掉就会在
    // 第一次被抢激活权时（对话框 / UAC）整块弹出来。这里先丢一次旧帧打底。
    refresh(hwnd, dark);
    Ok(())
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
        let corner = DWMWCP_ROUNDSMALL;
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
pub fn set_owner(child: Hwnd, owner: Hwnd) {
    if child == 0 || owner == 0 {
        return;
    }
    unsafe {
        SetWindowLongPtrW(child, GWL_HWNDPARENT, owner);
    }
}
