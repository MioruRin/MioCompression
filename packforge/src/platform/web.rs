use std::ffi::c_void;
use std::ptr;

use super::Windows;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
pub trait Web: Sync {
    fn open_url(&self, url: &str);
    fn redirect(&self, host: &str, path: &str) -> Result<String, String>;
}
pub fn client() -> &'static dyn Web {
    &Windows
}
impl Web for Windows {
    /// 用系统默认浏览器打开一个链接。
    fn open_url(&self, url: &str) {
        let op = wide("open");
        let u = wide(url);
        // SAFETY: 两个字符串都在本次调用期间存活；失败也只是「没打开」，没有可回收的东西
        unsafe {
            ShellExecuteW(
                ptr::null_mut::<c_void>() as HWND,
                op.as_ptr(),
                u.as_ptr(),
                ptr::null(),
                ptr::null(),
                1, // SW_SHOWNORMAL
            );
        }
    }

    // ---- WinHTTP -------------------------------------------------------------

    /// 发一个 https GET，**不跟随重定向**，返回 302 的 `Location`。
    fn redirect(&self, host: &str, path: &str) -> Result<String, String> {
        let agent = wide("MioCompression");
        let host_w = wide(host);
        let path_w = wide(path);
        let verb = wide("GET");
        let headers = wide("User-Agent: MioCompression\r\nAccept: text/html\r\n");

        // SAFETY: 所有入参都是本次调用期间有效的宽字符串；句柄按创建顺序逐个关闭
        unsafe {
            let session = WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            );
            if session.is_null() {
                return Err("无法初始化 WinHTTP".into());
            }
            // 解析 / 连接 / 发送 / 接收各给一段：最坏十几秒结束，界面靠轮询不会卡
            WinHttpSetTimeouts(session, 4000, 4000, 6000, 8000);

            let conn = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
            if conn.is_null() {
                WinHttpCloseHandle(session);
                return Err(format!("连接 {host} 失败"));
            }
            let req = WinHttpOpenRequest(
                conn,
                verb.as_ptr(),
                path_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            if req.is_null() {
                WinHttpCloseHandle(conn);
                WinHttpCloseHandle(session);
                return Err("创建请求失败".into());
            }

            let r = exchange(req, headers.as_ptr());
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            r
        }
    }
}
/// 发送请求并读状态码 / `Location`。句柄的关闭由调用方负责。
unsafe fn exchange(req: *mut c_void, headers: *const u16) -> Result<String, String> {
    // 关掉自动跟随：302 的 Location 本身就是答案
    let never: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    if WinHttpSetOption(
        req,
        WINHTTP_OPTION_REDIRECT_POLICY,
        &never as *const u32 as *const c_void,
        std::mem::size_of::<u32>() as u32,
    ) == 0
    {
        return Err("无法关闭自动重定向".into());
    }

    // dwHeadersLength = -1：头字符串以 NUL 结尾，长度由它自己算
    if WinHttpSendRequest(req, headers, u32::MAX, ptr::null(), 0, 0, 0) == 0 {
        return Err("请求发不出去（网络不通或被代理拦下）".into());
    }
    if WinHttpReceiveResponse(req, ptr::null_mut()) == 0 {
        return Err("等不到响应（可能超时）".into());
    }

    let mut status: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    if WinHttpQueryHeaders(
        req,
        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        ptr::null(),
        &mut status as *mut u32 as *mut c_void,
        &mut len,
        ptr::null_mut(),
    ) == 0
    {
        return Err("读不到 HTTP 状态码".into());
    }
    if status == 404 {
        return Err("仓库还没有发布版本".into());
    }
    if !(300..400).contains(&status) {
        return Err(format!("GitHub 返回 HTTP {status}"));
    }
    query_header(req, WINHTTP_QUERY_LOCATION).ok_or_else(|| "重定向响应里没有 Location".to_string())
}

/// 读一个字符串响应头：先问长度，再取内容（两次调用是 WinHTTP 的标准用法）。
unsafe fn query_header(req: *mut c_void, name: u32) -> Option<String> {
    let mut len: u32 = 0;
    WinHttpQueryHeaders(
        req,
        name,
        ptr::null(),
        ptr::null_mut(),
        &mut len,
        ptr::null_mut(),
    );
    if len == 0 {
        return None;
    }
    // 长度按字节算（含结尾 NUL），留一格余量
    let mut buf = vec![0u16; len as usize / 2 + 2];
    let mut got = (buf.len() * 2) as u32;
    if WinHttpQueryHeaders(
        req,
        name,
        ptr::null(),
        buf.as_mut_ptr() as *mut c_void,
        &mut got,
        ptr::null_mut(),
    ) == 0
    {
        return None;
    }
    let n = (got as usize / 2).min(buf.len());
    let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
    Some(String::from_utf16_lossy(&buf[..end]))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
