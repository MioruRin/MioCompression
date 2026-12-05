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

    // ---- 构建信息 ----
    let mut y3 = f3 + TAIL_DY + 24.0;
    sk.sec(y3, "构建信息", None);
    y3 += 12.0;
    let b1 = y3 + 22.0;
    sk.card_auto(0.0, y3, DW, b1);
    for (i, t) in [
        "界面 egui 0.31",
        "引擎 zstd / brotli / xz / bzip2 / lz4 / snappy",
        "校验 BLAKE3 + CRC32",
    ]
    .iter()
    .enumerate()
    {
        let x = PAD_X + i as f32 * 246.0;
        sk.text(x, b1, Align2::LEFT_CENTER, *t, theme::ui(11.5), p.text3);
    }
    sk.text(DW - PAD_X, b1, Align2::RIGHT_CENTER, "© 2026 Mio", theme::ui(11.5), p.text3);

    b1 + TAIL_DY
}
