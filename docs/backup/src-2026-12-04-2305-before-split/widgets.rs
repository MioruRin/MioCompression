//! 自绘控件集：导航项、命令按钮、卡片、分段控件、开关、进度条、矢量图标。
//!
//! 全部用 Painter 直接绘制，保证在任意 DPI 下清晰，且不依赖任何图标字体。

use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Id, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::{self, Pal};

// ---------------------------------------------------------------------------
// 动画基元
// ---------------------------------------------------------------------------

/// 视觉回归截图跑在第二帧，等不到动画结束：统一在这里退化成「终态」。
fn noanim() -> bool {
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
    /// 向上箭头（上一级）
    ArrowUp,
    /// 压缩包（ZIP 等），与「单文件流」区分开
    Zip,
    /// 单文件流（.zst/.gz 这类无目录容器）
    Stream,
}

impl Ic {
    /// Remix Icon 子集里的码位。名称对应关系见 `res/_subset.py`：
    /// 换字形只改这张表，不用碰任何调用点。
    pub fn ch(self) -> char {
        match self {
            Ic::Plus => '\u{ea13}',         // add-line
            Ic::Folder => '\u{ed54}',       // folder-3-line
            Ic::FilePlus => '\u{ecc9}',     // file-add-line
            Ic::File => '\u{eceb}',         // file-line
            Ic::Zip => '\u{ed1f}',          // file-zip-line
            Ic::Stream => '\u{ecd3}',       // file-copy-2-line
            Ic::Trash => '\u{ec2a}',        // delete-bin-line
            Ic::Play => '\u{f00a}',         // play-fill
            Ic::Stop => '\u{f1a0}',         // stop-fill
            Ic::Archive => '\u{ea48}',      // archive-line
            Ic::Extract => '\u{ee51}',      // inbox-unarchive-line
            Ic::Cpu => '\u{ebf0}',          // cpu-line
            Ic::Info => '\u{ee59}',         // information-line
            Ic::Sun => '\u{f1bf}',          // sun-line
            Ic::Moon => '\u{ef75}',         // moon-line
            Ic::Close => '\u{eb99}',        // close-line
            Ic::Check => '\u{eb7b}',        // check-line
            Ic::Bolt => '\u{f371}',         // speed-up-line
            Ic::ChevronDown => '\u{ea4e}',   // arrow-down-s-line
            Ic::Gear => '\u{f0e6}',         // settings-3-line
            Ic::Warn => '\u{eca1}',         // error-warning-line
            Ic::Layers => '\u{f181}',       // stack-line
            Ic::Key => '\u{ee6f}',          // key-2-line
            Ic::Menu => '\u{ef3e}',         // menu-line
            Ic::ChevronLeft => '\u{ea64}',   // arrow-left-s-line
            Ic::ChevronRight => '\u{ea6e}',  // arrow-right-s-line
            Ic::WinMin => '\u{f1af}',       // subtract-line
            Ic::WinMax => '\u{eb7f}',       // checkbox-blank-line
            Ic::WinRestore => '\u{eb87}',   // checkbox-multiple-blank-line
            Ic::Home => '\u{ee1f}',         // home-5-line
            Ic::Desktop => '\u{ebca}',      // computer-line
            Ic::Download => '\u{ec54}',     // download-2-line
            Ic::Doc => '\u{ed0f}',          // file-text-line
            Ic::Image => '\u{ee4b}',        // image-line
            Ic::Video => '\u{f3c9}',        // file-video-line
            Ic::Music => '\u{ecf7}',        // file-music-line
            Ic::Drive => '\u{edf9}',        // hard-drive-2-line
            Ic::FolderPlus => '\u{ed5a}',   // folder-add-line
            Ic::ArrowUp => '\u{ea76}',      // arrow-up-line
        }
    }
}

/// 在给定尺寸内居中绘制图标（字形，不是几何）。
///
/// `sw` / `bg` 是自绘时代的参数（线宽、挖空底色），字体字形没有这两个概念；
/// 签名保留是为了不动 100 多处调用点。
pub fn icon(p: &egui::Painter, center: Pos2, size: f32, ic: Ic, color: Color32, sw: f32, bg: Color32) {
    let _ = (sw, bg);
    // Remix 字形在 24 网格里四周留了约 2 的空隙，视觉边长只有字号的 0.83；
    // 乘 1.15 让 size 回到「看上去这么大」的语义，与自绘时代的取值对齐。
    p.text(
        center,
        Align2::CENTER_CENTER,
        ic.ch(),
        theme::icon(size * 1.15),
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
    let radius = CornerRadius::same(10);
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
            icon(&painter, Pos2::new(x + 9.5, rect.center().y), 19.0, i, fg, 2.0, fill);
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
    let radius = CornerRadius::same((height / 2.0).round() as u8);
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
        let highlight = Rect::from_min_max(
            Pos2::new(x, bar.top()),
            Pos2::new(x + band_w, bar.bottom()),
        );
        painter
            .with_clip_rect(bar)
            .rect_filled(highlight, CornerRadius::same(2), Color32::from_white_alpha(34));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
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
        theme::mix(Color32::TRANSPARENT, theme::alpha(p.text3, 0x1E), h)
    };
    painter.rect_filled(rect, CornerRadius::same(11), bg);
    if on {
        painter.rect_stroke(
            rect,
            CornerRadius::same(11),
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
        format!("{:.0} 时 {:.0} 分", (s / 3600.0).floor(), (s % 3600.0) / 60.0)
    }
}
