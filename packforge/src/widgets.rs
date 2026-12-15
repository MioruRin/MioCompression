//! 自绘控件集：导航项、命令按钮、卡片、分段控件、开关、进度条、矢量图标。
//!
//! 全部用 Painter 直接绘制，保证在任意 DPI 下清晰，且不依赖任何图标字体。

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
        .corner_radius(12)
        .fill(p.card)
        .stroke(Stroke::new(1., p.border))
        .shadow(ctx.style().visuals.window_shadow)
}

pub fn dialog_backdrop(p: &Pal) -> Color32 {
    Color32::from_black_alpha(if p.dark { 140 } else { 92 })
}

pub fn paint_dialog(ui: &Ui, p: &Pal, card: Rect) {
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
    egui::Modal::new(Id::new(id))
        .frame(dialog_frame(ctx, p))
        .backdrop_color(dialog_backdrop(p))
        .show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 72.).clamp(220., 360.));
            ui.spacing_mut().item_spacing = egui::vec2(8., 10.);
            ui.label(
                egui::RichText::new(title)
                    .font(theme::semibold(16.))
                    .color(p.text),
            );
            ui.visuals_mut().override_text_color = Some(p.text2);
            body(ui);
        })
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
    painter.rect_filled(r, 7, bg);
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
pub fn button(
    ui: &mut Ui,
    p: &Pal,
    label: &str,
    ic: Option<Ic>,
    primary: bool,
    enabled: bool,
    height: f32,
) -> Response {
    let font = theme::ui(14.0);
    let galley_w = ui
        .fonts(|f| f.layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE))
        .size()
        .x;
    let icon_w = if ic.is_some() { 30.0 } else { 0.0 };
    let w = (galley_w + icon_w + 28.0).max(if primary { 116.0 } else { 76.0 });
    let (slot, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    let resp = if enabled {
        resp
    } else {
        resp.on_hover_text("当前不可用")
    };

    let t = anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.14);
    // 按下时整体下沉 1px 并压暗：比只换颜色更像「真的按到了」
    let press = if resp.is_pointer_button_down_on() && enabled {
        1.0
    } else {
        0.0
    };
    let rect = slot.translate(Vec2::new(0.0, press));
    let radius = CornerRadius::same(theme::RADIUS);
    let painter = ui.painter().clone();

    let (fill, stroke, fg) = if !enabled {
        (
            if primary { p.accent_dim } else { p.card_alt },
            Stroke::new(1.0, p.border),
            p.text3,
        )
    } else if primary {
        (
            theme::mix(p.accent, p.accent_hover, t),
            Stroke::new(0.0, p.accent),
            p.on_accent,
        )
    } else {
        (
            theme::mix(p.card_alt, p.hover_strong, t),
            Stroke::new(1.0, theme::mix(p.border, p.accent, t * 0.55)),
            p.text,
        )
    };

    painter.rect_filled(rect, radius, fill);
    if stroke.width > 0.0 {
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    }
    if press > 0.0 {
        painter.rect_filled(rect, radius, Color32::from_black_alpha(18));
    }

    let total = galley_w + icon_w;
    let mut x = rect.center().x - total / 2.0;
    if let Some(i) = ic {
        if primary {
            // 主按钮整体已是强调色块，图标用前景色融入即可
            icon(
                &painter,
                Pos2::new(x + 9.5, rect.center().y),
                19.0,
                i,
                fg,
                2.0,
                fill,
            );
        } else {
            icon(
                &painter,
                Pos2::new(x + 9.5, rect.center().y),
                18.5,
                i,
                if enabled { p.accent } else { p.text3 },
                2.05,
                fill,
            );
        }
        x += icon_w;
    }
    painter.text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );

    if enabled {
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
            Color32::from_white_alpha(34),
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
    let bg = if on {
        theme::alpha(color, 0x2E)
    } else {
        fade(theme::alpha(p.text3, 0x1E), h)
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), bg);
    if on {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS),
            Stroke::new(1.0, theme::alpha(color, 0x66)),
            StrokeKind::Inside,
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

const MENU_ROW: f32 = 36.0;

/// Shared easing for feedback that must not affect layout.
pub fn motion(ctx: &Context, id: Id, active: bool, duration: f32) -> f32 {
    let t = anim_bool(ctx, id, active, duration);
    t * t * (3. - 2. * t)
}

pub fn toolbar_action(ui: &mut Ui, p: &Pal, ic: Ic, label: &str, compact: bool) -> Response {
    let font = theme::ui(13.);
    let width = if compact {
        32.
    } else {
        42. + ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), p.text)
            .size()
            .x
    };
    let (rect, res) = ui.allocate_exact_size(egui::vec2(width, 32.), Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hover = motion(
        ui.ctx(),
        res.id.with("hover"),
        res.hovered() || res.has_focus(),
        0.12,
    );
    let press = motion(
        ui.ctx(),
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        0.07,
    );
    let danger = matches!(ic, Ic::Trash);
    let color = theme::mix(p.text2, if danger { p.err } else { p.accent }, hover);
    let bg = if danger {
        theme::alpha(p.err, 28)
    } else {
        p.hover
    };
    let r = rect.translate(egui::vec2(0., press));
    ui.painter().rect_filled(r, 6, fade(bg, hover));
    let center = if compact {
        r.center()
    } else {
        r.left_center() + egui::vec2(18., 0.)
    };
    icon(ui.painter(), center, 16., ic, color, 1.5, p.bg);
    if !compact {
        ui.painter().text(
            r.left_center() + egui::vec2(32., 0.),
            Align2::LEFT_CENTER,
            label,
            font,
            color,
        );
    }
    let res = res.on_hover_cursor(egui::CursorIcon::PointingHand);
    if compact {
        res.on_hover_text(label)
    } else {
        res
    }
}
pub fn file_row_hover(ui: &Ui, p: &Pal, height: f32) -> f32 {
    let r = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), height));
    let t = motion(
        ui.ctx(),
        ui.next_auto_id().with("row"),
        ui.rect_contains_pointer(r),
        0.12,
    );
    ui.painter().rect_filled(r, 6, fade(p.hover, t * 0.65));
    t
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
    ui.painter().rect_filled(r, 6, fade(bg, t));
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
    let hot = res.enabled() && (res.hovered() || res.has_focus());
    let t = motion(ui.ctx(), res.id.with("highlight"), hot, 0.12);
    let painter = ui.painter();
    if selected {
        painter.rect_filled(row, 5, p.sel);
    }
    painter.rect_filled(row, 5, p.hover.gamma_multiply(t));
    let y = row.center().y;
    if let Some(ic) = ic {
        icon(
            painter,
            Pos2::new(row.left() + 18., y),
            16.,
            ic,
            if selected {
                p.accent
            } else {
                theme::mix(p.text3, p.accent, t)
            },
            1.5,
            p.surface,
        );
    }
    let small = theme::ui(11.);
    let reserve = if hint.is_empty() {
        0.
    } else {
        painter
            .text(
                Pos2::new(row.right() - 10., y),
                Align2::RIGHT_CENTER,
                hint,
                small,
                p.text3,
            )
            .width()
            + 10.
    };
    let font = theme::ui(13.);
    let text = ellipsize(ui, label, &font, (row.width() - 46. - reserve).max(0.));
    painter.text(
        Pos2::new(row.left() + 36., y),
        Align2::LEFT_CENTER,
        text,
        font,
        if selected {
            p.accent
        } else {
            theme::mix(p.text2, p.text, t)
        },
    );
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

pub fn paint_switch(painter: &egui::Painter, center: Pos2, p: &theme::Pal, t: f32) {
    let track = Rect::from_center_size(center, Vec2::new(28., 14.));
    painter.rect_filled(track, theme::RADIUS, theme::mix(p.card_alt, p.accent, t));
    painter.rect_stroke(
        track,
        theme::RADIUS,
        Stroke::new(1., theme::mix(p.border, p.accent, t)),
        StrokeKind::Inside,
    );
    let knob = Rect::from_center_size(center + Vec2::new(14. * t - 7., 0.), Vec2::splat(10.));
    painter.rect_filled(knob, theme::RADIUS, theme::mix(p.text2, p.on_accent, t));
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
        .layout_no_wrap(label.to_owned(), theme::ui(13.), p.text)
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
    painter.rect_filled(r, theme::RADIUS, p.hover.gamma_multiply(h));
    let center = r.left_center() + Vec2::new(11., 0.);
    let ink = theme::mix(p.text3, p.accent, t.max(h));
    painter.rect_stroke(
        Rect::from_center_size(center, Vec2::splat(14.)),
        theme::RADIUS,
        Stroke::new(1., ink),
        StrokeKind::Inside,
    );
    if t > 0. {
        painter.rect_filled(
            Rect::from_center_size(center, Vec2::splat(8. * t)),
            1,
            p.accent.gamma_multiply(t),
        );
    }
    painter.text(
        r.left_center() + Vec2::new(27., 0.),
        Align2::LEFT_CENTER,
        label,
        theme::ui(13.),
        p.text,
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
    if res.hovered() || res.has_focus() {
        painter.rect_filled(r, theme::RADIUS, p.hover);
    }
    let color = if *visible || res.hovered() {
        p.text
    } else {
        p.text2
    };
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
                    let r = check(ui, &theme::palette(false, false), &mut checked, "ZIP");
                    pos = r.rect.left_center() + Vec2::new(35., 0.);
                    assert_eq!(r.changed(), frame == 2);
                });
            });
        });
    }
    assert!(checked);
}
