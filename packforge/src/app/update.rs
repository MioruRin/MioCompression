//! 检查更新的后台任务：起线程问询，每帧轮询结果

use super::*;

impl App {
    /// 点「检查更新」：起工作线程去问 GitHub 的最新发行版。
    ///
    /// WinHTTP 在断网时会一直阻塞到超时，放在 UI 线程上整窗都会僵住，
    /// 所以与右键菜单 / 文件关联同一套做法：线程 + 结果通道。
    pub(crate) fn start_update(&mut self, ctx: &mioui::Context) {
        if matches!(self.ui.update, crate::update::State::Checking) {
            return;
        }
        self.ui.update = crate::update::State::Checking;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let st = match crate::update::latest_release() {
                Ok((tag, url)) => {
                    if crate::update::is_newer(&tag, env!("CARGO_PKG_VERSION")) {
                        crate::update::State::Newer { tag, url }
                    } else {
                        crate::update::State::Latest
                    }
                }
                Err(e) => crate::update::State::Failed(e),
            };
            let _ = tx.send(st);
            ctx2.request_repaint();
        });
        self.ui.update_rx = Some(rx);
    }

    /// 轮询检查结果。通道还空着就 150ms 后再来看一眼。
    pub(super) fn poll_update(&mut self, ctx: &mioui::Context) {
        let Some(rx) = self.ui.update_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(st) => {
                self.ui.update = st;
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.ui.update_rx = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
            // 线程没了（panic）：当失败处理，别让按钮永远停在「检查中」
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.ui.update = crate::update::State::Failed("检查已中断".into());
            }
        }
    }
}
