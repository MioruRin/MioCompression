//! 压缩页

use super::*;
use crate::engine::algo::Algo;

pub(super) fn compress(app: &mut App, sk: &mut Sk) -> f32 {
    let p = sk.pal.clone();
    sk.head("压缩", "拖入文件或文件夹，选一种格式，按开始。");

    // 页头按钮：主按钮贴右，副按钮在它左边
    let pw = sk.btn_w("开始压缩", true, Btn::Primary);
    let pr = sk.rect(DW - pw, 0.0, pw, 38.0);
    let en = !app.files.comp_inputs.is_empty() && app.start_blocker().is_none() && !app.busy();
    let resp = sk.button(pr, "开始压缩", Some(Ic::Play), Btn::Primary);
    if resp.clicked() && en {
        app.start(sk.ui.ctx());
    }
    if let Some(why) = app.start_blocker() {
        resp.on_hover_text(why);
    }
    let gw = sk.btn_w("压缩到…", false, Btn::Ghost);
    let gr = sk.rect(DW - pw - 12.0 - gw, 0.0, gw, 38.0);
    if sk.button(gr, "压缩到…", None, Btn::Ghost).clicked() {
        app.pick(PendingPick::BrowseOut);
    }

    // ---- 队列卡：高度按行数算（空态一行，最多 6 行后卡内滚动） ----
    let n = app.files.comp_inputs.len();
    let qb = if n == 0 {
        dropcard(app, sk, 66.0, false);
        list_h(0)
    } else {
        queue_card(app, sk, 66.0, false);
        queue_h(n)
    };
    let mut y = 66.0 + qb + 24.0;

    // ---- 输出格式 ----
    let fmt_desc = match app.opt.format {
        Format::Csa => "自研容器 · 分块并行 · 可选校验",
        Format::Zip => "通用兼容 · 并行 Deflate · 可设 AES-256 密码",
        Format::SevenZ => "7-Zip 原生格式 · 官方 LZMA2 · 可设 AES-256 密码",
        Format::Tar => "容器只打包 · 算法负责压缩：Store 产出 .tar，其余 .tar.zst 等",
        Format::Raw => "无目录 · 单文件压缩流",
    };
    sk.sec(y, "输出格式", Some((fmt_desc, p.text3)));
    seg_card(app, sk, y + 12.0);
    y += 12.0 + 52.0 + 24.0;

    // ---- 压缩密码：只有 ZIP 与 7z 带标准 AES-256 加密 ----
    // 其它格式还留着密码时也要把卡片画出来：开始按钮正被这条密码挡着，
    // 卡片一藏，用户就找不到地方清空它。
    let pw_capable = matches!(app.opt.format, Format::Zip | Format::SevenZ);
    let pw_left = !app.pw.comp_pw.trim().is_empty() || !app.pw.comp_pw2.trim().is_empty();
    if pw_capable || pw_left {
        y += pw_pane(app, sk, y) + 24.0;
    }

    // ---- 压缩算法：ZIP 固定 Deflate、7z 固定 LZMA2，不画算法网格，只给一行说明。
    // 网格里摆着选不动的选项，比不画更糟：用户会以为选了就生效。
    match app.opt.format {
        Format::SevenZ => {
            sk.sec(y, "压缩算法", Some(("LZMA2 · 由系统 7z.dll 编码", p.text3)));
            y += 12.0 + 24.0;
        }
        Format::Zip => {
            sk.sec(
                y,
                "压缩算法",
                Some(("Deflate · 内置并行编码 · 等级 0–9", p.text3)),
            );
            y += 12.0 + 24.0;
        }
        _ => {
            let tail = format!(
                "{} · 等级 {} · {}",
                app.opt.algo.label(),
                app.opt.level,
                app.opt.algo.desc()
            );
            sk.sec(y, "压缩算法", Some((&tail, p.text3)));
            y += 12.0 + algo_grid(app, sk, y + 12.0) + 24.0;
        }
    }

    // ---- 参数卡：只画当前格式与算法真正支持的项 ----
    // 左列按需叠卡（性能 + 格式选项），右列输出卡固定高度，页面按较高的一侧收尾。
    let left = param_cards(app, sk, y);
    out_pane(app, sk, y);
    y += left.max(180.0);
    y
}

/// 「选择文件 / 选择文件夹」二选一菜单。
///
/// Windows 的 IFileOpenDialog 只能选文件或选文件夹，不能混选；
/// 两个入口都得给到，否则用户对着文件夹点「打开」只会钻进目录里。
/// 返回 (是否继续保持展开, Some(true)=选了文件夹 / Some(false)=选了文件)。
pub(super) fn add_pick_menu(
    sk: &mut Sk,
    p: &Pal,
    mr: Rect,
    trigger: Rect,
    row_h: f32,
) -> (bool, Option<bool>) {
    let ctx = sk.ui.ctx().clone();
    let oui = overlay_ui(&ctx, "queue-add-menu", mr.expand(16.0));
    let painter = oui.painter().clone();
    painter.rect_filled(mr, CornerRadius::same(9), p.card);
    painter.rect_stroke(
        mr,
        CornerRadius::same(9),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    let mut chosen: Option<u8> = None;
    for (i, label) in ["选择文件…", "选择文件夹…"].iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(mr.left() + 3.0, mr.top() + 3.0 + i as f32 * (row_h + 2.0)),
            Vec2::new(mr.width() - 6.0, row_h),
        );
        let resp = oui.interact(row, egui::Id::new(("qadd", i)), Sense::click());
        let hv = widgets::anim_bool(&ctx, resp.id.with("h"), resp.hovered(), 0.10);
        if hv > 0.001 {
            painter.rect_filled(
                row,
                CornerRadius::same(6),
                theme::alpha(p.text2, (18.0 * hv) as u8),
            );
        }
        painter.text(
            row.center(),
            Align2::CENTER_CENTER,
            *label,
            theme::ui(12.0),
            if resp.hovered() { p.text } else { p.text2 },
        );
        if resp.clicked() {
            chosen = Some(i as u8);
        }
    }
    // 点菜单外、且不是点刚才那个触发按钮，才收起
    let outside = ctx.input(|i| i.pointer.any_click())
        && ctx
            .pointer_latest_pos()
            .map(|pos| !mr.contains(pos) && !trigger.contains(pos))
            .unwrap_or(false);
    let open = chosen.is_none() && !outside;
    (open, chosen.map(|k| k == 1))
}

/// 空态落点：一行高、带图标、整条可点击。
/// 压缩页与解压页共用，和「只有一个文件」时的行高一致。
pub(super) fn dropcard(app: &mut App, sk: &mut Sk, y: f32, extract: bool) {
    let p = sk.pal.clone();
    let h = list_h(0);
    let r = sk.rect(0.0, y, DW, h);
    let tint = if p.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 4)
    } else {
        theme::alpha(p.accent, 6)
    };
    sk.fill(r, 12.0, tint);
    dashed(&sk.painter(), r, 12.0, Stroke::new(1.0, theme::dash(&p)));

    let cy = y + h / 2.0;
    let (label, tip, icon) = if extract {
        (
            "拖入压缩包，或点击选择",
            "· 支持 zip / rar / 7z / iso / cab / lzh / tar / gz / csa",
            Ic::Archive,
        )
    } else {
        ("拖入文件或文件夹，或点击选择", "· 可选格式与算法，按开始压缩", Ic::File)
    };
    let lf = theme::semibold(12.5);
    let lw = sk.measure(label, &lf);
    let tf = theme::ui(11.5);
    let tw = sk.measure(tip, &tf);
    let total = 20.0 + 10.0 + lw + 8.0 + tw;
    let x0 = (DW - total) / 2.0;
    sk.icon(x0 + 10.0, cy, 19.0, icon, p.text3, 1.7, p.bg);
    sk.text(x0 + 30.0, cy, Align2::LEFT_CENTER, label, lf, p.text);
    sk.text(x0 + 30.0 + lw + 8.0, cy, Align2::LEFT_CENTER, tip, tf, p.text3);
    let hit = sk.ui.interact(r, egui::Id::new("dropcard"), Sense::click());
    if hit.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if extract {
        // 解压只认归档文件，选文件夹没有意义，不弹二选一菜单
        if hit.clicked() {
            app.pick(PendingPick::AddInputs);
        }
    } else {
        let menu_key = egui::Id::new("queue-add-open");
        let pos_key = egui::Id::new("queue-add-pos");
        let mut menu_open = sk.ui.data(|d| d.get_temp::<bool>(menu_key).unwrap_or(false));
        if hit.clicked() {
            menu_open = !menu_open;
            // 只在点开的这一帧取鼠标位置，之后固定住，否则菜单跟着指针跑没法点
            if menu_open {
                let at = sk.ui.ctx().pointer_latest_pos().unwrap_or_else(|| r.center());
                sk.ui.data_mut(|d| d.insert_temp(pos_key, at));
            }
        }
        if menu_open {
            // 位置夹在卡片内部，不能半截露到卡片外
            let mw = sk.w(146.0);
            const MH: f32 = 56.0;
            let pt = sk.ui.data(|d| d.get_temp::<Pos2>(pos_key).unwrap_or_else(|| r.center()));
            let mr = Rect::from_min_size(
                Pos2::new(
                    pt.x.clamp(r.left(), (r.right() - mw).max(r.left())),
                    pt.y.clamp(r.top(), (r.bottom() - MH).max(r.top())),
                ),
                Vec2::new(mw, MH),
            );
            let (open, chosen) = add_pick_menu(sk, &p, mr, r, 24.0);
            menu_open = open;
            if let Some(folder) = chosen {
                app.pick(if folder {
                    PendingPick::AddFolders
                } else {
                    PendingPick::AddInputs
                });
            }
        }
        sk.ui.data_mut(|d| d.insert_temp(menu_key, menu_open));
    }
}

/// 输入队列卡：表头 40（项数 + 添加/清空）+ 列表（内部滚动）
pub(super) fn queue_card(app: &mut App, sk: &mut Sk, y: f32, extract: bool) {
    let p = sk.pal.clone();
    let files: Vec<std::path::PathBuf> = if extract {
        app.files.ext_inputs.clone()
    } else {
        app.files.comp_inputs.clone()
    };
    let n = files.len();
    if n == 0 {
        app.ui.q_sel = None;
    } else if app.ui.q_sel.is_some_and(|i| i >= n) {
        app.ui.q_sel = None;
    }
    let h = queue_h(n);
    sk.card(0.0, y, DW, h);
    sk.hair(0.0, y + 34.0, DW);
    let total = app.total_input();
    sk.text(
        16.0,
        y + 17.0,
        Align2::LEFT_CENTER,
        format!("{} 项 · {}", n, widgets::human_bytes(total)),
        theme::semibold(12.0),
        p.text2,
    );
    // 右上：打开选中 / 清空 / 当前目录 / 添加▾。
    // 「打开」只对列表里选中的那一行生效，避免队列里有多个归档时猜错。
    let sel_archive = app.ui.q_sel.and_then(|i| files.get(i)).and_then(|p| {
        let (name, _) = app.input_label(p);
        let is_dir = p.is_dir();
        let is_vol = app.volume_of(p).is_some();
        (!is_dir && crate::preview::kind_of(&name, is_vol) == crate::preview::Kind::Archive)
            .then(|| p.clone())
    });
    let menu_key = egui::Id::new("queue-add-open");
    let mut menu_open = sk.ui.data(|d| d.get_temp::<bool>(menu_key).unwrap_or(false));
    let mut add_trigger = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
    let f = theme::ui(11.5);
    // 从右往左排太容易把误差累积成一个大缝；先算总宽，再从左往右摆
    let specs: Vec<(&str, u8, f32, f32)> = [("操作", 4u8), ("清空", 0), ("当前目录", 3), ("添加", 1)]
        .into_iter()
        .map(|(label, kind)| {
            let chev = if kind == 1 { 12.0 } else { 0.0 };
            let bw = sk.measure(label, &f) + 20.0 + chev;
            (label, kind, bw, chev)
        })
        .collect();
    let total = specs.iter().map(|s| s.2).sum::<f32>() + 2.0 * (specs.len() - 1) as f32;
    let mut x = DW - 16.0 - total;
    for (label, kind, bw, chev) in specs {
        // 行内动作统一成密码库行尾那一款：24 高、无边框、hover 才浮底色
        let r = sk.rect(x, y + 5.0, bw, 24.0);
        x += bw + 2.0;
        if kind == 1 {
            add_trigger = r;
        }
        let enabled = kind != 4 || sel_archive.is_some();
        let resp = sk.text_action(r, egui::Id::new(("q", label)), label, enabled);
        if chev > 0.0 {
            widgets::icon(
                &sk.painter(),
                Pos2::new(r.right() - 12.0, r.center().y + 0.5),
                11.0,
                Ic::ChevronDown,
                p.text3,
                1.7,
                p.card,
            );
        }
        if resp.clicked() {
            match kind {
                0 => {
                    app.clear_inputs();
                    menu_open = false;
                }
                1 => menu_open = !menu_open,
                3 => {
                    let dir = std::path::PathBuf::from(&app.opt.out_dir);
                    app.add_inputs(vec![dir]);
                    menu_open = false;
                }
                _ => {
                    if let Some(p) = sel_archive.clone() {
                        super::super::previewwin::open(app, p);
                    } else {
                        app.toast("先在列表里选中一个归档", false);
                    }
                    menu_open = false;
                }
            }
        }
    }
    if menu_open {
        let mr = sk.rect(DW - 158.0, y + 32.0, 146.0, 68.0);
        let (open, chosen) = add_pick_menu(sk, &p, mr, add_trigger, 30.0);
        menu_open = open;
        if let Some(folder) = chosen {
            app.pick(if folder {
                PendingPick::AddFolders
            } else {
                PendingPick::AddInputs
            });
        }
    }
    sk.ui.data_mut(|d| d.insert_temp(menu_key, menu_open));

    let list = sk.rect(0.0, y + 40.0, DW, h - 40.0);
    let mut remove = None;
    for (i, r) in sk.scroll_rows(list, n, ROW_H, "q-rows") {
        let path = files[i].clone();
        let is_dir = path.is_dir();
        // 分卷归档按归档本名与整组卷数显示（解压页）
        let is_volume = app.volume_of(&path).is_some();
        let (name, ext) = app.input_label(&path);
        let size = app.size_of(&path);
        let kind = if is_dir || is_volume {
            ext
        } else if ext.is_empty() {
            "文件".to_string()
        } else {
            format!("{ext} 文档")
        };
        let sub = format!("{} · {}", kind, path.display());
        let is_archive = !is_dir
            && crate::preview::kind_of(&name, is_volume) == crate::preview::Kind::Archive;
        let sel = app.ui.q_sel == Some(i);
        let mut s2 = sk.sub(list);
        let (removed, clicked, dbl) = prow(
            &mut s2,
            &p,
            r,
            &name,
            &sub,
            size,
            is_dir,
            i,
            sel,
            if is_archive { 56.0 } else { 0.0 },
        );
        if removed {
            remove = Some(i);
        }
        if clicked {
            app.ui.q_sel = Some(i);
        }
        if dbl && is_archive {
            app.ui.q_sel = Some(i);
            super::super::previewwin::open(app, path.clone());
        }
        // 右键命中区要先建：后面再建会把「操作」盖住，点击就落到整行上
        let resp = s2.ui.interact(r, egui::Id::new(("q-pv", i)), Sense::click());
        if resp.secondary_clicked() {
            app.ui.q_pv = Some((path.clone(), resp.ctx.pointer_latest_pos().unwrap_or_default()));
        }
        // 常显「操作」：与密码库行尾同一款文字动作（24 高、hover 浮底色）
        if is_archive {
            let br = Rect::from_center_size(
                Pos2::new(r.right() - 62.0, r.center().y),
                Vec2::new(44.0, 24.0),
            );
            if s2
                .text_action(br, egui::Id::new(("qrow-open", i)), "操作", true)
                .clicked()
            {
                app.ui.q_sel = Some(i);
                super::super::previewwin::open(app, path.clone());
            }
        }
    }
    // 选中一行后按 Enter 也能进，和双击同一条路
    if sk.ui.rect_contains_pointer(list)
        && !sk.ui.ctx().wants_keyboard_input()
        && sk.ui.input(|i| i.key_pressed(egui::Key::Enter))
    {
        if let Some(p) = sel_archive.clone() {
            super::super::previewwin::open(app, p);
        }
    }
    if let Some((path, pos)) = app.ui.q_pv.clone() {
        let header = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let is_archive =
            crate::preview::kind_of(&header, false) == crate::preview::Kind::Archive;
        let mut items: Vec<(&str, Option<Ic>, &str)> = Vec::new();
        if is_archive {
            items.push(("预览", Some(Ic::Image), ""));
            items.push(("解压到此处", Some(Ic::Extract), ""));
        }
        // 压缩包本身也能作为输入再压一层：输出名会自动避开同名
        items.push(("压缩", Some(Ic::Zip), ""));
        let ctx = sk.ui.ctx().clone();
        let (open, chosen) = widgets::popup_menu(&ctx, &p, pos, &header, &items);
        if !open {
            app.ui.q_pv = None;
        }
        if let Some(k) = chosen {
            app.ui.q_pv = None;
            match items[k].0 {
                "预览" => super::super::previewwin::open(app, path),
                "解压到此处" => app.extract_archive_here(path),
                _ => app.compress_now(&ctx, vec![path]),
            }
        }
    }
    if let Some(i) = remove {
        app.remove_input(i);
        app.ui.q_sel = None;
    }
}

/// 输出格式：一整张卡 + 等分分段（7z 走官方引擎，和 ZIP 并列）
pub(super) fn seg_card(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    let r = sk.rect(0.0, y, DW, 52.0);
    sk.fill(r, 12.0, p.card);
    let items = [
        (Format::Csa, "自研 .csa", "分块并行", Ic::Archive),
        (Format::Zip, "ZIP", "通用兼容", Ic::Zip),
        (Format::SevenZ, "7z", "高压缩比", Ic::Archive),
        (Format::Tar, "TAR", "打包 + 压缩", Ic::Layers),
        (Format::Raw, "单文件流", "无目录", Ic::Stream),
    ];
    let sw = DW / items.len() as f32;
    for (i, (f, title, hint, ic)) in items.iter().enumerate() {
        let x = i as f32 * sw;
        let sr = sk.rect(x, y, sw, 52.0);
        let resp = sk
            .ui
            .interact(sr, egui::Id::new(("seg", i)), Sense::click());
        let on = app.opt.format == *f;
        let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        let last = i + 1 == items.len();
        // 首尾分段必须跟着卡片外圆角走，否则悬停底色会探出直角边
        let cr = CornerRadius {
            nw: if i == 0 { 11 } else { 0 },
            sw: if i == 0 { 11 } else { 0 },
            ne: if last { 11 } else { 0 },
            se: if last { 11 } else { 0 },
        };
        if on {
            sk.painter().rect_filled(sr, cr, p.sel);
        } else if hv > 0.001 {
            sk.painter()
                .rect_filled(sr, cr, theme::alpha(p.card_alt, (200.0 * hv) as u8));
        }
        // 段间发丝线
        if i > 0 {
            sk.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(sk.x(x), sk.y(y) + 1.0),
                    Vec2::new(1.0, 50.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
        }
        let (fg, sub) = if on { (p.text, p.text3) } else { (p.text2, p.text3) };
        let icb = Rect::from_center_size(
            Pos2::new(sk.x(x + 28.0), sk.y(y + 26.0)),
            Vec2::splat(24.0),
        );
        // 选中态用实心强调底 + 白字形：半透明蓝底配蓝字形，深色主题下
        // 几乎糊成一个色块（浅色主题反而看得清，所以一直没暴露）。
        sk.fill(
            icb,
            7.0,
            if on {
                p.accent
            } else if p.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 13)
            } else {
                theme::alpha(p.text, 12)
            },
        );
        widgets::icon(
            &sk.painter(),
            icb.center(),
            14.0,
            *ic,
            if on { p.on_accent } else { p.text3 },
            1.7,
            p.card,
        );
        sk.text(x + 50.0, y + 20.0, Align2::LEFT_CENTER, *title, theme::semibold(12.5), fg);
        sk.text(x + 50.0, y + 35.0, Align2::LEFT_CENTER, *hint, theme::ui(10.5), sub);
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.set_format(*f);
        }
    }
    sk.stroke(r, 12.0, p.border, 1.0);
}

/// 压缩算法：一整张卡 + 4 列网格，只留发丝线。返回卡片高度。
///
/// `Store` 不给单文件流：没有压缩流可言，放进网格只会让「开始」被拦下。
pub(super) fn algo_grid(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let algos: &[Algo] = if app.opt.format == Format::Raw {
        &Algo::STREAM
    } else {
        &Algo::ALL
    };
    const COLS: usize = 4;
    let rows = algos.len().div_ceil(COLS);
    let h = rows as f32 * 48.0;
    let r = sk.rect(0.0, y, DW, h);
    sk.fill(r, 12.0, p.card);
    for (i, a) in algos.iter().enumerate() {
        let col = i % COLS;
        let row = i / COLS;
        let cx = col as f32 * 250.0;
        let cy = y + row as f32 * 48.0;
        let cr = sk.rect(cx, cy, 250.0, 48.0);
        let resp = sk
            .ui
            .interact(cr, egui::Id::new(("acell", i)), Sense::click());
        let on = app.opt.algo == *a;
        let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
        // 贴到卡片边缘的格子必须跟着卡片外圆角走：选中填色是直角的，
        // 压到 12px 圆角上会在拐角露出一个尖角。最后一格不一定在第 4 列。
        let last_row = row + 1 == rows;
        let last_col = if last_row {
            (algos.len() - 1) % COLS
        } else {
            COLS - 1
        };
        let cc = CornerRadius {
            nw: if col == 0 && row == 0 { 11 } else { 0 },
            ne: if col == last_col && row == 0 { 11 } else { 0 },
            sw: if col == 0 && last_row { 11 } else { 0 },
            se: if col == last_col && last_row { 11 } else { 0 },
        };
        if on {
            sk.painter().rect_filled(cr, cc, p.sel);
        } else if hv > 0.001 {
            sk.painter()
                .rect_filled(cr, cc, theme::alpha(p.card_alt, (170.0 * hv) as u8));
        }
        // 分隔线
        if col > 0 {
            sk.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(sk.x(cx), sk.y(cy)),
                    Vec2::new(1.0, 48.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
        }
        if row > 0 && col == 0 {
            sk.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(sk.x(0.0), sk.y(cy)),
                    Vec2::new(sk.w(DW), 1.0),
                ),
                CornerRadius::ZERO,
                p.divider,
            );
        }
        let name = a.label();
        let cname = a.cname();
        let (sp, ra) = (a.speed() as f32 * 20.0, a.ratio() as f32 * 20.0);
        let fg = if on { p.text } else { p.text2 };
        sk.text(cx + 14.0, cy + 15.0, Align2::LEFT_CENTER, name, theme::semibold(12.5), fg);
        let nw = sk.measure(name, &theme::semibold(12.5));
        sk.text(
            cx + 14.0 + nw + 6.0,
            cy + 16.0,
            Align2::LEFT_CENTER,
            cname,
            theme::ui(10.0),
            p.text3,
        );
        // 两根 3px 指标条
        for (k, (lb, v)) in [("速度", sp), ("压缩", ra)].iter().enumerate() {
            let bx = cx + 14.0 + k as f32 * 118.0;
            sk.text(bx, cy + 32.0, Align2::LEFT_CENTER, *lb, theme::ui(9.0), p.text3);
            let track = Rect::from_min_size(
                Pos2::new(sk.x(bx + 20.0), sk.y(cy + 32.0) - 1.5),
                Vec2::new(sk.w(76.0), 3.0),
            );
            sk.painter().rect_filled(
                track,
                CornerRadius::same(2),
                if p.dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 26)
                } else {
                    theme::alpha(p.text, 20)
                },
            );
            sk.painter().rect_filled(
                Rect::from_min_size(
                    track.min,
                    Vec2::new(track.width() * v / 100.0, 3.0),
                ),
                CornerRadius::same(2),
                if on {
                    p.accent
                } else if p.dark {
                    Color32::from_rgb(0x9E, 0xA4, 0xB6)
                } else {
                    Color32::from_rgb(0x5A, 0x62, 0x78)
                },
            );
        }
        if resp.hovered() {
            sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.set_algo(*a);
        }
    }
    sk.stroke(r, 12.0, p.border, 1.0);
    h
}

/// 参数卡组：左列按需叠卡，返回这一列占用的总高度。
///
/// 规则（见 DEVELOPMENT.md「控件与版式规范」）：
/// * 当前格式与算法真正支持的参数才画卡，不支持就整项不画；
/// * 支持但此刻不可调（固定等级的算法）保留滑杆，右端固定显示「—」；
/// * 编码器由格式固定时（ZIP / 7z）不画算法网格，改画一行说明。
fn param_cards(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let mut h = perf_card(app, sk, y);
    let opt_y = y + h + 12.0;
    let opt_h = match app.opt.format {
        Format::Csa => csa_opts(app, sk, opt_y),
        Format::Zip => split_card(app, sk, opt_y),
        Format::SevenZ => sevenz_opts(app, sk, opt_y),
        // TAR 只打包、单文件流没有容器选项：这一列不画第二张卡
        Format::Tar | Format::Raw => 0.0,
    };
    if opt_h > 0.0 {
        h += 12.0 + opt_h;
    }
    h
}

/// 左列参数卡的统一骨架：卡内小标题 + 按行数推高度。
/// 首行中心 46，之后每行 36，末行到卡底 26（与旧参数卡同一套度量）。
fn param_card(sk: &mut Sk, y: f32, rows: usize, title: &str) -> f32 {
    let p = sk.pal.clone();
    let last_cy = y + 46.0 + rows.saturating_sub(1) as f32 * 36.0;
    sk.card_auto(0.0, y, 490.0, last_cy);
    sk.text(18.0, y + 19.0, Align2::LEFT_CENTER, title, theme::ui(11.5), p.text3);
    last_cy - y + crate::layout::TAIL_DY
}

/// 等级 + 线程。线程只在真正影响编码时出现（见 `Format::uses_threads`）。
fn perf_card(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let threads = app.opt.format.uses_threads(app.opt.algo);
    let h = param_card(sk, y, 1 + threads as usize, "压缩参数");

    // 列：标签 / 拉杆 / 数值
    let lx = 18.0;
    let tx = 58.0;
    let vx = 472.0;

    // 等级：范围按格式给（ZIP / 7z 固定 0–9），不借用算法的 0..0
    let (lo, hi) = app.opt.format.level_range(app.opt.algo);
    let has_level = app.opt.format.has_level(app.opt.algo);
    let lv_cy = y + 46.0;
    sk.text(lx, lv_cy, Align2::LEFT_CENTER, "等级", theme::ui(12.0), p.text2);
    let mut lv = if has_level {
        app.opt.level.clamp(lo, hi)
    } else {
        lo
    };
    let sr = sk.rect(tx, lv_cy - 2.0, 442.0 - tx, 4.0);
    sk.slider(sr, &mut lv, lo, hi);
    app.opt.level = lv;
    sk.text(
        vx,
        lv_cy,
        Align2::RIGHT_CENTER,
        if has_level { lv.to_string() } else { "—".into() },
        theme::mono(11.0),
        p.accent,
    );

    if threads {
        let th_cy = y + 82.0;
        sk.text(lx, th_cy, Align2::LEFT_CENTER, "线程", theme::ui(12.0), p.text2);
        let mut th = app.opt.threads as i32;
        let sr = sk.rect(tx, th_cy - 2.0, 332.0, 4.0);
        if sk.slider(sr, &mut th, 1, app.sys.hw.logical.max(1) as i32).changed() {
            app.opt.threads = th.max(1) as usize;
        }
        // 「自动」放在数值左边，拉杆就够短，不会和数字挤在一起
        let auto = sk.rect(398.0, th_cy - 12.0, 50.0, 24.0);
        if sk.button(auto, "自动", None, Btn::Card).clicked() {
            app.opt.threads =
                crate::engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
        }
        sk.text(
            vx,
            th_cy,
            Align2::RIGHT_CENTER,
            app.opt.threads.to_string(),
            theme::mono(11.0),
            p.accent,
        );
    }
    h
}

/// CSA 专属：分块大小与 BLAKE3 校验（其它格式的引擎不读这两个参数）。
fn csa_opts(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let h = param_card(sk, y, 2, "分块与校验");
    let lx = 18.0;
    let tx = 58.0;

    let blk_cy = y + 46.0;
    sk.text(lx, blk_cy, Align2::LEFT_CENTER, "分块", theme::ui(12.0), p.text2);
    let sel = match app.opt.block_mb {
        1 => 0,
        2 => 1,
        4 => 2,
        8 => 3,
        _ => 4,
    };
    if let Some(i) = sk.seg(
        tx,
        blk_cy - 14.0,
        &["1M", "2M", "4M", "8M", "16M"],
        sel,
        34.0,
        "blk",
    ) {
        app.opt.block_mb = [1, 2, 4, 8, 16][i];
    }

    let vf_cy = y + 82.0;
    sk.text(lx, vf_cy, Align2::LEFT_CENTER, "校验", theme::ui(12.0), p.text2);
    if sk.switch(tx, vf_cy, app.opt.verify).clicked() {
        app.opt.verify = !app.opt.verify;
    }
    sk.text(tx + 40.0, vf_cy, Align2::LEFT_CENTER, "BLAKE3", theme::ui(11.5), p.text2);
    h
}

/// 分卷预设（值 MB / 标签），ZIP 与 7z 共用六档；之后是「自定义」。
///
/// 「4G」取 4000 MB 而不是 4096 MB：ZIP 的 WinZip 分卷按 32 位卷内偏移校验，
/// 单卷上限是 4 GiB−1 字节；4096 MB 正好等于 2^32，会超出一字节被拒。
/// 4000 MB = 4.0 GB（十进制），给 ZIP 留出余量，7z 也用同一档，避免两个格式的
/// 同名档位对应不同大小。
const VOLS: &[(u32, &str)] = &[
    (0, "关"),
    (100, "100M"),
    (500, "500M"),
    (1024, "1G"),
    (2048, "2G"),
    (4000, "4G"),
];
const VOL_CUSTOM: usize = VOLS.len();

fn vol_seg(app: &mut App, sk: &mut Sk, x: f32, cy: f32, id: &str) {
    let mut labels: Vec<&str> = VOLS.iter().map(|p| p.1).collect();
    labels.push("自定义");
    let preset = VOLS.iter().position(|p| p.0 == app.opt.vol_mb);
    let sel = if app.vol_custom {
        VOL_CUSTOM
    } else {
        preset.unwrap_or(0)
    };
    if let Some(i) = sk.seg(x, cy - 14.0, &labels, sel, 34.0, id) {
        if i == VOL_CUSTOM {
            app.vol_custom = true;
            // 从预设切过来时先填当前值，输入框不会是空的
            if app.vol_text.trim().is_empty() {
                app.vol_text = if app.opt.vol_mb > 0 {
                    app.opt.vol_mb.to_string()
                } else {
                    "500".into()
                };
            }
            if let Ok(v) = app.vol_text.trim().parse::<u32>() {
                if (1..=app.opt.format.vol_max_mb()).contains(&v) {
                    app.opt.vol_mb = v;
                }
            }
        } else {
            app.vol_custom = false;
            app.opt.vol_mb = VOLS[i].0;
            app.vol_text = if VOLS[i].0 == 0 {
                String::new()
            } else {
                VOLS[i].0.to_string()
            };
        }
    }
}

/// 自定义分卷输入行：输入 MB，实时夹到当前格式允许的范围。
/// 输入不合法时保留上一次的有效值，并在右侧给出范围提示。
fn vol_custom_row(app: &mut App, sk: &mut Sk, x: f32, cy: f32) {
    let p = sk.pal.clone();
    sk.text(18.0, cy, Align2::LEFT_CENTER, "自定义", theme::ui(12.0), p.text2);
    let _ = sk.edit_field(
        x,
        cy - 17.0,
        110.0,
        34.0,
        &mut app.vol_text,
        "例如 800",
        true,
        &[],
    );
    sk.text(x + 118.0, cy, Align2::LEFT_CENTER, "MB", theme::ui(11.5), p.text2);
    let max = app.opt.format.vol_max_mb();
    match app.vol_text.trim().parse::<u32>() {
        Ok(v) if (1..=max).contains(&v) => {
            app.opt.vol_mb = v;
            sk.text(
                x + 154.0,
                cy,
                Align2::LEFT_CENTER,
                format!("单卷 {v} MB"),
                theme::ui(11.0),
                p.text3,
            );
        }
        _ => {
            sk.text(
                x + 154.0,
                cy,
                Align2::LEFT_CENTER,
                format!("请输入 1–{max} MB"),
                theme::ui(11.0),
                p.warn,
            );
        }
    }
}

/// ZIP 专属：WinZip 分卷（`.z01…zip`）。
fn split_card(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let custom = app.vol_custom;
    let h = param_card(sk, y, 1 + custom as usize, "分卷");
    let cy = y + 46.0;
    sk.text(18.0, cy, Align2::LEFT_CENTER, "大小", theme::ui(12.0), p.text2);
    vol_seg(app, sk, 58.0, cy, "vol");
    if custom {
        vol_custom_row(app, sk, 58.0, y + 82.0);
    }
    h
}

/// 7z 专属：分卷、固实、字典。头加密跟密码走，画在密码卡里。
fn sevenz_opts(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let custom = app.vol_custom;
    let h = param_card(sk, y, 3 + custom as usize, "7z 选项");
    let lx = 18.0;
    let tx = 58.0;
    let vx = 472.0;

    let vol_cy = y + 46.0;
    sk.text(lx, vol_cy, Align2::LEFT_CENTER, "分卷", theme::ui(12.0), p.text2);
    vol_seg(app, sk, tx, vol_cy, "vol");

    let mut row = 82.0;
    if custom {
        vol_custom_row(app, sk, tx, y + row);
        row += 36.0;
    }

    let so_cy = y + row;
    sk.text(lx, so_cy, Align2::LEFT_CENTER, "固实", theme::ui(12.0), p.text2);
    if sk.switch(tx, so_cy, app.opt.solid).clicked() {
        app.opt.solid = !app.opt.solid;
    }
    sk.text(tx + 40.0, so_cy, Align2::LEFT_CENTER, "多文件共享字典", theme::ui(11.5), p.text2);

    let dic_cy = y + row + 36.0;
    sk.text(lx, dic_cy, Align2::LEFT_CENTER, "字典", theme::ui(12.0), p.text2);
    // 等级 0 是 7-Zip 的 Copy 方法，官方处理器不接受字典参数：
    // 保留行位，数值固定「—」，不画一个拖了也不生效的滑杆。
    if app.opt.level > 0 {
        let mut d = match app.opt.dict_mb {
            16 => 4,
            32 => 5,
            64 => 6,
            128 => 7,
            _ => 8,
        };
        let sr = sk.rect(tx, dic_cy - 2.0, 442.0 - tx, 4.0);
        if sk.slider(sr, &mut d, 4, 8).changed() {
            app.opt.dict_mb = 1u32 << d as u32; // 4..=8 → 16..=256 MB
        }
        sk.text(
            vx,
            dic_cy,
            Align2::RIGHT_CENTER,
            format!("{}M", app.opt.dict_mb),
            theme::mono(11.0),
            p.accent,
        );
    } else {
        sk.text(
            130.0,
            dic_cy,
            Align2::LEFT_CENTER,
            "等级 0 不用字典",
            theme::ui(11.0),
            p.text3,
        );
        sk.text(vx, dic_cy, Align2::RIGHT_CENTER, "—", theme::mono(11.0), p.text3);
    }
    h
}

pub(super) fn out_pane(app: &mut App, sk: &mut Sk, y: f32) {
    let p = sk.pal.clone();
    sk.card(510.0, y, 490.0, 180.0);
    sk.text(528.0, y + 19.0, Align2::LEFT_CENTER, "输出", theme::ui(11.5), p.text3);

    // 地址框里只放目录：能输入、能粘贴
    let same = app.opt.same_dir;
    // 「存到源目录」开着时框里给实际会落盘的目录：一改就自动关掉开关，
    // 不显示一个不生效的路径（跟「更改」选完文件夹的结果一致）
    let mut buf = if same {
        app.resolve_out().display().to_string()
    } else {
        app.opt.out_dir.clone()
    };
    let before = buf.clone();
    if sk.addr_field(528.0, y + 31.0, 454.0, 34.0, &mut buf, "输出目录", same, &["更改"])
        == Some(0)
    {
        app.pick(PendingPick::BrowseOut);
    }
    if buf != before {
        app.opt.out_dir = buf;
        app.opt.same_dir = false;
    }

    // 文件名：留空就按输入推导（文件夹名 / 文件名），占位提示里给出推导结果，
    // 扩展名按当前格式补——所以只写「备份」也能得到「备份.zip」
    let auto = app.out_file_name();
    sk.text(528.0, y + 90.0, Align2::LEFT_CENTER, "文件名", theme::ui(11.5), p.text3);
    sk.edit_field(
        570.0,
        y + 73.0,
        412.0,
        34.0,
        &mut app.opt.out_name,
        &format!("留空自动：{auto}"),
        true,
        &[],
    );

    let cy = y + 124.0;
    if sk.switch(528.0, cy, app.opt.same_dir).clicked() {
        app.opt.same_dir = !app.opt.same_dir;
    }
    sk.text(568.0, cy, Align2::LEFT_CENTER, "存到源目录", theme::ui(11.5), p.text2);
    if sk.switch(672.0, cy, app.opt.open_after).clicked() {
        app.opt.open_after = !app.opt.open_after;
        app.ui.prefs.open_after = app.opt.open_after;
    }
    sk.text(712.0, cy, Align2::LEFT_CENTER, "完成后打开", theme::ui(11.5), p.text2);

    // 说明行：真的会落盘的那个名字（自定义 + 补好的扩展名），后面接估算
    let total = app.total_input();
    let eta = if total == 0 {
        "选好文件后显示预计大小与耗时".to_string()
    } else {
        let name = app.out_file_name();
        // 仅存储 / ZIP、7z 的 0 级都几乎不缩小，别按 0.62 报一个假数字
        let plain = app.opt.algo == Algo::Store
            || (matches!(app.opt.format, Format::Zip | Format::SevenZ) && app.opt.level == 0);
        let out = if plain {
            total
        } else {
            (total as f64 * 0.62) as u64
        };
        let secs = total as f64 / (app.opt.threads.max(1) as f64 * 9.0e6);
        format!(
            "{name} · 压缩后约 {} · 预计 {}",
            widgets::human_bytes(out),
            widgets::human_time(secs)
        )
    };
    // 名字放最前：万一名字特别长，被省略号吃掉的是后面的估算，不是文件名
    sk.text_clip(528.0, y + 154.0, 454.0, &eta, theme::ui(11.5), p.text3);
}

/// 压缩密码：密码 + 确认两个框，列位置与解压页「解压密码 / 解压到」对齐。
/// 两次输入不一致时，开始按钮不可点，原因写在悬停提示里（见 `App::start_blocker`）。
///
/// 7z 多一行「加密文件名」（`-hp`）：它只对加密包有意义，所以跟着密码卡走，
/// 不单独占一张卡。返回卡片高度。
pub(super) fn pw_pane(app: &mut App, sk: &mut Sk, y: f32) -> f32 {
    let p = sk.pal.clone();
    let sevenz = app.opt.format == Format::SevenZ;
    // 卡高 80：标题中心线 21（11.5 号字约 15 高，字顶离卡顶约 13.5），
    // 输入框 33～67，框底到卡底 13——上下留白一致。7z 再加一行。
    let h = if sevenz { 124.0 } else { 80.0 };
    sk.card(0.0, y, DW, h);

    // 两边都输了才比较：输入到一半不打扰
    let pw_empty = app.pw.comp_pw.trim().is_empty();
    let pw2_empty = app.pw.comp_pw2.trim().is_empty();
    let mismatch = !pw_empty
        && !pw2_empty
        && app.pw.comp_pw.trim() != app.pw.comp_pw2.trim();

    sk.text(18.0, y + 21.0, Align2::LEFT_CENTER, "压缩密码", theme::ui(11.5), p.text3);
    sk.text(
        518.0,
        y + 21.0,
        Align2::LEFT_CENTER,
        if mismatch { "两次输入不一致" } else { "确认密码" },
        theme::ui(11.5),
        if mismatch { p.err } else { p.text3 },
    );
    let supports = matches!(app.opt.format, Format::Zip | Format::SevenZ);
    sk.text(
        DW - 18.0,
        y + 21.0,
        Align2::RIGHT_CENTER,
        if supports {
            "留空则不加密 · AES-256"
        } else {
            "当前格式不支持加密，请清空密码"
        },
        theme::ui(11.5),
        if supports { p.text3 } else { p.warn },
    );

    let acts: &[&str] = if app.pw.comp_show_pw { &["隐藏"] } else { &["显示"] };
    if let Some(0) = sk.edit_field(
        18.0,
        y + 33.0,
        484.0,
        34.0,
        &mut app.pw.comp_pw,
        "输入密码",
        app.pw.comp_show_pw,
        acts,
    ) {
        app.pw.comp_show_pw = !app.pw.comp_show_pw;
    }
    sk.edit_field(
        518.0,
        y + 33.0,
        464.0,
        34.0,
        &mut app.pw.comp_pw2,
        "再输一次",
        app.pw.comp_show_pw,
        &[],
    );

    if sevenz {
        sk.hair(18.0, y + 80.0, DW - 36.0);
        let cy = y + 102.0;
        if sk.switch(18.0, cy, app.opt.head_encrypt).clicked() {
            app.opt.head_encrypt = !app.opt.head_encrypt;
        }
        sk.text(58.0, cy, Align2::LEFT_CENTER, "加密文件名", theme::ui(11.5), p.text2);
        let hint = if pw_empty {
            "需先设置密码"
        } else {
            "-hp · 头信息也一起加密"
        };
        sk.text(130.0, cy, Align2::LEFT_CENTER, hint, theme::ui(11.0), p.text3);
    }
    h
}

/// 压缩输出的主文件名（不含扩展名）。任务窗口的准备页也要显示「将生成什么」，一并复用。
pub(in crate::app) fn compress_stem(app: &App) -> String {
    match (app.files.comp_inputs.len(), app.files.comp_inputs.first()) {
        (0, _) => "归档".to_string(),
        (1, Some(p0)) if p0.is_file() => engine::archive::base_stem(p0),
        (_, Some(p0)) => p0
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into()),
        _ => "archive".into(),
    }
}
