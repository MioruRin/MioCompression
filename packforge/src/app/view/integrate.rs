//! 系统集成页

use super::*;

pub(super) fn integrate(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("系统集成", "把 MioCompression 接进资源管理器的右键与「打开方式」。");

    poll_assoc(app, sk.ui.ctx());
    let kinds = crate::assoc::KINDS;
    let n = kinds.len();
    let (mut reg, mut def) = match &app.ui.assoc_cache {
        Some((_, _, r, d, _)) => (r.clone(), d.clone()),
        None => (vec![false; n], vec![false; n]),
    };
    let (state, count) = match app.ui.assoc_cache {
        Some((s, c, _, _, _)) => (s, c),
        None => (crate::assoc::State::None, 0),
    };
    // 注册表在后台线程里读：第一帧还没结果时报「读取中」，别当成「未启用」
    let loaded = app.ui.assoc_cache.is_some();
    let menu_ok = crate::menu::installed();
    let menu_ready = crate::menu::available();

    let mut do_register = false;
    let mut do_unregister = false;
    let mut open_settings = false;
    let mut menu_install = false;
    let mut menu_uninstall = false;
    let mut toggle_reg: Vec<usize> = Vec::new();
    let mut toggle_def: Vec<usize> = Vec::new();
    let mut set_all_default = false;
    let mut clear_all_default = false;
    // 写注册表的动作在后台一件一件做：没做完之前按钮按住，免得重复排队
    let assoc_busy = app.ui.assoc_job.is_some() || !app.ui.assoc_queue.is_empty();

    // 文件关联
    let lw = 640.0;
    let y1 = 62.0;
    let t1 = y1 + TITLE_DY;
    let d1 = t1 + 24.0;
    // 卡高先算：卡片背景必须在内容之前画，否则后一次 card_auto 会把文字与勾选框整个盖掉
    let rows = n.div_ceil(5) as f32;
    let g1 = d1 + 30.0;
    let bcy = g1 + (rows - 1.0) * 26.0 + 34.0;
    let s1 = bcy + 38.0;
    let g2 = s1 + 30.0;
    let chk = g2 + (rows - 1.0) * 26.0 + 34.0;
    sk.card_auto(0.0, y1, lw, chk);

    sk.text(PAD_X, t1, Align2::LEFT_CENTER, "文件关联与图标", theme::semibold(13.0), p.text);
    let (txt, col) = if assoc_busy {
        ("正在写入…".into(), p.accent)
    } else if !loaded {
        ("读取中…".into(), p.text3)
    } else {
        match state {
            crate::assoc::State::Ok => (format!("已启用 · {count}/{n}"), p.ok),
            crate::assoc::State::Stale => ("图标文件丢失，需修复".into(), p.warn),
            crate::assoc::State::None => ("未启用".into(), p.text3),
        }
    };
    let tw = sk.measure("文件关联与图标", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t1, &txt, col, theme::alpha(col, 30));
    sk.text(PAD_X, d1, Align2::LEFT_CENTER, "勾上的格式会进「打开方式」候选列表，并接管它的图标与分卷卷号的图标。", theme::ui(12.5), p.text2);

    // 逐格式勾选：关联
    for (i, k) in kinds.iter().enumerate() {
        let x = PAD_X + (i % 5) as f32 * 124.0;
        let y = g1 + (i / 5) as f32 * 26.0;
        if sk.check(x, y, reg[i]).clicked() {
            reg[i] = !reg[i];
            if !reg[i] {
                def[i] = false;
            }
            toggle_reg.push(i);
        }
        sk.text(x + 24.0, y, Align2::LEFT_CENTER, k.ext.to_uppercase(), theme::ui(12.0), p.text);
    }

    let mut bx = PAD_X;
    let w1 = sk.btn_w("启用 / 修复", true, Btn::Primary);
    let r1 = sk.button(sk.rect(bx, bcy - 16.0, w1, 32.0), "启用 / 修复", Some(Ic::Check), Btn::Primary);
    if r1.clicked() && !assoc_busy {
        do_register = true;
    }
    if assoc_busy {
        r1.on_hover_text("上一次操作还没结束，请稍候");
    }
    bx += w1 + 8.0;
    let w2 = sk.btn_w("移除关联", true, Btn::Ghost);
    let r2 = sk.button(sk.rect(bx, bcy - 16.0, w2, 32.0), "移除关联", Some(Ic::Trash), Btn::Ghost);
    if r2.clicked() && !assoc_busy {
        do_unregister = true;
    }
    if assoc_busy {
        r2.on_hover_text("上一次操作还没结束，请稍候");
    }
    if sk.check(lw - PAD_X - 150.0, bcy, app.ui.paint_icons).clicked() {
        app.ui.paint_icons = !app.ui.paint_icons;
    }
    sk.text(lw - PAD_X - 128.0, bcy, Align2::LEFT_CENTER, "同时接管图标", theme::ui(12.0), p.text2);

    // 逐格式勾选：默认打开方式
    sk.text(PAD_X, s1, Align2::LEFT_CENTER, "默认打开方式", theme::semibold(13.0), p.text);
    let dn: usize = def.iter().filter(|&&b| b).count();
    let (dtxt, dcol) = if !loaded {
        ("读取中…".into(), p.text3)
    } else if dn == 0 {
        ("未接管".into(), p.text3)
    } else {
        (format!("{dn}/{n} 由 MioCompression 打开"), p.ok)
    };
    let tw = sk.measure("默认打开方式", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, s1, &dtxt, dcol, theme::alpha(dcol, 30));
    sk.text(lw - PAD_X, s1, Align2::RIGHT_CENTER, "双击归档直接进解压页", theme::ui(11.5), p.text3);

    let g2 = s1 + 30.0;
    for (i, k) in kinds.iter().enumerate() {
        let x = PAD_X + (i % 5) as f32 * 124.0;
        let y = g2 + (i / 5) as f32 * 26.0;
        if sk.check(x, y, def[i]).clicked() {
            def[i] = !def[i];
            if def[i] {
                reg[i] = true;
            }
            toggle_def.push(i);
        }
        sk.text(x + 24.0, y, Align2::LEFT_CENTER, k.ext.to_uppercase(), theme::ui(12.0), p.text);
    }

    let mut bx = PAD_X;
    let b2 = g2 + (rows - 1.0) * 26.0 + 34.0;
    let a1 = sk.btn_w(&format!("全部设为默认（{n} 种）"), false, Btn::Primary);
    if sk.button(sk.rect(bx, b2 - 16.0, a1, 32.0), &format!("全部设为默认（{n} 种）"), Some(Ic::Check), Btn::Primary).clicked() && !assoc_busy {
        set_all_default = true;
    }
    bx += a1 + 8.0;
    let a2 = sk.btn_w("全部还原", true, Btn::Ghost);
    if sk.button(sk.rect(bx, b2 - 16.0, a2, 32.0), "全部还原", Some(Ic::Close), Btn::Ghost).clicked() && !assoc_busy {
        clear_all_default = true;
    }
    bx += a2 + 8.0;
    let w3 = sk.btn_w("默认应用设置", true, Btn::Ghost);
    if sk.button(sk.rect(bx, b2 - 16.0, w3, 32.0), "默认应用设置", Some(Ic::Gear), Btn::Ghost).clicked() {
        open_settings = true;
    }

    // 右键菜单
    let y2 = chk + TAIL_DY + 16.0;
    let t2 = y2 + TITLE_DY;
    let e1 = t2 + 24.0;
    let e3 = e1 + 2.0 * LINE;
    let b2 = e3 + GAP + 16.0;
    let n2 = b2 + 16.0 + GAP + 11.0;
    sk.card_auto(0.0, y2, lw, n2);

    sk.text(PAD_X, t2, Align2::LEFT_CENTER, "资源管理器右键菜单", theme::semibold(13.0), p.text);
    let (mtxt, mcol) = if menu_ok {
        ("已安装", p.ok)
    } else if menu_ready {
        ("可安装", p.text3)
    } else {
        ("组件缺失", p.warn)
    };
    let tw = sk.measure("资源管理器右键菜单", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t2, mtxt, mcol, theme::alpha(mcol, 30));
    sk.text(PAD_X, e1, Align2::LEFT_CENTER, "文件 / 文件夹右键 → 「使用 MioCompression 操作」，里面是压缩与打开（解压）。", theme::ui(12.5), p.text2);
    sk.text(PAD_X, e1 + LINE, Align2::LEFT_CENTER, "用 Win11 稀疏包 + IExplorerCommand 实现，出现在新版右键菜单和「应用扩展」设置里。", theme::ui(12.5), p.text2);
    sk.text(PAD_X, e3, Align2::LEFT_CENTER, "COM 组件跑在代理进程，DLL 用版本化文件名，不会再拖垮资源管理器。", theme::ui(12.5), p.text2);

    let m1 = sk.btn_w("安装右键菜单", true, Btn::Primary);
    if sk.button(sk.rect(PAD_X, b2 - 16.0, m1, 32.0), "安装右键菜单", Some(Ic::Layers), Btn::Primary).clicked() {
        menu_install = true;
    }
    let m2 = sk.btn_w("卸载", true, Btn::Ghost);
    if sk.button(sk.rect(PAD_X + m1 + 8.0, b2 - 16.0, m2, 32.0), "卸载", Some(Ic::Trash), Btn::Ghost).clicked() {
        menu_uninstall = true;
    }
    sk.text(PAD_X, n2, Align2::LEFT_CENTER, "安装 / 卸载只作用于当前用户，不需要管理员；菜单未刷新时重启资源管理器即可。", theme::ui(11.5), p.text3);

    // 右侧状态
    let rx = 660.0;
    let r1t = y1 + TITLE_DY;
    let r1_1 = r1t + 24.0;
    let r1_4 = r1_1 + 4.0 * 24.0;
    sk.card_auto(rx, y1, 340.0, r1_4);
    sk.text(rx + PAD_X, r1t, Align2::LEFT_CENTER, "当前状态", theme::semibold(13.0), p.text);
    for (i, (label, val, col)) in [
        ("格式关联", if loaded { format!("{count}/{n}") } else { "—".into() }, if state == crate::assoc::State::Ok { p.ok } else { p.warn }),
        ("默认打开", if loaded { format!("{dn}/{n}") } else { "—".into() }, if dn > 0 { p.ok } else { p.text3 }),
        ("右键菜单", if menu_ok { "已注册".into() } else { "未安装".into() }, if menu_ok { p.ok } else { p.text3 }),
        ("菜单方式", "稀疏包 · 新菜单".into(), p.ok),
        ("图标接管", if app.ui.paint_icons { "已勾选".into() } else { "未勾选".into() }, if app.ui.paint_icons { p.ok } else { p.warn }),
    ]
    .iter()
    .enumerate()
    {
        let yy = r1_1 + i as f32 * 24.0;
        sk.painter()
            .circle_filled(Pos2::new(sk.x(rx + PAD_X + 3.5), sk.y(yy)), 3.5, *col);
        sk.text(rx + PAD_X + 14.0, yy, Align2::LEFT_CENTER, *label, theme::ui(12.0), p.text2);
        sk.text(rx + 340.0 - PAD_X, yy, Align2::RIGHT_CENTER, val, theme::ui(11.5), p.text3);
    }

    let y2t = r1_4 + TAIL_DY + 16.0;
    let t3 = y2t + TITLE_DY;
    let s1 = t3 + 24.0;
    let s6 = s1 + 5.0 * LINE_S;
    sk.card_auto(rx, y2t, 340.0, s6);
    sk.text(rx + PAD_X, t3, Align2::LEFT_CENTER, "为什么换成稀疏包", theme::semibold(13.0), p.text);
    for (i, line) in [
        "旧版把 COM DLL 常驻在 explorer.exe，",
        "升级覆盖后留下悬空映射，右键就崩桌面。",
        "现在用 SurrogateServer 把 COM 放到代理进程，",
        "DLL 按版本命名、从不覆盖已加载文件。",
        "",
        "菜单进新版主菜单，可在设置里单独开关。",
    ]
    .iter()
    .enumerate()
    {
        sk.text(rx + PAD_X, s1 + i as f32 * LINE_S, Align2::LEFT_CENTER, *line, theme::ui(11.5), p.text3);
    }

    // 命令行：卡底统一按「末行中心 + TAIL_DY」算，再留一个标准卡间距。
    // 之前混用行中心参与 max，比上面每张卡都挤了 18 px。
    let bottom = |last_cy: f32| last_cy + TAIL_DY;
    let y6 = bottom(n2).max(bottom(r1_4)).max(bottom(s6)) + GAP;
    let t6 = y6 + TITLE_DY;
    let c1 = t6 + 24.0;
    let c2 = c1 + LINE;
    sk.card_auto(0.0, y6, DW, c2);
    sk.text(PAD_X, t6, Align2::LEFT_CENTER, "命令行", theme::semibold(13.0), p.text);
    let tw = sk.measure("命令行", &theme::semibold(13.0));
    sk.text(PAD_X + tw + 12.0, t6, Align2::LEFT_CENTER, "批处理与脚本可以直接调用，不弹界面", theme::ui(11.5), p.text3);
    sk.text(PAD_X, c1, Align2::LEFT_CENTER, "MioCompression.exe --extract <归档> [-o 目标目录] [-p 密码]", theme::mono(11.5), p.text2);
    sk.text(PAD_X, c2, Align2::LEFT_CENTER, "MioCompression.exe --list <归档> [-p 密码]", theme::mono(11.5), p.text2);

    // 文件关联：按面板上勾选的格式同步到注册表，后台线程执行，结果由 App::poll_assoc_job 回收
    // 乐观更新：面板先按点完的样子显示，注册表在后台慢慢写，写砸了再重画
    if do_register {
        // 一个都没勾时按全部处理（首次启用 / 图标丢失后的修复），否则只应用勾选
        if !reg.iter().any(|&b| b) {
            reg.iter_mut().for_each(|b| *b = true);
        }
        app.queue_assoc(crate::assoc::Op::Register(reg.clone()));
    }
    if do_unregister {
        reg.iter_mut().for_each(|b| *b = false);
        def.iter_mut().for_each(|b| *b = false);
        app.queue_assoc(crate::assoc::Op::Unregister);
    }
    if !toggle_reg.is_empty() {
        app.queue_assoc(crate::assoc::Op::Register(reg.clone()));
    }
    if !toggle_def.is_empty() {
        app.queue_assoc(crate::assoc::Op::SetDefault(
            toggle_def.iter().map(|&i| (kinds[i].ext.to_string(), def[i])).collect(),
        ));
    }
    if set_all_default {
        def.iter_mut().for_each(|b| *b = true);
        reg.iter_mut().for_each(|b| *b = true);
        app.queue_assoc(crate::assoc::Op::SetDefault(kinds.iter().map(|k| (k.ext.to_string(), true)).collect()));
    }
    if clear_all_default {
        def.iter_mut().for_each(|b| *b = false);
        app.queue_assoc(crate::assoc::Op::ClearDefaults);
    }
    // 记下这次设为默认的格式：后台写完后核对系统有没有把 UserChoice 改回去
    let mut expect_on: Vec<String> = Vec::new();
    for &i in &toggle_def {
        if def[i] {
            expect_on.push(kinds[i].ext.to_string());
        }
    }
    if set_all_default {
        expect_on.extend(kinds.iter().map(|k| k.ext.to_string()));
    }
    for ext in expect_on {
        app.ui.assoc_expect.retain(|(x, _)| x != &ext);
        app.ui.assoc_expect.push((ext, Instant::now()));
    }

    if do_register || do_unregister || !toggle_reg.is_empty() || !toggle_def.is_empty() || set_all_default || clear_all_default {
        if let Some(c) = app.ui.assoc_cache.as_mut() {
            c.2 = reg;
            c.3 = def;
            // 写盘要持续一会儿：这段时间别让后台快照把勾选框刷回旧状态
            c.4 = Instant::now();
        }
        sk.ui.ctx().request_repaint();
    }
    if open_settings {
        crate::assoc::open_default_apps();
    }
    // 注册稀疏包要起 PowerShell，几秒到十几秒；同步调用会让窗口被系统判「未响应」，
    // 所以统一扔给后台线程，结果由 App::poll_menu 回收。
    if menu_install {
        app.start_menu_job(sk.ui.ctx(), true);
    }
    if menu_uninstall {
        app.start_menu_job(sk.ui.ctx(), false);
    }
    // 页面高度多留一截：滚到底时最后一张卡不贴视口边缘，
    // 否则圆角与底边会被裁掉一半，看起来像「显示不全」
    c2 + TAIL_DY + 24.0
}

pub(super) fn assoc_state() -> crate::assoc::State {
    crate::assoc::state()
}

pub(super) fn assoc_count() -> usize {
    crate::assoc::registered_count()
}

pub(super) fn assoc_exts() -> (Vec<bool>, Vec<bool>) {
    (crate::assoc::registered_exts(), crate::assoc::default_exts())
}

/// 集成页的注册状态在后台线程里查（要开十几个注册表键，放 UI 线程会卡一拍），
/// 结果缓存 [`ASSOC_TTL`]；过期后后台刷新，刷新期间继续显示上一次的结果。
pub(crate) const ASSOC_TTL: std::time::Duration = std::time::Duration::from_secs(2);

pub(super) static ASSOC_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

type AssocSnap = (crate::assoc::State, usize, Vec<bool>, Vec<bool>);

pub(super) static ASSOC_RESULT: std::sync::Mutex<Option<AssocSnap>> =
    std::sync::Mutex::new(None);

pub(super) fn poll_assoc(app: &mut App, ctx: &egui::Context) {
    use std::sync::atomic::Ordering;
    // 后台线程查完了：收下结果
    if let Some(r) = ASSOC_RESULT.lock().ok().and_then(|mut g| g.take()) {
        app.ui.assoc_cache = Some((r.0, r.1, r.2, r.3, Instant::now()));
        ASSOC_BUSY.store(false, Ordering::Release);
        // 核对刚设置过的默认打开方式：系统会在 1–2 秒内用 Hash 校验，
        // 不通过就把 UserChoice 删回去。这里给用户一句明确原因，而不是静默掉勾。
        let mut refused: Vec<String> = Vec::new();
        if let Some((_, _, _, def, _)) = &app.ui.assoc_cache {
            app.ui.assoc_expect.retain(|(ext, t0)| {
                let Some(i) = crate::assoc::KINDS.iter().position(|k| k.ext == ext) else {
                    return false;
                };
                if def.get(i).copied().unwrap_or(false) {
                    // 3 秒后仍然成立才算真的写住了
                    return t0.elapsed() < std::time::Duration::from_secs(3);
                }
                // 刚写完就读，Explorer 还没来得及校验；给它 1.2 秒
                if t0.elapsed() < std::time::Duration::from_millis(1200) {
                    return true;
                }
                refused.push(format!(".{ext}"));
                false
            });
        }
        if !refused.is_empty() {
            app.toast(
                format!(
                    "Windows 拒绝了 {} 的默认打开方式，请在「设置 → 默认应用」里手动选择",
                    refused.join("、")
                ),
                true,
            );
        }
    }
    let fresh = app
        .ui
        .assoc_cache
        .as_ref()
        .is_some_and(|(_, _, _, _, t)| t.elapsed() < ASSOC_TTL);
    if fresh || ASSOC_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let (reg, def) = assoc_exts();
        let r = (assoc_state(), assoc_count(), reg, def);
        if let Ok(mut g) = ASSOC_RESULT.lock() {
            *g = Some(r);
        }
        ctx.request_repaint();
    });
}
