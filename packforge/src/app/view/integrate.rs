//! 系统集成页

use super::*;

pub(super) fn integrate(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("系统集成", "把 MioCompression 接进资源管理器的右键与「打开方式」。");

    poll_assoc(app, sk.ui.ctx());
    let (state, count) = app
        .ui
        .assoc_cache
        .map(|(s, c, _)| (s, c))
        .unwrap_or((crate::assoc::State::None, 0));
    let menu_ok = crate::menu::installed();
    let menu_ready = crate::menu::available();

    let mut do_register = false;
    let mut do_unregister = false;
    let mut open_settings = false;
    let mut menu_install = false;
    let mut menu_uninstall = false;
    // 注册 / 移除在后台跑的那几秒：按钮先按住，免得重复排队
    let assoc_busy = app.ui.assoc_job.is_some();

    // 文件关联
    let lw = 640.0;
    let y1 = 62.0;
    let t1 = y1 + TITLE_DY;
    let d1 = t1 + 24.0;
    let d2 = d1 + LINE;
    let bcy = d2 + GAP + 16.0;
    let chk = bcy + 32.0;
    sk.card_auto(0.0, y1, lw, chk);

    sk.text(PAD_X, t1, Align2::LEFT_CENTER, "文件关联与图标", theme::semibold(13.0), p.text);
    let (txt, col) = match state {
        crate::assoc::State::Ok => (format!("已启用 · {count}/12"), p.ok),
        crate::assoc::State::Stale => ("图标文件丢失，需修复".into(), p.warn),
        crate::assoc::State::None => ("未启用".into(), p.text3),
    };
    let tw = sk.measure("文件关联与图标", &theme::semibold(13.0));
    chip_pill(sk, PAD_X + tw + 12.0, t1, &txt, col, theme::alpha(col, 30));

    sk.text(PAD_X, d1, Align2::LEFT_CENTER, "启用后，MioCompression 会出现在「打开方式」候选列表里，并接管 .csa 的默认打开方式；", theme::ui(12.5), p.text2);
    sk.text(PAD_X, d2, Align2::LEFT_CENTER, "同时可以把 12 种格式的图标换成 MioCompression 的配色版本。", theme::ui(12.5), p.text2);

    let mut bx = PAD_X;
    let w1 = sk.btn_w("启用 / 修复", true, Btn::Primary);
    let r1 = sk.button(
        sk.rect(bx, bcy - 16.0, w1, 32.0),
        "启用 / 修复",
        Some(Ic::Check),
        Btn::Primary,
    );
    if r1.clicked() && !assoc_busy {
        do_register = true;
    }
    if assoc_busy {
        r1.on_hover_text("上一次操作还没结束，请稍候");
    }
    bx += w1 + 8.0;
    let w2 = sk.btn_w("移除关联", true, Btn::Ghost);
    if sk
        .button(
            sk.rect(bx, bcy - 16.0, w2, 32.0),
            "移除关联",
            Some(Ic::Trash),
            Btn::Ghost,
        )
        .clicked()
        && !assoc_busy
    {
        do_unregister = true;
    }
    bx += w2 + 8.0;
    let w3 = sk.btn_w("默认应用设置", true, Btn::Ghost);
    if sk.button(sk.rect(bx, bcy - 16.0, w3, 32.0), "默认应用设置", Some(Ic::Gear), Btn::Ghost).clicked() {
        open_settings = true;
    }

    if sk.check(PAD_X, chk, app.ui.paint_icons).clicked() {
        app.ui.paint_icons = !app.ui.paint_icons;
    }
    sk.text(44.0, chk, Align2::LEFT_CENTER, "同时接管这 12 种格式的图标（即使默认程序还不是它）", theme::ui(12.0), p.text2);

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
    sk.text(PAD_X, e1, Align2::LEFT_CENTER, "文件或文件夹右键 → 「使用 MioCompression 压缩」；压缩包右键 → 「打开（解压）」。", theme::ui(12.5), p.text2);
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
    let r1_4 = r1_1 + 3.0 * 24.0;
    sk.card_auto(rx, y1, 340.0, r1_4);
    sk.text(rx + PAD_X, r1t, Align2::LEFT_CENTER, "当前状态", theme::semibold(13.0), p.text);
    for (i, (label, val, col)) in [
        ("格式关联", format!("{count}/12"), if state == crate::assoc::State::Ok { p.ok } else { p.warn }),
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

    // 命令行
    let y6 = n2.max(s6).max(r1_4).max(s6) + TAIL_DY + 24.0;
    let y6 = y6.max(n2 + TAIL_DY + 24.0);
    let t6 = y6 + TITLE_DY;
    let c1 = t6 + 24.0;
    let c2 = c1 + LINE;
    sk.card_auto(0.0, y6, DW, c2);
    sk.text(PAD_X, t6, Align2::LEFT_CENTER, "命令行", theme::semibold(13.0), p.text);
    let tw = sk.measure("命令行", &theme::semibold(13.0));
    sk.text(PAD_X + tw + 12.0, t6, Align2::LEFT_CENTER, "批处理与脚本可以直接调用，不弹界面", theme::ui(11.5), p.text3);
    sk.text(PAD_X, c1, Align2::LEFT_CENTER, "MioCompression.exe --extract <归档> [-o 目标目录] [-p 密码]", theme::mono(11.5), p.text2);
    sk.text(PAD_X, c2, Align2::LEFT_CENTER, "MioCompression.exe --list <归档> [-p 密码]", theme::mono(11.5), p.text2);

    // 文件关联：写注册表 + 现画 12 种图标，同样放后台线程，结果由 App::poll_assoc_job 回收
    if do_register {
        app.start_assoc_job(sk.ui.ctx(), true);
    }
    if do_unregister {
        app.start_assoc_job(sk.ui.ctx(), false);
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
    c2 + TAIL_DY
}

pub(super) fn assoc_state() -> crate::assoc::State {
    crate::assoc::state()
}

pub(super) fn assoc_count() -> usize {
    crate::assoc::registered_count()
}

/// 集成页的注册状态在后台线程里查（要开十几个注册表键，放 UI 线程会卡一拍），
/// 结果缓存 [`ASSOC_TTL`]；过期后后台刷新，刷新期间继续显示上一次的结果。
pub(super) const ASSOC_TTL: std::time::Duration = std::time::Duration::from_secs(2);

pub(super) static ASSOC_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) static ASSOC_RESULT: std::sync::Mutex<Option<(crate::assoc::State, usize)>> =
    std::sync::Mutex::new(None);

pub(super) fn poll_assoc(app: &mut App, ctx: &egui::Context) {
    use std::sync::atomic::Ordering;
    // 后台线程查完了：收下结果
    if let Some(r) = ASSOC_RESULT.lock().ok().and_then(|mut g| g.take()) {
        app.ui.assoc_cache = Some((r.0, r.1, Instant::now()));
        ASSOC_BUSY.store(false, Ordering::Release);
    }
    let fresh = app
        .ui
        .assoc_cache
        .as_ref()
        .is_some_and(|(_, _, t)| t.elapsed() < ASSOC_TTL);
    if fresh || ASSOC_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let r = (assoc_state(), assoc_count());
        if let Ok(mut g) = ASSOC_RESULT.lock() {
            *g = Some(r);
        }
        ctx.request_repaint();
    });
}
