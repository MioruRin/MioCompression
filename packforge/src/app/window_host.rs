//! Window lifetime and platform effects. No device access from pages.
use super::*;
use crate::material::{Backdrop, WindowMaterial};
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Chrome {
    dark: bool,
    background: mioui::Color32,
    archive: mioui::Color32,
    task: mioui::Color32,
    backdrop: Backdrop,
}

impl App {
    pub(super) fn sync_sys_theme(
        &mut self,
        ctx: &mioui::Context,
        system: mioui::extensions::Appearance,
    ) {
        let follow = self.ui.prefs.follow_dark;
        let accent = self.ui.prefs.colors.system_accent;
        if ctx.input(|i| i.viewport().system_changed) {
            if self.ui.backdrop == Backdrop::Unavailable {
                self.ui.chrome_applied = None;
            }
            self.ui.effects_enabled = system.effects;
            self.ui.sys_dark = system.dark.or(self.ui.sys_dark);
            let color = system.accent.or(self.ui.sys_accent);
            let dark = if follow {
                self.ui.sys_dark.unwrap_or(self.ui.dark)
            } else {
                self.ui.dark
            };
            if self.ui.dark != dark || (accent && color != self.ui.sys_accent) {
                self.begin_theme_change(ctx);
            }
            self.ui.dark = dark;
            self.ui.sys_accent = color;
        }
    }

    pub(super) fn sync_chrome(
        &mut self,
        apply: impl FnOnce(WindowMaterial) -> mioui::extensions::MaterialResult,
    ) {
        let Some(hwnd) = self.sys.hwnd else {
            return;
        };
        let pal = self.target_scope(self.scope());
        let archive = self.target_scope("archive");
        let task = self.target_scope("tasks");
        let backdrop = if self.quick || self.task_root || self.pv_root {
            Backdrop::Solid
        } else {
            Backdrop::resolve(
                self.ui.prefs.window_material,
                self.ui.effects_enabled,
                pal.sidebar != theme::pal(pal.dark).sidebar,
            )
        };
        let key = Chrome {
            dark: pal.dark,
            background: pal.bg,
            archive: archive.bg,
            task: task.bg,
            backdrop,
        };
        if self.ui.chrome_applied == Some(key) {
            return;
        }
        if self.ui.chrome_applied.is_none() {
            if !self.sys.desktop.prepare(hwnd, &pal) {
                return;
            }
        } else {
            self.sys.desktop.set_dark_title(hwnd, &pal);
            for (child, colors) in [(self.pv.hwnd, archive), (self.task_hwnd, task)] {
                let Some(child) = child else { continue };
                if child != hwnd {
                    self.sys.desktop.set_dark_title(child, &colors);
                }
            }
        }
        let old = self.ui.backdrop.material();
        let next = backdrop.material();
        self.ui.backdrop = if next != old
            && apply(next) != mioui::extensions::MaterialResult::Applied
            && next != WindowMaterial::Solid
        {
            Backdrop::Unavailable
        } else {
            backdrop
        };
        self.ui.chrome_applied = Some(key);
        // 面板填充色变了，样式得重刷一遍
        self.ui.applied_pal = None;
    }
}

/// 无边框窗口的补正：圆角、深色标题栏、去掉系统按钮。
/// HWND 只能靠标题找，找到一次就记住。
pub(super) fn task_chrome(app: &mut App, ctx: &mioui::Context) {
    if app.task_hwnd.is_none() {
        app.task_hwnd = if app.quick || app.task_root {
            app.sys.hwnd
        } else {
            app.sys
                .desktop
                .bind_child(taskwin::TITLE, app.sys.hwnd, &app.scoped_pal("tasks"))
        };
    }
    edge_resize(ctx);
}

/// 认领到 HWND 之前不能动标题：`app.sys.desktop.find_window` 靠 [`TITLE`] 找这扇窗。
pub(super) fn set_native_title(app: &App, ctx: &mioui::Context, text: &str) {
    let Some(hwnd) = app.task_hwnd else {
        return;
    };
    let key = mioui::Id::new("task-native-title");
    if ctx.data(|d| d.get_temp::<String>(key)).as_deref() == Some(text) {
        return;
    }
    // 直接 SetWindowTextW：走 ViewportCommand::Title 会让 winit 重走一遍窗口属性，
    // 无边框样式有机会被写回来（系统标题栏「返祖」）。
    app.sys.desktop.set_text(hwnd, text);
    ctx.data_mut(|d| d.insert_temp(key, text.to_string()));
}
pub(super) fn archive_chrome(app: &mut App, ctx: &mioui::Context) {
    if app.pv.hwnd.is_none() {
        app.pv.hwnd = if app.pv_root {
            app.sys.hwnd
        } else {
            app.sys.desktop.bind_child(
                &app.pv.native_title(),
                app.sys.hwnd,
                &app.scoped_pal("archive"),
            )
        };
    }
    edge_resize(ctx);
}
