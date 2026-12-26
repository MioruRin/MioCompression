//! 检查更新的后台任务：起线程问询，每帧轮询结果

use super::*;

impl App {
    /// 点「检查更新」：起工作线程去问 GitHub 的最新发行版。
    ///
    /// WinHTTP 在断网时会一直阻塞到超时，放在 UI 线程上整窗都会僵住，
    /// 所以与右键菜单 / 文件关联同一套做法：线程 + 结果通道。
    pub(crate) fn start_update(&mut self, ctx: &mioui::Context) {
        if matches!(self.pending.update, crate::update::State::Checking) {
            return;
        }
        self.pending.update = crate::update::State::Checking;
        self.pending.update_rx = Some(crate::update::check(
            env!("CARGO_PKG_VERSION"),
            super::wake(ctx),
        ));
    }

    /// 服务完成或中断后唤醒窗口。
    pub(super) fn poll_update(&mut self, ctx: &mioui::Context) {
        let Some(rx) = self.pending.update_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(st) => {
                self.pending.update = st;
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.pending.update_rx = Some(rx);
            }
            // 线程没了（panic）：当失败处理，别让按钮永远停在「检查中」
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pending.update = crate::update::State::Failed("检查已中断".into());
            }
        }
    }
}
