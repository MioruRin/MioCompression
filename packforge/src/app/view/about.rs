//! 关于页

use super::*;

pub(super) fn about(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("关于", "版本信息、格式支持范围，以及它为什么这么快。");

    // ---- 品牌卡：logo 与文本块同高居中 ----
    let y = 62.0;
    let t1 = y + 28.0;
    let ver = t1 + 24.0;
    let body = ver + 24.0;
    let body2 = body + LINE;
    sk.card_auto(0.0, y, DW, body2);
    let logo = Rect::from_min_size(
        Pos2::new(sk.x(PAD_X + 4.0), sk.y(y + 30.0)),
        Vec2::splat(64.0),
    );
    paint_logo(&sk.painter(), &app.sys.logo, logo);
    sk.text(104.0, t1, Align2::LEFT_CENTER, "MioCompression · 压缩工坊", theme::semibold(18.0), p.text);
    sk.text(104.0, ver, Align2::LEFT_CENTER, format!("版本 {} · Rust 2021 构建 · 仅支持 Windows 10/11 x64", env!("CARGO_PKG_VERSION")), theme::ui(11.5), p.text3);
    sk.text(104.0, body, Align2::LEFT_CENTER, "一款以「吃满现代硬件」为设计目标的压缩工具。核心思路是把压缩任务切分成可并行的小块，", theme::ui(12.5), p.text2);
    sk.text(104.0, body2, Align2::LEFT_CENTER, "让单线程编码器也能用上全部核心；同时对校验、内存拷贝、指令集选择做了针对性优化。", theme::ui(12.5), p.text2);

    // ---- 支持的格式 ----
    let mut y2 = body2 + TAIL_DY + 24.0;
    sk.sec(y2, "支持的格式", None);
    y2 += 12.0;
    let f1 = y2 + 22.0;
    let f3 = f1 + 2.0 * 34.0;
    sk.card_auto(0.0, y2, DW, f3);
    for (i, (k, v)) in [
        ("压缩输出", "17 种：.csa（自研并行容器）· .zip · .tar / .tar.zst / .tar.gz / .tar.xz / .tar.bz2 / .tar.lz4 / .tar.br / .tar.sz · 单文件流 .zst / .gz / .xz / .bz2 / .lz4 / .br / .sz"),
        ("解压识别", ".csa .zip .rar .tar .tar.* .gz .xz .bz2 .zst .lz4 .br（含 RAR4/RAR5 固实包、加密 ZIP / RAR；按魔数识别，改扩展名也能解）"),
        ("完整性", "分块 CRC32（硬件加速）+ 整文件 BLAKE3（可关闭）"),
    ]
    .iter()
    .enumerate()
    {
        let yy = f1 + i as f32 * 34.0;
        sk.text(PAD_X + 2.0, yy, Align2::LEFT_CENTER, *k, theme::ui(12.0), p.text3);
        sk.text(112.0, yy, Align2::LEFT_CENTER, *v, theme::ui(11.5), p.text2);
    }

    // ---- 更新与反馈 ----
    //
    // 检查更新走系统 WinHTTP（见 `update.rs`）：点一下才发请求，不自动查——
    // 一个压缩工具在后台偷偷联网，比「没提示新版本」更让人不舒服。
    let y4 = f3 + TAIL_DY + 24.0;
    let t4 = y4 + TITLE_DY;
    let a1 = t4 + 24.0;          // 作者行
    let a2 = a1 + LINE;          // 仓库行
    let bcy = a2 + GAP + 16.0;   // 按钮行中心
    sk.card_auto(0.0, y4, DW, bcy);
    sk.text(PAD_X, t4, Align2::LEFT_CENTER, "更新与反馈", theme::semibold(13.0), p.text);

    sk.text(PAD_X + 2.0, a1, Align2::LEFT_CENTER, "作者", theme::ui(12.0), p.text3);
    sk.text(112.0, a1, Align2::LEFT_CENTER, "MioruRin", theme::ui(11.5), p.text2);
    sk.text(PAD_X + 2.0, a2, Align2::LEFT_CENTER, "仓库", theme::ui(12.0), p.text3);
    link(sk, 112.0, a2, "github.com/MioruRin/MioCompression", crate::update::REPO_URL);

    let busy = matches!(app.ui.update, crate::update::State::Checking);
    let label = if busy { "检查中…" } else { "检查更新" };
    let w1 = sk.btn_w(label, false, Btn::Ghost);
    let r_check = sk.button(sk.rect(PAD_X, bcy - 16.0, w1, 32.0), label, None, Btn::Ghost);
    if r_check.clicked() && !busy {
        app.start_update(sk.ui.ctx());
    }
    if busy {
        r_check.on_hover_text("正在向 GitHub 询问最新版本…");
    }
    let w2 = sk.btn_w("打开仓库", false, Btn::Ghost);
    let bx2 = PAD_X + w1 + 8.0;
    if sk
        .button(sk.rect(bx2, bcy - 16.0, w2, 32.0), "打开仓库", None, Btn::Ghost)
        .clicked()
    {
        crate::update::open_url(crate::update::REPO_URL);
    }

    // 结果贴在按钮行右侧：有新版本时整段可点，直接去 Release 页
    let (txt, col) = match &app.ui.update {
        crate::update::State::Idle => (format!("当前 v{}", env!("CARGO_PKG_VERSION")), p.text3),
        crate::update::State::Checking => ("正在检查…".to_string(), p.text3),
        crate::update::State::Latest => ("已是最新版本".to_string(), p.ok),
        crate::update::State::Newer { tag, .. } => (format!("发现新版本 {tag} · 点击下载"), p.accent),
        crate::update::State::Failed(e) => (format!("检查失败：{e}"), p.warn),
    };
    let f = theme::ui(11.5);
    let room = DW - PAD_X - (bx2 + w2 + 16.0);
    let shown = sk.ellipsis(&txt, &f, sk.w(room.max(10.0)));
    let tw = sk.measure(&shown, &f);
    let lx = DW - PAD_X - tw;
    sk.text(lx, bcy, Align2::LEFT_CENTER, &shown, f, col);
    if let crate::update::State::Newer { url, .. } = &app.ui.update {
        let r = sk.rect(lx, bcy - 9.0, tw, 18.0);
        let resp = sk.ui.interact(r, sk.ui.id().with("about-update"), Sense::click());
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            crate::update::open_url(url);
        }
        // 下划线：告诉用户「这行能点」
        sk.painter().hline(
            sk.x(lx)..=sk.x(DW - PAD_X),
            sk.y(bcy) + 9.0,
            Stroke::new(1.0, col),
        );
    }

    // ---- 构建信息 ----
    let mut y3 = bcy + TAIL_DY + 24.0;
    sk.sec(y3, "构建信息", None);
    y3 += 12.0;
    let b1y = y3 + 22.0;
    sk.card_auto(0.0, y3, DW, b1y);
    for (i, t) in [
        "界面 egui 0.31",
        "引擎 zstd / brotli / xz / bzip2 / lz4 / snappy",
        "校验 BLAKE3 + CRC32",
    ]
    .iter()
    .enumerate()
    {
        let x = PAD_X + i as f32 * 246.0;
        sk.text(x, b1y, Align2::LEFT_CENTER, *t, theme::ui(11.5), p.text3);
    }
    sk.text(DW - PAD_X, b1y, Align2::RIGHT_CENTER, "© 2026 MioruRin", theme::ui(11.5), p.text3);

    b1y + TAIL_DY
}

/// 一行可点击的链接文字：悬停变强调色 + 下划线常驻，点了交给系统浏览器。
fn link(sk: &Sk, x: f32, cy: f32, label: &str, url: &str) {
    let f = theme::ui(11.5);
    let w = sk.measure(label, &f);
    let r = sk.rect(x, cy - 9.0, w, 18.0);
    let resp = sk.ui.interact(r, sk.ui.id().with(("link", url)), Sense::click());
    let col = if resp.hovered() {
        sk.pal.accent
    } else {
        theme::mix(sk.pal.text2, sk.pal.accent, 0.55)
    };
    sk.text(x, cy, Align2::LEFT_CENTER, label, f, col);
    sk.painter()
        .hline(sk.x(x)..=sk.x(x + w), sk.y(cy) + 9.0, Stroke::new(1.0, col));
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        crate::update::open_url(url);
    }
}
