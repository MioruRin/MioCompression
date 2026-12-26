//! 系统集成后台任务：右键菜单与文件关联的安装 / 移除都在工作线程里跑

use super::*;

impl App {
    /// 右键菜单安装/卸载：扔到工作线程。
    ///
    /// `Add-AppxPackage -Register` 和 `Remove-AppxPackage` 都要起 PowerShell，
    /// 一两秒到十几秒不等；同步跑会把消息循环停住，Windows 判定「未响应」，
    /// 弹「关闭程序 / 等待程序响应」——2026-12-04 的截图就是这么来的。
    pub(crate) fn start_menu_job(&mut self, ctx: &mioui::Context, install: bool) {
        if self.ui.menu_job.is_some() {
            self.toast("右键菜单操作还没结束，请稍候", true);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let r = if install {
                crate::menu::install()
            } else {
                crate::menu::uninstall()
            };
            let _ = tx.send(r.map_err(|e| format!("{e:#}")));
            ctx2.request_repaint();
        });
        self.ui.menu_job = Some((install, rx));
        self.toast(
            if install {
                "正在安装右键菜单…"
            } else {
                "正在卸载右键菜单…"
            },
            false,
        );
    }

    /// 轮询后台菜单任务：完成即报告结果。
    pub(super) fn poll_menu(&mut self, ctx: &mioui::Context) {
        let Some((install, rx)) = self.ui.menu_job.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.toast(msg, false);
                ctx.request_repaint();
            }
            Ok(Err(e)) => {
                self.toast(
                    format!("{}失败：{e}", if install { "安装" } else { "卸载" }),
                    true,
                );
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.ui.menu_job = Some((install, rx));
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            // 线程没了：当失败处理，别让按钮一直处于「进行中」
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast("右键菜单操作已中断", true);
            }
        }
    }

    /// 让集成页的注册表快照过期：后台重新去读，读完之前继续显示旧内容。
    /// 做完一件不清缓存——面板上的勾选是乐观更新的，清掉会闪回旧状态。
    pub(super) fn expire_assoc_cache(&mut self) {
        if let Some(c) = self.ui.assoc_cache.as_mut() {
            c.4 = Instant::now()
                - crate::app::view::integrate::ASSOC_TTL
                - std::time::Duration::from_secs(1);
        }
    }

    /// 集成面板上的动作排队：点了什么先记下，由 [`poll_assoc_job`](Self::poll_assoc_job)
    /// 一件一件地做。面板已经先把勾选状态改好了（乐观更新），做砸了再按注册表重画。
    pub(crate) fn queue_assoc(&mut self, op: crate::assoc::Op) {
        self.ui.assoc_queue.push_back(op);
    }

    /// 排队里下一件动作开工（没有在跑的任务时）。
    fn start_next_assoc(&mut self, ctx: &mioui::Context) {
        if self.ui.assoc_job.is_some() {
            return;
        }
        let Some(op) = self.ui.assoc_queue.pop_front() else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        if let crate::assoc::Op::FileIcons(style) = &op {
            self.ui.pending_icons = Some(*style);
        }
        let paint = self.ui.paint_icons;
        std::thread::spawn(move || {
            let r = crate::assoc::run_op(&op, paint).map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
        self.ui.assoc_job = Some(rx);
    }

    /// 轮询后台文件关联任务：完成后清掉状态缓存，让集成页重新去读注册表。
    ///
    /// 做完一件就吐一句提示的话太吵：只有全部排空时才提示最后一句；出错总是提示。
    pub(super) fn poll_assoc_job(&mut self, ctx: &mioui::Context) {
        self.start_next_assoc(ctx);
        let Some(rx) = self.ui.assoc_job.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                if let Some(style) = self.ui.pending_icons.take() {
                    self.ui.prefs.file_icons = style;
                    self.ui.saved.file_icons = style;
                    self.pv.invalidate_system_icons();
                }
                self.expire_assoc_cache();
                if self.ui.assoc_queue.is_empty() {
                    self.toast(msg, false);
                }
                ctx.request_repaint();
            }
            Ok(Err(e)) => {
                self.ui.pending_icons = None;
                // 做砸了：勾选框按注册表里的真实状态重画
                self.expire_assoc_cache();
                self.toast(e, true);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // 还没跑完：通道放回去，下一帧再看
                self.ui.assoc_job = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            // 线程没了：当失败处理，别让按钮一直灰着
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.ui.pending_icons = None;
                self.expire_assoc_cache();
                self.toast("文件关联操作已中断", true);
            }
        }
    }
}
