//! 绝对定位绘制层。
//!
//! egui 的布局系统没有盒模型：`ui.horizontal/vertical` 每嵌套一层就叠一次
//! `item_spacing`，再叠上取整误差，嵌套七八层之后左右边距就对不齐了；文字又按
//! 行框居中，中文「字大行松」，标题和副标题永远贴在一起。
//!
//! 所以页面层不用它：按设计稿坐标直接画，间距只取 4/8/12/16/24 这几档，
//! 横坐标以 1000 为设计宽、按窗口实际宽度映射，纵向保持 1:1。

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

/// 设计稿的页面宽度。所有 x 坐标都以它为准。
pub const DW: f32 = 1000.0;

// ---- 不可变卡片的统一度量 -------------------------------------------------
//
// 这三组数就是「卡片设计规范」的全部：卡内任何元素的 y 都由它们推出来，
// 不再各自手写常数。改字号或行距只改这里，14 张卡一起跟着变。
//
//   top ──── TITLE_DY ──▶ 标题中心
//   末行中心 ── TAIL_DY ─▶ 卡底
//
/// 左右内边距
pub const PAD_X: f32 = 18.0;
/// 卡顶 → 标题中心
pub const TITLE_DY: f32 = 20.0;
/// 末行中心 → 卡底
pub const TAIL_DY: f32 = 26.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    /// 强调色实心
    Primary,
    /// 次级：浅底 + 描边
    Ghost,

}

pub struct Sk<'a, 'b> {
    pub ui: &'a mut Ui,
    pub pal: &'b Pal,
    /// 页面左上角（屏幕坐标）
    pub o: Pos2,
    /// 横向缩放：窗口比 1000 窄时按比例压
    pub k: f32,
    /// 绘制裁剪区：列表滚动时用它把行挡在视口内
    pub clip: Rect,
}

/// 地址是否「看起来是绝对路径」：盘符（`D:\` / `D:/`）或 UNC（`\\server`）。
/// 空串不算错——那是「还没填」，交给占位提示去说。
fn addr_is_abs(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return true;
    }
    let b = s.as_bytes();
    (b.len() >= 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) || s.starts_with("\\\\")
}

/// 去尾部多余的分隔符，但保留 `D:\` 这种盘根（右键粘贴常带一个尾巴）。
fn addr_trim_sep(s: &str) -> String {
    let mut out = s.to_string();
    while out.len() > 3 && (out.ends_with('\\') || out.ends_with('/')) {
        out.pop();
    }
    out
}

// ---- 滚动 ----------------------------------------------------------------
//
// 主界面页面、任务窗口的两页、卡内清单共用同一套：滚轮只吃「指针在自己视口内、
// 内容确实超出」的那些，滚动条自己画、自己抓。egui 的 ScrollArea 在「先 allocate
// 再自绘」的组合里会把内容放到错误的 y 上；浮动条又只有 3px 宽，鼠标基本抓不住。

/// 滑块的可抓半宽：条本身 3px，鼠标左右各 7px 都算命中。
const BAR_GRAB: f32 = 7.0;

/// 滚动条的横坐标：贴视口右缘内侧。
pub fn scroll_bar_x(view: Rect) -> f32 {
    view.right() - 5.0
}

/// 一帧的滚动状态：`scroll_begin` 产出，内容画完交给 `scroll_end`。
pub struct ScrollPos {
    /// 当前偏移（屏幕像素）
    pub off: f32,
    /// 可滚距离；0 表示内容没超出，不画条也不吃滚轮
    pub max: f32,
    /// 这一帧用户自己动过滚动条（拖 / 点轨道）。任务运行中的「跟到末尾」要因此让位
    pub acted: bool,
    view: Rect,
    bar_x: f32,
    key: egui::Id,
}

impl ScrollPos {
    /// Keep both painting and hit testing outside the scrollbar drag strip.
    pub fn content_rect(&self) -> Rect {
        let mut rect = self.view;
        if self.max > 0.5 {
            rect.max.x = (self.bar_x - BAR_GRAB - 2.0).max(rect.left());
        }
        rect
    }

    /// 换一个偏移（任务运行中要「始终跟到末尾」）
    pub fn at(mut self, off: f32) -> Self {
        self.off = off.clamp(0.0, self.max);
        self
    }
}

/// 读偏移 + 处理拖动 / 点轨道。必须在画内容之前调用：偏移决定内容原点。
pub fn scroll_begin<I: std::hash::Hash>(
    ui: &mut Ui,
    view: Rect,
    content: f32,
    id: I,
    bar_x: f32,
) -> ScrollPos {
    let key = ui.id().with(("scroll", id));
    let max = (content - view.height()).max(0.0);
    let off = ui
        .data(|d| d.get_temp::<f32>(key).unwrap_or(0.0))
        .clamp(0.0, max);
    let off = scroll_drag(ui, view, off, max, key, bar_x);
    ScrollPos {
        off: off.0,
        max,
        acted: off.1,
        view,
        bar_x,
        key,
    }
}

/// 处理滚轮、存偏移、画条。**内容画完之后**再调：内层清单先吃掉的滚轮
/// 不会重复作用到这一层（外层只看剩下的那部分）。
pub fn scroll_end(ui: &mut Ui, sp: ScrollPos, pal: &Pal) {
    let off = scroll_wheel(ui, sp.view, sp.off, sp.max);
    ui.data_mut(|d| d.insert_temp(sp.key, off));
    scroll_draw(ui, pal, &sp, off);
}

/// 滚轮：内容没超出就不吃，事件留给外层。
fn scroll_wheel(ui: &mut Ui, view: Rect, off: f32, max: f32) -> f32 {
    if max <= 0.5 || !ui.ctx().pointer_latest_pos().is_some_and(|q| view.contains(q)) {
        return off;
    }
    let dy = ui.input_mut(|i| {
        let dy = i.smooth_scroll_delta.y;
        if dy.abs() > 0.01 {
            i.smooth_scroll_delta = Vec2::ZERO;
        }
        dy
    });
    if dy.abs() > 0.01 {
        ui.ctx().request_repaint();
        (off - dy).clamp(0.0, max)
    } else {
        off
    }
}

/// 轨道（上下各留 2px）
fn scroll_track(view: Rect) -> Rect {
    view.shrink2(Vec2::new(0.0, 2.0))
}

/// 滑块矩形与「可走行程」。滑块长度按内容比例算，最短 26px。
fn scroll_thumb(view: Rect, off: f32, max: f32, bar_x: f32) -> (Rect, f32) {
    let track = scroll_track(view);
    let total = track.height();
    let content = total + max.max(0.0);
    let h = (total * total / content.max(1.0)).clamp(26.0f32.min(total), total);
    let t = if max > 0.0 { (off / max).clamp(0.0, 1.0) } else { 0.0 };
    let top = track.top() + (total - h) * t;
    (
        Rect::from_min_size(Pos2::new(bar_x - 1.5, top), Vec2::new(3.0, h)),
        (total - h).max(0.0),
    )
}

/// 拖动滑块 / 点轨道。命中带比条宽：7px 半宽，抓起来才不费劲。
/// 返回 (新偏移, 这一帧有没有用户动作)。
fn scroll_drag(ui: &mut Ui, view: Rect, off: f32, max: f32, key: egui::Id, bar_x: f32) -> (f32, bool) {
    if max <= 0.5 {
        return (off, false);
    }
    let strip = Rect::from_min_max(
        Pos2::new(bar_x - BAR_GRAB, view.top()),
        Pos2::new(bar_x + BAR_GRAB, view.bottom()),
    );
    let resp = ui.interact(strip, key.with("bar"), Sense::click_and_drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let Some(q) = ui.ctx().pointer_latest_pos() else {
        return (off, false);
    };
    let track = scroll_track(view);
    let (thumb, travel) = scroll_thumb(view, off, max, bar_x);
    let grab_key = key.with("grab");
    if resp.drag_started() {
        // 记住「按在滑块的哪个位置」，拖动时滑块不会跳到指针下面
        let g = (q.y - thumb.top()).clamp(0.0, thumb.height());
        ui.data_mut(|d| d.insert_temp(grab_key, g));
    }
    let mut out = off;
    let mut acted = false;
    if resp.dragged() && travel > 0.0 {
        let g = ui
            .data(|d| d.get_temp::<f32>(grab_key).unwrap_or(thumb.height() * 0.5))
            .clamp(0.0, thumb.height());
        out = (((q.y - g) - track.top()) / travel).clamp(0.0, 1.0) * max;
        acted = true;
        ui.ctx().request_repaint();
    } else if resp.clicked() && !thumb.contains(q) && travel > 0.0 {
        // 点轨道：滑块中心跳到指针处
        out = (((q.y - thumb.height() * 0.5) - track.top()) / travel).clamp(0.0, 1.0) * max;
        acted = true;
    }
    (out, acted)
}

fn scroll_draw(ui: &Ui, pal: &Pal, sp: &ScrollPos, off: f32) {
    if sp.max <= 0.5 {
        return;
    }
    let (view, bar_x) = (sp.view, sp.bar_x);
    let (thumb, _) = scroll_thumb(view, off, sp.max, bar_x);
    let strip = Rect::from_min_max(
        Pos2::new(bar_x - BAR_GRAB, view.top()),
        Pos2::new(bar_x + BAR_GRAB, view.bottom()),
    );
    let hot = ui.rect_contains_pointer(strip) || ui.ctx().is_being_dragged(sp.key.with("bar"));
    let t = ui.ctx().animate_bool_responsive(sp.key.with("bar_hover"), hot);
    let scroll = ui.spacing().scroll;
    let width = egui::lerp(scroll.floating_width..=scroll.bar_width, t);
    let idle = if ui.rect_contains_pointer(view) {
        scroll.active_handle_opacity
    } else {
        scroll.dormant_handle_opacity
    };
    let opacity = egui::lerp(idle..=scroll.interact_handle_opacity, t);
    let p = ui.painter().with_clip_rect(view.intersect(ui.clip_rect()));
    let track = scroll_track(view);
    let radius = CornerRadius::same(3);
    p.rect_filled(
        Rect::from_center_size(Pos2::new(bar_x, track.center().y), Vec2::new(width, track.height())),
        radius,
        pal.text.gamma_multiply(scroll.interact_background_opacity * t),
    );
    p.rect_filled(
        Rect::from_center_size(thumb.center(), Vec2::new(width, thumb.height())),
        radius,
        pal.text.gamma_multiply(opacity),
    );
}

impl<'a, 'b> Sk<'a, 'b> {
    pub fn new(ui: &'a mut Ui, pal: &'b Pal, o: Pos2, k: f32) -> Self {
        let clip = ui.clip_rect();
        Self { ui, pal, o, k, clip }
    }

    /// 同坐标、不同裁剪区的子画笔。
    pub fn sub(&mut self, clip: Rect) -> Sk<'_, 'b> {
        Sk {
            ui: &mut *self.ui,
            pal: self.pal,
            o: self.o,
            k: self.k,
            clip,
        }
    }

    // ---- 坐标 ------------------------------------------------------------
    pub fn x(&self, v: f32) -> f32 {
        self.o.x + v * self.k
    }
    pub fn y(&self, v: f32) -> f32 {
        self.o.y + v
    }
    pub fn w(&self, v: f32) -> f32 {
        v * self.k
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::new(self.x(x), self.y(y)), Vec2::new(self.w(w), h))
    }

    fn id(&self, r: Rect) -> egui::Id {
        self.ui
            .id()
            .with((r.left().to_bits(), r.top().to_bits(), r.width().to_bits()))
    }

    // ---- 基础绘制 --------------------------------------------------------
    pub fn painter(&self) -> egui::Painter {
        self.ui.painter().with_clip_rect(self.clip)
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color32) {
        self.painter().rect_filled(r, CornerRadius::same(rad(radius)), c);
    }

    pub fn stroke(&self, r: Rect, radius: f32, c: Color32, w: f32) {
        self.painter().rect_stroke(
            r,
            CornerRadius::same(rad(radius)),
            Stroke::new(w, c),
            StrokeKind::Inside,
        );
    }

    /// 卡片：填充 + 1px 描边
    pub fn card(&self, x: f32, y: f32, w: f32, h: f32) {
        let r = self.rect(x, y, w, h);
        self.fill(r, theme::RADIUS as f32, self.pal.card);
        self.stroke(r, theme::RADIUS as f32, self.pal.border, 1.0);
    }

    /// 卡高由末行中心算出来：末行 + `TAIL_DY` 就是卡底。
    /// 这样上下留白永远相等，不会再出现「卡是空的，文字挤在顶上」。
    pub fn card_auto(&self, x: f32, top: f32, w: f32, last_cy: f32) {
        self.card(x, top, w, (last_cy + TAIL_DY - top).max(48.0));
    }

    pub fn hair(&self, x: f32, y: f32, w: f32) {
        let r = Rect::from_min_size(
            Pos2::new(self.x(x), self.y(y)),
            Vec2::new(self.w(w), 1.0),
        );
        self.painter().rect_filled(r, CornerRadius::ZERO, self.pal.divider);
    }

    pub fn text(
        &self,
        x: f32,
        y: f32,
        anchor: Align2,
        s: impl ToString,
        font: FontId,
        color: Color32,
    ) {
        self.painter()
            .text(Pos2::new(self.x(x), self.y(y)), anchor, s.to_string(), font, color);
    }

    /// 单行左对齐 + 省略号
    pub fn text_clip(
        &self,
        x: f32,
        y: f32,
        max_w: f32,
        s: &str,
        font: FontId,
        color: Color32,
    ) {
        let shown = self.ellipsis(s, &font, self.w(max_w));
        self.text(x, y, Align2::LEFT_CENTER, shown, font, color);
    }

    pub fn ellipsis(&self, s: &str, font: &FontId, max_w: f32) -> String {
        if max_w <= 4.0 {
            return String::new();
        }
        widgets::ellipsize(self.ui, s, font, max_w)
    }

    pub fn measure(&self, s: &str, font: &FontId) -> f32 {
        self.ui
            .fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE))
            .size()
            .x
            / self.k
    }

    pub fn icon(&self, cx: f32, cy: f32, size: f32, ic: Ic, color: Color32, sw: f32, bg: Color32) {
        widgets::icon(
            &self.painter(),
            Pos2::new(self.x(cx), self.y(cy)),
            size,
            ic,
            color,
            sw,
            bg,
        );
    }

    // ---- 行内动作（设计规范）----------------------------------------------
    //
    // 密码库行尾的「填入 / 显示 / 编辑 / 删除」是标准样式：
    // 无边框、24 高、hover 才浮出 22/255 的底色、文字 11.5、动作间距 2。
    // 新增的行内入口（打开 / 清空 / 当前目录 …）一律走这两个方法，别再各画一套。
    pub fn text_action(&self, r: Rect, id: egui::Id, label: &str, enabled: bool) -> egui::Response {
        let resp = self.ui.interact(r, id, egui::Sense::click());
        let hv = widgets::anim_bool(
            self.ui.ctx(),
            resp.id.with("h"),
            enabled && resp.hovered(),
            0.1,
        );
        if hv > 0.001 {
            self.fill(r, theme::RADIUS as f32, theme::alpha(self.pal.text2, (22.0 * hv) as u8));
        }
        let color = if enabled {
            theme::mix(self.pal.text2, self.pal.text, hv)
        } else {
            theme::alpha(self.pal.text3, 110)
        };
        self.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            theme::ui(11.5),
            color,
        );
        if enabled && resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// 只有图标的行内动作，末尾删除键用；`hot` 是 hover 时的强调色。
    pub fn icon_action(&self, r: Rect, id: egui::Id, ic: Ic, hot: Color32) -> egui::Response {
        let resp = self.ui.interact(r, id, egui::Sense::click());
        let hv = widgets::anim_bool(self.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        if hv > 0.001 {
            self.fill(r, theme::RADIUS as f32, theme::alpha(self.pal.text2, (22.0 * hv) as u8));
        }
        widgets::icon(
            &self.painter(),
            r.center(),
            12.0,
            ic,
            theme::mix(self.pal.text3, hot, hv),
            1.6,
            self.pal.card,
        );
        if resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    // ---- 页面骨架 --------------------------------------------------------    /// 页头：24px 标题 + 36px 处的说明。两者共用同一份坐标，六页一致。
    pub fn head(&self, title: &str, sub: &str) {
        self.text(0.0, 13.0, Align2::LEFT_CENTER, title, theme::semibold(24.0), self.pal.text);
        self.text(0.0, 45.0, Align2::LEFT_CENTER, sub, theme::ui(12.5), self.pal.text3);
    }

    /// 段标题：左侧小字 + 细线 + 右侧说明。`y` 是这一行的中心线。
    pub fn sec(&self, y: f32, title: &str, tail: Option<(&str, Color32)>) {
        self.text(
            0.0,
            y,
            Align2::LEFT_CENTER,
            title,
            theme::ui(12.0),
            self.pal.text3,
        );
        let tw = self.measure(title, &theme::ui(12.0));
        let tail_x = match &tail {
            Some((s, _)) => {
                let f = theme::ui(11.5);
                let w = self.measure(s, &f);
                self.text(
                    DW,
                    y,
                    Align2::RIGHT_CENTER,
                    s,
                    f,
                    tail.as_ref().map(|t| t.1).unwrap_or(self.pal.text3),
                );
                DW - w - 12.0
            }
            None => DW,
        };
        if tail_x > tw + 20.0 {
            let r = Rect::from_min_size(
                Pos2::new(self.x(tw + 12.0), self.y(y) - 0.5),
                Vec2::new(self.w(tail_x - tw - 12.0), 1.0),
            );
            self.painter()
                .rect_filled(r, CornerRadius::ZERO, self.pal.divider);
        }
    }

    // ---- 控件 ------------------------------------------------------------
    /// 按钮。宽度由 `btn_w` 算，调用方给矩形。
    pub fn button(&self, r: Rect, label: &str, icon: Option<Ic>, kind: Btn) -> Response {
        let resp = self.ui.interact(r, self.id(r), Sense::click());
        let hov = widgets::anim_bool(self.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.10);
        let press = resp.is_pointer_button_down_on();
        let p = self.pal;
        let radius = theme::RADIUS as f32;

        let (mut bg, mut bd, fg) = match kind {
            Btn::Primary => (p.accent, p.accent, p.on_accent),
            Btn::Ghost => (p.card_alt, p.border, p.text),

        };
        match kind {
            Btn::Primary => {
                bg = theme::mix(p.accent, theme::mix(p.accent, Color32::WHITE, 0.10), hov);
                bd = bg;
                if press {
                    bg = theme::mix(p.accent, Color32::BLACK, 0.08);
                }
            }
            Btn::Ghost => {
                bg = theme::mix(bg, p.hover_strong, hov);
                bd = theme::mix(bd, p.accent, hov * 0.35);
            }
        }
        self.fill(r, radius, bg);
        if bd != Color32::TRANSPARENT {
            self.stroke(r, radius, bd, 1.0);
        }

        let font = if kind == Btn::Primary {
            theme::semibold(13.0)
        } else {
            theme::ui(12.5)
        };
        let tw = self.measure(label, &font);
        let icon_w = if icon.is_some() { 17.0 } else { 0.0 };
        let total = tw + icon_w;
        let left = r.center().x - self.w(total) / 2.0;
        if let Some(ic) = icon {
            let sz = if kind == Btn::Primary { 12.0 } else { 14.0 };
            widgets::icon(
                &self.painter(),
                Pos2::new(left + self.w(6.0), r.center().y),
                sz,
                ic,
                fg,
                1.9,
                bg,
            );
        }
        self.painter().text(
            Pos2::new(left + self.w(icon_w), r.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
        if resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    pub fn btn_w(&self, label: &str, icon: bool, kind: Btn) -> f32 {
        let font = if kind == Btn::Primary {
            theme::semibold(13.0)
        } else {
            theme::ui(12.5)
        };
        let pad = 16.0;
        self.measure(label, &font) + pad * 2.0 + if icon { 19.0 } else { 0.0 }
    }

    /// 弹窗按钮：高 32、字号 14、最小宽 76。
    pub fn mbtn(&self, r: Rect, label: &str, icon: Option<Ic>, primary: bool) -> Response {
        let resp = self.ui.interact(r, self.id(r), Sense::click());
        let hov = widgets::anim_bool(self.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.10);
        let p = self.pal;
        let (bg, bd, fg) = if primary {
            let bg = theme::mix(p.accent, theme::mix(p.accent, Color32::WHITE, 0.10), hov);
            (bg, bg, p.on_accent)
        } else {
            (
                theme::mix(p.card_alt, p.hover_strong, hov),
                theme::mix(p.border, p.text3, hov * 0.4),
                p.text,
            )
        };
        self.fill(r, theme::RADIUS as f32, bg);
        self.stroke(r, theme::RADIUS as f32, bd, 1.0);
        let font = if primary {
            theme::semibold(14.0)
        } else {
            theme::ui(14.0)
        };
        let tw = self.measure(label, &font);
        let iw = if icon.is_some() { 23.0 } else { 0.0 };
        let left = r.center().x - self.w(tw + iw) / 2.0;
        if let Some(ic) = icon {
            widgets::icon(
                &self.painter(),
                Pos2::new(left + self.w(7.5), r.center().y),
                15.0,
                ic,
                if primary { fg } else { p.accent },
                1.9,
                bg,
            );
        }
        self.painter().text(
            Pos2::new(left + self.w(iw), r.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
        if resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// 开关：32×18，圆点 14。
    pub fn switch(&self, x: f32, cy: f32, on: bool) -> Response {
        // 轨道 34×20、钮径 14、四周统一留 3。左右对称，开关两种状态看起来
        // 才是一颗钮在轨道里滑动，而不是「贴边」。
        const TRACK_W: f32 = 34.0;
        const TRACK_H: f32 = 20.0;

        let r = Rect::from_center_size(
            Pos2::new(self.x(x + TRACK_W / 2.0), self.y(cy)),
            Vec2::new(TRACK_W, TRACK_H),
        );
        let resp = self.ui.interact(r, self.id(r), Sense::click());
        let t = widgets::anim_bool(self.ui.ctx(), resp.id.with("s"), on, 0.12);
        crate::widgets::paint_switch(&self.painter(), r.center(), self.pal, t);
        if resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }


    /// 输入框外壳：底、描边、右侧动作按钮（从右往左排，和「更改」一致）。
    ///
    /// `stroke` = (颜色, 线宽)：平常是 `border`/1.0，聚焦时强调色/1.4，
    /// 地址不合法时 warn 色。返回文字区矩形与被点的按钮下标。
    fn field_frame(
        &self,
        r: Rect,
        stroke: (Color32, f32),
        acts: &[&str],
        tag: &str,
    ) -> (Rect, Option<usize>) {
        self.fill(r, theme::RADIUS as f32, self.pal.card_alt);
        self.stroke(r, theme::RADIUS as f32, stroke.0, stroke.1);
        let mut right = r.right() - self.w(6.0);
        let mut hit = None;
        let bh = 24.0;
        for (i, a) in acts.iter().enumerate().rev() {
            let f = theme::ui(11.0);
            let bw = self.measure(a, &f) + 22.0;
            let br = Rect::from_min_size(
                Pos2::new(right - self.w(bw), r.center().y - bh / 2.0),
                Vec2::new(self.w(bw), bh),
            );
            let resp = self
                .ui
                .interact(br, self.id(r).with((tag, i)), Sense::click());
            self.fill(br, theme::RADIUS as f32, self.pal.card);
            self.stroke(br, theme::RADIUS as f32, self.pal.border, 1.0);
            self.painter().text(
                br.center(),
                Align2::CENTER_CENTER,
                *a,
                f,
                theme::mix(self.pal.text2, self.pal.text, if resp.hovered() { 1.0 } else { 0.0 }),
            );
            if resp.clicked() {
                hit = Some(i);
            }
            right = br.left() - self.w(6.0);
        }
        // 输入区几乎铺满整块（左边与按钮之间）：点击落点偏上偏下都不会空
        let tr = Rect::from_min_max(
            Pos2::new(r.left() + self.w(10.0), r.top() + 5.0),
            Pos2::new(right - self.w(2.0), r.bottom() - 5.0),
        );
        (tr, hit)
    }

    /// 地址框：可直接输入 / 粘贴的路径，外观与 `edit_field` 同一套。
    ///
    /// 底和边框自己画（同密码框），文字交给 `egui::TextEdit`，所以光标、选区、
    /// Ctrl+A/C/V、输入法全都跟密码框一样。差的是三条地址卫生规则：
    ///
    /// - 粘贴带引号的（资源管理器「复制为路径」给的是 `"D:\a\b"`）当场去引号；
    /// - 首尾空白在失焦时去掉；尾部多余的 `\` 也只在失焦时去（`D:\` 这种盘根保留，
    ///   正在敲 `D:\` 时不会被抢走）；
    /// - 不是绝对路径时描边转 warn 色——只提示，不拦输入、不自动补盘符。
    ///
    /// Esc 还原进编辑前的值：路径比密码长，误按一次毁掉整条太疼。
    /// 返回被点的动作按钮下标。
    pub fn addr_field(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: &mut String,
        placeholder: &str,
        dim: bool,
        acts: &[&str],
    ) -> Option<usize> {
        let r = self.rect(x, y, w, h);
        // id 跨帧稳定：跟着设计坐标走，不跟绘制顺序
        let fid = self.ui.id().with(("adr", x.to_bits(), y.to_bits()));
        let focused = self.ui.memory(|m| m.has_focus(fid));
        // 进编辑那一刻记下原文，Esc 用它还原
        let was = self
            .ui
            .data(|d| d.get_temp::<bool>(fid.with("was")).unwrap_or(false));
        if focused && !was {
            self.ui
                .data_mut(|d| d.insert_temp(fid.with("orig"), text.clone()));
        }
        self.ui.data_mut(|d| d.insert_temp(fid.with("was"), focused));
        // 框内文字区以外的地方点了也要进编辑：TextEdit 只占文字区
        if self
            .ui
            .interact(r, fid.with("hit"), Sense::click())
            .clicked()
        {
            self.ui.memory_mut(|m| m.request_focus(fid));
        }

        let stroke = if focused {
            (self.pal.accent, 1.4)
        } else if !addr_is_abs(text) {
            (self.pal.warn, 1.0)
        } else {
            (self.pal.border, 1.0)
        };
        let (tr, hit) = self.field_frame(r, stroke, acts, "addr-act");

        let te = egui::TextEdit::singleline(text)
            .id(fid)
            .frame(false)
            .font(theme::ui(13.0))
            .text_color(if dim { self.pal.text3 } else { self.pal.text })
            .desired_width(f32::INFINITY)
            .vertical_align(egui::Align::Center)
            .margin(egui::Margin::same(0))
            .hint_text(
                egui::RichText::new(placeholder)
                    .color(self.pal.text3)
                    .font(theme::ui(11.5)),
            );
        let resp = self.ui.put(tr, te);

        // 粘贴进来的引号当场清掉：`"D:\a"` 直接变成 `D:\a`
        if resp.changed() && text.contains('"') {
            text.retain(|c| c != '"');
        }
        // 收尾只在离开编辑时做：编辑中剪空白会跟正在敲的空格打架
        if resp.lost_focus() {
            let t = text.trim().to_string();
            *text = addr_trim_sep(&t);
        }
        // Esc：退回进编辑前的原文
        if focused && self.ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            *text = self
                .ui
                .data(|d| d.get_temp::<String>(fid.with("orig")).unwrap_or_default());
            self.ui.memory_mut(|m| m.surrender_focus(fid));
        }
        hit
    }

    /// 可编辑字段：单行输入 + 右侧动作按钮，外观跟 `addr_field` 同一套壳。
    ///
    /// 底和边框由 `field_frame` 画，文字交给 `egui::TextEdit` 且去掉它自己的
    /// 框——混合绘制里这是唯一能同时拿到「光标/选区/输入法/粘贴」的办法。
    /// 返回被点的动作按钮下标。
    pub fn edit_field(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: &mut String,
        placeholder: &str,
        reveal: bool,
        acts: &[&str],
    ) -> Option<usize> {
        let r = self.rect(x, y, w, h);
        // id 必须跨帧稳定：跟着设计坐标走，而不是跟着绘制顺序
        let fid = self.ui.id().with(("edf", x.to_bits(), y.to_bits()));
        // 焦点查的是上一帧的状态：晚一帧看不出，但能避免本帧改描边导致重排
        let focused = self.ui.memory(|m| m.has_focus(fid));
        // 框内文字区以外的地方点了也要进编辑：TextEdit 只占文字区
        if self
            .ui
            .interact(r, fid.with("hit"), Sense::click())
            .clicked()
        {
            self.ui.memory_mut(|m| m.request_focus(fid));
        }

        let (tr, hit) = self.field_frame(
            r,
            if focused {
                (self.pal.accent, 1.4)
            } else {
                (self.pal.border, 1.0)
            },
            acts,
            "edit-act",
        );

        let mut te = egui::TextEdit::singleline(text)
            .id(fid)
            .frame(false)
            .font(theme::ui(13.0))
            .text_color(self.pal.text)
            .desired_width(f32::INFINITY)
            .vertical_align(egui::Align::Center)
            .margin(egui::Margin::same(0))
            .hint_text(
                egui::RichText::new(placeholder)
                    .color(self.pal.text3)
                    .font(theme::ui(11.5)),
            );
        if !reveal {
            te = te.password(true);
        }
        // 点击文字区直接落光标；点框内其它地方由上面的 interact 接手
        self.ui.put(tr, te);
        hit
    }

    /// 绝对定位的滚动列表：返回当前应当绘制的行的矩形（已扣掉滚动偏移）。
    ///
    /// egui 的 ScrollArea 在「先 allocate 再自绘」的组合里会把内容放到错误的 y 上，
    /// 这里索性自己算偏移：滚轮、裁剪、滚动条都由我们控制。
    pub fn scroll_rows(&mut self, rect: Rect, n: usize, row_h: f32, id: &str) -> Vec<(usize, Rect)> {
        let content = n as f32 * row_h;
        let bar_x = scroll_bar_x(rect);
        let sp = scroll_begin(self.ui, rect, content, id, bar_x);
        let rect = sp.content_rect();
        let off = sp.off;

        let first = (off / row_h).floor() as usize;
        let last = (((off + rect.height()) / row_h).ceil() as usize).min(n);
        let mut out = Vec::with_capacity(last.saturating_sub(first));
        for i in first..last {
            let top = rect.top() + i as f32 * row_h - off;
            out.push((
                i,
                Rect::from_min_size(Pos2::new(rect.left(), top), Vec2::new(rect.width(), row_h)),
            ));
        }
        scroll_end(self.ui, sp, self.pal);
        out
    }


}

/// 覆盖层用的 Ui：直接挂到 Foreground 图层。
///
/// 不能用 `egui::Area`——它在首帧的 sizing pass 里会把画笔永久标记为「渐变到透明」，
/// 之后 `set_opacity` 也救不回来，弹窗在自己实现的淡入动画里就整层消失了。
pub fn overlay_ui(ctx: &egui::Context, id: &str, rect: Rect) -> Ui {
    let lid = egui::LayerId::new(egui::Order::Foreground, egui::Id::new(id));
    let mut ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new((id, "ui")),
        egui::UiBuilder::new().layer_id(lid).max_rect(rect),
    );
    ui.set_clip_rect(rect);
    ui
}

fn rad(r: f32) -> u8 {
    r.round().clamp(0.0, 255.0) as u8
}
