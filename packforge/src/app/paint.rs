//! 主题色板过渡、窗口边框样式、页面动画与几个自绘件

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
    /// 当前生效的色板。切换主题后的一段时间内返回插值色板，做柔和过渡。
    pub(super) fn pal(&self) -> Pal {
        self.scoped_pal(self.scope())
    }
    fn scope(&self) -> &'static str {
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
    fn target_scope(&self, scope: &str) -> Pal {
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
    pub(super) fn sync_sys_theme(&mut self, ctx: &mioui::Context) {
        let follow = self.ui.prefs.follow_dark;
        let accent = self.ui.prefs.colors.system_accent;
        let material = !self.quick
            && !self.task_root
            && !self.pv_root
            && self.ui.prefs.window_material != WindowMaterial::Solid;
        if !follow && !accent && !material && self.ui.page != Page::Appearance {
            return;
        }
        if ctx.input(|i| i.viewport().system_changed) {
            if material || self.ui.page == Page::Appearance {
                self.ui.effects_enabled = crate::syscolor::effects_enabled();
            }
            self.ui.sys_dark = crate::syscolor::dark().or(self.ui.sys_dark);
            let color = if accent || self.ui.page == Page::Appearance {
                crate::syscolor::accent().or(self.ui.sys_accent)
            } else {
                self.ui.sys_accent
            };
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

    /// 标题栏、侧栏和工作区外沿共享同一层。主题渐变和自定义侧栏仍以色板为准。
    pub(super) fn shell_fill(&self, pal: &Pal) -> mioui::Color32 {
        if self.ui.backdrop.material() != WindowMaterial::Solid && self.ui.theme_fade.is_none() {
            mioui::Color32::TRANSPARENT
        } else {
            pal.sidebar
        }
    }

    pub(super) fn sync_chrome(&mut self) {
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
            if !winfx::prepare(hwnd, &pal) {
                return;
            }
        } else {
            winfx::set_dark_title(hwnd, &pal);
            for (child, colors) in [(self.pv.hwnd, archive), (self.taskwin.hwnd, task)] {
                let Some(child) = child else { continue };
                if child != hwnd {
                    winfx::set_dark_title(child, &colors);
                }
            }
        }
        let old = self.ui.backdrop.material();
        let next = backdrop.material();
        self.ui.backdrop =
            if next != old && !winfx::set_backdrop(hwnd, next) && next != WindowMaterial::Solid {
                Backdrop::Unavailable
            } else {
                backdrop
            };
        self.ui.chrome_applied = Some(key);
        // 面板填充色变了，样式得重刷一遍
        self.ui.applied_pal = None;
    }
}

/// 把嵌入的裸 RGBA 交给 mioui 变成纹理。
///
/// 用 `from_rgba_unmultiplied` 是因为生成脚本写的就是直通 alpha（未预乘）；
/// 圆角是烘在 alpha 通道里的，所以绘制时不用再裁剪。
pub(super) fn load_logo(ctx: &mioui::Context) -> mioui::TextureHandle {
    let s = crate::LOGO_SIZE;
    let img = mioui::ColorImage::from_rgba_unmultiplied([s, s], crate::logo_data());
    ctx.load_texture("mio-logo", img, mioui::TextureOptions::LINEAR)
}

/// 在 rect 内居中画 logo，保持正方形
pub(super) fn paint_logo(painter: &mioui::Painter, tex: &mioui::TextureHandle, rect: Rect) {
    let side = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), Vec2::splat(side));
    painter.image(
        tex.id(),
        r,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// 标题栏上的一个窗口按钮（最小化 / 最大化 / 关闭）。
/// 关闭按钮悬停变红，是 Windows 11 的固定约定，照抄能省掉一次试错。
pub(super) const WINDOW_BUTTONS: f32 = 3. * 46.;

fn drag_regions(bar: Rect, controls: &[Rect]) -> Vec<Rect> {
    let mut start = bar.left();
    let mut regions = Vec::with_capacity(controls.len() + 1);
    let end = bar.right() - WINDOW_BUTTONS;
    for field in controls {
        if field.left() > start {
            regions.push(bar.with_min_x(start).with_max_x(field.left().min(end)));
        }
        start = start.max(field.right());
    }
    if start < end {
        regions.push(bar.with_min_x(start).with_max_x(end));
    }
    regions
}

pub(super) fn window_controls(ui: &mut mioui::Ui, p: &Pal, bar: Rect, controls: &[Rect]) -> bool {
    let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    for (i, region) in drag_regions(bar, controls).into_iter().enumerate() {
        let drag = ui.interact(
            region,
            ui.id().with(("title-drag", i)),
            Sense::click_and_drag(),
        );
        if drag.drag_started_by(mioui::PointerButton::Primary) {
            ui.ctx()
                .send_viewport_cmd(mioui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ui.ctx()
                .send_viewport_cmd(mioui::ViewportCommand::Maximized(!maxed));
        }
    }
    let mut x = bar.right();
    for (id, ic, close) in [
        ("close", Ic::Close, true),
        (
            "max",
            if maxed { Ic::WinRestore } else { Ic::WinMax },
            false,
        ),
        ("min", Ic::WinMin, false),
    ] {
        x -= 46.0;
        let r = Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(46.0, bar.height()));
        if window_button(ui, p, r, ic, close, id) {
            match id {
                "close" => return true,
                "max" => ui
                    .ctx()
                    .send_viewport_cmd(mioui::ViewportCommand::Maximized(!maxed)),
                _ => ui
                    .ctx()
                    .send_viewport_cmd(mioui::ViewportCommand::Minimized(true)),
            }
        }
    }

    false
}

pub(super) fn window_button(
    ui: &mut mioui::Ui,
    p: &Pal,
    rect: Rect,
    ic: Ic,
    is_close: bool,
    id: &str,
) -> bool {
    let resp = ui.interact(rect, mioui::Id::new(("wbtn", id)), Sense::click());
    let t = widgets::action_motion(&resp);
    if t > 0.0 {
        let fill = if is_close {
            p.close_hover().gamma_multiply(t)
        } else {
            p.hover.gamma_multiply(t)
        };
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let fg = if is_close && t > 0.6 {
        p.on_status()
    } else {
        // 用正文色而不是次级灰：浅色主题下 10px 的细线灰字几乎看不见
        p.text
    };
    widgets::icon(ui.painter(), rect.center(), 16.0, ic, fg, 1.2, p.surface);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(mioui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 窗口贴边：给缩放光标，按下时直接发起系统缩放。
///
/// 无边框窗口的非客户区被 winit 压成了 0，系统级的边框命中区也就跟着没了，
/// 所以左右下三条边由我们自己接管：光标提示 + `BeginResize`（winit 会转成
/// `WM_SYSCOMMAND / SC_SIZE`）。顶部不接管，那里是标题栏。
pub(super) fn edge_resize(ctx: &mioui::Context) {
    let rect = ctx.screen_rect();
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    if !rect.contains(pos) {
        return;
    }
    use mioui::viewport::ResizeDirection as Dir;
    let m = 6.0;
    let left = pos.x - rect.left() < m;
    let right = rect.right() - pos.x < m;
    let bottom = rect.bottom() - pos.y < m;
    let dir = match (left, right, bottom) {
        (true, _, true) => Some((mioui::CursorIcon::ResizeSouthWest, Dir::SouthWest)),
        (_, true, true) => Some((mioui::CursorIcon::ResizeSouthEast, Dir::SouthEast)),
        (true, _, _) => Some((mioui::CursorIcon::ResizeWest, Dir::West)),
        (_, true, _) => Some((mioui::CursorIcon::ResizeEast, Dir::East)),
        (_, _, true) => Some((mioui::CursorIcon::ResizeSouth, Dir::South)),
        _ => None,
    };
    let Some((cursor, dir)) = dir else {
        return;
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(mioui::ViewportCommand::BeginResize(dir));
    }
}

#[test]
fn caption_commands_never_drag_or_maximize() {
    for width in [760., 960., 1180., 1820.] {
        let bar = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 48.));
        let open = widgets::archive_action_bounds(bar, WINDOW_BUTTONS);
        let regions = drag_regions(bar, &[open]);
        assert!(open.right() + 16. <= bar.right() - WINDOW_BUTTONS);
        assert!(regions.iter().all(|r| r.intersect(open).width() <= 0.));
        assert!(regions.iter().any(|r| r.width() >= 400.));
    }
}
