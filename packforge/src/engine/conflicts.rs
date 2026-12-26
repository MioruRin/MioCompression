//! 同名冲突：后台线程 ↔ 界面的询问闸门
//!
//! 后台线程撞到同名文件时串行排队，协调器按请求通知转交用户决定。
//!
//! 不用「先跳过再补写」那种无状态方案：用户要的是**当场决定**，
//! 而且「剩余文件同样处理」必须让后续文件不再打断。
//!
//! 没有界面的场景（命令行 `--extract`、提权子进程）各有入口：
//! 前者预设 [`Conflicts::with_policy`]，后者挂 [`Conflicts::set_hook`] 把问题转交给父进程。

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use super::error::bail_cancel;
use super::progress::Progress;
use anyhow::Result;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConflictAct {
    Overwrite,
    Skip,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct ConflictReq {
    /// 撞名的那个目标路径
    pub path: PathBuf,
    /// true = 压缩输出文件；false = 解压出来的文件（界面据此换措辞）
    pub compress: bool,
}

struct ConflictInner {
    req: Option<ConflictReq>,
    ans: Option<(ConflictAct, bool)>,
    remembered: Option<ConflictAct>,
    /// 非交互模式下的预设决定：有了它就不再询问
    policy: Option<ConflictAct>,
}

/// 决定来源的转交钩子：返回 `Some((决定, 是否应用到剩余全部))` 表示已由外部处理，
/// 返回 `None` 表示转交失败，按取消处理。
pub type ConflictHook = Arc<dyn Fn(ConflictReq) -> Option<(ConflictAct, bool)> + Send + Sync>;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub enum Route {
    /// 单个顶层项直接解压，其余自动建目录。
    Smart,
    SourceSmart,
    #[default]
    Direct,
    Folders,
    Sources,
    SourceFolders,
}

impl Route {
    pub fn per_source(self) -> bool {
        matches!(
            self,
            Self::Sources | Self::SourceFolders | Self::SourceSmart
        )
    }

    pub fn smart(self) -> bool {
        matches!(self, Self::Smart | Self::SourceSmart)
    }
    pub fn with_source(self, per_source: bool) -> Self {
        match (self, per_source) {
            (Self::Smart | Self::SourceSmart, true) => Self::SourceSmart,
            (Self::Smart | Self::SourceSmart, false) => Self::Smart,
            (Self::Folders | Self::SourceFolders, true) => Self::SourceFolders,
            (Self::Folders | Self::SourceFolders, false) => Self::Folders,
            (_, true) => Self::Sources,
            (_, false) => Self::Direct,
        }
    }
    pub fn creates_folder(self) -> bool {
        matches!(self, Self::Folders | Self::SourceFolders)
    }
}

pub struct Conflicts {
    pub route: Route,
    inner: Mutex<ConflictInner>,
    cv: Condvar,
    hook: Mutex<Option<ConflictHook>>,
    wake: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    dialog: Mutex<()>,
}

impl Conflicts {
    pub fn new() -> Arc<Self> {
        Self::routed(Route::Smart)
    }
    pub fn routed(route: Route) -> Arc<Self> {
        Arc::new(Self {
            route,
            inner: Mutex::new(ConflictInner {
                req: None,
                ans: None,
                remembered: None,
                policy: None,
            }),
            cv: Condvar::new(),
            hook: Mutex::new(None),
            wake: Default::default(),
            dialog: Mutex::new(()),
        })
    }

    /// 非交互模式：所有同名冲突一律按 `act` 处理，不再询问。
    pub fn with_policy(act: ConflictAct) -> Arc<Self> {
        let g = Self::new();
        g.set_policy(Some(act));
        g
    }

    pub(crate) fn on_request(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.wake.set(Box::new(wake));
    }

    pub fn set_policy(&self, act: Option<ConflictAct>) {
        self.inner.lock().unwrap().policy = act;
    }

    /// 挂上转交钩子（提权子进程把冲突写给父进程）。传 `None` 摘掉。
    pub fn set_hook(&self, hook: Option<ConflictHook>) {
        *self.hook.lock().unwrap() = hook;
    }

    /// 后台线程调用：登记请求并阻塞，直到界面给出决定（或任务被取消）。
    pub fn ask(&self, req: ConflictReq, prog: &Progress) -> ConflictAct {
        let _single = self.dialog.lock().unwrap();
        if prog.cancelled() {
            return ConflictAct::Cancel;
        }
        let (policy, hook) = {
            let g = self.inner.lock().unwrap();
            if let Some(a) = g.remembered {
                return a;
            }
            (g.policy, self.hook.lock().unwrap().clone())
        };
        if let Some(a) = policy {
            return a;
        }
        // 转交给外部（父进程 / 其它前端）：不占用内部锁，外部回调可以慢慢等
        if let Some(h) = hook {
            let act = h(req.clone()).map(|(a, all)| {
                if all {
                    self.inner.lock().unwrap().remembered = Some(a);
                }
                a
            });
            return act.unwrap_or(ConflictAct::Cancel);
        }

        let mut g = self.inner.lock().unwrap();
        let prev = prog.phase();
        prog.set_phase("等待确认同名文件…");
        g.req = Some(req);
        if let Some(wake) = self.wake.get() {
            wake();
        }
        self.cv.notify_all();

        let mut act = ConflictAct::Cancel;
        loop {
            if let Some((a, all)) = g.ans.take() {
                if all {
                    g.remembered = Some(a);
                }
                act = a;
                break;
            }
            if prog.cancelled() {
                break;
            }
            // 超时轮询而非无限等待：用户点顶栏「取消」时不用再等一次回传
            let (ng, _) = self.cv.wait_timeout(g, Duration::from_millis(80)).unwrap();
            g = ng;
        }
        g.req = None;
        if !prog.cancelled() {
            prog.set_phase(&prev);
        }
        act
    }

    /// 取出待处理的冲突（没有则为 None）。
    pub fn take(&self) -> Option<ConflictReq> {
        self.inner.lock().unwrap().req.clone()
    }

    /// 调用方回传决定。`apply_all` 为真时本次任务余下的冲突都按同一方式处理。
    pub fn answer(&self, act: ConflictAct, apply_all: bool) {
        let mut g = self.inner.lock().unwrap();
        g.req = None;
        g.ans = Some((act, apply_all));
        self.cv.notify_all();
    }
}

/// 目标文件已存在时问一次：覆盖 → 原路径；跳过 → None；取消 → 中止任务。
pub(crate) fn ask_dst(
    conflicts: &Conflicts,
    prog: &Progress,
    dst: PathBuf,
    compress: bool,
) -> Result<Option<PathBuf>> {
    // 用 symlink_metadata：断链的符号链接也算「已存在」，不能默默跟过去写
    if std::fs::symlink_metadata(&dst).is_err() {
        return Ok(Some(dst));
    }
    match conflicts.ask(
        ConflictReq {
            path: dst.clone(),
            compress,
        },
        prog,
    ) {
        ConflictAct::Overwrite => Ok(Some(dst)),
        ConflictAct::Skip => Ok(None),
        ConflictAct::Cancel => Err(bail_cancel()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn temp_target(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mio-conflict-{tag}.txt"));
        std::fs::write(&p, b"x").unwrap();
        p
    }

    /// 后台阻塞等待、界面回传决定、「剩余同样处理」记住决定——三条都要成立
    #[test]
    fn answer_is_delivered_and_remembered() {
        let gate = Conflicts::new();
        let prog = Progress::new();
        let dst = temp_target("overwrite");
        let g2 = gate.clone();
        let p2 = prog.clone();
        let d2 = dst.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let first = ask_dst(&g2, &p2, d2.clone(), false).unwrap().is_some();
            let second = ask_dst(&g2, &p2, d2, false).unwrap().is_some();
            let _ = tx.send((first, second));
        });

        let mut pending = None;
        for _ in 0..200 {
            pending = gate.take();
            if pending.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let req = pending.expect("后台没有登记冲突请求");
        assert!(!req.compress);
        gate.answer(ConflictAct::Overwrite, true);

        let (first, second) = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("后台没有在收到决定后继续");
        assert!(first && second, "覆盖应当返回原路径，且第二次不再询问");
        let _ = std::fs::remove_file(dst);
    }

    /// 取消要能让后台立刻返回 Cancel，而不是继续干等
    #[test]
    fn cancel_unblocks_worker() {
        let gate = Conflicts::new();
        let prog = Progress::new();
        let dst = temp_target("cancel");
        let g2 = gate.clone();
        let p2 = prog.clone();
        let d2 = dst.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let act = match ask_dst(&g2, &p2, d2, false) {
                Ok(_) => ConflictAct::Overwrite,
                Err(_) => ConflictAct::Cancel,
            };
            let _ = tx.send(act);
        });
        for _ in 0..200 {
            if gate.take().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        gate.answer(ConflictAct::Cancel, false);
        let act = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("取消后后台仍卡住");
        assert_eq!(act, ConflictAct::Cancel);
        let _ = std::fs::remove_file(dst);
    }

    /// 非交互策略：不弹窗、直接按预设决定走
    #[test]
    fn policy_skips_asking() {
        let gate = Conflicts::with_policy(ConflictAct::Skip);
        let prog = Progress::new();
        let dst = temp_target("policy");
        let r = ask_dst(&gate, &prog, dst.clone(), false).unwrap();
        assert!(r.is_none(), "预设跳过时不应该写入");
        assert!(gate.take().is_none(), "预设策略下不应登记请求");
        let _ = std::fs::remove_file(dst);
    }
}
