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
//   top ──── BODY_DY  ──▶ 正文首行中心（标题中心 +24）
//   末行中心 ── TAIL_DY ─▶ 卡底
//
/// 左右内边距
pub const PAD_X: f32 = 18.0;
/// 卡顶 → 标题中心
pub const TITLE_DY: f32 = 20.0;
/// 卡顶 → 正文首行中心
pub const BODY_DY: f32 = 44.0;
/// 末行中心 → 卡底
pub const TAIL_DY: f32 = 26.0;
/// 正文行距（12.5 号）
pub const LINE: f32 = 22.0;
/// 正文行距（11.5 号及以下）
pub const LINE_S: f32 = 20.0;
/// 段间距：正文块 → 按钮 / 勾选行
pub const GAP: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    /// 强调色实心
    Primary,
    /// 次级：浅底 + 描边
    Ghost,
    /// 卡片内的方形按钮
    Card,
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
    /// 页面可视区的高度（设计坐标）。内容不足一屏时，多出来的高度由 [`spare`] 报给页面层。
    /// 弹窗里的画笔不设（0），永远不会触发拉伸。
    pub avail_h: f32,
}

impl<'a, 'b> Sk<'a, 'b> {
    pub fn new(ui: &'a mut Ui, pal: &'b Pal, o: Pos2, k: f32) -> Self {
        let clip = ui.clip_rect();
        Self { ui, pal, o, k, clip, avail_h: 0.0 }
    }

    /// 同坐标、不同裁剪区的子画笔。
    pub fn sub(&mut self, clip: Rect) -> Sk<'_, 'b> {
        Sk {
            ui: &mut *self.ui,
            pal: self.pal,
            o: self.o,
            k: self.k,
            clip,
            avail_h: self.avail_h,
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
        self.fill(r, 12.0, self.pal.card);
        self.stroke(r, 12.0, self.pal.border, 1.0);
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

    /// 卡片内多行内容块的垂直居中：返回**首行中心**的 y（设计坐标）。
    ///
    /// 卡片高度与内容行数是两个独立常数，手写 y 一定会偏（曾经规则卡下方空出 48px）。
    /// `line_h` 是一行的实际行高（不是字号），`gap` 是行间距。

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

    // ---- 页面骨架 --------------------------------------------------------
    /// 页头：24px 标题 + 36px 处的说明。两者共用同一份坐标，六页一致。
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
        let radius = 9.0;

        let (mut bg, mut bd, fg) = match kind {
            Btn::Primary => (p.accent, p.accent, p.on_accent),
            Btn::Ghost => (p.card_alt, p.border, p.text),
            Btn::Card => (p.card, p.border, p.text2),
        };
        match kind {
            Btn::Primary => {
                bg = theme::mix(p.accent, theme::mix(p.accent, Color32::WHITE, 0.10), hov);
                bd = bg;
                if press {
                    bg = theme::mix(p.accent, Color32::BLACK, 0.08);
                }
            }
            Btn::Ghost | Btn::Card => {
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
        self.fill(r, 10.0, bg);
        self.stroke(r, 10.0, bd, 1.0);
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
        const KNOB: f32 = 14.0;
        const PAD: f32 = 3.0;
        let r = Rect::from_center_size(
            Pos2::new(self.x(x + TRACK_W / 2.0), self.y(cy)),
            Vec2::new(self.w(TRACK_W), TRACK_H),
        );
        let resp = self.ui.interact(r, self.id(r), Sense::click());
        let t = widgets::anim_bool(self.ui.ctx(), resp.id.with("s"), on, 0.12);
        let p = self.pal;
        let bg = if on { p.accent } else { p.card_alt };
        self.fill(r, TRACK_H / 2.0, theme::mix(p.card_alt, bg, t.max(if on { 0.001 } else { 0.0 })));
        if !on {
            self.stroke(r, TRACK_H / 2.0, p.border, 1.0);
        }
        let travel = TRACK_W - KNOB - PAD * 2.0;
        let kx = r.left() + PAD + travel * t;
        self.painter().circle_filled(
            Pos2::new(kx + KNOB / 2.0, r.center().y),
            KNOB / 2.0,
            if on { Color32::WHITE } else { p.text3 },
        );
        if resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// 勾选框：18×18。
    pub fn check(&self, x: f32, cy: f32, on: bool) -> Response {
        let r = Rect::from_center_size(
            Pos2::new(self.x(x + 9.0), self.y(cy)),
            Vec2::splat(18.0),
        );
        let resp = self.ui.interact(r, self.id(r), Sense::click());
        let p = self.pal;
        let bg = if on { p.accent } else { Color32::TRANSPARENT };
        self.fill(r, 4.0, bg);
        self.stroke(r, 4.0, if on { p.accent } else { p.text3 }, 1.0);
        if on {
            let c = r.center();
            let pts = [
                Pos2::new(c.x - 3.4, c.y + 0.2),
                Pos2::new(c.x - 1.0, c.y + 2.6),
                Pos2::new(c.x + 3.4, c.y - 2.4),
            ];
            self.painter()
                .add(egui::Shape::line(pts.to_vec(), Stroke::new(1.7, p.on_accent)));
        }
        if resp.hovered() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// 拉杆：4px 轨道 + 13px 圆点，可直接拖，也可点轨道跳转。
    pub fn slider(&self, r: Rect, value: &mut i32, lo: i32, hi: i32) -> Response {
        let mut hit = self
            .ui
            .interact(r.expand2(Vec2::new(0.0, 8.0)), self.id(r), Sense::click_and_drag());
        if (hit.dragged() || hit.clicked()) && hi > lo {
            if let Some(pos) = self.ui.ctx().pointer_interact_pos() {
                let t = ((pos.x - r.left()) / r.width()).clamp(0.0, 1.0);
                *value = lo + ((hi - lo) as f32 * t).round() as i32;
                hit.mark_changed();
            }
        }
        let p = self.pal;
        let t = if hi > lo {
            ((*value - lo) as f32 / (hi - lo) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let track = Rect::from_center_size(
            Pos2::new(r.center().x, r.center().y),
            Vec2::new(r.width(), 4.0),
        );
        self.fill(track, 2.0, p.card_alt);
        if t > 0.0 {
            let f = Rect::from_min_size(
                track.min,
                Vec2::new(r.width() * t, 4.0),
            );
            self.fill(f, 2.0, p.accent);
        }
        let kx = r.left() + r.width() * t;
        self.painter()
            .circle_filled(Pos2::new(kx, r.center().y), 6.5, Color32::WHITE);
        if hit.hovered() || hit.dragged() {
            self.ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        hit
    }

    /// 内嵌分段（1M/2M/4M…）：底槽 card_alt，选中格用 sel 色。
    pub fn seg(
        &self,
        x: f32,
        y: f32,
        labels: &[&str],
        sel: usize,
        cell: f32,
        idtag: &str,
    ) -> Option<usize> {
        let h = 28.0;
        let total = cell * labels.len() as f32 + 4.0;
        let r = self.rect(x, y, total, h);
        self.fill(r, 8.0, self.pal.card_alt);
        let mut out = None;
        for (i, lb) in labels.iter().enumerate() {
            let cr = Rect::from_min_size(
                Pos2::new(r.left() + self.w(2.0 + cell * i as f32), r.top() + 2.0),
                Vec2::new(self.w(cell), h - 4.0),
            );
            let resp = self
                .ui
                .interact(cr, self.id(r).with((idtag, i)), Sense::click());
            if i == sel {
                self.fill(cr, 6.0, self.pal.accent_dim);
            } else if resp.hovered() {
                self.fill(cr, 6.0, self.pal.hover_strong);
            }
            self.painter().text(
                cr.center(),
                Align2::CENTER_CENTER,
                *lb,
                theme::ui(11.0),
                if i == sel { self.pal.text } else { self.pal.text3 },
            );
            if resp.clicked() {
                out = Some(i);
            }
        }
        out
    }

    /// 路径框：图标 + 单行路径 + 右侧动作按钮。
    pub fn path_field(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        ic: Ic,
        text: &str,
        dim: bool,
        acts: &[&str],
    ) -> Option<usize> {
        let r = self.rect(x, y, w, h);
        self.fill(r, 9.0, self.pal.card_alt);
        self.stroke(r, 9.0, self.pal.border, 1.0);
        widgets::icon(
            &self.painter(),
            Pos2::new(r.left() + self.w(17.0), r.center().y),
            15.0,
            ic,
            self.pal.text3,
            1.7,
            self.pal.card_alt,
        );
        // 从右往左排动作按钮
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
                .interact(br, self.id(r).with(("act", i)), Sense::click());
            self.fill(br, 6.0, self.pal.card);
            self.stroke(br, 6.0, self.pal.border, 1.0);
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
        let font = if dim {
            theme::ui(11.5)
        } else {
            theme::mono(11.5)
        };
        let avail = (right - r.left()) / self.k - 26.0;
        self.text_clip(
            x + 26.0,
            y + h / 2.0,
            avail,
            text,
            font,
            if dim { self.pal.text3 } else { self.pal.text2 },
        );
        hit
    }

    /// 可编辑字段：图标 + 单行输入 + 右侧动作按钮，外观跟 `path_field` 一致。
    ///
    /// 底和边框自己画（跟路径框同一套），文字交给 `egui::TextEdit` 且去掉它自己的
    /// 框——混合绘制里这是唯一能同时拿到「光标/选区/输入法/粘贴」的办法。
    /// 返回被点的动作按钮下标。
    pub fn edit_field(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        ic: Ic,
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
        // 图标那一段也要能进编辑：TextEdit 只占文字区，点左边会落空
        if self
            .ui
            .interact(r, fid.with("hit"), Sense::click())
            .clicked()
        {
            self.ui.memory_mut(|m| m.request_focus(fid));
        }

        self.fill(r, 9.0, self.pal.card_alt);
        self.stroke(
            r,
            9.0,
            if focused {
                self.pal.accent
            } else {
                self.pal.border
            },
            if focused { 1.4 } else { 1.0 },
        );
        widgets::icon(
            &self.painter(),
            Pos2::new(r.left() + self.w(17.0), r.center().y),
            15.0,
            ic,
            if focused {
                self.pal.text2
            } else {
                self.pal.text3
            },
            1.7,
            self.pal.card_alt,
        );

        // 右侧动作按钮：从右往左排，跟 path_field 一致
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
                .interact(br, self.id(r).with(("edit-act", i)), Sense::click());
            self.fill(br, 6.0, self.pal.card);
            self.stroke(br, 6.0, self.pal.border, 1.0);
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

        // 输入区几乎铺满整块（图标与按钮之间）：点击落点偏上偏下都不会空
        let tr = Rect::from_min_max(
            Pos2::new(r.left() + self.w(24.0), r.top() + 5.0),
            Pos2::new(right - self.w(2.0), r.bottom() - 5.0),
        );
        let mut te = egui::TextEdit::singleline(text)
            .id(fid)
            .frame(false)
            .font(theme::mono(11.5))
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
}

fn rad(r: f32) -> u8 {
    r.round().clamp(0.0, 255.0) as u8
}
