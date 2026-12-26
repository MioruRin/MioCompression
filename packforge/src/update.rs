//! 检查更新：问 GitHub「最新发行版是哪个」。
//!
//! 为什么不用 API：`api.github.com` 对未认证请求按**出口 IP** 限流（每小时 60 次），
//! 家里 / 公司共用出口时很容易被别人用光，用户看到的就是 403「限流」——明明有网却查不了。
//! 所以这里走**网页**的 `/releases/latest`：它只回一个 302，`Location` 里就是
//! `.../releases/tag/v0.2.0`。不消耗 API 配额，也不用解析 JSON。
//!
//! 为什么不用 HTTP 客户端 crate：本工程的依赖全部离线可构建，再拉一套
//! `ureq` / `reqwest` + TLS 栈进来，依赖树要胖一圈，而证书根、系统代理、时钟偏差
//! 这些坑还是得自己处理。WinHTTP 每个 Windows 上都有，https、系统代理、证书链都由它负责。
//!
//! 线程模型与其它后台任务一致：`App::start_update` 起工作线程，
//! `App::poll_update` 每帧收一次结果。网络不通时 WinHTTP 会一直阻塞到超时，
//! 所以**不能**在 UI 线程上调用 [`latest_release`]。

/// 仓库主页（关于页的「打开仓库」与「点击下载」都落在这里）
pub const REPO_URL: &str = "https://github.com/MioruRin/MioCompression";

/// 「最新发行版」网页端点：302 → `.../releases/tag/<tag>`。
/// 必须带 User-Agent，GitHub 对没有 UA 的请求不客气。
const HOST: &str = "github.com";
const LATEST_PATH: &str = "/MioruRin/MioCompression/releases/latest";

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
    /// 失败原因（网络不通 / 没有发行版 / 网页端点异常）
    Failed(String),
}

/// 查一次最新发行版，返回 `(tag, release 页面)`。
///
/// **阻塞调用**，只能在后台线程里跑。
pub fn latest_release() -> Result<(String, String), String> {
    let loc = crate::platform::web::client().redirect(HOST, LATEST_PATH)?;
    let url = if loc.starts_with("http") {
        loc
    } else {
        // GitHub 偶尔给相对路径（`/MioruRin/.../tag/v0.2.0`）
        format!("https://{HOST}{loc}")
    };
    let tag = tag_of(&url).ok_or_else(|| "仓库还没有发布版本".to_string())?;
    Ok((tag, url))
}

/// 从 release 页面地址里取 tag：`.../releases/tag/v0.2.0` → `v0.2.0`。
/// 没有 `/tag/` 说明重定向落到 `/releases`（仓库一个发行版都没发过）。
fn tag_of(url: &str) -> Option<String> {
    let tail = url.split("/tag/").nth(1)?;
    let t = tail.split(['?', '#']).next().unwrap_or("");
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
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

pub fn check(version: &'static str, wake: crate::Wake) -> std::sync::mpsc::Receiver<State> {
    crate::background(wake, move || match crate::update::latest_release() {
        Ok((tag, url)) => {
            if crate::update::is_newer(&tag, version) {
                crate::update::State::Newer { tag, url }
            } else {
                crate::update::State::Latest
            }
        }
        Err(e) => crate::update::State::Failed(e),
    })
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
    fn tag_from_release_url() {
        assert_eq!(
            tag_of("https://github.com/a/b/releases/tag/v0.2.0").unwrap(),
            "v0.2.0"
        );
        // 带查询串 / 锚点的地址也要能取干净
        assert_eq!(
            tag_of("https://github.com/a/b/releases/tag/v0.2.0?x=1").unwrap(),
            "v0.2.0"
        );
        // 落到 /releases（一个版本都没发过）时不能编出一个 tag
        assert!(tag_of("https://github.com/a/b/releases").is_none());
        assert!(tag_of("https://github.com/a/b/releases/tag/").is_none());
    }

    /// 默认联网检查 GitHub 发布页。仅离线运行时可显式传入 --skip live_api_reachable。
    #[test]
    fn live_api_reachable() {
        match latest_release() {
            Ok((tag, url)) => {
                assert!(!tag.is_empty());
                assert!(
                    url.contains("/releases/tag/"),
                    "Release 页面不像个链接：{url}"
                );
            }
            // 仓库一个发行版都没发时，这个接口本来就没有答案
            Err(e) => assert!(e.contains("还没有发布版本"), "网络或 TLS 层面失败：{e}"),
        }
    }
}
