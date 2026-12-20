//! 统一控件库：全应用所有可复用控件只在这里定义一次外观与交互内核。
//!
//! 界面层（主窗口 desk/view、归档管理 previewwin、任务窗口 taskwin、弹层）只调用
//! 这里的按钮、文字动作、页签、开关、复选框、输入框、下拉与图标开关，不再各自
//! 手写一套绘制。`layout::Sk::button / mbtn` 只是设计坐标到 `paint_button` 的适配；
//! 新增控件一律加在本文件，规范见 docs/DESIGN.md「控件库」一节。

use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Id, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::theme::{self, Pal};

// ---------------------------------------------------------------------------
// 动画基元
// ---------------------------------------------------------------------------

/// 视觉回归截图跑在第二帧，等不到动画结束：统一在这里退化成「终态」。
pub(crate) fn noanim() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var_os("MIO_NOANIM").is_some())
}

/// One painted marker per selection group. Coordinates are relative to the
/// group so scrolling never changes the destination or starts an animation.
#[derive(Clone, Copy)]
struct Slide {
    key: Id,
    offset: Vec2,
    size_delta: Vec2,
    start: f64,
    pass: u64,
}
impl Slide {
    fn rect(self, target: Rect, now: f64) -> Rect {
        let t = ((now - self.start) / 0.16).clamp(0., 1.) as f32;
        let remaining = 1. - t * t * (3. - 2. * t);
        Rect::from_min_size(
            target.min + self.offset * remaining,
            target.size() + self.size_delta * remaining,
        )
    }
}

pub fn slide_rect(
    ctx: &Context,
    group: Id,
    selection: impl std::hash::Hash,
    origin: Pos2,
    target: Rect,
) -> Rect {
    if noanim() {
        return target;
    }
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let key = Id::new(selection);
    let local = target.translate(-origin.to_vec2());
    let id = group.with(("slide", ctx.viewport_id()));
    let (rect, moving) = ctx.data_mut(|data| {
        let (mut slide, prior) = data.get_temp::<(Slide, Rect)>(id).unwrap_or((
            Slide {
                key,
                offset: Vec2::ZERO,
                size_delta: Vec2::ZERO,
                start: now - 1.,
                pass,
            },
            local,
        ));
        if pass.saturating_sub(slide.pass) > 1 {
            slide = Slide {
                key,
                offset: Vec2::ZERO,
                size_delta: Vec2::ZERO,
                start: now - 1.,
                pass,
            };
        } else if slide.key != key {
            let from = slide.rect(prior, now);
            slide = Slide {
                key,
                offset: from.min - local.min,
                size_delta: from.size() - local.size(),
                start: now,
                pass,
            };
        }
        slide.pass = pass;
        data.insert_temp(id, (slide, local));
        (slide.rect(local, now), now - slide.start < 0.16)
    });
    if moving {
        ctx.request_repaint();
    }
    rect.translate(origin.to_vec2())
}

pub fn sliding_line(ui: &Ui, group: Id, item: usize, origin: Pos2, rect: Rect, color: Color32) {
    let line = slide_rect(ui.ctx(), group, item, origin, rect);
    ui.painter().rect_filled(line, 0, color);
}

/// 布尔状态 → 0..1 动画值。所有悬停 / 选中 / 展开过渡都必须走这里，
/// 这样深色浅色、截图模式的节奏才一致。
pub fn anim_bool(ctx: &Context, id: Id, on: bool, secs: f32) -> f32 {
    if noanim() {
        return if on { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time(id, on, secs)
}

/// Smoothstep keeps velocity at zero at both ends. The linear clock can reverse mid-flight.
pub fn sidebar_motion(ctx: &Context, key: &str, open: bool) -> f32 {
    let t = anim_bool(ctx, Id::new(key), open, 0.22);
    #[cfg(feature = "shot")]
    let t = std::env::var("MIO_RAIL_PHASE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(t)
        .clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// 连续值 → 平滑后的值（进度条、滑动指示器用）。
pub fn anim_f32(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    if noanim() {
        return target;
    }
    ctx.animate_value_with_time(id, target, secs)
}

/// 给颜色套一个 0..1 的透明度系数（保留原 alpha 比例）。
pub fn fade(c: Color32, t: f32) -> Color32 {
    let a = (c.a() as f32 * t.clamp(0.0, 1.0)) as u8;
    theme::alpha(c, a)
}

// ---------------------------------------------------------------------------
// 矢量图标
// ---------------------------------------------------------------------------

/// 图标字形表。不是每个字形都时刻有人用（比如 ChevronDown 留给将来的下拉），
/// 但它们是同一套线条规格，拆掉反而难维护。
#[allow(dead_code)]
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Ic {
    Plus,
    Folder,
    FilePlus,
    /// 普通文件（选择器列表用）
    File,
    Trash,
    Pencil,
    Play,
    Stop,
    Archive,
    Extract,
    Cpu,
    Info,
    Sun,
    Moon,
    Close,
    Check,
    Bolt,
    ChevronDown,
    Gear,
    Warn,
    Layers,
    Key,
    Menu,
    ChevronLeft,
    ChevronRight,
    /// 窗口控制：最小化 / 最大化 / 还原
    WinMin,
    WinMax,
    WinRestore,
    /// 位置类（选择器侧栏）
    Home,
    Desktop,
    Download,
    Doc,
    Image,
    Video,
    Music,
    Drive,
    /// 文件夹 + 加号
    FolderPlus,
    FolderOutput,
    /// 向上箭头（上一级）
    ArrowUp,
    /// 压缩包（ZIP 等），与「单文件流」区分开
    Zip,
    /// 单文件流（.zst/.gz 这类无目录容器）
    Stream,
    /// 外观 / 主题色
    Palette,
    /// 预览窗口：列表 / 网格视图、左右两侧面板
    List,
    Grid,
    PanelLeft,
    PanelRight,
}

impl Ic {
    /// Lucide 子集里的码位。名称对应关系见 `res/subset_icons.py`：
    /// 换字形只改这张表，不用碰任何调用点。
    pub fn ch(self) -> char {
        match self {
            Ic::Plus => '\u{e13d}',         // plus
            Ic::Folder => '\u{e0d7}',       // folder
            Ic::FilePlus => '\u{e0c9}',     // file-plus
            Ic::File => '\u{e0c0}',         // file
            Ic::Trash => '\u{e18e}',        // trash-2
            Ic::Pencil => '\u{e1f9}',       // pencil
            Ic::Play => '\u{e13c}',         // play
            Ic::Stop => '\u{e167}',         // square
            Ic::Archive => '\u{e041}',      // archive
            Ic::Extract => '\u{e2cd}',      // archive-restore
            Ic::Cpu => '\u{e0a9}',          // cpu
            Ic::Info => '\u{e0f9}',         // info
            Ic::Sun => '\u{e178}',          // sun
            Ic::Moon => '\u{e11e}',         // moon
            Ic::Close => '\u{e1b2}',        // x
            Ic::Check => '\u{e06c}',        // check
            Ic::Bolt => '\u{e1b4}',         // zap
            Ic::ChevronDown => '\u{e06d}',  // chevron-down
            Ic::Gear => '\u{e154}',         // settings
            Ic::Warn => '\u{e193}',         // triangle-alert
            Ic::Layers => '\u{e529}',       // layers
            Ic::Key => '\u{e4a3}',          // key-round
            Ic::Menu => '\u{e115}',         // menu
            Ic::ChevronLeft => '\u{e06e}',  // chevron-left
            Ic::ChevronRight => '\u{e06f}', // chevron-right
            Ic::WinMin => '\u{e11c}',       // minus
            Ic::WinMax => '\u{e167}',       // square
            Ic::WinRestore => '\u{e09e}',   // copy
            Ic::Home => '\u{e0f5}',         // house
            Ic::Desktop => '\u{e11d}',      // monitor
            Ic::Download => '\u{e0b2}',     // download
            Ic::Doc => '\u{e0cc}',          // file-text
            Ic::Image => '\u{e0f6}',        // image
            Ic::Video => '\u{e321}',        // file-video
            Ic::Music => '\u{e55e}',        // file-music
            Ic::Drive => '\u{e0ed}',        // hard-drive
            Ic::FolderOutput => '\u{e337}', // folder-output
            Ic::FolderPlus => '\u{e0d9}',   // folder-plus
            Ic::ArrowUp => '\u{e04a}',      // arrow-up
            Ic::Zip => '\u{e30d}',          // file-archive
            Ic::Stream => '\u{e0cf}',       // files
            Ic::Palette => '\u{e1dd}',      // palette
            Ic::List => '\u{e106}',         // list
            Ic::Grid => '\u{e0ff}',         // layout-grid
            Ic::PanelLeft => '\u{e12a}',    // panel-left
            Ic::PanelRight => '\u{e431}',   // panel-right
        }
    }
}

/// 在给定尺寸内居中绘制图标（字形，不是几何）。
///
/// `sw` / `bg` 是自绘时代的参数（线宽、挖空底色），字体字形没有这两个概念；
/// 签名保留是为了不动 100 多处调用点。
pub fn icon(
    p: &egui::Painter,
    center: Pos2,
    size: f32,
    ic: Ic,
    color: Color32,
    sw: f32,
    bg: Color32,
) {
    let _ = (sw, bg);
    // Lucide 字形在 24 网格里四周留了约 2.5 的空隙，视觉边长约字号的 0.85；
    // 0.92 让 size 回到「看上去这么大」的语义——和 Remix 时代 1.15×0.68 的观感对齐。
    // 字形自然压在基线上（descent 为 0），垂直方向交给字体 tweak，不再额外下移。
    p.text(
        center,
        Align2::CENTER_CENTER,
        ic.ch(),
        theme::icon(size * 0.92),
        color,
    );
}

// ---------------------------------------------------------------------------
// 模态弹窗（所有二级界面共用同一套外观与入场动效）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 卡片 / 分隔线
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 按钮
// ---------------------------------------------------------------------------

pub fn dialog_frame(ctx: &Context, p: &Pal) -> egui::Frame {
    egui::Frame::new()
        .inner_margin(20)
        .corner_radius(theme::RADIUS)
        .fill(p.form_surface())
        .stroke(Stroke::new(1., p.border))
        .shadow(ctx.style().visuals.window_shadow)
}

pub fn dialog_backdrop(p: &Pal) -> Color32 {
    p.modal_scrim()
}

// Retain only timing, never the contents of a password dialog.
fn scrim_id(ctx: &Context) -> Id {
    Id::new(("dialog-scrim", ctx.viewport_id()))
}
fn mark_dialog(ctx: &Context) {
    if !noanim() {
        let id = scrim_id(ctx);
        let stamp = (ctx.cumulative_pass_nr(), ctx.input(|i| i.time));
        ctx.data_mut(|d| d.insert_temp(id, stamp));
    }
}
pub fn fade_scrim(ctx: &Context, p: &Pal) {
    let id = scrim_id(ctx);
    let Some((frame, time)) = ctx.data(|d| d.get_temp::<(u64, f64)>(id)) else {
        return;
    };
    if frame == ctx.cumulative_pass_nr() {
        return;
    }
    let remaining = (1. - (ctx.input(|i| i.time) - time) / 0.11).clamp(0., 1.) as f32;
    if remaining <= 0. {
        ctx.data_mut(|d| d.remove::<(u64, f64)>(id));
        return;
    }
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id))
        .rect_filled(
            ctx.screen_rect(),
            0,
            dialog_backdrop(p).gamma_multiply(remaining * remaining),
        );
    ctx.request_repaint();
}
pub fn paint_dialog(ui: &Ui, p: &Pal, card: Rect) {
    mark_dialog(ui.ctx());
    let frame = dialog_frame(ui.ctx(), p);
    ui.painter()
        .rect_filled(ui.ctx().screen_rect(), 0, dialog_backdrop(p));
    ui.painter().add(frame.paint(card - frame.total_margin()));
}

pub fn dialog(
    ctx: &Context,
    p: &Pal,
    id: &str,
    title: &str,
    body: impl FnOnce(&mut Ui),
) -> egui::ModalResponse<()> {
    mark_dialog(ctx);
    egui::Modal::new(Id::new(id))
        .frame(dialog_frame(ctx, p))
        .backdrop_color(dialog_backdrop(p))
        .show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 72.).clamp(220., 360.));
            ui.spacing_mut().item_spacing = egui::vec2(8., 10.);
            ui.label(
                egui::RichText::new(title)
                    .font(theme::semibold(18.))
                    .color(p.text),
            );
            ui.visuals_mut().override_text_color = Some(p.text2);
            body(ui);
        })
}

/// 主操作先传入，固定在对话框右下方。
pub fn dialog_actions(ui: &mut Ui, actions: impl FnOnce(&mut Ui)) {
    ui.add_space(theme::GAP_2);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = theme::GAP_2;
        actions(ui);
    });
}

pub fn dialog_option(ui: &mut Ui, p: &Pal, ic: Ic, label: &str, detail: &str) -> Response {
    let (r, res) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.), Sense::click());
    let t = motion(
        ui.ctx(),
        res.id.with("hover"),
        res.hovered() || res.has_focus(),
        0.12,
    );
    let painter = ui.painter();
    let bg = theme::mix(p.card_alt, p.sel, t);
    painter.rect_filled(r, theme::RADIUS, bg);
    let y = r.center().y;
    icon(
        painter,
        Pos2::new(r.left() + 23., y),
        20.,
        ic,
        p.accent,
        1.5,
        bg,
    );
    let x = r.left() + 46.;
    painter.text(
        Pos2::new(x, y - 10.),
        Align2::LEFT_CENTER,
        label,
        theme::semibold(14.),
        p.text,
    );
    painter.text(
        Pos2::new(x, y + 10.),
        Align2::LEFT_CENTER,
        detail,
        theme::ui(12.),
        p.text2,
    );
    icon(
        painter,
        Pos2::new(r.right() - 18., y),
        15.,
        Ic::ChevronRight,
        p.text3,
        1.5,
        bg,
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
}
// ---------------------------------------------------------------------------
// 统一控件内核：所有按钮 / 文字动作 / 图标开关只在这里定义一次外观
// ---------------------------------------------------------------------------

/// 按钮语义：唯一一套填充、描边、文字色规则。
/// 主窗口（Sk::button / Sk::mbtn）与任务窗口（widgets::button）共用同一内核。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    /// 强调色实心：每个操作区最多一颗
    Primary,
    /// 浅底 + 描边：弹窗次键、卡片内次要按钮
    Secondary,
    /// 无底无框，悬停才浮底色：工具栏、行内动作
    Ghost,
    /// 危险确认：错误色实底，只用于确认后不可撤销的弹窗主键
    Danger,
}

pub struct ButtonState {
    pub hover: f32,
    pub press: bool,
    pub enabled: bool,
}

/// 按钮绘制内核。只画视觉，不处理交互与命中区。
pub fn paint_button(
    painter: &egui::Painter,
    r: Rect,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    kind: BtnKind,
    state: ButtonState,
) {
    let ButtonState {
        hover,
        press,
        enabled,
    } = state;
    let radius = theme::RADIUS;
    let (bg, bd, fg) = if !enabled {
        match kind {
            BtnKind::Primary => (p.accent_dim, p.accent_dim, theme::alpha(p.text3, 170)),
            BtnKind::Secondary => (p.card_alt, Color32::TRANSPARENT, theme::alpha(p.text3, 170)),
            BtnKind::Ghost => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                theme::alpha(p.text3, 150),
            ),
            BtnKind::Danger => (
                theme::alpha(p.err, 70),
                theme::alpha(p.err, 70),
                theme::alpha(p.text3, 170),
            ),
        }
    } else {
        match kind {
            BtnKind::Primary => {
                let fill = if press {
                    p.accent_pressed()
                } else {
                    theme::mix(p.primary, p.primary_ink, hover * 0.055)
                };
                (fill, fill, p.primary_ink)
            }
            BtnKind::Secondary => {
                let fill = theme::mix(p.card_alt, p.hover_strong, hover);
                (fill, Color32::TRANSPARENT, p.text)
            }
            BtnKind::Ghost => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                theme::mix(p.text2, p.accent, hover),
            ),
            BtnKind::Danger => {
                let fill = p.danger_fill(press, hover);
                (fill, fill, p.on_status())
            }
        }
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(r, radius, bg);
    }
    if bd != Color32::TRANSPARENT {
        painter.rect_stroke(r, radius, Stroke::new(1.0, bd), StrokeKind::Inside);
    }
    let font = match kind {
        BtnKind::Primary | BtnKind::Danger => theme::semibold(14.),
        _ => theme::ui(13.),
    };
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let tw = galley.size().x;
    let iw = if ic.is_some() { 20.0 } else { 0.0 };
    let left = r.center().x - (tw + iw) / 2.0;
    if let Some(i) = ic {
        let tint = match kind {
            BtnKind::Primary | BtnKind::Danger => fg,
            _ if enabled => p.accent,
            _ => theme::alpha(p.text3, 160),
        };
        icon(
            painter,
            Pos2::new(left + 7.5, r.center().y),
            15.0,
            i,
            tint,
            1.8,
            bg,
        );
    }
    if kind == BtnKind::Ghost && enabled {
        underline(
            painter,
            Rect::from_center_size(Pos2::new(left + iw + tw / 2., r.center().y), galley.size()),
            p.accent,
            hover,
        );
    }
    painter.galley(
        Pos2::new(left + iw, r.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
}

/// 图标 + 文字的行内 ghost 动作（工具栏 / 标签行 / 归档工具栏共用）。
pub fn ghost_action_at(
    ui: &mut Ui,
    r: Rect,
    p: &Pal,
    ic: Ic,
    label: &str,
    danger: bool,
    enabled: bool,
) -> Response {
    let id = ui
        .id()
        .with((r.left().to_bits(), r.top().to_bits(), r.width().to_bits()));
    let resp = ui.interact(
        r,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let h = if enabled { action_motion(&resp) } else { 0. };
    let color = if !enabled {
        theme::alpha(p.text3, 140)
    } else if danger {
        theme::mix(p.text2, p.err, h)
    } else {
        theme::mix(p.text2, p.accent, h)
    };
    icon(
        ui.painter(),
        r.left_center() + Vec2::new(18., 0.),
        16.,
        ic,
        color,
        1.5,
        p.bg,
    );
    let text = ui.painter().text(
        r.left_center() + Vec2::new(32., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        color,
    );
    underline(ui.painter(), text, color, h);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 二级工具带 / 标签行上的文字切换钮：无底，选中用强调色文字 + 2px 下划线。
pub fn archive_tab(ui: &mut Ui, p: &Pal, label: &str, index: usize, on: bool) -> Response {
    let font = if on {
        theme::semibold(13.)
    } else {
        theme::ui(13.)
    };
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(13.), p.text)
        .size()
        .x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(tw + 20., 32.), Sense::click());
    let h = motion(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.12);
    let col = theme::mix(p.text2, p.text, if on { 1. } else { h });
    if !on {
        ui.painter().rect_filled(r, theme::RADIUS, fade(p.hover, h));
    }
    ui.painter().text(
        r.center() - Vec2::new(0., if on { 1. } else { 0. }),
        Align2::CENTER_CENTER,
        label,
        font,
        col,
    );
    if on {
        let mark =
            Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 2.), Vec2::new(tw, 2.));
        sliding_line(
            ui,
            ui.id().with("archive-tabs"),
            index,
            ui.min_rect().min,
            mark,
            p.mark,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 窗口内的图标按钮（32 见方）：开启用强调短线，未开启悬停浮灰。
pub fn icon_button(sk: &mut crate::layout::Sk, r: Rect, ic: Ic, on: bool, tip: &str) -> bool {
    let id = sk
        .ui
        .id()
        .with(("icon-btn", r.left().to_bits(), r.top().to_bits()));
    let resp = sk.ui.interact(r, id, Sense::click()).on_hover_text(tip);
    let hv = anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    let p = sk.pal;
    if on {
        sk.fill(
            Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 2.), Vec2::new(14., 2.)),
            0.,
            p.accent,
        );
    } else if hv > 0.001 {
        sk.fill(
            r,
            theme::RADIUS as f32,
            theme::alpha(p.text, (15.0 * hv) as u8),
        );
    }
    let (color, bg) = if on {
        (p.accent, p.bg)
    } else {
        (p.text3, p.bg)
    };
    icon(&sk.painter(), r.center(), 15.0, ic, color, 1.8, bg);
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 分段控件格子（列表 / 网格视图切换）：只画图标，选中动画由外层滑块承担。
pub fn seg_cell(sk: &mut crate::layout::Sk, r: Rect, ic: Ic, on: bool, tip: &str) -> bool {
    let rr = r.shrink(2.0);
    let id = sk
        .ui
        .id()
        .with(("seg", r.left().to_bits(), r.top().to_bits()));
    let resp = sk.ui.interact(rr, id, Sense::click()).on_hover_text(tip);
    let hv = motion(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let selected = motion(sk.ui.ctx(), resp.id.with("selected"), on, 0.16);
    sk.fill(
        rr,
        theme::RADIUS as f32,
        theme::alpha(sk.pal.text, (12. * hv * (1. - selected)) as u8),
    );
    sk.icon(
        rr.center(),
        13.0,
        ic,
        theme::mix(sk.pal.text3, sk.pal.text, selected.max(hv)),
        1.7,
        sk.pal.card_alt,
    );
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// The reserved layer keeps the moving background behind all labels and icons.
pub fn nav_item(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Ic,
    layer: Option<egui::layers::ShapeIdx>,
    opacity: f32,
) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.), Sense::click());
    let hover = motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    let selected = motion(ui.ctx(), res.id.with("selected"), layer.is_some(), 0.16);
    ui.painter()
        .rect_filled(r, theme::RADIUS, fade(p.hover, hover * (1. - selected)));
    if let Some(slot) = layer {
        let moving = slide_rect(ui.ctx(), Id::new("main-rail-marker"), label, Pos2::ZERO, r);
        let mark = Rect::from_center_size(
            Pos2::new(moving.left() + 2., moving.center().y),
            Vec2::new(3., 18.),
        );
        ui.painter().set(
            slot,
            egui::Shape::Vec(vec![
                egui::Shape::rect_filled(moving, theme::RADIUS, theme::mix(p.bg, p.card, 0.82)),
                egui::Shape::rect_filled(mark, 0, p.mark),
            ]),
        );
    }
    let c = theme::mix(p.text2, p.accent, selected);
    icon(
        ui.painter(),
        Pos2::new(r.left() + 22., r.center().y),
        20.,
        ic,
        c,
        1.6,
        p.bg,
    );
    if opacity > 0. {
        ui.painter().with_clip_rect(r).text(
            Pos2::new(r.left() + 44., r.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::semibold(14.),
            fade(theme::mix(p.text2, p.text, selected), opacity),
        );
    }
    res.on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// 整行开关：标签左对齐、开关右对齐并贴齐输入框右缘。返回是否被点击。
pub fn switch_row(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str) -> bool {
    let (r, res) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.), Sense::click());
    let changed = res.clicked();
    if changed {
        *value = !*value;
    }
    let t = motion(ui.ctx(), res.id, *value, 0.16);
    let hover = motion(ui.ctx(), res.id.with("hover"), res.hovered(), 0.12);
    paint_switch(ui.painter(), r.right_center() - Vec2::new(14., 0.), p, t);
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        theme::mix(p.text2, p.text, hover),
    );
    res.on_hover_cursor(egui::CursorIcon::PointingHand);
    changed
}

/// 行内文字链接（表单里的「从密码库选择」「填入匹配密码」）：和 field_label 同字号，
/// 只用强调色区分可点，悬停加深并浮出下划线。
pub const PAGE_TOP: i8 = 22;
pub fn description(ui: &mut Ui, p: &Pal, text: impl Into<String>) -> Response {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text.into())
                .font(theme::ui(12.))
                .color(p.text3),
        )
        .wrap(),
    )
}
pub fn warning(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(theme::ui(12.5))
                .color(p.warn),
        )
        .wrap(),
    );
}
pub fn action_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("text-action"),
        resp.enabled() && (resp.hovered() || resp.has_focus()),
        if resp.hovered() || resp.has_focus() {
            0.12
        } else {
            0.15
        },
    ) * (1. - 0.28 * press_motion(resp))
}
pub fn press_motion(resp: &Response) -> f32 {
    motion(
        &resp.ctx,
        resp.id.with("press"),
        resp.enabled() && resp.is_pointer_button_down_on(),
        0.07,
    )
}
#[path = "../sfx/src/controls.rs"]
pub mod controls;
pub use controls::underline;
pub fn action_label(
    ui: &Ui,
    p: &Pal,
    resp: &Response,
    at: Pos2,
    label: &str,
    font: FontId,
) -> Rect {
    let h = action_motion(resp);
    let rect = ui.painter().text(
        at,
        Align2::LEFT_CENTER,
        label,
        font,
        theme::mix(p.text, p.accent, h),
    );
    underline(ui.painter(), rect, p.accent, h);
    rect
}

pub fn add_action(ui: &Ui, p: &Pal, hit: &Response, title: &str) {
    let r = hit.rect;
    icon(
        ui.painter(),
        r.left_center() + egui::vec2(8., 0.),
        15.,
        Ic::Plus,
        theme::mix(p.text, p.accent, action_motion(hit)),
        1.5,
        p.bg,
    );
    action_label(
        ui,
        p,
        hit,
        r.left_center() + egui::vec2(23., 0.),
        title,
        theme::semibold(14.),
    );
}
pub fn inline_link(ui: &mut Ui, p: &Pal, label: &str) -> Response {
    let font = theme::ui(13.);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.accent)
        .size()
        .x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w + 4., 24.), Sense::click());
    let h = action_motion(&resp);
    let text = ui.painter().text(
        r.left_center() + egui::vec2(2., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        theme::mix(p.accent, p.accent_hover, h),
    );
    underline(ui.painter(), text, p.accent, h);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 表单字段标签：全应用统一 13 号、次要色。
pub fn field_label(ui: &mut Ui, p: &Pal, label: &str) {
    ui.label(egui::RichText::new(label).size(13.).color(p.text2));
}

/// 以格为单位滑动，滚动面板、改变窗口宽度时跟随当前布局。
/// 自定义参数没有选中档位，重新选中时直接落在目标格。
pub fn segment_indicator(
    ui: &Ui,
    p: &Pal,
    key: &str,
    group: Rect,
    unit: f32,
    count: usize,
    selected: usize,
) {
    if selected >= count || unit <= 6. {
        return;
    }
    let left = group.left() + unit * selected as f32;
    let right = if selected + 1 == count {
        group.right()
    } else {
        left + unit
    };
    let cell = group.with_min_x(left).with_max_x(right);
    let tile = slide_rect(
        ui.ctx(),
        ui.id().with(("segment", key, count)),
        selected,
        group.min,
        cell,
    )
    .shrink(3.);
    let painter = ui.painter().with_clip_rect(group);
    painter.rect_filled(
        tile,
        theme::RADIUS,
        theme::mix(p.card, p.mark, if p.dark { 0.15 } else { 0.10 }),
    );
    painter.rect_filled(
        Rect::from_min_size(
            tile.min + egui::vec2(0., 5.),
            egui::vec2(2.5, tile.height() - 10.),
        ),
        0,
        p.mark,
    );
}

pub fn segment_surface(ui: &Ui, p: &Pal, resp: &Response, on: bool, h: f32) {
    let tile = resp.rect.shrink(3.);
    if !on && h > 0. {
        ui.painter()
            .rect_filled(tile, theme::RADIUS, theme::alpha(p.text, (14. * h) as u8));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            tile,
            theme::RADIUS,
            Stroke::new(1., p.accent),
            StrokeKind::Inside,
        );
    }
}

pub fn segmented_ex(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    options: &[&str],
    selected: usize,
    cell_w: Option<f32>,
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let avail = ui.available_width().max(0.);
    let w = cell_w.map_or(avail, |c| (c * options.len() as f32).min(avail));
    let (inner, _) = ui.allocate_exact_size(Vec2::new(w, 34.), Sense::hover());
    let preference = matches!(key, "level" | "tool-format");
    if preference {
        ui.painter().rect_filled(inner, theme::RADIUS, p.card);
    }
    let cell_w = inner.width() / options.len() as f32;
    if preference {
        segment_indicator(ui, p, key, inner, cell_w, options.len(), selected);
    }
    let mut out = None;
    for (i, label) in options.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(inner.left() + i as f32 * cell_w, inner.top()),
            Vec2::new(cell_w, inner.height()),
        );
        let id = ui.id().with((key, i));
        let resp = ui.interact(cell, id, Sense::click());
        let on = i == selected;
        let h = motion(ui.ctx(), resp.id.with("h"), resp.hovered() && !on, 0.12);
        if preference {
            segment_surface(ui, p, &resp, on, h);
        } else if key == "assoc-tab" {
            let pos = Pos2::new(cell.left(), cell.center().y);
            let font = if on {
                theme::semibold(12.5)
            } else {
                theme::ui(12.5)
            };
            let color = if on {
                p.accent
            } else {
                theme::mix(p.text3, p.text, h)
            };
            let text = ui
                .painter()
                .text(pos, Align2::LEFT_CENTER, *label, font, color);
            if on {
                let line = Rect::from_min_size(
                    Pos2::new(text.left(), cell.bottom() - 3.),
                    Vec2::new(text.width(), 2.),
                );
                sliding_line(ui, ui.id().with(key), i, inner.min, line, color);
            } else if resp.has_focus() {
                ui.painter()
                    .hline(text.x_range(), cell.bottom() - 2., Stroke::new(1., color));
            }
        } else if on || resp.has_focus() {
            let mark = Rect::from_center_size(
                Pos2::new(cell.center().x, cell.bottom() - 2.),
                Vec2::new(cell.width().min(40.), if on { 2. } else { 1. }),
            );
            if on {
                sliding_line(ui, ui.id().with(key), i, inner.min, mark, p.mark);
            } else {
                ui.painter().rect_filled(mark, 0, p.text2);
            }
        }
        let (font, col) = if on {
            (theme::semibold(13.), p.text)
        } else {
            (theme::ui(13.), theme::mix(p.text2, p.text, h))
        };
        if key != "assoc-tab" {
            ui.painter()
                .text(cell.center(), Align2::CENTER_CENTER, *label, font, col);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !on {
            out = Some(i);
        }
    }
    out
}

pub fn quick_start(ui: &mut Ui, p: &Pal, enabled: bool) -> Response {
    controls::start_button(
        ui,
        enabled,
        if enabled { p.primary } else { p.accent_dim },
        if enabled { p.primary_ink } else { p.text3 },
        theme::semibold(14.),
    )
}
pub fn button(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    primary: bool,
    enabled: bool,
    height: f32,
) -> Response {
    let kind = if primary {
        BtnKind::Primary
    } else {
        BtnKind::Ghost
    };
    button_ex(ui, p, label, ic, kind, enabled, height)
}

/// 指定语义的按钮入口：需要描边次键（Secondary）或危险确认（Danger）时用它。
pub fn button_ex(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    kind: BtnKind,
    enabled: bool,
    height: f32,
) -> Response {
    let primary = kind == BtnKind::Primary;
    let font = match kind {
        BtnKind::Primary | BtnKind::Danger => theme::semibold(14.),
        _ => theme::ui(13.),
    };
    let galley_w = ui
        .fonts(|f| f.layout_no_wrap(label.to_owned(), font, Color32::WHITE))
        .size()
        .x;
    let icon_w = if ic.is_some() { 20.0 } else { 0.0 };
    let min_w = if primary {
        112.0
    } else if kind == BtnKind::Secondary {
        84.0
    } else {
        72.0
    };
    let w = (galley_w + icon_w + 36.0).max(min_w);
    let (slot, resp) = ui.allocate_exact_size(
        Vec2::new(w, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let resp = if enabled {
        resp
    } else {
        resp.on_hover_text("当前不可用")
    };
    let t = if kind == BtnKind::Ghost && enabled {
        action_motion(&resp)
    } else {
        anim_bool(
            ui.ctx(),
            resp.id.with("h"),
            (resp.hovered() || resp.has_focus()) && enabled,
            0.14,
        )
    };
    let press = enabled && resp.is_pointer_button_down_on();
    paint_button(
        ui.painter(),
        slot,
        p,
        label,
        ic,
        kind,
        ButtonState {
            hover: t,
            press,
            enabled,
        },
    );
    if enabled {
        if resp.has_focus() && kind != BtnKind::Ghost {
            ui.painter().hline(
                slot.x_range(),
                slot.bottom() - 1.,
                Stroke::new(1., p.accent),
            );
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ---------------------------------------------------------------------------
// 分段控件（Segmented / RadioButtons）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 开关（WinUI ToggleSwitch）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 复选框（WinUI CheckBox）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 小按钮（列表行内操作用，比主按钮紧凑）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 进度条
// ---------------------------------------------------------------------------

/// 带平滑与「流光」的进度条。
///
/// 后台回报的百分比是跳变的，直接画会一抖一抖；这里先把比例插值再画。
/// `running` 为真时，已填充段上有一道缓慢扫过的高光，用来表达「在工作」，
/// 也让 0% 阶段不那么像卡死。
pub fn progress_bar_ex(ui: &mut Ui, p: &Pal, ratio: f32, height: f32, running: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height.max(4.0)), Sense::hover());
    let painter = ui.painter().clone();
    let radius = CornerRadius::same(theme::RADIUS);
    let target = ratio.clamp(0.0, 1.0);
    let shown = anim_f32(ui.ctx(), ui.id().with("ratio"), target, 0.18);

    painter.rect_filled(rect, radius, p.divider);
    if shown <= 0.001 {
        return;
    }
    let fw = (rect.width() * shown).max(height);
    let bar = Rect::from_min_size(rect.min, Vec2::new(fw, rect.height()));
    painter.rect_filled(bar, radius, p.accent);

    if running && shown < 0.999 {
        // 一道 26% 宽的白色高光在已填充段里匀速扫过
        let phase = (ui.input(|i| i.time) as f32 * 0.55).fract();
        let band_w = fw * 0.28;
        let x = bar.left() - band_w + (fw + band_w) * phase;
        let highlight =
            Rect::from_min_max(Pos2::new(x, bar.top()), Pos2::new(x + band_w, bar.bottom()));
        painter.with_clip_rect(bar).rect_filled(
            highlight,
            CornerRadius::same(theme::RADIUS),
            p.progress_highlight(),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
}

// ---------------------------------------------------------------------------
// 滑块（自绘，替代 egui 默认 Slider：默认那套灰不溜秋，和整体不搭）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 输入框
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 徽标
// ---------------------------------------------------------------------------

/// 可点的筛选胶囊（任务窗口「只看失败」之类）。
/// 未选中是灰字透明底，选中后染上对应语义色，一眼能看出筛选生效了。
pub fn chip_button(ui: &mut Ui, p: &Pal, text: &str, color: Color32, on: bool) -> Response {
    let font = theme::ui(11.0);
    let tw = ui
        .fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE))
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 20.0, 22.0), Sense::click());
    let h = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let painter = ui.painter().clone();
    if on || resp.has_focus() {
        painter.hline(
            rect.shrink(8.).x_range(),
            rect.bottom() - 1.,
            Stroke::new(2., color),
        );
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        if on {
            color
        } else {
            theme::mix(p.text3, p.text2, h)
        },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// 右键菜单
// ---------------------------------------------------------------------------

pub(crate) const MENU_ROW: f32 = 34.0;

/// Shared easing for feedback that must not affect layout.
pub fn motion(ctx: &Context, id: Id, active: bool, duration: f32) -> f32 {
    let t = anim_bool(ctx, id, active, duration);
    t * t * (3. - 2. * t)
}

pub fn toolbar_action(ui: &mut Ui, p: &Pal, ic: Ic, label: &str, compact: bool) -> Response {
    let font = theme::ui(13.);
    let (rect, slot) = if compact {
        ui.allocate_exact_size(Vec2::new(32., 32.), Sense::click())
    } else {
        let tw = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text)
            .size()
            .x;
        ui.allocate_exact_size(Vec2::new((44. + tw).max(44.), 32.), Sense::click())
    };
    if compact {
        let danger = matches!(ic, Ic::Trash);
        let hover = motion(ui.ctx(), slot.id.with("hover"), slot.hovered(), 0.12);
        let color = theme::mix(p.text2, if danger { p.err } else { p.accent }, hover);
        let bg = if danger {
            theme::alpha(p.err, 28)
        } else {
            p.hover
        };
        ui.painter()
            .rect_filled(rect, theme::RADIUS, fade(bg, hover));
        icon(ui.painter(), rect.center(), 16., ic, color, 1.5, p.bg);
        return slot
            .on_hover_text(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let res = ghost_action_at(ui, rect, p, ic, label, matches!(ic, Ic::Trash), true);
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    res
}

/// 文字级轻量动作：平时无底无框，悬停时从左向右展开细线。
/// `danger` 用错误色提示不可逆（清空、移除），其余用正文色。
pub fn quiet_action(ui: &mut Ui, p: &Pal, label: &str, danger: bool) -> Response {
    quiet_sized(ui, p, label, danger, 26.)
}
pub fn quiet_sized(ui: &mut Ui, p: &Pal, label: &str, danger: bool, height: f32) -> Response {
    let font = theme::ui(13.);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text)
        .size()
        .x
        + 16.;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    let h = action_motion(&resp);
    let text = ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if danger {
            p.err
        } else {
            theme::mix(p.text3, p.text, h)
        },
    );
    underline(ui.painter(), text, if danger { p.err } else { p.accent }, h);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 列表行尾的文字入口（重新载入 / 载入重试）：比状态文字亮一档，
/// 悬停染主题色，让「可点」和「只读状态」一眼分得开。
pub fn link_action(ui: &mut Ui, p: &Pal, label: &str, enabled: bool) -> Response {
    let font = theme::ui(13.);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text)
        .size()
        .x
        + 18.;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.), Sense::click());
    let h = if enabled { action_motion(&resp) } else { 0. };
    let text = ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if enabled {
            theme::mix(p.text2, p.accent, h)
        } else {
            fade(p.text3, 120.0 / 255.0)
        },
    );
    underline(ui.painter(), text, p.accent, h);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn file_kind(name: &str, folder: bool) -> String {
    if folder {
        return "文件夹".into();
    }
    let ext = crate::preview::ext_of(name);
    if ext.is_empty() {
        "文件".into()
    } else {
        ext.to_uppercase()
    }
}

pub fn file_icon(name: &str, folder: bool) -> Ic {
    use crate::preview::Kind;
    match crate::preview::kind_of(name, folder) {
        Kind::Folder => Ic::Folder,
        Kind::Image => Ic::Image,
        Kind::Text => Ic::Doc,
        Kind::Video => Ic::Video,
        Kind::Audio => Ic::Music,
        Kind::Archive => Ic::Zip,
        Kind::File => Ic::File,
    }
}

// ---- 文件表：与归档管理列表（previewwin::table）同一款式 ----------------------
/// 行高与表头高，和归档管理列表保持一致。
pub const FILE_ROW_H: f32 = 39.0;
pub const FILE_HEAD_H: f32 = 32.0;
const FILE_KIND_W: f32 = 54.0;
const FILE_SIZE_W: f32 = 76.0;
/// 文件行默认列位：名称（含图标与动作区）。供表头与行共用，保证列线对齐。
pub fn file_cols(right: f32, actions_w: f32) -> (f32, f32) {
    let size_r = right - actions_w - 6.;
    (size_r - FILE_SIZE_W - 14. - FILE_KIND_W, size_r)
}

/// 文件表表头：名称 / 类型 / 大小。底色、字号与列位都和归档管理表头一致。
pub fn file_head(ui: &mut Ui, p: &Pal, actions_w: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, FILE_HEAD_H), Sense::hover());
    paint_file_head(ui, p, rect, actions_w);
}

pub fn paint_file_head(ui: &Ui, p: &Pal, rect: Rect, actions_w: f32) {
    let (kind_x, size_r) = file_cols(rect.right(), actions_w);
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS, theme::mix(p.surface, p.bg, 0.3));
    let cy = rect.center().y;
    let font = theme::ui(11.5);
    painter.text(
        Pos2::new(rect.left() + 40., cy),
        Align2::LEFT_CENTER,
        "名称",
        font.clone(),
        p.text3,
    );
    painter.text(
        Pos2::new(kind_x, cy),
        Align2::LEFT_CENTER,
        "类型",
        font.clone(),
        p.text3,
    );
    painter.text(
        Pos2::new(size_r, cy),
        Align2::RIGHT_CENTER,
        "大小",
        font,
        p.text3,
    );
}

/// 文件行底：悬停浅底 + 底部内缩 16 的发丝线（同归档管理列表），返回悬停进度。
pub fn file_row_bg(ui: &Ui, p: &Pal, rect: Rect) -> f32 {
    let t = motion(
        ui.ctx(),
        ui.next_auto_id().with("frow"),
        ui.rect_contains_pointer(rect),
        0.1,
    );
    let painter = ui.painter();
    if t > 0.001 {
        painter.rect_filled(rect, theme::RADIUS, theme::alpha(p.text, (14.0 * t) as u8));
    }
    painter.rect_filled(
        Rect::from_min_size(
            rect.left_bottom() + egui::vec2(16., -1.),
            egui::vec2(rect.width() - 32., 1.),
        ),
        theme::RADIUS,
        theme::mix(p.bg, p.divider, 0.32),
    );
    t
}

pub struct FileEntry<'a> {
    pub icon: Ic,
    pub name: &'a str,
    pub kind: &'a str,
    pub size: &'a str,
}

/// 与表头使用同一列宽，调用方只指定行尾操作区。
pub fn file_cells(ui: &Ui, p: &Pal, rect: Rect, actions: f32, entry: FileEntry<'_>) {
    let (kind_x, size_r) = file_cols(rect.right(), actions);
    let FileEntry {
        icon: ic,
        name,
        kind,
        size,
    } = entry;
    let painter = ui.painter();
    let cy = rect.center().y;
    icon(
        painter,
        Pos2::new(rect.left() + 20., cy),
        15.,
        ic,
        p.text3,
        1.7,
        p.bg,
    );
    let name_w = (kind_x - 12. - (rect.left() + 40.)).max(40.);
    let nf = theme::ui(13.);
    let shown = ellipsize(ui, name, &nf, name_w);
    painter.text(
        Pos2::new(rect.left() + 40., cy),
        Align2::LEFT_CENTER,
        shown,
        nf,
        p.text,
    );
    if !kind.is_empty() {
        let kf = theme::ui(11.5);
        let ks = ellipsize(ui, kind, &kf, FILE_KIND_W);
        painter.text(Pos2::new(kind_x, cy), Align2::LEFT_CENTER, ks, kf, p.text2);
    }
    if !size.is_empty() {
        painter.text(
            Pos2::new(size_r, cy),
            Align2::RIGHT_CENTER,
            size,
            theme::mono(11.5),
            p.text2,
        );
    }
}

pub fn file_action(
    ui: &mut Ui,
    p: &Pal,
    ic: Option<Ic>,
    label: &str,
    row: f32,
    active: bool,
) -> Response {
    let (r, res) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hot = active || res.hovered() || res.has_focus();
    let t = motion(ui.ctx(), res.id.with("hot"), hot, 0.12);
    let down = motion(
        ui.ctx(),
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        0.07,
    );
    let remove = matches!(ic, Some(Ic::Close));
    let idle = theme::mix(p.text3, p.text2, row);
    let color = theme::mix(idle, if remove { p.err } else { p.accent }, t);
    let bg = theme::alpha(if remove { p.err } else { p.accent }, 28);
    let r = r.translate(egui::vec2(0., down));
    ui.painter().rect_filled(r, theme::RADIUS, fade(bg, t));
    if let Some(ic) = ic {
        icon(ui.painter(), r.center(), 16., ic, color, 1.5, p.surface);
    } else {
        for dx in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(r.center() + egui::vec2(dx, 0.), 1.5, color);
        }
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}
fn paint_menu_row(
    ui: &Ui,
    p: &Pal,
    res: &Response,
    item: (&str, Option<Ic>, &str),
    selected: bool,
) {
    let (label, ic, hint) = item;
    let row = res.rect.shrink2(egui::vec2(0., 1.));
    let enabled = res.enabled();
    let hot = enabled && (res.hovered() || res.has_focus());
    let t = motion(ui.ctx(), res.id.with("highlight"), hot, 0.12);
    let press = motion(
        ui.ctx(),
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        0.07,
    );
    let painter = ui.painter();
    let y = row.center().y;
    if selected {
        painter.rect_filled(
            row,
            theme::RADIUS,
            theme::mix(p.card, p.sel, 0.68 + 0.16 * t + 0.16 * press),
        );
        painter.rect_filled(
            Rect::from_min_size(
                row.left_top() + egui::vec2(0., 6.),
                egui::vec2(3., row.height() - 12.),
            ),
            0,
            p.mark,
        );
    } else if t > 0.001 {
        painter.rect_filled(row, theme::RADIUS, fade(p.hover, t * (0.6 + 0.4 * press)));
    }
    let fg = if !enabled {
        theme::alpha(p.text3, 130)
    } else if selected {
        p.text
    } else {
        theme::mix(p.text2, p.text, t)
    };
    // 有图标的行留出图标槽；没有图标的取值列表文字直接贴左，不再空一列。
    let text_x = if ic.is_some() {
        row.left() + 36.
    } else {
        row.left() + 11.
    };
    if let Some(ic) = ic {
        icon(
            painter,
            Pos2::new(row.left() + 18., y),
            16.,
            ic,
            if !enabled {
                theme::alpha(p.text3, 120)
            } else if selected {
                p.accent
            } else {
                theme::mix(p.text3, p.accent, t)
            },
            1.5,
            p.card,
        );
    }
    let small = theme::ui(11.);
    let reserve = if hint.is_empty() {
        0.
    } else {
        painter
            .text(
                Pos2::new(row.right() - 12., y),
                Align2::RIGHT_CENTER,
                hint,
                small.clone(),
                if enabled {
                    p.text3
                } else {
                    theme::alpha(p.text3, 130)
                },
            )
            .width()
            + 12.
    };
    let right = row.right() - 6. - reserve;
    value_text(ui, p, label, Pos2::new(text_x, y), right, fg);
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

pub fn menu_item(ui: &mut Ui, p: &Pal, label: &str, ic: Option<Ic>, selected: bool) -> Response {
    let (_, res) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), MENU_ROW), Sense::click());
    paint_menu_row(ui, p, &res, (label, ic, ""), selected);
    res
}

/// 菜单 / 弹层里的分组线：两侧内缩 10，上下各留 5，节奏与行高一致。
pub fn menu_separator(ui: &mut Ui, p: &Pal) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 11.), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_max(
            Pos2::new(r.left() + 10., r.center().y - 0.5),
            Pos2::new(r.right() - 10., r.center().y + 0.5),
        ),
        CornerRadius::ZERO,
        p.divider,
    );
}

/// 通用右键菜单：在屏幕坐标 `at` 处弹出一列选项。
///
/// 返回 `(是否还开着, 被点中的下标)`。调用方自己保存「开着」这件事——
/// 菜单的位置是打开那一刻定下的，不能每帧跟着指针走。
/// 点菜单外、按 Esc、选中一项都会收起。
pub fn popup_menu(
    ctx: &Context,
    p: &Pal,
    at: Pos2,
    header: &str,
    items: &[(&str, Option<Ic>, &str)],
) -> (bool, Option<usize>) {
    const W: f32 = 196.0;
    const ROW: f32 = MENU_ROW;
    const HEAD: f32 = 27.0;
    let frame = egui::Frame::popup(&ctx.style());
    let pad = frame.inner_margin.leftf();
    let h = HEAD + items.len() as f32 * ROW + pad * 2.0;
    let screen = ctx.screen_rect();
    // 贴边时往回夹：菜单不能被挤出窗口
    let x = at.x.min(screen.right() - W - 8.0).max(screen.left() + 8.0);
    let y = at.y.min(screen.bottom() - h - 8.0).max(screen.top() + 8.0);
    let mr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(W, h));

    let ui = crate::layout::overlay_ui(ctx, "popup-menu", mr.expand(40.0));
    let painter = ui.painter().clone();
    painter.add(frame.paint(mr - frame.total_margin()));
    painter.text(
        Pos2::new(mr.left() + 12.0, mr.top() + HEAD * 0.5),
        Align2::LEFT_CENTER,
        // 标题只当提示用：超长文件名必须省略，不能顶出弹窗边界
        ellipsize(&ui, header, &theme::ui(10.5), W - 24.0),
        theme::ui(10.5),
        p.text3,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(mr.left() + pad, mr.top() + HEAD),
            Pos2::new(mr.right() - pad, mr.top() + HEAD + 1.0),
        ),
        CornerRadius::ZERO,
        p.divider,
    );

    let mut chosen = None;
    for (i, (label, ic, hint)) in items.iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(mr.left() + pad, mr.top() + HEAD + pad + i as f32 * ROW),
            Vec2::new(mr.width() - pad * 2.0, ROW),
        );
        let resp = ui.interact(row, Id::new(("pmi", i)), Sense::click());
        paint_menu_row(&ui, p, &resp, (*label, *ic, *hint), false);
        if resp.clicked() {
            chosen = Some(i);
        }
    }

    let outside = ctx.input(|i| i.pointer.any_click())
        && ctx
            .pointer_latest_pos()
            .map(|q| !mr.contains(q))
            .unwrap_or(false);
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    (!(outside || esc || chosen.is_some()), chosen)
}

// ---------------------------------------------------------------------------
// 拖放区空态
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 轻提示 / 拖放遮罩
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 文本省略
// ---------------------------------------------------------------------------

/// Preserve the output name and extension when the status line is narrow.
pub fn compact_destination(ui: &Ui, line: &str, font: &FontId, width: f32) -> String {
    let fits = |v: &str| {
        ui.painter()
            .layout_no_wrap(v.into(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= width
    };
    if fits(line) {
        return line.into();
    }
    let (summary, path) = line.split_once("    →    ").unwrap_or(("", line));
    let mut prefix = if summary.is_empty() {
        String::new()
    } else {
        format!("{summary}    →    ")
    };
    let leaf = path.rsplit(['/', char::from(92)]).next().unwrap_or(path);
    if !fits(&format!("{prefix}…{leaf}")) {
        prefix.clear();
    }
    let offsets: Vec<_> = path.char_indices().map(|(i, _)| i).collect();
    let start = offsets.partition_point(|&i| !fits(&format!("{prefix}…{}", &path[i..])));
    if let Some(&i) = offsets.get(start) {
        format!("{prefix}…{}", &path[i..])
    } else {
        String::new()
    }
}

#[test]
fn compact_path_retains_output_extension() {
    egui::__run_test_ui(|ui| {
        let font = theme::ui(13.);
        let line = "2 项   ·   30 MB    →    C:/very/long/directory/文件.zip.exe";
        assert_eq!(compact_destination(ui, line, &font, 900.), line);
        let short = compact_destination(ui, line, &font, 120.);
        assert!(short.ends_with("文件.zip.exe"));
        assert!(
            ui.painter()
                .layout_no_wrap(short, font, Color32::WHITE)
                .size()
                .x
                <= 120.
        );
    });
}

pub fn ellipsize(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE));
    let w = galley.size().x;
    if w <= max_w {
        return text.to_owned();
    }
    let ratio = (max_w / w).clamp(0.0, 1.0) * 0.96;
    let n = ((text.chars().count() as f32) * ratio).floor() as usize;
    let s: String = text.chars().take(n.saturating_sub(1)).collect();
    format!("{s}…")
}

/// 人类可读的字节数
pub fn human_bytes(v: u64) -> String {
    const U: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut x = v as f64;
    let mut i = 0;
    while x >= 1024.0 && i < U.len() - 1 {
        x /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", v, U[0])
    } else if x >= 100.0 {
        format!("{:.0} {}", x, U[i])
    } else {
        format!("{:.1} {}", x, U[i])
    }
}

pub fn human_time(s: f64) -> String {
    if s < 1.0 {
        "<1 秒".into()
    } else if s < 60.0 {
        format!("{:.0} 秒", s)
    } else if s < 3600.0 {
        format!("{:.0} 分 {:.0} 秒", (s / 60.0).floor(), s % 60.0)
    } else {
        format!(
            "{:.0} 时 {:.0} 分",
            (s / 3600.0).floor(),
            (s % 3600.0) / 60.0
        )
    }
}

#[test]
fn segmented_options_share_available_width() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    for width in [228., 320., 502.] {
        let frame = |events| {
            let mut pos = Pos2::ZERO;
            let mut picked = None;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                            Rect::from_min_size(ui.next_widget_position(), Vec2::new(width, 40.)),
                        ));
                        let ui = &mut child;
                        pos = ui.next_widget_position();
                        picked = segmented_ex(
                            ui,
                            &theme::pal(false),
                            "level",
                            &["快速", "平衡", "极限"],
                            usize::MAX,
                            None,
                        );
                        assert!(ui.min_rect().width() <= width + 0.5);
                    });
                },
            );
            (pos, picked)
        };
        let origin = frame(vec![]).0;
        for i in 0..3 {
            let pos = origin + Vec2::new(width * (i as f32 + 0.5) / 3., 17.);
            let click = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(pos), click(true)]);
            assert_eq!(frame(vec![click(false)]).1, Some(i));
        }
    }
}

#[test]
fn dropdown_selects_and_closes_without_moving() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut selected = 0;
    let mut frame = |events| {
        let mut open = false;
        let mut origin = Pos2::ZERO;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    origin = ui.next_widget_position();
                    let id = ui.make_persistent_id("formats-test").with("popup");
                    choice(
                        ui,
                        &theme::pal(false),
                        "formats-test",
                        &mut selected,
                        &[(0, "ZIP   ·   通用兼容"), (1, "7z   ·   高压缩率")],
                    );
                    open = ui.memory(|m| m.is_popup_open(id));
                });
            },
        );
        (origin, open, selected)
    };
    let origin = frame(vec![]).0;
    let click = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let button = origin + Vec2::new(40., 16.);
    frame(vec![egui::Event::PointerMoved(button), click(button, true)]);
    assert!(frame(vec![click(button, false)]).1);
    frame(vec![]);
    let option = button + Vec2::new(0., theme::CONTROL_H + 9. + MENU_ROW);
    frame(vec![egui::Event::PointerMoved(option), click(option, true)]);
    assert_eq!(frame(vec![click(option, false)]), (origin, false, 1));
    frame(vec![egui::Event::PointerMoved(button), click(button, true)]);
    assert!(frame(vec![click(button, false)]).1);
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    assert_eq!(frame(vec![escape]), (origin, false, 1));
}

#[test]
fn numeric_edit_stays_fixed_and_uses_text_cursor() {
    let ctx = Context::default();
    let mut n = 0u32;
    let mut frame = |events, focus| {
        let mut rect = Rect::NOTHING;
        let out = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let field = integer_field(ui, &theme::pal(false), &mut n, 0..=100, 64., "不限");
                    rect = field.rect;
                    if focus {
                        field.request_focus();
                    }
                });
            },
        );
        (rect, n, out.platform_output.cursor_icon)
    };
    let (rect, _, _) = frame(vec![], true);
    for (input, expected) in [("1", 1), ("0", 10), ("0", 100), ("5", 100)] {
        let (bounds, value, cursor) = frame(
            vec![
                egui::Event::PointerMoved(rect.center()),
                egui::Event::Text(input.into()),
            ],
            false,
        );
        assert_eq!(bounds, rect);
        assert_eq!(value, expected);
        assert_eq!(cursor, egui::CursorIcon::Text);
    }
    ctx.memory_mut(|m| m.stop_text_input());
    assert_eq!(frame(vec![], false).1, 100);
}

/// Keep a separate draft while editing so partial numbers never resize the field.
pub fn integer_field<N: egui::emath::Numeric>(
    ui: &mut Ui,
    p: &Pal,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    width: f32,
    zero_hint: &str,
) -> Response {
    let id = ui.next_auto_id().with("integer");
    let focused = ui.memory(|m| m.has_focus(id));
    let current = value.to_f64() as i64;
    let mut draft = focused
        .then(|| ui.data(|d| d.get_temp::<String>(id)))
        .flatten()
        .unwrap_or_else(|| {
            if current == 0 && !zero_hint.is_empty() {
                String::new()
            } else {
                current.to_string()
            }
        });
    let resp = sized_edit(
        ui,
        p,
        width,
        egui::TextEdit::singleline(&mut draft)
            .id(id)
            .hint_text(zero_hint)
            .clip_text(true),
    );
    let lo = range.start().to_f64() as i64;
    let hi = range.end().to_f64() as i64;
    let number = if draft.is_empty() && !zero_hint.is_empty() {
        Some(0)
    } else {
        draft.trim().parse::<i64>().ok()
    };
    if let Some(n) = number.filter(|n| (lo..=hi).contains(n)) {
        if resp.changed() {
            *value = N::from_f64(n as f64);
        }
    } else if resp.has_focus() {
        field_error(ui, p, resp.interact_rect);
    }
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, draft));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    resp.on_hover_text(format!("整数范围 {lo}–{hi}，无效输入失焦后恢复上次有效值"))
}

/// TextEdit 的 rect 只包含文字，交互区还包括左右留白和密码显示按钮。
fn field_surface(ui: &Ui, p: &Pal, bg: egui::layers::ShapeIdx, resp: &Response) {
    let rect = resp.interact_rect;
    if !rect.is_positive() {
        return;
    }
    ui.painter()
        .set(bg, egui::Shape::rect_filled(rect, theme::RADIUS, p.card));
    field_line(ui, p, rect, resp.id, resp.has_focus(), p.field);
}

pub fn field_error(ui: &Ui, p: &Pal, r: Rect) {
    ui.painter()
        .hline(r.x_range(), r.bottom() - 1., Stroke::new(2., p.err));
}

pub fn field_line(ui: &Ui, p: &Pal, r: Rect, id: Id, focused: bool, idle: Color32) {
    let t = motion(ui.ctx(), id.with("focus-line"), focused, 0.16);
    controls::baseline(ui, r, t, theme::mix(idle, p.accent, t));
}

pub fn fixed_edit(
    ui: &mut Ui,
    p: &Pal,
    r: Rect,
    inner: Rect,
    edit: egui::TextEdit<'_>,
) -> Response {
    ui.painter().rect_filled(r, theme::RADIUS, p.card);
    let resp = ui.put(inner, edit.frame(false));
    field_line(ui, p, r, resp.id, resp.has_focus(), p.field);
    resp
}

pub fn sized_edit(ui: &mut Ui, p: &Pal, width: f32, edit: egui::TextEdit<'_>) -> Response {
    line_edit(
        ui,
        p,
        edit.min_size(Vec2::new(width, theme::CONTROL_H))
            .margin(theme::FIELD_PAD)
            .desired_width(width - theme::FIELD_PAD.sum().x),
    )
}

pub fn line_edit(ui: &mut Ui, p: &Pal, edit: egui::TextEdit<'_>) -> Response {
    let bg = ui.painter().add(egui::Shape::Noop);
    let resp = ui.add(edit.frame(false));
    field_surface(ui, p, bg, &resp);
    resp
}

// 触发框与列表共用首列宽度，格式说明不参与主标签的对齐。
fn value_text(ui: &Ui, p: &Pal, label: &str, at: Pos2, right: f32, fg: Color32) {
    let width = (right - at.x).max(0.);
    let pair = label
        .split_once('·')
        .map(|(name, detail)| (name.trim(), detail.trim()));
    let title = pair.map_or(label, |(name, _)| name);
    let font = if pair.is_some() {
        theme::semibold(13.)
    } else {
        theme::ui(13.)
    };
    let text = ellipsize(ui, title, &font, width);
    ui.painter().text(at, Align2::LEFT_CENTER, text, font, fg);
    if let Some((_, detail)) = pair {
        let font = theme::ui(12.);
        if width >= 100. {
            let text = ellipsize(ui, detail, &font, width - 68.);
            ui.painter().text(
                at + Vec2::new(68., 0.),
                Align2::LEFT_CENTER,
                text,
                font,
                p.text3,
            );
        }
    }
}

fn menu_arrow(ui: &Ui, r: Rect, color: Color32, phase: f32) {
    let c = r.right_center() - Vec2::new(17., 0.5);
    let dy = 2. - 4. * phase;
    ui.painter().add(egui::Shape::line(
        vec![
            c + Vec2::new(-4., -dy),
            c + Vec2::new(0., dy),
            c + Vec2::new(4., -dy),
        ],
        Stroke::new(1.4, color),
    ));
}

/// Keep a single layout slot through the entire transition. Measure the real body
/// before revealing it, including its final gap, even on the first expansion.
pub fn disclosure(ui: &mut Ui, p: &Pal, label: &str, open: &mut bool, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("disclosure", label));
    let font = theme::semibold(13.);
    let width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), p.text)
        .size()
        .x
        + 28.;
    let (r, response) = ui.allocate_exact_size(egui::vec2(width, theme::CONTROL_H), Sense::click());
    let phase = motion(ui.ctx(), id, *open, 0.18);
    if response.clicked() {
        *open = !*open;
        ui.ctx().request_repaint();
    }
    let hover = action_motion(&response);
    let ink = theme::mix(p.text, p.accent, hover);
    let c = r.left_center() + egui::vec2(8., 0.);
    let rotation = egui::emath::Rot2::from_angle(phase * std::f32::consts::FRAC_PI_2);
    ui.painter().add(egui::Shape::line(
        vec![
            c + rotation * egui::vec2(-2., -4.),
            c + rotation * egui::vec2(2., 0.),
            c + rotation * egui::vec2(-2., 4.),
        ],
        Stroke::new(1.5, ink),
    ));
    let text = ui.painter().text(
        r.left_center() + egui::vec2(22., 0.),
        Align2::LEFT_CENTER,
        label,
        font,
        ink,
    );
    underline(ui.painter(), text, ink, hover);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let gap = ui.spacing().item_spacing.y;
    let area = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(area));
    if phase <= 0. {
        return;
    }
    let key = id.with("full-height");
    let old = ui.data(|d| d.get_temp::<f32>(key));
    if phase < 1. {
        child.set_clip_rect(
            child
                .clip_rect()
                .intersect(area.with_max_y(area.top() + old.unwrap_or(0.) * phase)),
        );
    }
    child.indent(id, body);
    let full = child.min_rect().height() + gap;
    ui.data_mut(|d| d.insert_temp(key, full));
    if old.is_none() && phase < 1. {
        ui.ctx().request_discard("measure disclosure");
    }
    ui.add_space(full * phase);
}

pub fn show_dropdown(
    ui: &mut Ui,
    p: &Pal,
    key: &str,
    width: f32,
    title: &str,
    height: f32,
    menu: impl FnOnce(&mut Ui),
) -> Response {
    let id = ui.make_persistent_id(key).with("popup");
    #[cfg(feature = "shot")]
    if std::env::var("MIO_OPEN").is_ok_and(|v| v.split(',').any(|x| x.trim() == key)) {
        ui.memory_mut(|m| m.open_popup(id));
    }
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, theme::CONTROL_H), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), title)
    });
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    let phase = motion(ui.ctx(), id.with("arrow"), open, 0.14);
    let hover = action_motion(&resp);
    let text = theme::mix(p.text2, p.accent, hover);
    let header = |ui: &Ui| {
        value_text(
            ui,
            p,
            title,
            r.left_center() + Vec2::new(12., 0.),
            r.right() - 30.,
            p.text,
        );
        menu_arrow(ui, r, text, phase);
    };
    ui.painter().rect_filled(r, theme::RADIUS, p.card);
    field_line(
        ui,
        p,
        r,
        resp.id,
        resp.has_focus(),
        theme::mix(p.field, p.accent, 0.32 * hover),
    );
    header(ui);
    controls::Popup {
        phase,
        id,
        height,
        search: key == "archive-extension",
        card: p.card,
        border: p.border,
    }
    .show(ui, &resp, header, menu);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn choice<V: PartialEq + Copy>(ui: &mut Ui, p: &Pal, key: &str, v: &mut V, all: &[(V, &str)]) {
    let title = all
        .iter()
        .find(|a| a.0 == *v)
        .map(|a| a.1)
        .unwrap_or("自定义");
    let width = ui.available_width().min(204.);
    let height = all.len().min(8) as f32 * MENU_ROW;
    show_dropdown(ui, p, key, width, title, height, |ui| {
        for (value, label) in all {
            let row = menu_item(ui, p, label, None, *v == *value);
            if row.clicked() {
                *v = *value;
                ui.memory_mut(|m| m.close_popup());
            }
        }
    });
}

pub fn page_column(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let mut area = ui.available_rect_before_wrap();
    let inset = ((area.width() - crate::layout::DW) * 0.5).max(0.);
    area = area.shrink2(egui::vec2(inset, 0.));
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), contents);
}

pub fn section_title(ui: &mut Ui, p: &Pal, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(theme::semibold(16.))
            .color(p.text),
    );
}

pub fn section(ui: &mut Ui, p: &Pal, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(p.section())
        .corner_radius(theme::RADIUS)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui);
        });
}

pub fn paint_switch(painter: &egui::Painter, center: Pos2, p: &theme::Pal, t: f32) {
    let track = Rect::from_center_size(center, Vec2::new(28., 14.));
    painter.rect_filled(track, theme::RADIUS, theme::mix(p.card_alt, p.mark, t));
    painter.rect_stroke(
        track,
        theme::RADIUS,
        Stroke::new(1., theme::mix(p.border, p.mark, t)),
        StrokeKind::Inside,
    );
    let knob = Rect::from_center_size(center + Vec2::new(14. * t - 7., 0.), Vec2::splat(10.));
    painter.rect_filled(
        knob,
        theme::RADIUS,
        theme::mix(p.text2, theme::contrast_ink(p.mark), t),
    );
}

#[cfg(test)]
#[test]
fn sidebar_reverses_without_jumping() {
    if noanim() {
        return;
    }
    let ctx = Context::default();
    let frame = |tick: u32, open: bool| {
        let mut t = 0.;
        let _ = ctx.run(
            egui::RawInput {
                time: Some(tick as f64 / 60.),
                ..Default::default()
            },
            |ctx| {
                t = sidebar_motion(ctx, "test-sidebar", open);
            },
        );
        t
    };
    assert_eq!(frame(0, false), 0.);
    let mut last = 0.;
    for tick in 1..=7 {
        let t = frame(tick, true);
        assert!(t > last && t - last < 0.15);
        last = t;
    }
    for tick in 8..=16 {
        let t = frame(tick, false);
        assert!(t <= last && last - t < 0.15);
        last = t;
    }
    assert_eq!(last, 0.);
    for tick in 17..=33 {
        last = frame(tick, true);
    }
    assert_eq!(last, 1.);
}

pub fn check(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str) -> Response {
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::ui(13.), p.text2)
        .size()
        .x
        + 32.;
    check_cell(ui, p, value, label, w)
}
pub fn check_cell(ui: &mut Ui, p: &Pal, value: &mut bool, label: &str, width: f32) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(width, 26.), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    let t = anim_bool(ui.ctx(), resp.id.with("fill"), *value, 0.14);
    let h = anim_bool(
        ui.ctx(),
        resp.id.with("hover"),
        resp.hovered() || resp.has_focus(),
        0.12,
    );
    let painter = ui.painter();
    let center = r.left_center() + Vec2::new(11., 0.);
    let square = Rect::from_center_size(center, Vec2::splat(15.));
    let enabled = ui.is_enabled();
    let accent = if enabled { p.accent } else { p.text3 };
    let ink = theme::mix(p.text3, accent, t.max(h));
    painter.rect_filled(r, theme::RADIUS, p.hover.gamma_multiply(h));
    painter.rect_filled(square, theme::RADIUS, theme::mix(p.card, accent, t));
    painter.rect_stroke(
        square,
        theme::RADIUS,
        Stroke::new(1., ink),
        StrokeKind::Inside,
    );
    if t > 0. {
        let tick = [
            center + Vec2::new(-4., 0.),
            center + Vec2::new(-1.25, 2.75),
            center + Vec2::new(4., -3.),
        ];
        painter.add(egui::Shape::line(
            tick.to_vec(),
            Stroke::new(1.8, p.on_accent.gamma_multiply(t)),
        ));
    }
    painter.with_clip_rect(r.intersect(ui.clip_rect())).text(
        r.left_center() + Vec2::new(27., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        if enabled { p.text2 } else { p.text3 },
    );
    if resp.has_focus() {
        painter.rect_stroke(
            r,
            theme::RADIUS,
            Stroke::new(1., p.accent),
            StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Reserve space inside the field so the eye never covers editable text.
pub fn reveal(ui: &mut Ui, p: &Pal, field: Rect, visible: &mut bool) {
    let c = field.right_center() - Vec2::new(17., 0.);
    let r = Rect::from_center_size(c, Vec2::splat(28.));
    let res = ui.interact(r, ui.next_auto_id().with("eye"), Sense::click());
    if res.clicked() {
        *visible = !*visible;
    }
    let label = if *visible {
        "隐藏密码"
    } else {
        "显示密码"
    };
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let painter = ui.painter();
    let hover = action_motion(&res);
    if hover > 0. {
        painter.rect_filled(r, theme::RADIUS, fade(p.hover, hover));
    }
    let color = theme::mix(p.text2, p.text, if *visible { 1. } else { hover });
    let stroke = Stroke::new(1.35, color);
    for sign in [-1., 1.] {
        painter.add(egui::Shape::line(
            (-8..=8)
                .map(|i| {
                    let x = i as f32;
                    c + Vec2::new(x, sign * 5. * (1. - x * x / 64.))
                })
                .collect(),
            stroke,
        ));
    }
    painter.circle_filled(c, 2.2, color);
    if !*visible {
        painter.line_segment([c - Vec2::new(6., 7.), c + Vec2::new(6., 7.)], stroke);
    }
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
}

#[cfg(test)]
#[test]
fn checkbox_label_toggles_and_disabled_row_is_inert() {
    let ctx = Context::default();
    let mut checked = false;
    let mut pos = Pos2::ZERO;
    for (frame, enabled) in [true, true, true, false, false, false]
        .into_iter()
        .enumerate()
    {
        let mut input = egui::RawInput::default();
        if frame % 3 != 0 {
            input.events.push(egui::Event::PointerMoved(pos));
            input.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: frame % 3 == 1,
                modifiers: Default::default(),
            });
        }
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let r = check(
                        ui,
                        &theme::palette(false, theme::Preset::Warm),
                        &mut checked,
                        "ZIP",
                    );
                    pos = r.rect.left_center() + Vec2::new(35., 0.);
                    assert_eq!(r.changed(), frame == 2);
                });
            });
        });
    }
    assert!(checked);
}

#[test]
fn input_hover_preserves_fill_and_line() {
    for dark in [false, true] {
        for pink in [
            theme::Preset::Warm,
            theme::Preset::Pink,
            theme::Preset::Mint,
        ] {
            let p = theme::palette(dark, pink);
            let ctx = egui::Context::default();
            let frame = |events, focus| {
                let mut r = Rect::NOTHING;
                let mut hovered = false;
                let out = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let mut text = String::new();
                            let resp = line_edit(
                                ui,
                                &p,
                                egui::TextEdit::singleline(&mut text).margin(theme::FIELD_PAD),
                            );
                            r = resp.interact_rect;
                            hovered = resp.hovered();
                            if focus {
                                resp.request_focus();
                            }
                        });
                    },
                );
                let mut fill = None;
                let mut line = None;
                for clipped in out.shapes {
                    match clipped.shape {
                        egui::Shape::Rect(rect) if rect.rect == r => fill = Some(rect.fill),
                        egui::Shape::LineSegment { points, stroke }
                            if points[0].x == r.left() && points[1].x == r.right() =>
                        {
                            line = Some(stroke)
                        }
                        _ => {}
                    }
                }
                (r, hovered, fill, line)
            };
            let (r, _, fill, line) = frame(vec![], false);
            assert_eq!(fill, Some(p.card));
            assert_ne!(fill, Some(p.form_surface()));
            assert_eq!(line, Some(Stroke::new(1., p.field)));
            assert_eq!(
                frame(vec![egui::Event::PointerMoved(r.center())], true),
                (r, true, fill, line)
            );
            for _ in 0..5 {
                frame(vec![], false);
            }
            let mid = frame(vec![], false).3.unwrap();
            if !noanim() {
                assert!(mid.width > 1. && mid.width < 2.);
            }
            for _ in 0..12 {
                frame(vec![], false);
            }
            assert_eq!(frame(vec![], false).3, Some(Stroke::new(2., p.accent)));
        }
    }
}

#[test]
fn segment_moves_and_reverses_without_moving_labels() {
    if noanim() {
        return;
    }
    for (key, labels) in [
        ("level", vec!["快速", "平衡", "极限"]),
        ("tool-format", vec!["ZIP", "7z", "tar.zst", "CSA"]),
    ] {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let p = theme::palette(false, theme::Preset::Mint);
        let frame = |time, selected| {
            let out = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        segmented_ex(ui, &p, key, &labels, selected, Some(68.));
                    });
                },
            );
            out.shapes.into_iter().find_map(|item| match item.shape {
                egui::Shape::Rect(r) if r.fill == p.mark && r.rect.width() < 4. => {
                    Some(r.rect.left())
                }
                _ => None,
            })
        };
        let first = frame(0., 0).unwrap();
        let last = labels.len() - 1;
        let end = first + 68. * last as f32;
        assert_eq!(frame(0.1, last), Some(first));
        let mid = frame(0.17, last).unwrap();
        assert!(mid > first && mid < end);
        assert!((frame(0.17, 0).unwrap() - mid).abs() < 0.01);
        assert!(frame(0.23, 0).unwrap() < mid);
        assert_eq!(frame(0.40, 0), Some(first));
        assert_eq!(frame(0.41, usize::MAX), None);
        assert_eq!(frame(0.42, last), Some(end));
        assert_eq!(frame(0.43, last), Some(end));
    }
}

#[test]
fn slide_tracks_scrolling_and_resizes_without_lag() {
    if noanim() {
        return;
    }
    let ctx = Context::default();
    let frame = |time, key, y: f32, width| {
        let mut actual = Rect::NOTHING;
        let _ = ctx.run(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| {
                let origin = egui::pos2(0., y);
                actual = slide_rect(
                    ctx,
                    Id::new("rail-test"),
                    key,
                    origin,
                    Rect::from_min_size(
                        origin + Vec2::new(0., key as f32 * 80.),
                        Vec2::new(width, 30.),
                    ),
                );
            },
        );
        actual
    };
    assert_eq!(frame(0., 0, 0., 120.).top(), 0.);
    assert_eq!(frame(0.1, 1, 0., 120.).top(), 0.);
    let mid = frame(0.18, 1, -20., 120.);
    assert!((mid.top() - 20.).abs() < 0.01);
    assert_eq!(frame(0.18, 0, -20., 120.), mid);
    assert_eq!(frame(0.4, 0, -20., 48.).width(), 48.);
}

#[test]
fn disclosure_keeps_following_control_stable() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    let mut clock = 0.;
    let mut frame = |mut open: bool| {
        clock += 1. / 60.;
        let mut result = (Id::NULL, 0.);
        let _ = ctx.run(
            egui::RawInput {
                time: Some(clock),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    disclosure(ui, &theme::pal(false), "高级设置", &mut open, |ui| {
                        ui.allocate_space(Vec2::new(100., 180.));
                    });
                    result = (ui.next_auto_id(), ui.next_widget_position().y);
                });
            },
        );
        result
    };
    let (id, base) = frame(false);
    let mut last = base;
    for state in [true, false] {
        for _ in 0..18 {
            let (next, y) = frame(state);
            assert_eq!(id, next);
            assert!(if state { y >= last } else { y <= last });
            if !noanim() {
                assert!((y - last).abs() < 45., "{last} -> {y}");
            }
            last = y;
        }
        if state {
            assert!(last >= base + 180.);
        } else {
            assert_eq!(last, base);
        }
    }
}
