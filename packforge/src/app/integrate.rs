//! 系统集成后台任务：右键菜单与文件关联的安装 / 移除都在工作线程里跑

use super::*;

impl App {
    /// 右键菜单安装/卸载：扔到工作线程。
    ///
    /// `Add-AppxPackage -Register` 和 `Remove-AppxPackage` 都要起 PowerShell，
    /// 一两秒到十几秒不等；同步跑会把消息循环停住，Windows 判定「未响应」，
    /// 弹「关闭程序 / 等待程序响应」——2026-12-04 的截图就是这么来的。
    pub(crate) fn start_menu_job(&mut self, ctx: &egui::Context, install: bool) {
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
    pub(super) fn poll_menu(&mut self, ctx: &egui::Context) {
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

    /// 文件关联的启用 / 移除放到后台线程：写十几个注册表键、再现画 12 种格式的图标，
    /// 同步跑会让窗口被系统判「未响应」。结果由 [`poll_assoc_job`](Self::poll_assoc_job) 回收。
    pub(crate) fn start_assoc_job(&mut self, ctx: &egui::Context, register: bool) {
        if self.ui.assoc_job.is_some() {
            self.toast("文件关联操作还没结束，请稍候", true);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let paint = self.ui.paint_icons;
        std::thread::spawn(move || {
            let r = if register {
                crate::assoc::register(paint)
                    .map(|n| format!("已注册 {n} 种格式的关联"))
                    .map_err(|e| format!("注册失败：{e}"))
            } else {
                crate::assoc::unregister()
                    .map(|()| "已移除关联与图标".to_string())
                    .map_err(|e| format!("移除失败：{e}"))
            };
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
        self.ui.assoc_job = Some((register, rx));
        self.toast(
            if register { "正在注册文件关联…" } else { "正在移除文件关联…" },
            false,
        );
    }

    /// 轮询后台文件关联任务：完成后清掉状态缓存，让集成页重新去读注册表。
    pub(super) fn poll_assoc_job(&mut self, ctx: &egui::Context) {
        let Some((register, rx)) = self.ui.assoc_job.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.ui.assoc_cache = None;
                self.toast(msg, false);
                ctx.request_repaint();
            }
            Ok(Err(e)) => {
                self.toast(e, true);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // 还没跑完：通道放回去，下一帧再看
                self.ui.assoc_job = Some((register, rx));
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            // 线程没了：当失败处理，别让按钮一直灰着
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast("文件关联操作已中断", true);
            }
        }
    }
}
