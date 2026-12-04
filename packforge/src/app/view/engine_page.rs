//! 引擎页

use super::*;

pub(super) fn engine_page(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("引擎与硬件", "这台机器实际能跑多快，取决于下面这些数字。");

    // ---- 处理器 ----
    let y = 62.0;
    let t1 = y + TITLE_DY;
    let model = t1 + 24.0;
    let num = model + 36.0;
    let lbl = num + 20.0;
    let isa = lbl + 34.0;
    sk.card_auto(0.0, y, 612.0, isa);
    sk.text(PAD_X, t1, Align2::LEFT_CENTER, "处理器", theme::semibold(13.0), p.text);
    // 胶囊与标题共用一条中线，左缘跟在标题宽度后面
    let tw = sk.measure("处理器", &theme::semibold(13.0));
    let chip = app.sys.hw.accel_summary();
    chip_pill(sk, PAD_X + tw + 12.0, t1, &chip, p.accent, theme::alpha(p.accent, 30));
    sk.text_clip(PAD_X, model, 576.0, &app.sys.hw.model, theme::ui(11.5), p.text3);

    let ram = app.sys.ram_gb
        .map(|g| format!("{g:.0}"))
        .unwrap_or_else(|| "—".into());
    let os_short = {
        let n = app.sys.os_label.chars().count();
        if n > 12 {
            format!("{}…", app.sys.os_label.chars().take(12).collect::<String>())
        } else {
            app.sys.os_label.clone()
        }
    };
    let specs = [
        (format!("{}", app.sys.hw.physical), "物理核心", Ic::Cpu),
        (format!("{}", app.sys.hw.logical), "逻辑处理器", Ic::Layers),
        (ram, "物理内存 GB", Ic::Drive),
        (os_short, "操作系统", Ic::Desktop),
    ];
    for (i, (v, k, ic)) in specs.iter().enumerate() {
        let x = PAD_X + i as f32 * 146.0;
        let f = if i == 3 {
            theme::semibold(13.0)
        } else {
            theme::semibold(18.0)
        };
        sk.text_clip(x, num, 136.0, v, f, p.text);
        // 标签行左侧一个 13 号图标，四个标签统一从 x+18 起排
        sk.icon(x + 7.0, lbl, 13.0, *ic, p.text3, 1.6, p.card);
        sk.text(x + 20.0, lbl, Align2::LEFT_CENTER, *k, theme::ui(11.5), p.text3);
    }
    sk.text(PAD_X, isa, Align2::LEFT_CENTER, "指令集", theme::ui(11.5), p.text3);
    let mut cx = PAD_X + sk.measure("指令集", &theme::ui(11.5)) + 12.0;
    for isa_name in ["AVX2", "AVX-512", "SHA-NI", "BMI2", "AES-NI"] {
        let w = chip_pill(sk, cx, isa, isa_name, p.accent, theme::alpha(p.accent, 30));
        cx += w + 6.0;
    }

    // ---- 硬件加速 ----
    let y2 = isa + TAIL_DY + 16.0;
    let t2 = y2 + TITLE_DY;
    let r1 = t2 + 38.0;
    let r2 = r1 + 34.0;
    sk.card_auto(0.0, y2, 612.0, r2);
    sk.text(PAD_X, t2, Align2::LEFT_CENTER, "硬件加速", theme::semibold(13.0), p.text);
    let tw = sk.measure("硬件加速", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t2, "运行时探测", p.text3, p.card_alt);
    sk.hair(PAD_X, t2 + 20.0, 576.0);
    for (i, (k, v, tag, ok)) in [
        ("BLAKE3 校验", "AVX-512 向量化 + rayon 分片", "生效", true),
        ("解码派发", "多后端并行", &format!("{} 线程", app.opt.threads), true),
    ]
    .iter()
    .enumerate()
    {
        let yy = if i == 0 { r1 } else { r2 };
        sk.text(PAD_X, yy, Align2::LEFT_CENTER, *k, theme::ui(12.0), p.text2);
        sk.text(168.0, yy, Align2::LEFT_CENTER, *v, theme::mono(11.5), p.text3);
        let (c, bg) = if *ok { (p.ok, theme::alpha(p.ok, 30)) } else { (p.text3, p.card_alt) };
        let w = sk.measure(tag, &theme::ui(11.0)) + 16.0;
        chip_pill(sk, 594.0 - w, yy, tag, c, bg);
    }

    // ---- 默认参数 ----
    let y3 = r2 + TAIL_DY + 16.0;
    let t3 = y3 + TITLE_DY;
    let p1 = t3 + 42.0;
    let p3 = p1 + 62.0;
    sk.card_auto(0.0, y3, 612.0, p3);
    sk.text(PAD_X, t3, Align2::LEFT_CENTER, "默认参数", theme::semibold(13.0), p.text);
    let tw = sk.measure("默认参数", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t3, "每次任务可在压缩页调整", p.text3, p.card_alt);
    for (i, (k, v, rt, col)) in [
        ("线程", "物理核心数 · 自动", app.opt.threads.to_string(), p.text2),
        ("分块大小", "吞吐与内存的平衡点", format!("{} MB", app.opt.block_mb), p.text2),
        ("BLAKE3 校验", "压缩完成后校验一遍", if app.opt.verify { "开".into() } else { "关".into() }, if app.opt.verify { p.ok } else { p.text3 }),
    ]
    .iter()
    .enumerate()
    {
        let yy = p1 + i as f32 * 31.0;
        if i < 2 {
            sk.hair(PAD_X, yy + 15.0, 576.0);
        }
        sk.text(PAD_X, yy, Align2::LEFT_CENTER, *k, theme::ui(12.0), p.text2);
        sk.text(150.0, yy, Align2::LEFT_CENTER, *v, theme::mono(11.5), p.text3);
        sk.text(594.0, yy, Align2::RIGHT_CENTER, rt.as_str(), theme::mono(11.5), *col);
    }

    // ---- 算法与后端 ----
    let rx = 628.0;
    let t4 = 62.0 + TITLE_DY;
    let sub4 = t4 + 24.0;
    let h1 = sub4 + 24.0;
    let h8 = h1 + 7.0 * 34.0;
    sk.card_auto(rx, 62.0, 372.0, h8);
    sk.text(rx + PAD_X, t4, Align2::LEFT_CENTER, "算法与后端", theme::semibold(13.0), p.text);
    // 表头：一格一个标签，x 与下面每行的列坐标完全一致；不再是串成一句的说明
    let hf = theme::ui(10.5);
    for (x, t) in [
        (116.0, "等级"),
        (158.0, "实现库"),
        (230.0, "线程"),
        (266.0, "速度"),
        (308.0, "压缩率"),
    ] {
        sk.text(rx + x, sub4, Align2::LEFT_CENTER, t, hf.clone(), p.text3);
    }
    let algos = crate::engine::algo::Algo::ALL;
    let rows: Vec<(&str, String, &str, &str, f32, f32)> = algos
        .iter()
        .map(|a| {
            let (lo, hi) = a.level_range();
            let lv = if lo == hi {
                "—".to_string()
            } else {
                format!("{lo}–{hi}")
            };
            (
                a.label(),
                lv,
                a.backend(),
                if a.native_mt() { "原生" } else { "—" },
                a.speed() as f32 * 20.0,
                a.ratio() as f32 * 20.0,
            )
        })
        .collect();
    for (i, (n, lv, be, mt, sp, ra)) in rows.iter().enumerate() {
        let yy = h1 + i as f32 * 34.0;
        if i < 7 {
            sk.hair(rx + PAD_X, yy + 17.0, 336.0);
        }
        sk.text(rx + PAD_X, yy, Align2::LEFT_CENTER, *n, theme::ui(12.0), p.text);
        sk.text(rx + 116.0, yy, Align2::LEFT_CENTER, lv, theme::mono(11.0), p.text3);
        sk.text_clip(rx + 158.0, yy, 66.0, be, theme::ui(11.0), p.text3);
        sk.text(
            rx + 230.0,
            yy,
            Align2::LEFT_CENTER,
            *mt,
            theme::ui(10.5),
            if *mt == "—" { p.text3 } else { p.ok },
        );
        for (k, v) in [(0.0, *sp), (42.0, *ra)] {
            let base = Rect::from_min_size(
                Pos2::new(sk.x(rx + 266.0 + k), sk.y(yy) - 2.0),
                Vec2::new(38.0, 4.0),
            );
            sk.fill(base, 2.0, p.card_alt);
            sk.painter().rect_filled(
                Rect::from_min_size(base.min, Vec2::new(38.0 * v / 100.0, 4.0)),
                CornerRadius::same(2),
                if p.dark {
                    Color32::from_rgb(0x96, 0x9C, 0xAC)
                } else {
                    Color32::from_rgb(0x6A, 0x72, 0x88)
                },
            );
        }
    }

    // ---- 底部三栏 ----
    // 「外观」已经独立成页（更多 → 外观），右列到「算法与后端」为止
    let col_bottom = p3 + TAIL_DY + 16.0;
    let b1 = col_bottom + 22.0;
    let b3 = b1 + 42.0;
    sk.card_auto(0.0, col_bottom, DW, b3);
    for (i, (t, l1, l2)) in [
        ("指令集", "启动时按 CPUID 探测一次；有 AVX-512 时校验走 512 位路径，", "没有则回落到 AVX2 / 标量。"),
        ("线程", "默认取物理核心数；超过核心数时收益递减，", "只在 I/O 等待多的场景有意义。"),
        ("分块", "块越大压缩率越高、并行粒度越粗；", "4 MB 是吞吐与内存占用的平衡点。"),
    ]
    .iter()
    .enumerate()
    {
        let x = PAD_X + i as f32 * 326.0;
        sk.text(x, b1, Align2::LEFT_CENTER, *t, theme::ui(12.0), p.text2);
        sk.text(x, b1 + 22.0, Align2::LEFT_CENTER, *l1, theme::ui(11.0), p.text3);
        sk.text(x, b1 + 38.0, Align2::LEFT_CENTER, *l2, theme::ui(11.0), p.text3);
    }

    b3 + TAIL_DY
}

/// 小药丸标签，返回宽度
pub(super) fn chip_pill(sk: &Sk, x: f32, cy: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    let f = theme::ui(11.0);
    let w = sk.measure(text, &f) + 16.0;
    let r = sk.rect(x, cy - 10.0, w, 20.0);
    sk.fill(r, 6.0, bg);
    sk.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, f, fg);
    w
}
