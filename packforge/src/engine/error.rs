//! 类型化失败：任务为什么没做完。
//!
//! 以前错误以字符串流转，界面靠 `msg.contains("拒绝访问")` 这类子串猜测该弹密码框、
//! 该提权还是该报错——措辞一改判断就失效。现在每个分支在源头抛出 [`Fail`]，
//! 沿 `anyhow` 的错误链传到顶层，界面按枚举分支处理。
//!
//! 第三方库的错误（IO / zip / unrar）在 [`classify`] 里按类型归类，
//! 子串匹配只作为个别只能拿到英文文本的库（unrar）的兜底。

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// 用户主动取消
    Cancelled,
    /// 归档已加密但没给密码
    NeedPassword,
    /// 给了密码但解不开
    WrongPassword,
    /// 目标位置没有写权限（携带路径，界面据此判断是否值得提权）
    AccessDenied(String),
    Other(String),
    /// 只收集未成功的归档，索引对应这次任务的输入顺序。
    Batch(Vec<(usize, Fail)>),
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fail::Cancelled => write!(f, "已取消"),
            Fail::NeedPassword => write!(f, "该归档已加密，请填写密码后重试"),
            Fail::WrongPassword => write!(f, "密码不正确，请核对后重试"),
            Fail::AccessDenied(p) => write!(f, "权限不足，无法写入：{p}"),
            Fail::Batch(items) => write!(f, "{} 个归档未解压", items.len()),
            Fail::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Fail {}

impl Fail {
    pub fn is_cancel(&self) -> bool {
        matches!(self, Fail::Cancelled)
    }

    /// 跨进程协议用的单字母编码（提权子进程与主进程之间只传文本行）。
    pub fn code(&self) -> &'static str {
        match self {
            Fail::Cancelled => "C",
            Fail::NeedPassword => "P",
            Fail::WrongPassword => "W",
            Fail::AccessDenied(_) => "A",
            Fail::Batch(_) => "B",
            Fail::Other(_) => "O",
        }
    }

    /// [`code`](Self::code) 的逆：`detail` 是路径（AccessDenied）或说明文字（Other）。
    pub fn from_code(code: &str, detail: &str) -> Fail {
        match code {
            "B" => Fail::Batch(Vec::new()),
            "C" => Fail::Cancelled,
            "P" => Fail::NeedPassword,
            "W" => Fail::WrongPassword,
            "A" => Fail::AccessDenied(detail.to_string()),
            _ => Fail::Other(detail.to_string()),
        }
    }

    /// 把任意错误归类成 [`Fail`]。
    ///
    /// 先沿错误链找已经类型化的 `Fail`，再看 IO 错误的种类，
    /// 最后才对整条链的文本做兜底匹配。
    pub fn classify(err: &anyhow::Error) -> Fail {
        for cause in err.chain() {
            if let Some(f) = cause.downcast_ref::<Fail>() {
                return f.clone();
            }
            if let Some(io) = cause.downcast_ref::<std::io::Error>() {
                if io.kind() == std::io::ErrorKind::PermissionDenied {
                    return Fail::AccessDenied(io.to_string());
                }
            }
        }
        let text = format!("{err:#}");
        let low = text.to_ascii_lowercase();
        if text.contains("已取消") || low.contains("cancelled by user") {
            return Fail::Cancelled;
        }
        if low.contains("password") && (low.contains("wrong") || low.contains("incorrect")) {
            return Fail::WrongPassword;
        }
        Fail::Other(text)
    }

    /// 给一段已经写好的说明补上上下文（路径等），保留类型化分类。
    pub fn other(msg: impl Into<String>) -> anyhow::Error {
        anyhow::Error::new(Fail::Other(msg.into()))
    }
}

/// 取消检查：所有循环的头部统一调它。
pub fn check(prog: &super::Progress) -> anyhow::Result<()> {
    prog.checkpoint();
    if prog.cancelled() {
        return Err(anyhow::Error::new(Fail::Cancelled));
    }
    Ok(())
}

/// 把一个普通错误包成「已取消」
pub fn bail_cancel() -> anyhow::Error {
    anyhow::Error::new(Fail::Cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_fails_through_context() {
        let e = anyhow::Error::new(Fail::Cancelled).context("解出失败：a.txt");
        assert_eq!(Fail::classify(&e), Fail::Cancelled);

        let io = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "os error 5");
        let e = anyhow::Error::new(io).context("创建失败：C:\\Windows\\x");
        assert!(matches!(Fail::classify(&e), Fail::AccessDenied(_)));

        let e = anyhow::anyhow!("损坏").context("读取失败");
        assert!(matches!(Fail::classify(&e), Fail::Other(_)));
    }
}
