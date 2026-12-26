//! 系统集成后台任务：右键菜单与文件关联的安装 / 移除都在工作线程里跑

use super::*;

impl App {
    pub(super) fn choose_icons(&mut self, family: crate::icons::Family) {
        self.queue_assoc(assoc::Op::FileIcons(family))
    }
    /// 右键菜单安装/卸载：扔到工作线程。
    ///
    /// `Add-AppxPackage -Register` 和 `Remove-AppxPackage` 都要起 PowerShell，
    /// 一两秒到十几秒不等；同步跑会把消息循环停住，Windows 判定「未响应」，
    /// 弹「关闭程序 / 等待程序响应」——2026-12-04 的截图就是这么来的。
    pub(crate) fn start_menu_job(&mut self, ctx: &mioui::Context, install: bool) {
        if self.integration.menu_job.is_some() {
            self.toast("右键菜单操作还没结束，请稍候", true);
            return;
        }
        self.integration.invalidate_read();
        let rx = mio_services::integration::menu(
            self.sys.integration.clone(),
            install,
            super::wake(ctx),
        );
        self.integration.menu_job = Some((install, rx));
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
        let Some((install, rx)) = self.integration.menu_job.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.expire_assoc_cache();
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
                self.integration.menu_job = Some((install, rx));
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
        self.integration.invalidate_read();
        if let Some(c) = self.integration.assoc_cache.as_mut() {
            c.4 = Instant::now() - ASSOC_TTL - std::time::Duration::from_secs(1);
        }
    }

    pub(crate) fn queue_assoc(&mut self, op: crate::assoc::Op) {
        self.integration.invalidate_read();
        if let assoc::Op::FileIcons(family) = &op {
            self.ui.pending_icons = Some(*family)
        }
        if let Err(e) = self.integration.associations.enqueue(
            self.sys.integration.clone(),
            op,
            self.ui.paint_icons,
            super::wake(&self.sys.wake),
        ) {
            self.ui.pending_icons = None;
            self.toast(e, true);
        }
    }
    pub(super) fn poll_assoc_job(&mut self, ctx: &mioui::Context) {
        while let Some(event) = self.integration.associations.poll() {
            self.expire_assoc_cache();
            if event.icon.is_some() || !self.integration.busy() {
                self.ui.pending_icons = None
            }
            match event.result {
                Ok(msg) => {
                    if let Some(style) = event.icon {
                        self.ui.prefs.file_icons = style;
                        self.saved.file_icons = style;
                        self.pv.invalidate_system_icons()
                    }
                    if !self.integration.busy() {
                        self.toast(msg, false)
                    }
                }
                Err(e) => self.toast(e, true),
            }
            ctx.request_repaint();
        }
    }
}

// Snapshots and channels are private to each application instance.
pub(super) use crate::assoc::KINDS;
pub(super) type AssociationSnapshot = (assoc::State, usize, Vec<bool>, Vec<bool>, Instant);
const ASSOC_TTL: std::time::Duration = std::time::Duration::from_secs(2);
#[derive(Default)]
pub(super) struct Integration {
    pub menu: (bool, bool),
    pending: Option<std::sync::mpsc::Receiver<crate::platform::IntegrationSnapshot>>,
    /// 文件关联状态缓存，避免每帧都去读注册表
    pub assoc_cache: Option<AssociationSnapshot>,
    /// 刚点过「设为默认」的格式：等下一次注册表快照回来核对，
    /// 被系统悄悄改回去时给出明确提示，而不是让勾选框自己跳回去
    pub assoc_expect: mio_services::integration::Expectations,
    /// 右键菜单安装/卸载在后台跑（`Add-AppxPackage -Register` 要几秒，
    /// 同步执行会让主窗口被系统判为「未响应」）。值：(是否安装, 结果通道)
    pub menu_job: Option<(bool, std::sync::mpsc::Receiver<Result<String, String>>)>,
    associations: mio_services::integration::Associations,
}
impl Integration {
    // In-flight answers belong to the state preceding the command.
    fn invalidate_read(&mut self) {
        self.pending = None;
    }

    pub(super) fn busy(&self) -> bool {
        self.associations.busy()
    }
}
pub(super) use mio_services::integration::Changes;
pub(super) fn apply(app: &mut App, ctx: &mioui::Context, changes: Changes) {
    let Some(plan) = mio_services::integration::plan(changes) else {
        return;
    };
    app.integration.assoc_expect.add(plan.expected);
    if !plan.operations.is_empty() {
        for op in plan.operations {
            app.queue_assoc(op)
        }
        let (reg, def) = (plan.reg, plan.def);
        if let Some(c) = app.integration.assoc_cache.as_mut() {
            c.2 = reg;
            c.3 = def;
            // 写盘要持续一会儿：这段时间别让后台快照把勾选框刷回旧状态
            c.4 = Instant::now();
        }
        ctx.request_repaint();
    }
    if plan.open_settings {
        app.sys.integration.defaults()
    }
    if let Some(install) = plan.menu {
        app.start_menu_job(ctx, install)
    }
}
pub(super) fn refresh(app: &mut App, ctx: &mioui::Context) {
    if app.integration.busy() || app.integration.menu_job.is_some() {
        return;
    }
    if let Some(rx) = app.integration.pending.take() {
        match rx.try_recv() {
            Ok(snapshot) => accept(app, snapshot),
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                app.integration.pending = Some(rx);
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                app.toast("系统集成查询已中断", true);
                return;
            }
        }
    }
    if app
        .integration
        .assoc_cache
        .as_ref()
        .is_some_and(|v| v.4.elapsed() < ASSOC_TTL)
    {
        return;
    }
    let service = app.sys.integration.clone();
    #[cfg(feature = "shot")]
    if app.integration.assoc_cache.is_none() && super::hooks::env_os("MIO_SCREENSHOT_TO") {
        accept(app, service.query());
        return;
    }
    app.integration.pending = Some(mio_services::integration::read(service, super::wake(ctx)));
}
fn accept(app: &mut App, snapshot: crate::platform::IntegrationSnapshot) {
    let r = snapshot.associations;
    app.integration.menu = snapshot.menu;
    app.integration.assoc_cache = Some((r.0, r.1, r.2, r.3, Instant::now()));
    let refused = app
        .integration
        .assoc_expect
        .check(&app.integration.assoc_cache.as_ref().unwrap().3);
    if !refused.is_empty() {
        app.toast(
            format!(
                "Windows 拒绝了 {} 的默认打开方式，请在「设置 → 默认应用」里手动选择",
                refused.join("、")
            ),
            true,
        );
    }
}

#[test]
fn replacing_a_read_discards_late_results_for_that_instance_only() {
    let (one, rx1) = std::sync::mpsc::channel();
    let (two, rx2) = std::sync::mpsc::channel();
    let mut a = Integration {
        pending: Some(rx1),
        ..Default::default()
    };
    let b = Integration {
        pending: Some(rx2),
        ..Default::default()
    };
    let sample = || crate::platform::IntegrationSnapshot {
        associations: (assoc::State::None, 0, vec![], vec![]),
        menu: (false, true),
    };
    a.invalidate_read();
    assert!(one.send(sample()).is_err());
    assert!(two.send(sample()).is_ok());
    assert_eq!(b.pending.unwrap().try_recv().unwrap().menu, (false, true));
}
