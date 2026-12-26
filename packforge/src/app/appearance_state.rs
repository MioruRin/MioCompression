use super::*;
use crate::material::WindowMaterial;

impl App {
    /// 当前生效的色板。切换主题后的一段时间内返回插值色板，做柔和过渡。
    pub(super) fn pal(&self) -> Pal {
        self.scoped_pal(self.scope())
    }
    pub(super) fn scope(&self) -> &'static str {
        if self.quick {
            "quick"
        } else if self.task_root {
            "tasks"
        } else if self.pv_root && self.pv.open {
            "archive"
        } else {
            match self.ui.page {
                Page::Compress => "compress",
                Page::Extract => "extract",
                Page::Vault => "vault",
                Page::Queue | Page::Tools => "tasks",
                _ => "settings",
            }
        }
    }
    pub(super) fn target_scope(&self, scope: &str) -> Pal {
        self.ui
            .prefs
            .colors
            .effective(self.ui.dark, scope, self.ui.sys_accent)
    }

    pub(super) fn scoped_pal(&self, scope: &str) -> Pal {
        let target = self.target_scope(scope);
        self.ui
            .theme_fade
            .as_ref()
            .map_or(target, |fade| fade.sample(scope, &target))
    }
    pub(super) fn begin_theme_change(&mut self, ctx: &mioui::Context) {
        self.ui.theme_fade = widgets::ThemeTransition::capture(ctx, |scope| self.scoped_pal(scope));
    }
    /// 触发一次主题切换过渡：从当前（可能是插值中的）色板过渡到目标主题。
    pub(super) fn fade_to(&mut self, dark: bool, ctx: &mioui::Context) {
        if self.ui.dark == dark {
            return;
        }
        self.begin_theme_change(ctx);
        self.ui.dark = dark;
        // 窗口边框（深色标题栏 / 浅色）立即切换，不跟着渐变，避免系统材质抖动
        self.ui.applied_pal = None;
        ctx.request_repaint();
    }

    /// 系统广播、首次显示和重新取得焦点时同步，无需空闲轮询。
    /// 标题栏、侧栏和工作区外沿共享同一层。主题渐变和自定义侧栏仍以色板为准。
    pub(super) fn shell_fill(&self, pal: &Pal) -> mioui::Color32 {
        if self.ui.backdrop.material() != WindowMaterial::Solid && self.ui.theme_fade.is_none() {
            mioui::Color32::TRANSPARENT
        } else {
            pal.sidebar
        }
    }
}

impl App {
    pub(super) fn copy_feedback(
        &mut self,
        ctx: &mioui::Context,
        key: &str,
        label: &str,
        job: bool,
    ) {
        use mioui::extensions::CopyResult;
        let Some(result) = ctx.take_copy_result(mioui::Id::new(key)) else {
            return;
        };
        let message = match result {
            CopyResult::Written => label,
            CopyResult::Unsupported => "剪贴板不可用",
            CopyResult::Rejected => "复制失败，请稍后重试",
        };
        if job {
            self.toast_job(message, result != CopyResult::Written)
        } else {
            self.toast(message, result != CopyResult::Written)
        }
    }
}
