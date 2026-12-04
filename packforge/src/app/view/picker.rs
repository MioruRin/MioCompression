//! 主题色取色盘：色相条 + 明度/饱和度方块 + 十六进制输入。
//!
//! 沿用二级弹窗那套皮肤（`modal()`）。拖动时**即时生效**——整窗跟着变色，
//! 所见即所得；点「应用」才落盘，点「取消」退回打开前的颜色。

use super::*;

/// 明度/饱和度方块与色相条的网格数。用网格而不是两片大三角形：
/// 三角形之间的线性插值会在对角线上留一道亮暗分界，网格密了就看不出来。
const SN: usize = 20;
const SM: usize = 10;
const HN: usize = 72;

/// 某一色相下 (s, v) 的颜色 = 黑 → (白 → 色相) 的两次混合
fn sv_color(hue: Color32, s: f32, v: f32) -> Color32 {
    theme::mix(Color32::BLACK, theme::mix(Color32::WHITE, hue, s), v)
}

pub(super) fn accent_modal(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut dlg) = app.ui.accent_dlg.take() else {
        return;
    };
    let mut close = false;
    let mut apply = false;
    let mut cancel = false;

    let touched = modal(
        ctx,
        p,
        "accent",
        Vec2::new(400.0, 340.0),
        Some(app.ui.dlg_t0),
        |sk| {
            // 这一帧用户动过没有：没动过就不写回偏好，
            // 否则「只是打开看一下」也会把颜色按 HSV 往返算一遍（可能差 1 个色阶）
            let mut touched = false;
            sk.text(0.0, 11.0, Align2::LEFT_CENTER, "主题色", theme::semibold(16.0), p.text);
            sk.text(
                372.0,
                11.0,
                Align2::RIGHT_CENTER,
                "拖动即时预览",
                theme::ui(11.0),
                p.text3,
            );

            let hue = theme::from_hsv(dlg.h, 1.0, 1.0);
            let hue_c = Color32::from_rgb(hue[0], hue[1], hue[2]);
            // 拖动前后的 HSV：变过就重写 hex 文本，没变就别碰用户正在打的字
            let before_hsv = (dlg.h, dlg.s, dlg.v);

            // ---- 明度 / 饱和度方块 ----
            let sv = sk.rect(0.0, 36.0, 360.0, 144.0);
            let mut mesh = egui::epaint::Mesh::default();
            for j in 0..=SM {
                for i in 0..=SN {
                    let (s, v) = (i as f32 / SN as f32, 1.0 - j as f32 / SM as f32);
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: Pos2::new(
                            sv.left() + sv.width() * s,
                            sv.top() + sv.height() * (1.0 - v),
                        ),
                        uv: egui::epaint::WHITE_UV,
                        color: sv_color(hue_c, s, v),
                    });
                }
            }
            let row = SN + 1;
            for j in 0..SM {
                for i in 0..SN {
                    let a = (j * row + i) as u32;
                    let b = a + 1;
                    let c = a + row as u32;
                    let d = c + 1;
                    mesh.indices.extend([a, b, c, b, d, c]);
                }
            }
            sk.painter().add(egui::Shape::mesh(mesh));

            let sv_resp = sk
                .ui
                .interact(sv, egui::Id::new("accent-sv"), Sense::click_and_drag());
            if sv_resp.dragged() || sv_resp.clicked() {
                if let Some(q) = sk.ui.ctx().pointer_interact_pos() {
                    dlg.s = ((q.x - sv.left()) / sv.width()).clamp(0.0, 1.0);
                    dlg.v = (1.0 - (q.y - sv.top()) / sv.height()).clamp(0.0, 1.0);
                    touched = true;
                }
            }
            // 光标：方块是「拖一个点」，十字比箭头直观
            if sv_resp.hovered() || sv_resp.dragged() {
                sk.ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            let knob = Pos2::new(
                sv.left() + sv.width() * dlg.s,
                sv.top() + sv.height() * (1.0 - dlg.v),
            );
            sk.painter().circle_stroke(knob, 6.5, Stroke::new(3.0, Color32::WHITE));
            sk.painter().circle_stroke(knob, 8.0, Stroke::new(1.0, Color32::from_black_alpha(120)));

            // ---- 色相条 ----
            let hb = sk.rect(0.0, 192.0, 360.0, 14.0);
            for i in 0..HN {
                let t = i as f32 / HN as f32;
                let c = theme::from_hsv(t * 360.0, 1.0, 1.0);
                let seg = Rect::from_min_size(
                    Pos2::new(hb.left() + hb.width() * t, hb.top()),
                    Vec2::new(hb.width() / HN as f32 + 0.6, hb.height()),
                );
                sk.painter()
                    .rect_filled(seg, CornerRadius::ZERO, Color32::from_rgb(c[0], c[1], c[2]));
            }
            let h_resp = sk
                .ui
                .interact(hb.expand2(Vec2::new(0.0, 6.0)), egui::Id::new("accent-hue"), Sense::click_and_drag());
            if h_resp.dragged() || h_resp.clicked() {
                if let Some(q) = sk.ui.ctx().pointer_interact_pos() {
                    dlg.h = ((q.x - hb.left()) / hb.width()).clamp(0.0, 1.0) * 360.0;
                    touched = true;
                }
            }
            if h_resp.hovered() || h_resp.dragged() {
                sk.ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let hx = hb.left() + hb.width() * (dlg.h / 360.0);
            // 游标：实心白条 + 一圈暗描边。空心描边会被看成两根白线
            let mark = Rect::from_center_size(
                Pos2::new(hx, hb.center().y),
                Vec2::new(6.0, hb.height() + 6.0),
            );
            sk.painter()
                .rect_filled(mark, CornerRadius::same(3), Color32::WHITE);
            sk.painter().rect_stroke(
                mark,
                CornerRadius::same(3),
                Stroke::new(1.0, Color32::from_black_alpha(110)),
                egui::StrokeKind::Outside,
            );

            // ---- 十六进制 + 预览 ----
            let rgb = theme::from_hsv(dlg.h, dlg.s, dlg.v);
            // 拖过色盘：文本跟着走；只打字的话保持原样（否则「15F」会被立刻改写成六位）
            if (dlg.h, dlg.s, dlg.v) != before_hsv {
                dlg.hex = theme::hex(rgb);
                dlg.err = false;
            }
            let before = dlg.hex.clone();
            sk.edit_field(0.0, 222.0, 150.0, 34.0, &mut dlg.hex, "156DF5", true, &[]);
            if dlg.hex != before {
                touched = true;
                match theme::parse_hex(&dlg.hex) {
                    Some(c) => {
                        let (h, s, v) = theme::to_hsv(c);
                        dlg.h = h;
                        dlg.s = s;
                        dlg.v = v;
                        dlg.err = false;
                    }
                    None => dlg.err = true,
                }
            }
            if dlg.err {
                sk.stroke(sk.rect(0.0, 222.0, 150.0, 34.0), 9.0, p.err, 1.2);
            }
            let sw = sk.rect(158.0, 222.0, 34.0, 34.0);
            sk.fill(sw, 9.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            sk.stroke(sw, 9.0, p.border, 1.0);
            sk.text(
                202.0,
                228.0,
                Align2::LEFT_CENTER,
                "浅色 / 深色会各自调整明度",
                theme::ui(11.0),
                p.text3,
            );
            sk.text(
                202.0,
                248.0,
                Align2::LEFT_CENTER,
                "选中底、悬停色由它派生",
                theme::ui(11.0),
                p.text3,
            );

            if sk
                .mbtn(sk.rect(184.0, 268.0, 76.0, 32.0), "取消", None, false)
                .clicked()
            {
                cancel = true;
            }
            if sk
                .mbtn(sk.rect(272.0, 268.0, 88.0, 32.0), "应用", Some(Ic::Check), true)
                .clicked()
            {
                apply = true;
            }
            touched
        },
    );

    // 拖动 / 输十六进制都即时生效（不叠过渡，跟手）
    let live = theme::hex(theme::from_hsv(dlg.h, dlg.s, dlg.v));
    if touched && !apply && !cancel && !dlg.err && app.ui.prefs.accent != live {
        app.ui.prefs.accent = live.clone();
        app.ui.prefs.follow_accent = false;
        app.ui.accent_buf = None;
        app.theme_now(ctx);
    }
    if apply {
        app.ui.prefs.accent = live;
        app.ui.prefs.follow_accent = false;
        app.ui.accent_buf = None;
        app.retarget(ctx, 0.2);
        close = true;
    }
    if cancel {
        app.ui.prefs.accent = dlg.orig.clone();
        app.ui.accent_buf = None;
        app.retarget(ctx, 0.2);
        close = true;
    }
    app.ui.accent_dlg = if close { None } else { Some(dlg) };
}
