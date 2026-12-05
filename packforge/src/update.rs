//! 检查更新：用系统自带的 WinHTTP 问一次 GitHub 的最新 Release。
//!
//! 为什么不用 HTTP 客户端 crate：本工程的依赖全部离线可构建，再拉一套
//! `ureq` / `reqwest` + TLS 栈（rustls / native-tls + hyper）进来，依赖树要胖一圈，
//! 而证书根、系统代理、时钟偏差这些坑还是得自己处理。WinHTTP 每个 Windows 上都有，
//! https、系统代理、证书链都由它负责，这里只发一个 GET。
//!
//! 线程模型与其它后台任务一致：`App::start_update` 起工作线程，
//! `App::poll_update` 每帧收一次结果。网络不通时 WinHTTP 会一直阻塞到超时，
//! 所以**不能**在 UI 线程上调用 [`State::fetch`]。

use std::ffi::c_void;
use std::ptr;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;

/// 仓库主页（关于页的「打开仓库」直连这里）
pub const REPO_URL: &str = "https://github.com/MioruRin/MioCompression";

/// 取「最新发行版」的公开接口。不需要 token，但**必须**带 User-Agent——
/// GitHub 对没有 UA 的请求直接回 403。
const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/MioruRin/MioCompression/releases/latest";

/// 检查结果。放在 `App::ui` 里当界面状态，所以是纯数据、可 `Clone`。
#[derive(Clone, PartialEq, Eq)]
pub enum State {
    /// 还没查过
    Idle,
    /// 工作线程正在查
    Checking,
    /// 已是最新
    Latest,
    /// 有更新：`tag` 形如 `v0.2.0`，`url` 是 Release 页面
    Newer { tag: String, url: String },
    /// 失败原因（网络不通 / 被限流 / 接口字段变了）
    Failed(String),
}

/// 查一次最新发行版，返回 `(tag, release 页面)`。
///
/// **阻塞调用**，只能在后台线程里跑。
pub fn latest_release() -> Result<(String, String), String> {
    let body = get(API_HOST, API_PATH)?;
    let tag = json_value(&body, "tag_name").ok_or("接口返回里没有 tag_name")?;
    let url = json_value(&body, "html_url").ok_or("接口返回里没有 html_url")?;
    Ok((tag, url))
}

/// 远端版本是否比本地新。两边的写法都可能是 `v0.2.0` / `0.2` / `0.2.0-beta.1`，
/// 只比前三段数字，预发布后缀不参与——`v0.2.0-beta` 也算「有新东西」。
pub fn is_newer(remote: &str, local: &str) -> bool {
    let a = version_parts(remote);
    let b = version_parts(local);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// 用系统默认浏览器打开一个链接。
pub fn open_url(url: &str) {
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

// ---- 版本号 --------------------------------------------------------------

/// 取所有数字段：`v0.2.0` → `[0, 2, 0]`；`0.2.0-beta.1` → `[0, 2, 0, 1]`。
/// 最后那段 `1` 落在 patch 之后，比较时不会顶替 patch。
fn version_parts(s: &str) -> Vec<u32> {
    s.trim()
        .trim_start_matches(['v', 'V'])
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect()
}

// ---- 极简 JSON 取字段 ------------------------------------------------------
//
// 只要 tag_name 与 html_url 两个字符串字段，为此引 serde_json 不值得。
// 手找 `"key"` + 冒号 + 引号串，反斜杠转义按 JSON 规则吃掉一层。

fn json_value(body: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let after = body.find(&pat)? + pat.len();
    let rest = body[after..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for c in rest.chars() {
        if esc {
            out.push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

// ---- WinHTTP -------------------------------------------------------------

/// 发一个 https GET，返回响应体。
fn get(host: &str, path: &str) -> Result<String, String> {
    let agent = wide("MioCompression");
    let host_w = wide(host);
    let path_w = wide(path);
    let verb = wide("GET");
    let headers = wide("User-Agent: MioCompression\r\nAccept: application/vnd.github+json\r\n");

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

/// 发送 + 收状态码 + 读正文。句柄的关闭由调用方负责。
unsafe fn exchange(req: *mut c_void, headers: *const u16) -> Result<String, String> {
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
    if status != 200 {
        return Err(match status {
            // GitHub 的未认证接口按 IP 限流（每小时 60 次）。家里/公司共用出口 IP 时
            // 很容易被别人用光，表现就是「刚打开就报限流」——不是本程序的 bug
            403 => "GitHub 接口限流（403，未登录每小时 60 次），请稍后再试".to_string(),
            404 => "仓库还没有发布版本（404）".to_string(),
            s => format!("接口返回 HTTP {s}"),
        });
    }

    let mut buf = vec![0u8; 8192];
    let mut out: Vec<u8> = Vec::new();
    loop {
        let mut n: u32 = 0;
        if WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n) == 0 {
            return Err("读取响应中断".into());
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        // 这个接口的响应只有几 KB；超过 1MB 一定不是我们要的东西
        if out.len() > 1 << 20 {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(is_newer("v1.0.0-beta.2", "0.9.9"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        // 解析不出数字就不算「有更新」，免得界面永远提示升级
        assert!(!is_newer("latest", "0.1.0"));
    }

    #[test]
    fn json_takes_string_field() {
        let body = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/a/b/releases/tag/v0.2.0","draft":false}"#;
        assert_eq!(json_value(body, "tag_name").unwrap(), "v0.2.0");
        assert_eq!(
            json_value(body, "html_url").unwrap(),
            "https://github.com/a/b/releases/tag/v0.2.0"
        );
        assert!(json_value(body, "missing").is_none());
    }

    /// 反斜杠转义要吃掉一层：接口换了编码风格也不会把 `\"` 原样塞进界面。
    #[test]
    fn json_unescapes_quotes() {
        assert_eq!(json_value(r#"{"a":"x\"y"}"#, "a").unwrap(), "x\"y");
    }

    /// 真连一次 GitHub。带 `#[ignore]`：离线构建与 CI 不会碰网络，
    /// 但改了接口或怀疑「检查更新为什么总失败」时，
    /// `cargo test --bins live_api -- --ignored` 一条命令就能分清是网络还是解析。
    #[test]
    #[ignore]
    fn live_api_reachable() {
        match latest_release() {
            Ok((tag, url)) => {
                assert!(!tag.is_empty());
                assert!(url.starts_with("https://"), "Release 页面不像个链接：{url}");
            }
            // 403 = 本机 IP 被限流，404 = 仓库还没发过版本：能收到状态码就说明
            // 域名、TLS、请求头都通了，只是这次没拿到 JSON
            Err(e) => assert!(
                e.contains("403") || e.contains("404"),
                "网络或 TLS 层面失败：{e}"
            ),
        }
    }
}
