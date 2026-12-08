//! 独立任务窗口。
//!
//! 压缩 / 解压一开始就弹出自己的系统窗口，而不是在主界面里盖一层遮罩：
//! 任务常常跑几分钟，用户要能把它挪到一边继续干别的，主窗口也可以同时操作。
//!
//! 窗口里只回答四个问题：
//! 1. 现在在干什么（阶段 + 总进度 + 速度 + 剩余时间）；
//! 2. 正在处理哪个文件（第二条进度条，按本文件字节算）；
//! 3. 每个文件结果如何（排队 / 进行中 / 完成 / 跳过 / 失败，失败带原因）；
//! 4. 出问题怎么办（红色横幅写清原因，可只看失败行）。
//!
//! 结束后窗口不自己关：停成结果页，等用户看完点「关闭」。
//!
//! 两种开法：
//! - **程序内**（主界面点压缩 / 解压）：任务一开始就弹这扇窗，直接开跑；
//! - **快捷模式**（右键菜单、双击关联文件、拖到 exe 上）：不出主界面，根窗口本身就是
//!   这扇窗，先停在「准备页」（选位置、输密码、压缩再选格式与算法），点「开始」才跑。
//!   见 [`render`] 与 [`setup`]。

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::engine::{algo::Algo, Format, Row, RowState};
use crate::layout::Sk;
use crate::theme::{self, Pal};
use crate::widgets::{self, Ic};

use super::{sysdlg, winfx, App, Page, PendingPick};
use std::time::Instant;

/// 窗口标题。`winfx::find_window` 靠它认领自己的 HWND，不能和主窗口重名。
pub const TITLE: &str = "MioCompression 任务";

const TITLE_H: f32 = 44.0;
const FOOT_H: f32 = 58.0;
const PAD: f32 = 22.0;
/// 窗口最小尺寸。高度按「标题 44 + 头部约 150 + 文件表头 30 + 至少 6 行 + 底栏 58」估，
/// 再矮文件列表就只剩一两行，出错时还会被横幅挤没。
/// 宽度要给同名冲突弹窗（470 宽）和底栏那排按钮留出余量：再窄，弹窗会顶到窗口边。
pub const MIN_W: f32 = 520.0;
pub const MIN_H: f32 = 460.0;
/// 快捷模式的初始高度：与程序内弹出的任务窗口同尺寸，两扇窗看起来是同一个东西。
/// 按最高的一页算：压缩 + ZIP 的五行设置卡 + 三个文件的清单
/// （44 标题 + 14 + 66 页头 + 250 设置卡 + 36 + 118 清单 + 24 + 8 + 58 底栏 = 618）。
/// 文件清单吃掉余下的高度，窗口更矮时才整页滚动。
pub const QUICK_H: f32 = 664.0;
/// 准备页只有两行设置时的初始高度（解压）；四行的非 ZIP 压缩再要 [`QUICK_H_MID`]。
pub const QUICK_H_LOW: f32 = 460.0;
pub const QUICK_H_MID: f32 = 584.0;

/// 任务窗口当根窗口时的参数：标题、无边框、上次的位置。初始尺寸 560 × [`quick_h`]。
/// `main` 在建 `App` 之前就要它，所以单独成函数。
pub(crate) fn root_viewport() -> egui::ViewportBuilder {
    let h0 = quick_h();
    let mut b = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([560.0, h0])
        .with_min_inner_size([MIN_W, MIN_H])
        .with_resizable(true)
        .with_icon(app_icon())
        .with_decorations(false);
    if let Some([x, y, w, _]) = crate::prefs::Prefs::load().task_geom {
        // 位置和宽度沿用上次的；高度按这次任务的准备页定，免得矮的那一页底下空出一大块
        b = b
            .with_position([x as f32, y as f32])
            .with_inner_size([(w as f32).max(MIN_W), h0]);
    }
    b
}

/// 快捷窗口的初始高度，按这次任务的准备页来定：
/// 压缩 + ZIP（或填了密码）有六行设置，要 [`QUICK_H`]；非 ZIP 压缩四行用 [`QUICK_H_MID`]；
/// 解压两行用 [`QUICK_H_LOW`]。免得矮的那一页底下空出一大块。
fn quick_h() -> f32 {
    let page = super::hooks::quick().or_else(|| super::startup_args().0);
    if page.is_some_and(|pg| pg == Page::Extract) {
        return QUICK_H_LOW;
    }
    let zip = crate::prefs::Prefs::load().format.eq_ignore_ascii_case("zip")
        // 截图钩子用 MIO_FORMAT 指定格式，不走偏好
        || std::env::var("MIO_FORMAT").is_ok_and(|v| v.eq_ignore_ascii_case("zip"))
        || std::env::var("MIO_COMPW").is_ok_and(|v| !v.is_empty());
    if zip { QUICK_H } else { QUICK_H_MID }
}

/// 每帧入口：立即 viewport，和主窗口同一趟渲染。
pub fn show(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if !app.taskwin.open || app.quick {
        return;
    }
    let view = egui::ViewportId::from_hash_of("mio-task");
    let mut builder = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("MioCompression.Task")
        .with_inner_size([560.0, 540.0])
        .with_min_inner_size([MIN_W, MIN_H])
        .with_resizable(true)
        .with_icon(app_icon())
        // 和主窗口一样自己画标题栏：两套窗口的观感必须一致
        .with_decorations(false);
    // 只在建窗那一帧套用上次的位置和大小。窗口已经在了就不再下发尺寸：
    // 系统回报的尺寸总比用户刚拖出来的慢一拍，每帧都下发会把它顶回去。
    if !app.taskwin.placed {
        if let Some([x, y, w, h]) = app.taskwin.geom {
            builder = builder
                // 存过的尺寸可能来自更老的版本（当时最小高度更小），夹到现在的下限
                .with_position([x, y])
                .with_inner_size([w.max(MIN_W), h.max(MIN_H)]);
        }
    }

    ctx.show_viewport_immediate(view, builder, |ctx, _class| {
        // 第二 viewport 是独立 Context：字体和样式都得再装一次。
        // set_fonts 很贵，只在该 Context 的第一帧做。
        let key = egui::Id::new("mio-task-ready");
        let ready = ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
        if !ready {
            theme::install_fonts(ctx);
            theme::apply_style(ctx, p);
            ctx.data_mut(|d| d.insert_temp(key, true));
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            close_window(app);
        }
        render(app, ctx, p);
    });
}

/// 任务窗口的一帧：标题栏、内容、底栏，再叠上等用户拍板的弹窗。
///
/// 程序内模式在子 viewport 里调（[`show`]），快捷模式直接画在根窗口上（`update`）。
/// 快捷模式没有主窗口，关闭确认框和所有轻提示也都落在这扇窗上。
pub fn render(app: &mut App, ctx: &egui::Context, p: &Pal) {
    app.taskwin.placed = true;
    remember_geom(app, ctx);
    chrome(app, ctx, p);
    frame(app, ctx, p);
    // 任务卡住等拍板的两个弹窗：归属这个窗口，不画到主窗口去
    super::view::task_modals(app, ctx, p);
    if app.task.conflict.is_some() || app.pw.pw_ask.is_some() {
        // 等回答期间后台线程不产出进度，得自己催帧，否则弹窗动画停住
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
}

/// 记下窗口现在的位置与大小（逻辑像素）：关闭后下次还在这里弹出。
/// 位置取外框（含系统看不见的边），大小取内框（和 `with_inner_size` 同一口径）。
fn remember_geom(app: &mut App, ctx: &egui::Context) {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let Some(outer) = outer else {
        return;
    };
    let size = inner.map(|r| r.size()).unwrap_or(outer.size());
    let g = [outer.min.x, outer.min.y, size.x, size.y];
    // 只有真的变了才写：偏好落盘靠「快照变了」触发，别每帧都标脏
    if app.taskwin.geom.is_none_or(|o| o != g) {
        app.taskwin.geom = Some(g);
    }
}

/// 关窗时清掉的东西：窗口一关 HWND 就作废（下次重开是新的，得重新找），
/// 位置/大小留到下次建窗那一帧再下发。
fn close_window(app: &mut App) {
    app.taskwin.open = false;
    app.taskwin.placed = false;
    app.taskwin.hwnd = None;
}

/// 无边框窗口的补正：圆角、深色标题栏、去掉系统按钮。
/// HWND 只能靠标题找，找到一次就记住。
fn chrome(app: &mut App, ctx: &egui::Context, p: &Pal) {
    if app.taskwin.hwnd.is_none() {
        // 快捷模式下这扇窗就是根窗口，句柄现成的（标题会跟着进度变，不能靠标题找）；
        // 视觉检查（task_root）同理。
        app.taskwin.hwnd = if app.quick || app.task_root {
            app.sys.hwnd
        } else {
            winfx::find_window(TITLE)
        };
        if let Some(h) = app.taskwin.hwnd {
            let _ = winfx::prepare(h, p.dark);
            // 认领到句柄后把「无装饰」再告诉 winit 一次：我们自己 SetWindowLongW 只改了
            // 系统样式，winit 内部的 flags 若仍记着 decorations=true，它会在每次
            // 窗口状态变化时把标题栏写回来——这就是「标题栏一闪一闪」的乒乓。
            // 走它的接口一次，两边就对齐了。
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
            // 挂到主窗口名下：任务窗口始终盖在主窗口之上（决策弹窗不会被主窗口挡住），
            // 主窗口最小化时它跟着收起。egui 在 Windows 上不建这层从属关系，自己补。
            // 快捷模式没有主窗口，不能把自己挂给自己。
            if !app.quick && !app.task_root && Some(h) != app.sys.hwnd {
                if let Some(owner) = app.sys.hwnd {
                    winfx::set_owner(h, owner);
                }
            }
        }
    }
    if let Some(h) = app.taskwin.hwnd {
        let _ = winfx::ensure_no_caption(h);
    }
    super::edge_resize(ctx);
}

pub(crate) fn app_icon() -> std::sync::Arc<egui::IconData> {
    use crate::icons;
    std::sync::Arc::new(egui::IconData {
        rgba: icons::logo_rgba(64),
        width: 64,
        height: 64,
    })
}

fn frame(app: &mut App, ctx: &egui::Context, p: &Pal) {
    titlebar(app, ctx, p);
    footer(app, ctx, p);
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(egui::Margin {
                    left: PAD as i8,
                    right: PAD as i8,
                    top: 14,
                    bottom: 8,
                }),
        )
        .show(ctx, |ui| {
            // 这一页的行距全由各处的 add_space 决定：主题的 item_spacing 是给
            // 主界面的按钮、开关准备的，叠在定高的文字行上会让行距忽大忽小
            ui.spacing_mut().item_spacing.y = 0.0;
            if app.taskwin.setup {
                // 快捷模式的准备页：还没开始，先选位置 / 密码 / 格式
                setup(app, ui, p);
                return;
            }
            head(app, ui, p);
            ui.add_space(14.0);
            // 准备页的右键菜单不该跟到进度页上
            app.ui.q_pv = None;
            if let Some((msg, hard)) = app.taskwin.err.clone() {
                alert(ui, p, &msg, hard);
                ui.add_space(14.0);
            }
            if !app.running() {
                hash_rows(app, ui, p);
            }
            // 校验没有逐文件产物，列表留空反而像出错了
            if !app.task.run_is_verify {
                list(app, ui, p);
            }
        });
}

// ---------------------------------------------------------------------------
// 准备页（快捷模式）
// ---------------------------------------------------------------------------
//
// 快捷模式是根窗口，宽度可变：这里不套主界面的 1000 设计宽映射，Sk 的横向缩放取 1，
// 宽度 `w` 由调用方按实际可用宽度传入。控件、卡片、段标题、间距全部沿用主界面那一套
// （`Sk::addr_field / edit_field / dropdown`、`card_h` 的度量规则），两扇窗口才像同一个程序。

/// 页头高度（标题 + 说明），与主界面页头同一套度量
const HEAD_H: f32 = 66.0;
/// 设置卡里首行中心线到卡顶的距离；之后每行间隔 `ROW_DY`
const ROW0_DY: f32 = 48.0;
const ROW_DY: f32 = 44.0;
/// 末行中心线到卡底（与主界面卡片的 `TAIL_DY` 同值）
const TAIL: f32 = 26.0;
/// 输入框 / 下拉框的高度
const FIELD_H: f32 = 34.0;
/// 行首标签列的宽度
const LABEL_W: f32 = 64.0;
/// 输入清单：行高、上下内边距、最多露出的行数
const IN_ROW_H: f32 = 34.0;
const IN_PAD: f32 = 8.0;
const IN_MAX: usize = 6;

/// 输出格式的五个选项：(格式, 名称, 一句话说明)
const FORMATS: [(Format, &str, &str); 5] = [
    (Format::Csa, "自研 .csa", "分块并行 · 可选校验"),
    (Format::Zip, "ZIP", "通用兼容 · 可设密码"),
    (Format::SevenZ, "7z", "官方引擎 · LZMA2"),
    (Format::Tar, "TAR", "打包 + 压缩"),
    (Format::Raw, "单文件流", "无目录 · 只支持单个文件"),
];

/// 密码行是否出现。解压总有；压缩只有 ZIP / 7z 带加密——但已经输了密码又切到别的
/// 格式时行不能凭空消失，否则「密码只对 ZIP / 7z 生效」这句提示就无处可指。
fn show_pw(app: &App) -> bool {
    app.ui.page == Page::Extract
        || matches!(app.opt.format, Format::Zip | Format::SevenZ)
        || !app.pw.comp_pw.trim().is_empty()
        || !app.pw.comp_pw2.trim().is_empty()
}

/// 设置卡的行数：位置必有；压缩再加格式与算法；密码行按 [`show_pw`] 追加在末尾
/// （追加在末尾，前两行的位置不会因为切到 ZIP 而跳动）。
fn row_count(app: &App) -> usize {
    // 解压：位置 + 密码；压缩：位置 + 文件名 + 格式 + 算法（ZIP 再加两行密码）
    let base = if app.ui.page == Page::Extract { 2 } else { 4 };
    if show_pw(app) {
        base + if app.ui.page == Page::Extract { 0 } else { 2 }
    } else {
        base
    }
}

/// 卡高由行数算出来，规则与主界面卡片一致：首行 `ROW0_DY`，末行到卡底 `TAIL`
fn card_h(rows: usize) -> f32 {
    ROW0_DY + ROW_DY * rows.saturating_sub(1) as f32 + TAIL
}

/// 输入清单卡的高度：最多露 `IN_MAX` 行，再多的卡内滚动
fn inputs_h(n: usize) -> f32 {
    if n == 0 {
        0.0
    } else {
        IN_PAD * 2.0 + IN_ROW_H * n.clamp(1, IN_MAX) as f32
    }
}

/// 准备页的总高度：高度是算出来的，不依赖上一帧量到的值
fn setup_height(app: &App) -> f32 {
    let n = app.list().len();
    let mut y = HEAD_H + card_h(row_count(app)) + 24.0;
    if n > 0 {
        y += 12.0 + inputs_h(n) + 24.0;
    }
    y
}

/// 准备页一帧：页头 + 设置卡 + 文件清单。高度放不下就整页滚，规则与主界面页面相同。
fn setup(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let aw = ui.available_width();
    let avail = ui.available_height();
    // 窗口比内容高时，多出来的高度全给文件清单，
    // 清单卡底与底栏对齐；窗口太矮（内容放不下）才整页滚动
    let extra = (avail - setup_height(app)).max(0.0);
    let h = setup_height(app).max(avail);
    let view = Rect::from_min_size(ui.cursor().min, Vec2::new(aw, avail));
    let sp = crate::layout::scroll_begin(
        ui,
        view,
        h,
        "task-setup",
        crate::layout::scroll_bar_x(view),
    );
    ui.set_clip_rect(view);
    // 卡片仍旧占满内容宽：条落在卡片的 8px 内边距里（清单行止于 card-8，抓不到行上去）
    let w = aw;
    let mut sk = Sk::new(ui, p, Pos2::new(view.left(), view.top() - sp.off), 1.0);
    sk.clip = view;
    setup_page(app, &mut sk, w, extra);
    crate::layout::scroll_end(ui, sp, p);
    ui.advance_cursor_after_rect(view);
}

fn setup_page(app: &mut App, sk: &mut Sk, w: f32, extra: f32) {
    let p = sk.pal.clone();
    let extract = app.ui.page == Page::Extract;
    let n = app.list().len();
    let total = app.total_input();

    // ---- 页头 ----
    let unit = if extract { "个归档" } else { "项" };
    let what = if extract { "位置" } else { "格式与算法" };
    sk.head(
        if extract { "准备解压" } else { "准备压缩" },
        &format!("{n} {unit} · {} · 选好{what}后按「开始」", widgets::human_bytes(total)),
    );

    // ---- 设置卡：行首标签 + 右侧控件 ----
    let rows = row_count(app);
    sk.card(0.0, HEAD_H, w, card_h(rows));
    sk.text(18.0, HEAD_H + 19.0, Align2::LEFT_CENTER, "任务设置", theme::ui(11.5), p.text3);

    // 卡片右上角的提示：密码相关的说明 / 出错原因都放这里，不另起一行挤布局
    let (a, b) = (app.pw.comp_pw.trim(), app.pw.comp_pw2.trim());
    let mismatch = !extract && !a.is_empty() && !b.is_empty() && a != b;
    let (tail, tail_c) = if extract {
        ("加密的归档才需要密码", p.text3)
    } else if mismatch {
        ("两次输入不一致", p.err)
    } else if matches!(app.opt.format, Format::Zip | Format::SevenZ) {
        ("留空则不加密 · AES-256", p.text3)
    } else if show_pw(app) {
        ("密码只对 ZIP / 7z 生效", p.warn)
    } else {
        ("", p.text3)
    };
    if !tail.is_empty() {
        sk.text(w - 18.0, HEAD_H + 19.0, Align2::RIGHT_CENTER, tail, theme::ui(11.5), tail_c);
    }

    let lx = 18.0;
    let cx = lx + LABEL_W;
    let cw = w - 18.0 - cx;
    let mut cy = HEAD_H + ROW0_DY;

    // 位置：可直接输入 / 粘贴的地址框，「更改」仍走系统对话框，两条路写同一个值
    sk.text(lx, cy, Align2::LEFT_CENTER, "位置", theme::ui(12.0), p.text2);
    // 空着时框里提示「实际会用的目录」：继承主界面的设置，比「选择输出目录」有信息量
    let hint = format!("默认 {}", app.resolve_out().display());
    if sk.addr_field(
        cx,
        cy - FIELD_H / 2.0,
        cw,
        FIELD_H,
        &mut app.taskwin.qout,
        &hint,
        false,
        &["更改"],
    ) == Some(0)
    {
        app.pick(PendingPick::BrowseOut);
    }

    if !extract {
        // 文件名：留空按输入推导（文件夹名 / 文件名），填了就用它，扩展名按格式补
        cy += ROW_DY;
        let auto = app.out_file_name();
        sk.text(lx, cy, Align2::LEFT_CENTER, "文件名", theme::ui(12.0), p.text2);
        sk.edit_field(
            cx,
            cy - FIELD_H / 2.0,
            cw,
            FIELD_H,
            &mut app.opt.out_name,
            &format!("留空自动：{auto}"),
            true,
            &[],
        );

        // 格式
        cy += ROW_DY;
        let sel = FORMATS.iter().position(|(f, _, _)| *f == app.opt.format);
        let items: Vec<(&str, &str)> = FORMATS.iter().map(|(_, a, b)| (*a, *b)).collect();
        let cur = sel.map(|i| FORMATS[i].1).unwrap_or("");
        sk.text(lx, cy, Align2::LEFT_CENTER, "格式", theme::ui(12.0), p.text2);
        if let Some(i) = sk.dropdown(
            cx,
            cy - FIELD_H / 2.0,
            cw,
            FIELD_H,
            cur,
            &items,
            sel,
            "quick-format",
        ) {
            app.set_format(FORMATS[i].0);
        }

        // 算法：ZIP 固定 Deflate、7z 固定 LZMA2，不给下拉——摆着选不动的项，
        // 用户会以为选了就生效。其余格式（CSA / TAR / 单文件流）才出下拉。
        cy += ROW_DY;
        sk.text(lx, cy, Align2::LEFT_CENTER, "算法", theme::ui(12.0), p.text2);
        match app.opt.format {
            Format::Zip => {
                sk.text(
                    cx,
                    cy,
                    Align2::LEFT_CENTER,
                    "Deflate · 并行（固定）",
                    theme::ui(11.5),
                    p.text3,
                );
            }
            Format::SevenZ => {
                sk.text(
                    cx,
                    cy,
                    Align2::LEFT_CENTER,
                    "LZMA2 · 7z.dll（固定）",
                    theme::ui(11.5),
                    p.text3,
                );
            }
            _ => {
                let algos: &[Algo] = if app.opt.format == Format::Raw {
                    &Algo::STREAM
                } else {
                    &Algo::ALL
                };
                let items: Vec<(&str, &str)> =
                    algos.iter().map(|a| (a.label(), a.cname())).collect();
                let sel = algos.iter().position(|a| *a == app.opt.algo);
                if let Some(i) = sk.dropdown(
                    cx,
                    cy - FIELD_H / 2.0,
                    cw,
                    FIELD_H,
                    app.opt.algo.label(),
                    &items,
                    sel,
                    "quick-algo",
                ) {
                    app.set_algo(algos[i]);
                }
            }
        }
    }

    // 密码：解压一行（带「密码库」一键填入）；压缩两行（密码 + 确认）
    if show_pw(app) {
        cy += ROW_DY;
        if extract {
            let acts: &[&str] = if app.pw.show_pw { &["密码库", "隐藏"] } else { &["密码库", "显示"] };
            sk.text(lx, cy, Align2::LEFT_CENTER, "密码", theme::ui(12.0), p.text2);
            if let Some(i) = sk.edit_field(
                cx,
                cy - FIELD_H / 2.0,
                cw,
                FIELD_H,
                &mut app.pw.password,
                "归档未加密就留空",
                app.pw.show_pw,
                acts,
            ) {
                match i {
                    0 => {
                        app.pw.picker = true;
                        app.ui.dlg_t0 = Instant::now();
                    }
                    _ => app.pw.show_pw = !app.pw.show_pw,
                }
            }
        } else {
            let acts: &[&str] = if app.pw.comp_show_pw { &["隐藏"] } else { &["显示"] };
            sk.text(lx, cy, Align2::LEFT_CENTER, "密码", theme::ui(12.0), p.text2);
            if let Some(0) = sk.edit_field(
                cx,
                cy - FIELD_H / 2.0,
                cw,
                FIELD_H,
                &mut app.pw.comp_pw,
                "输入密码",
                app.pw.comp_show_pw,
                acts,
            ) {
                app.pw.comp_show_pw = !app.pw.comp_show_pw;
            }
            cy += ROW_DY;
            sk.text(lx, cy, Align2::LEFT_CENTER, "确认密码", theme::ui(12.0), p.text2);
            sk.edit_field(
                cx,
                cy - FIELD_H / 2.0,
                cw,
                FIELD_H,
                &mut app.pw.comp_pw2,
                "再输一次",
                app.pw.comp_show_pw,
                &[],
            );
        }
    }

    // ---- 文件清单 ----
    if n == 0 {
        return;
    }
    let paths: Vec<std::path::PathBuf> = app.list().clone();
    let sy = HEAD_H + card_h(rows) + 24.0;
    sec_line(sk, w, sy, "文件", &format!("{n} {unit} · {}", widgets::human_bytes(total)));
    let lt = sy + 12.0;
    // 多出来的高度给清单，但文件少时最多撑到三行高，免得一个文件占一大块空白
    let lh = inputs_h(n).max((inputs_h(n) + extra).min(inputs_h(n.max(3))));
    // 清单卡与上面的设置卡同一个款式：同色底 + 同一条 1px 描边，两块是一套
    sk.card(0.0, lt, w, lh);
    let list = sk.rect(IN_PAD, lt + IN_PAD, w - IN_PAD * 2.0, lh - IN_PAD * 2.0);
    for (i, r) in sk.scroll_rows(list, n, IN_ROW_H, "task-setup-rows") {
        let path = &paths[i];
        let (name, note) = app.input_label(path);
        let is_archive =
            !path.is_dir() && crate::preview::kind_of(&name, false) == crate::preview::Kind::Archive;
        let mut s2 = sk.sub(list);
        if input_row(
            &mut s2,
            r,
            &name,
            &note,
            app.size_of(path),
            path.is_dir(),
            if is_archive { 46.0 } else { 0.0 },
        ) {
            // 快捷模式下根窗口就是任务窗口：右键只留一个「打开」入口
            if is_archive {
                app.ui.q_pv = Some((path.clone(), s2.ui.ctx().pointer_latest_pos().unwrap_or_default()));
            }
        }
        // 常显「打开」：和主界面一样，不用先猜右键
        if is_archive {
            let br = Rect::from_center_size(
                Pos2::new(r.right() - 14.0 - 22.0, r.center().y),
                Vec2::new(44.0, 24.0),
            );
            if s2
                .text_action(br, egui::Id::new(("task-open", i)), "操作", true)
                .clicked()
            {
                super::previewwin::open(app, path.clone());
            }
        }
    }
    if let Some((path, pos)) = app.ui.q_pv.clone() {
        let header = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let items: Vec<(&str, Option<Ic>, &str)> = vec![("操作", Some(Ic::Image), "")];
        let ctx = sk.ui.ctx().clone();
        let (open, chosen) = widgets::popup_menu(&ctx, sk.pal, pos, &header, &items);
        if !open {
            app.ui.q_pv = None;
        }
        if chosen == Some(0) {
            app.ui.q_pv = None;
            super::previewwin::open(app, path);
        }
    }
}

/// 段标题：与 `Sk::sec` 同一款式，但右端按调用方给的宽度算（任务窗口不是 1000 宽）
fn sec_line(sk: &Sk, w: f32, y: f32, title: &str, tail: &str) {
    let tf = theme::ui(12.0);
    sk.text(0.0, y, Align2::LEFT_CENTER, title, tf.clone(), sk.pal.text3);
    let tw = sk.measure(title, &tf);
    let f = theme::ui(11.5);
    let tw2 = sk.measure(tail, &f);
    sk.text(w, y, Align2::RIGHT_CENTER, tail, f, sk.pal.text3);
    if w - tw2 - 12.0 > tw + 20.0 {
        let r = Rect::from_min_size(
            Pos2::new(sk.x(tw + 12.0), sk.y(y) - 0.5),
            Vec2::new(sk.w(w - tw2 - 12.0 - tw - 12.0), 1.0),
        );
        sk.painter().rect_filled(r, CornerRadius::ZERO, sk.pal.divider);
    }
}

/// 输入清单的一行：方块图标 + 名称 + 右侧的体积（图标块与主界面队列行同一个款式）。
/// 返回这一行是否被右键点了（预览窗口的入口）。
fn input_row(sk: &mut Sk, r: Rect, name: &str, note: &str, size: u64, is_dir: bool, reserve: f32) -> bool {
    let p = sk.pal;
    let resp = sk.ui.interact(r, egui::Id::new(("task-setup-row", name)), Sense::click());
    let hv = widgets::anim_bool(
        sk.ui.ctx(),
        resp.id.with("h"),
        // 用指针是否在行内判断，而不是 resp.hovered()：
        // 指针移到行尾「操作」上时 resp 会失焦，hover 底色一帧有一帧没有，看起来就是闪
        sk.ui.rect_contains_pointer(r),
        0.1,
    );
    let painter = sk.painter();
    if hv > 0.001 {
        // 不要 expand：行外的部分会被列表裁剪，圆角就变成直角
        painter.rect_filled(
            r.shrink2(Vec2::new(6.0, 2.0)),
            CornerRadius::same(8),
            theme::alpha(p.text, (if p.dark { 10.0 } else { 14.0 } * hv) as u8),
        );
    }
    let ic_r = Rect::from_center_size(Pos2::new(r.left() + 21.0, r.center().y), Vec2::splat(22.0));
    painter.rect_filled(ic_r, CornerRadius::same(6), p.card_alt);
    widgets::icon(
        &painter,
        ic_r.center(),
        13.0,
        if is_dir { Ic::Folder } else { Ic::File },
        if is_dir { p.accent } else { p.text3 },
        1.7,
        p.card_alt,
    );
    // 卡内滚动条贴右缘 5 宽，右侧留 14 给它
    let rx = r.right() - 14.0 - reserve;
    let sz = widgets::human_bytes(size);
    let szf = theme::ui(11.0);
    let szw = sk.measure(&sz, &szf);
    let note_w = if note.is_empty() { 0.0 } else { sk.measure(&note, &szf) + 10.0 };
    let maxw = r.width() - 50.0 - 14.0 - szw - note_w - reserve;
    painter.text(
        Pos2::new(r.left() + 42.0, r.center().y),
        Align2::LEFT_CENTER,
        widgets::ellipsize(sk.ui, name, &theme::ui(12.0), maxw),
        theme::ui(12.0),
        p.text,
    );
    painter.text(
        Pos2::new(rx, r.center().y),
        Align2::RIGHT_CENTER,
        &sz,
        szf.clone(),
        p.text3,
    );
    if !note.is_empty() {
        painter.text(
            Pos2::new(rx - szw - 10.0, r.center().y),
            Align2::RIGHT_CENTER,
            note,
            szf,
            p.text3,
        );
    }
    let fired = resp.secondary_clicked();
    if resp.hovered() {
        resp.on_hover_text(name);
    }
    fired
}

/// 底栏左侧的文字与颜色（准备页）：不能开始的原因直接写在这里，
/// 否则说明这次任务会产出什么 / 落到哪里
fn setup_foot(app: &App) -> (String, Color32) {
    let p = app.pal();
    if let Some(why) = app.start_blocker() {
        return (why.to_string(), p.warn);
    }
    let out = app.resolve_out();
    let text = if app.ui.page == Page::Extract {
        format!("解压到　{}", out.display())
    } else {
        format!("将生成　{}", out.join(app.out_file_name()).display())
    };
    (text, p.text3)
}

// ---------------------------------------------------------------------------
// 标题栏
// ---------------------------------------------------------------------------

fn titlebar(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::top("task-title")
        .exact_height(TITLE_H)
        .frame(egui::Frame::new().fill(p.bg))
        .show(ctx, |ui| {
            let bar = Rect::from_min_size(
                ui.min_rect().min,
                Vec2::new(ui.available_width(), TITLE_H),
            );
            let painter = ui.painter().clone();

            let drag = ui.interact(
                bar,
                egui::Id::new("task-title-drag"),
                Sense::click_and_drag(),
            );
            if drag.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            let logo = Rect::from_center_size(
                Pos2::new(bar.left() + 22.0, bar.center().y),
                Vec2::splat(18.0),
            );
            super::paint_logo(&painter, &app.sys.logo, logo);

            let running = app.running();
            // 还没开始时按当前页面判断：设置阶段 run_is_extract 还没被置上，只看它会
            // 把解压的任务窗口写成「压缩任务」
            let action = if app.task.run_is_verify {
                "校验"
            } else if app.task.run_is_extract || (app.taskwin.setup && app.ui.page == Page::Extract) {
                "解压"
            } else {
                "压缩"
            };
            // 标题带百分比：任务栏缩略图 / Alt+Tab 上扫一眼就知道到哪了
            let pct = app
                .task
                .prog
                .as_ref()
                .map(|pr| (pr.ratio().clamp(0.0, 1.0) * 100.0).round() as u32)
                .unwrap_or(0);
            let sub = if running {
                format!("进行中 {pct}%")
            } else if app.taskwin.setup {
                "等待开始".to_string()
            } else {
                "已结束".to_string()
            };
            set_native_title(app, ctx, &format!("{action}任务 · {sub}"));
            painter.text(
                Pos2::new(bar.left() + 38.0, bar.center().y),
                Align2::LEFT_CENTER,
                format!("{action}任务 · {sub}"),
                theme::semibold(12.5),
                p.text2,
            );

            // 只给关闭键：这是个对话框，最小化/最大化没有意义
            let r = Rect::from_min_size(
                Pos2::new(bar.right() - 46.0, bar.top()),
                Vec2::new(46.0, TITLE_H),
            );
            if super::window_button(ui, p, r, Ic::Close, true, "task-close") {
                close_window(app);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }

            // 顶部一条分割线，和主窗标题栏的处理一致
            painter.line_segment(
                [
                    Pos2::new(bar.left(), bar.bottom() - 0.5),
                    Pos2::new(bar.right(), bar.bottom() - 0.5),
                ],
                Stroke::new(1.0, p.divider),
            );
        });
}

/// 系统标题栏 / 任务栏上的标题跟着进度走。文字没变就不下发，别每帧都动窗口。
///
/// 认领到 HWND 之前不能动标题：`winfx::find_window` 靠 [`TITLE`] 找这扇窗。
fn set_native_title(app: &App, ctx: &egui::Context, text: &str) {
    let Some(hwnd) = app.taskwin.hwnd else {
        return;
    };
    let key = egui::Id::new("task-native-title");
    if ctx.data(|d| d.get_temp::<String>(key)).as_deref() == Some(text) {
        return;
    }
    // 直接 SetWindowTextW：走 ViewportCommand::Title 会让 winit 重走一遍窗口属性，
    // 无边框样式有机会被写回来（系统标题栏「返祖」）。
    winfx::set_text(hwnd, text);
    ctx.data_mut(|d| d.insert_temp(key, text.to_string()));
}

// ---------------------------------------------------------------------------
// 头部：总进度
// ---------------------------------------------------------------------------
//
// 这一页不用 `ui.label` 排版：文字行的高度取自字体度量，行距又叠着主题的
// 全局 `item_spacing`（主界面的按钮、开关还要用它），叠在一起行距忽大忽小。
// 进度页的每一行都由这里定高，和准备页、主界面一样是「算出来的版式」。

/// 定高的一整行：行高由这里定
fn row_rect(ui: &mut egui::Ui, h: f32) -> Rect {
    let w = ui.available_width();
    ui.allocate_exact_size(Vec2::new(w, h), Sense::hover()).0
}

/// 在 `r` 这一行里放一段文字：水平按 `align`，垂直居中，超宽省略
fn put(ui: &egui::Ui, r: Rect, align: Align2, text: &str, font: egui::FontId, color: Color32) {
    let shown = widgets::ellipsize(ui, text, &font, r.width());
    ui.painter()
        .text(Pos2::new(if align == Align2::RIGHT_CENTER { r.right() } else { r.left() }, r.center().y), align, shown, font, color);
}

/// 同一行左右各一段：右段优先占宽，左段只用剩下的空间。
///
/// `put` 左右两段都按整行宽度截断，窗口缩窄后两边会从中间压到一起；
/// 任务窗口最小 460 宽，哈希那种长串一定会撞上左边的标签。
fn put_pair(
    ui: &egui::Ui,
    r: Rect,
    left: (&str, egui::FontId, Color32),
    right: (&str, egui::FontId, Color32),
) {
    let rw = ui
        .fonts(|f| f.layout_no_wrap(right.0.to_owned(), right.1.clone(), Color32::WHITE))
        .size()
        .x;
    let room = (r.width() - rw - 12.0).max(48.0);
    let shown = widgets::ellipsize(ui, left.0, &left.1, room);
    let painter = ui.painter();
    painter.text(
        Pos2::new(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        shown,
        left.1,
        left.2,
    );
    painter.text(
        Pos2::new(r.right(), r.center().y),
        Align2::RIGHT_CENTER,
        right.0,
        right.1,
        right.2,
    );
}

fn head(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    let Some(pr) = app.task.prog.clone() else {
        // 还没跑过任务：给一行说明，别留白板
        let r = row_rect(ui, 24.0);
        put(ui, r, Align2::LEFT_CENTER, "暂无任务", theme::semibold(15.0), p.text2);
        return;
    };
    let running = app.running();
    let (failed, cancelled) = match &app.taskwin.err {
        Some((_, true)) => (true, false),
        Some((_, false)) => (false, true),
        None => (false, false),
    };
    let ratio = if running { pr.ratio() } else { 1.0 };

    // 状态词 + 大号百分比，同一行两端对齐
    let (word, color) = if running {
        (pr.phase(), p.text)
    } else if failed {
        ("任务失败".to_string(), p.err)
    } else if cancelled {
        ("已取消".to_string(), p.warn)
    } else {
        ("全部完成".to_string(), p.text)
    };
    let pct_color = if failed {
        p.err
    } else if cancelled {
        p.warn
    } else {
        p.accent
    };
    let r = row_rect(ui, 36.0);
    put_pair(
        ui,
        r,
        (&word, theme::semibold(17.0), color),
        (
            &format!("{:.0}%", ratio * 100.0),
            theme::mono(24.0),
            pct_color,
        ),
    );
    ui.add_space(10.0);

    // 主进度条：9px，圆头。完成后整条变绿，比停在全蓝更像「结束了」
    let h = 9.0;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter().clone();
    let shown = widgets::anim_f32(
        ui.ctx(),
        egui::Id::new("task-ratio"),
        ratio.clamp(0.0, 1.0),
        0.16,
    );
    let radius = CornerRadius::same((h / 2.0) as u8);
    painter.rect_filled(rect, radius, p.divider);
    if shown > 0.001 {
        let fw = (rect.width() * shown).max(h);
        let bar = Rect::from_min_size(rect.min, Vec2::new(fw, h));
        let fill = if failed {
            p.err
        } else if cancelled {
            p.warn
        } else if running {
            p.accent
        } else {
            p.ok
        };
        painter.rect_filled(bar, radius, fill);
        if running && shown < 0.999 {
            // 高光扫过：告诉用户「还在动」，而不是卡住了。
            // 进度线程 80ms 才刷一次，这里自己按 33ms 催，扫过才顺
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
            let phase = (ui.input(|i| i.time) as f32 * 0.6).fract();
            let band = fw * 0.26;
            let x = bar.left() - band + (fw + band) * phase;
            painter.with_clip_rect(bar).rect_filled(
                Rect::from_min_max(Pos2::new(x, bar.top()), Pos2::new(x + band, bar.bottom())),
                radius,
                Color32::from_white_alpha(36),
            );
        }
    }
    ui.add_space(14.0);

    // 元信息一行：左「已处理 / 总量 · 文件数」，右「速度 · 剩余时间」或收尾时的
    // 「原始 → 输出 · 耗时」。全用等宽字体，数字才对得齐
    let (done, total) = (pr.done(), pr.total());
    let elapsed = pr.elapsed();
    let mut left = if app.task.run_is_verify {
        if running {
            "正在校验归档…".to_string()
        } else if let Some(s) = &app.task.last {
            format!(
                "校验通过　·　{} 个文件　·　{}",
                s.files,
                widgets::human_bytes(s.in_bytes)
            )
        } else {
            String::new()
        }
    } else {
        format!(
            "{} / {}",
            widgets::human_bytes(done),
            if total > 0 {
                widgets::human_bytes(total)
            } else {
                "—".into()
            }
        )
    };
    if !app.task.run_is_verify {
        let (fd, ft) = pr.files();
        if ft > 0 {
            left.push_str(&format!("　·　{fd}/{ft} 文件"));
        }
    }
    let mut right = String::new();
    if running {
        right = format!("{}/s", widgets::human_bytes(pr.speed() as u64));
        if let Some(eta) = pr.eta() {
            right.push_str(&format!("　·　剩余 {}", widgets::human_time(eta)));
        }
    } else if app.task.run_is_verify {
        if let Some(s) = &app.task.last {
            right = format!("耗时 {:.1}s", s.seconds);
        }
    } else if let Some(s) = &app.task.last {
        right = format!(
            "{} → {}　·　耗时 {:.1}s",
            widgets::human_bytes(s.in_bytes),
            widgets::human_bytes(s.out_bytes),
            s.seconds
        );
    }
    if right.is_empty() {
        right = format!("已用 {}", widgets::human_time(elapsed));
    }
    let r = row_rect(ui, 18.0);
    put_pair(
        ui,
        r,
        (&left, theme::mono(11.5), p.text3),
        (
            &right,
            theme::mono(11.5),
            if running { p.accent } else { p.text3 },
        ),
    );

    // 当前文件：运行中才有，做完就撤掉，不留一行 0%
    if !running {
        return;
    }
    let Some((name, start, size)) = pr.current() else {
        return;
    };
    let got = pr.done().saturating_sub(start).min(size.max(1));
    let fr = if size > 0 {
        got as f32 / size as f32
    } else {
        0.0
    };
    ui.add_space(12.0);
    let r = row_rect(ui, 18.0);
    put_pair(
        ui,
        r,
        ("当前文件", theme::ui(11.0), p.text3),
        (
            &format!("{} / {}", widgets::human_bytes(got), widgets::human_bytes(size)),
            theme::mono(10.5),
            p.text3,
        ),
    );
    let r = row_rect(ui, 20.0);
    put(ui, r, Align2::LEFT_CENTER, &name, theme::ui(12.5), p.text2);
    ui.add_space(6.0);
    widgets::progress_bar_ex(ui, p, fr, 4.0, fr < 0.999);
}

// ---------------------------------------------------------------------------
// 错误横幅
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 错误横幅
// ---------------------------------------------------------------------------

fn hash_rows(app: &App, ui: &mut egui::Ui, p: &Pal) {
    let Some(list) = app.task.last.as_ref().and_then(|s| s.hashes.as_ref()) else {
        return;
    };
    ui.add_space(10.0);
    for (label, value) in list {
        let r = row_rect(ui, 20.0);
        put_pair(
            ui,
            r,
            (label, theme::mono(10.5), p.text3),
            (value, theme::mono(10.0), p.text2),
        );
    }
    let r = row_rect(ui, 18.0);
    put(
        ui,
        r,
        Align2::LEFT_CENTER,
        "哈希按所选归档文件计算；分卷归档即当前这一卷",
        theme::ui(10.5),
        p.text3,
    );
    ui.add_space(6.0);
}

fn alert(ui: &mut egui::Ui, p: &Pal, msg: &str, hard: bool) {    let text = msg.trim();
    let color = if hard { p.err } else { p.warn };
    let font = theme::ui(12.0);
    let w = ui.available_width();
    let galley = ui.fonts(|f| f.layout(text.to_owned(), font.clone(), color, w - 44.0));
    let h = galley.size().y + 22.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(10), theme::alpha(color, 20));
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, theme::alpha(color, 70)),
        StrokeKind::Inside,
    );
    widgets::icon(
        &painter,
        Pos2::new(rect.left() + 18.0, rect.center().y),
        15.0,
        Ic::Warn,
        color,
        2.1,
        p.card,
    );
    painter.galley(
        Pos2::new(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

// ---------------------------------------------------------------------------
// 文件状态列表
// ---------------------------------------------------------------------------

fn list(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    // 行快照按版本号缓存：版本没变就不重拷；之后一律借用，不再每帧克隆整张表
    let mut ver = app
        .taskwin
        .rows
        .as_ref()
        .map(|(v, _)| *v)
        .unwrap_or(0);
    let changed = app
        .task
        .prog
        .as_ref()
        .and_then(|pr| pr.rows_if_changed(&mut ver));
    if let Some(rows) = changed {
        app.taskwin.rows = Some((ver, rows));
    }
    let (fails, active, total) = {
        let rows: &[Row] = app
            .taskwin
            .rows
            .as_ref()
            .map(|(_, r)| r.as_slice())
            .unwrap_or(&[]);
        (
            rows.iter().filter(|r| r.state == RowState::Failed).count(),
            rows.iter().filter(|r| r.state == RowState::Active).count(),
            rows.len(),
        )
    };
    let mut only_err = app.taskwin.only_err;

    // 段标题：标题 + 分割线 + 右侧说明，与准备页 / 主界面的段标题同一款式。
    // 右侧先摆（「只看失败」筛选 + 说明文字），量出占了多宽，分割线才画到它前面。
    // 起点取光标而不是 min_rect：后者是这一页已排内容的顶（页头那里）
    let w = ui.available_width();
    let top = ui.cursor().top();
    let mut right_w = 0.0;
    ui.allocate_ui_with_layout(
        Vec2::new(w, 24.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if fails > 0 {
                let on = only_err;
                let label = format!("只看失败 {fails}");
                let color = if on { p.err } else { p.text3 };
                if widgets::chip_button(ui, p, &label, color, on).clicked() {
                    only_err = !only_err;
                }
            }
            let note = if active > 0 {
                format!("{active} 个进行中")
            } else if total == 0 {
                String::new()
            } else {
                format!("{total} 项")
            };
            if !note.is_empty() {
                ui.label(
                    egui::RichText::new(note)
                        .font(theme::ui(11.5))
                        .color(p.text3),
                );
            }
            right_w = ui.min_rect().width();
        },
    );
    sec_head(
        &ui.painter().clone(),
        p,
        Rect::from_min_size(Pos2::new(ui.min_rect().left(), top), Vec2::new(w, 24.0)),
        "文件状态",
        right_w,
    );

    app.taskwin.only_err = only_err;
    let only = only_err && fails > 0;
    let running = app.running();
    let rows: &[Row] = app
        .taskwin
        .rows
        .as_ref()
        .map(|(_, r)| r.as_slice())
        .unwrap_or(&[]);

    // 文件表：吃掉这一页剩下的高度。卡片自带上下 6 的内边距，卡底与底栏之间留 8
    ui.add_space(8.0);
    let height = (ui.available_height() - 8.0).max(72.0);
    egui::Frame::new()
        .fill(p.surface)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_height((height - 12.0).max(48.0));
            let view = ui.available_rect_before_wrap();
            let vis: Vec<&Row> = rows
                .iter()
                .filter(|r| !only || r.state == RowState::Failed)
                .collect();
            let content = (vis.len() as f32 * ROW_H + 10.0).max(view.height());
            let sp = crate::layout::scroll_begin(
                ui,
                view,
                content,
                "task-rows",
                crate::layout::scroll_bar_x(view),
            );
            // 运行中默认跟到末尾（用户关心的是「现在到哪了」）；
            // 一旦自己拖过条，就不再抢他的位置
            if sp.acted {
                ui.data_mut(|d| d.insert_temp(ui.id().with("task-rows-follow"), false));
            }
            let mut follow = ui
                .data(|d| d.get_temp::<bool>(ui.id().with("task-rows-follow")).unwrap_or(true));
            if !running {
                follow = true;
                ui.data_mut(|d| d.insert_temp(ui.id().with("task-rows-follow"), true));
            }
            let off = if running && follow { sp.max } else { sp.off };
            // 行宽比视口窄 10：滚动条那条带子落在行外面，鼠标抓得到
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        Pos2::new(view.left(), view.top() - off),
                        Vec2::new(view.width() - 10.0, content),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(view);
            // 筛完一行不剩（空表，或「只看失败」却没有失败行）
            if vis.is_empty() {
                child.add_space(10.0);
                child.label(
                    egui::RichText::new(if only {
                        "没有失败的文件"
                    } else if running {
                        "等待文件清单…"
                    } else {
                        // 任务在列清单之前就失败了（比如选错文件），
                        // 再挂「等待…」会让人以为还在跑
                        "本次任务没有产生文件"
                    })
                    .font(theme::ui(12.0))
                    .color(p.text3),
                );
            }
            let t = ui.input(|i| i.time) as f32;
            for r in &vis {
                row(&mut child, p, r, t);
            }
            crate::layout::scroll_end(ui, sp.at(off), p);
            ui.advance_cursor_after_rect(view);
        });
}

/// 段标题：左侧标题、一条分割线、右侧是调用方已经摆好的控件（宽 `right_w`）。
/// 与准备页的 [`sec_line`] 同一款式，只是按屏幕坐标画
fn sec_head(painter: &egui::Painter, p: &Pal, r: Rect, title: &str, right_w: f32) {
    let tf = theme::ui(12.0);
    painter.text(
        Pos2::new(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        title,
        tf.clone(),
        p.text3,
    );
    let tw = painter
        .layout_no_wrap(title.to_owned(), tf, Color32::WHITE)
        .size()
        .x;
    let from = r.left() + tw + 12.0;
    let to = r.right() - right_w - 12.0;
    if to > from + 20.0 {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(from, r.center().y - 0.5), Pos2::new(to, r.center().y + 0.5)),
            CornerRadius::ZERO,
            p.divider,
        );
    }
}

const ROW_H: f32 = 32.0;

fn row(ui: &mut egui::Ui, p: &Pal, r: &Row, t: f32) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::hover());
    let painter = ui.painter().clone();

    if resp.hovered() {
        // 收缩而不是外扩，否则圆角会被列表裁剪成直角
        painter.rect_filled(
            rect.shrink2(Vec2::new(6.0, 2.0)),
            CornerRadius::same(7),
            p.hover,
        );
    }

    // 左：状态字形
    let cx = Pos2::new(rect.left() + 12.0, rect.center().y);
    match r.state {
        RowState::Done => widgets::icon(&painter, cx, 13.0, Ic::Check, p.ok, 2.2, p.surface),
        RowState::Failed => widgets::icon(&painter, cx, 13.0, Ic::Warn, p.err, 2.1, p.surface),
        RowState::Active => spinner(&painter, cx, t, p.accent),
        RowState::Skipped => {
            painter.line_segment(
                [
                    Pos2::new(cx.x - 4.0, cx.y),
                    Pos2::new(cx.x + 4.0, cx.y),
                ],
                Stroke::new(2.0, p.text3),
            );
        }
        RowState::Queued => widgets::icon(&painter, cx, 12.0, Ic::File, p.text3, 1.9, p.surface),
    }

    // 右：大小
    let size = if r.size > 0 && !r.state.finished() {
        widgets::human_bytes(r.size)
    } else if r.size > 0 {
        widgets::human_bytes(r.size)
    } else {
        String::new()
    };
    let mut right_w = 0.0;
    if !size.is_empty() {
        let galley = ui.fonts(|f| {
            f.layout_no_wrap(size.clone(), theme::mono(10.5), p.text3)
        });
        right_w = galley.size().x + 10.0;
        painter.galley(
            Pos2::new(rect.right() - galley.size().x - 8.0, rect.center().y - galley.size().y / 2.0),
            galley,
            p.text3,
        );
    }

    // 中：文件名（失败时把原因缀在后面）
    let name_w = rect.width() - 26.0 - right_w;
    let (text, color) = match r.state {
        RowState::Failed => (format!("{}　{}", r.name, r.note), p.err),
        RowState::Skipped => (
            if r.note.is_empty() {
                r.name.clone()
            } else {
                format!("{}　{}", r.name, r.note)
            },
            p.text3,
        ),
        RowState::Queued => (r.name.clone(), p.text3),
        _ => (r.name.clone(), p.text2),
    };
    let font = theme::ui(12.0);
    let shown = widgets::ellipsize(ui, &text, &font, name_w.max(40.0));
    painter.text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        color,
    );
    if resp.hovered() {
        resp.on_hover_text(&text);
    }
}

/// 进行中：一段 270° 的弧在转。比马赛克式跳动更安静，也不会每帧重布局。
fn spinner(painter: &egui::Painter, center: Pos2, t: f32, color: Color32) {
    let r = 5.5;
    let a0 = t * 3.4;
    let n = 18;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (i as f32 / n as f32) * std::f32::consts::TAU * 0.72;
            Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(2.0, color)));
}

// ---------------------------------------------------------------------------
// 底栏
// ---------------------------------------------------------------------------

fn footer(app: &mut App, ctx: &egui::Context, p: &Pal) {
    egui::TopBottomPanel::bottom("task-foot")
        .exact_height(FOOT_H)
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(egui::Margin {
                    left: PAD as i8,
                    right: PAD as i8,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let top = ui.min_rect().top();
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(ui.min_rect().left(), top),
                    Vec2::new(ui.available_width(), 1.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
            // 内容在底栏里垂直居中
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), FOOT_H - 1.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                        let running = app.running();
                        let setup = app.taskwin.setup;
                        // 左：已用时间 / 结果摘要 / 准备页的产出说明。
                    // 分三档：完整版 → 短版 → 不画。按钮是右对齐的，给摘要的宽度必须
                    // 按按钮的实际占宽算，否则窗口一窄就压到按钮下面
                    let (full, short, color): (String, Option<String>, Color32) =
                        match (&app.task.prog, running) {
                            (Some(pr), true) => {
                                let used = widgets::human_time(pr.elapsed());
                                (
                                    format!("已用 {}　·　{} 线程", used, app.opt.threads),
                                    Some(format!("已用 {used}")),
                                    p.text3,
                                )
                            }
                            _ if setup => {
                                let (t, c) = setup_foot(app);
                                (t, None, c)
                            }
                            _ => match app.task.last.as_ref() {
                                Some(s) => (
                                    format!("共 {} 个文件　·　耗时 {:.1}s", s.files, s.seconds),
                                    Some(format!("{} 个文件 · {:.1}s", s.files, s.seconds)),
                                    p.text3,
                                ),
                                None => (String::new(), None, p.text3),
                            },
                        };
                    // 先把右侧按钮摆好，量出最左那颗落在哪里；左边的说明再按剩下的宽度省略。
                    // 以前给按钮留死 240，四颗按钮时（打开归档 / 打开文件夹 / 校验 / 关闭）
                    // 实际占得更宽，窗口一缩窄，文字就压到按钮底下。
                    let row = ui.min_rect();
                    let mut btn_left = f32::INFINITY;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if setup {
                            // 准备页：主键「开始」贴右，「取消」在它左边（取消 = 不做了，关窗退出）
                            let en = !app.busy() && app.start_blocker().is_none();
                            let b = widgets::button(ui, p, "开始", Some(Ic::Play), true, en, 32.0);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() && en {
                                app.start(ui.ctx());
                            }
                            if let Some(why) = app.start_blocker() {
                                b.on_hover_text(why);
                            }
                            let b = widgets::button(ui, p, "取消", None, false, true, 32.0);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() {
                                close_window(app);
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        } else if running {
                            let b = widgets::button(ui, p, "取消", None, false, true, 32.0);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() {
                                if let Some(j) = &app.task.job {
                                    j.cancel();
                                }
                                if let Some(pr) = &app.task.prog {
                                    pr.set_phase("正在取消…");
                                }
                            }
                        } else {
                            // 本次任务真正产出的归档：压缩任务看输出文件，解压/校验看来源
                            let open_arc = if app.task.last_ok {
                                if app.task.run_is_extract || app.task.run_is_verify {
                                    app.task.src.clone().filter(|p| p.exists())
                                } else {
                                    let p = app.resolve_out().join(app.out_file_name());
                                    p.exists().then_some(p)
                                }
                            } else {
                                None
                            };
                            let b = widgets::button(ui, p, "关闭", None, false, true, 32.0);
                            btn_left = btn_left.min(b.rect.left());
                            if b.clicked() {
                                close_window(app);
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            // 解压成功后可以直接对原归档做完整性校验
                            if app.task.last_ok && app.task.run_is_extract {
                                if let Some(src) = app.task.src.clone() {
                                    let b = widgets::button(ui, p, "校验", Some(Ic::Check), false, true, 32.0);
                                    btn_left = btn_left.min(b.rect.left());
                                    if b.clicked() {
                                        app.start_verify(src);
                                    }
                                }
                            }
                            // 只在本次任务正常结束时才有「它解出来的那个目录」可开；
                            // 失败或取消后 last 留的是上一次的结果，不能指过去
                            if app.task.last_ok
                                && app.task.last.is_some()
                                && !app.task.run_is_verify
                            {
                                let b = widgets::button(
                                    ui,
                                    p,
                                    "打开文件夹",
                                    Some(Ic::Folder),
                                    false,
                                    true,
                                    32.0,
                                );
                                btn_left = btn_left.min(b.rect.left());
                                if b.clicked() {
                                    sysdlg::reveal_dir(&app.open_target());
                                }
                            }
                            // 任务做完直接进操作窗口：不用回主界面再从右键里找
                            if let Some(arc) = open_arc {
                                let b = widgets::button(
                                    ui,
                                    p,
                                    "打开归档",
                                    Some(Ic::Archive),
                                    true,
                                    true,
                                    32.0,
                                );
                                btn_left = btn_left.min(b.rect.left());
                                if b.clicked() {
                                    super::previewwin::open(app, arc);
                                }
                            }
                        }
                    });
                    if !full.is_empty() {
                        let room = btn_left - 12.0 - row.left();
                        let f = theme::mono(11.0);
                        let fits = |s: &str| {
                            ui.fonts(|fo| {
                                fo.layout_no_wrap(s.to_owned(), f.clone(), Color32::WHITE)
                                    .size()
                                    .x
                            }) <= room
                        };
                        let text = if room >= 24.0 && fits(&full) {
                            Some(full.clone())
                        } else if room >= 24.0 {
                            short.filter(|s| fits(s))
                        } else {
                            None
                        };
                        if let Some(t) = text {
                            ui.painter().text(
                                Pos2::new(row.left(), row.center().y),
                                Align2::LEFT_CENTER,
                                t,
                                f,
                                color,
                            );
                        }
                    }
            });
        });
}
