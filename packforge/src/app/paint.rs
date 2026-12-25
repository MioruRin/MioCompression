//! 主题色板过渡、窗口边框样式、页面动画与几个自绘件

use super::*;

impl App {
    /// 当前生效的色板。切换主题后的一段时间内返回插值色板，做柔和过渡。
    pub(super) fn pal(&self) -> Pal {
        if let Some((from, to, start)) = &self.ui.theme_fade {
            let secs = self.ui.fade_secs.max(0.01);
            let t = start.elapsed().as_secs_f32() / secs;
            if t < 1.0 {
                // ease-in-out：起止更缓，中段更快，观感顺滑
                let e = if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                };
                return theme::blend(from, to, e);
            }
        }
        self.target_pal()
    }

    /// 目标色板（不考虑过渡）
    pub(super) fn target_pal(&self) -> Pal {
        let scope = if self.quick {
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
                Page::History | Page::Tools => "tasks",
                _ => "settings",
            }
        };
        self.scoped_pal(scope)
    }
    pub(super) fn scoped_pal(&self, scope: &str) -> Pal {
        self.ui.prefs.colors.resolve(self.ui.dark, scope)
    }

    /// 从当前色板过渡到当前偏好。点预选色、开关「跟随系统」都走这里。
    pub(super) fn retarget(&mut self, ctx: &egui::Context, from: Pal, secs: f32) {
        let to = self.target_pal();
        self.ui.theme_fade = Some((from, to, Instant::now()));
        self.ui.fade_secs = secs;
        ctx.request_repaint();
    }

    /// 触发一次主题切换过渡：从当前（可能是插值中的）色板过渡到目标主题。
    pub(super) fn fade_to(&mut self, dark: bool, ctx: &egui::Context) {
        if self.ui.dark == dark {
            return;
        }
        let from = self.pal();
        self.ui.dark = dark;
        let to = self.target_pal();
        self.ui.theme_fade = Some((from, to, Instant::now()));
        self.ui.fade_secs = 0.35;
        // 窗口边框（深色标题栏 / 浅色）立即切换，不跟着渐变，避免系统材质抖动
        self.ui.applied_pal = None;
        ctx.request_repaint();
    }

    /// 打开「跟随系统」时，把系统的深浅 / 强调色同步进来。
    pub(super) fn sync_sys_theme(&mut self, ctx: &egui::Context) {
        let follow = self.ui.prefs.follow_dark;
        if !follow && self.ui.page != Page::Appearance {
            return;
        }
        if self.ui.sys_t.elapsed() >= std::time::Duration::from_millis(1000) {
            self.ui.sys_t = Instant::now();
            self.ui.sys_dark = crate::syscolor::dark();
        }
        if self.ui.prefs.follow_dark {
            if let Some(d) = self.ui.sys_dark {
                if d != self.ui.dark {
                    self.fade_to(d, ctx);
                }
            }
        }
    }

    /// 把窗口边框样式下发给系统。主题变化时重新下发（圆角、无系统按钮、深色边框）。
    pub(super) fn sync_chrome(&mut self) {
        let Some(hwnd) = self.sys.hwnd else {
            return;
        };
        let pal = self.target_pal();
        let archive = self.scoped_pal("archive");
        let task = self.scoped_pal("tasks");
        let key = (pal.dark, pal.bg, archive.bg, task.bg);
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
        self.ui.chrome_applied = Some(key);
        // 面板填充色变了，样式得重刷一遍
        self.ui.applied_pal = None;
    }

    /// 换页淡入：0.18s 内从 0 到 1，内容同时上浮 6px。
    pub(super) fn page_anim(&self) -> f32 {
        if crate::widgets::noanim() {
            return 1.;
        }
        let t = (self.ui.page_t0.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
        t * t * (3. - 2. * t)
    }
}

/// 把嵌入的裸 RGBA 交给 egui 变成纹理。
///
/// 用 `from_rgba_unmultiplied` 是因为生成脚本写的就是直通 alpha（未预乘）；
/// 圆角是烘在 alpha 通道里的，所以绘制时不用再裁剪。
pub(super) fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let s = crate::LOGO_SIZE;
    let img = egui::ColorImage::from_rgba_unmultiplied([s, s], crate::logo_data());
    ctx.load_texture("mio-logo", img, egui::TextureOptions::LINEAR)
}

/// 在 rect 内居中画 logo，保持正方形
pub(super) fn paint_logo(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect) {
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
pub(super) fn window_controls(ui: &mut egui::Ui, p: &Pal, bar: Rect) -> bool {
    let drag = ui.interact(
        bar.with_max_x(bar.right() - 138.),
        ui.id().with("title-drag"),
        Sense::click_and_drag(),
    );
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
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
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)),
                _ => ui
                    .ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            }
        }
    }

    false
}

pub(super) fn window_button(
    ui: &mut egui::Ui,
    p: &Pal,
    rect: Rect,
    ic: Ic,
    is_close: bool,
    id: &str,
) -> bool {
    let resp = ui.interact(rect, egui::Id::new(("wbtn", id)), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.08);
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
    widgets::icon(ui.painter(), rect.center(), 11.0, ic, fg, 1.4, p.surface);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 窗口贴边：给缩放光标，按下时直接发起系统缩放。
///
/// 无边框窗口的非客户区被 winit 压成了 0，系统级的边框命中区也就跟着没了，
/// 所以左右下三条边由我们自己接管：光标提示 + `BeginResize`（winit 会转成
/// `WM_SYSCOMMAND / SC_SIZE`）。顶部不接管，那里是标题栏。
pub(super) fn edge_resize(ctx: &egui::Context) {
    let rect = ctx.screen_rect();
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    if !rect.contains(pos) {
        return;
    }
    use egui::viewport::ResizeDirection as Dir;
    let m = 6.0;
    let left = pos.x - rect.left() < m;
    let right = rect.right() - pos.x < m;
    let bottom = rect.bottom() - pos.y < m;
    let dir = match (left, right, bottom) {
        (true, _, true) => Some((egui::CursorIcon::ResizeSouthWest, Dir::SouthWest)),
        (_, true, true) => Some((egui::CursorIcon::ResizeSouthEast, Dir::SouthEast)),
        (true, _, _) => Some((egui::CursorIcon::ResizeWest, Dir::West)),
        (_, true, _) => Some((egui::CursorIcon::ResizeEast, Dir::East)),
        (_, _, true) => Some((egui::CursorIcon::ResizeSouth, Dir::South)),
        _ => None,
    };
    let Some((cursor, dir)) = dir else {
        return;
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}
