use super::*;

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

pub(super) fn icon_button(sk: &mut Sk, r: Rect, ic: Ic, on: bool, id: &str) -> bool {
    let resp = sk
        .ui
        .interact(r, egui::Id::new((id, "btn")), Sense::click());
    let tip = match id {
        "pv-side" => "目录栏",
        "pv-panel" => "文件预览栏",
        "pv-vl" => "列表视图",
        _ => "网格视图",
    };
    let resp = resp.on_hover_text(tip);
    let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);
    if on {
        sk.fill(r, theme::RADIUS as f32, sk.pal.accent_dim);
    } else if hv > 0.001 {
        sk.fill(
            r,
            theme::RADIUS as f32,
            theme::alpha(sk.pal.text, (15.0 * hv) as u8),
        );
    }
    let (color, bg) = if on {
        (sk.pal.accent, sk.pal.accent_dim)
    } else {
        (sk.pal.text3, sk.pal.bg)
    };
    sk.icon(r.center().x, r.center().y, 15.0, ic, color, 1.8, bg);
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

pub(super) fn seg_cell(sk: &mut Sk, r: Rect, ic: Ic, on: bool, id: &str) -> bool {
    let rr = r.shrink(2.0);
    let resp = sk
        .ui
        .interact(rr, egui::Id::new((id, "seg")), Sense::click());
    let tip = match id {
        "pv-side" => "目录栏",
        "pv-panel" => "文件预览栏",
        "pv-vl" => "列表视图",
        _ => "网格视图",
    };
    let resp = resp.on_hover_text(tip);
    let hv = widgets::motion(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let selected = widgets::motion(sk.ui.ctx(), resp.id.with("selected"), on, 0.16);
    sk.fill(rr, 5., theme::alpha(sk.pal.text, (12. * hv * (1. - selected)) as u8));
    sk.icon(
        rr.center().x,
        rr.center().y,
        13.0,
        ic,
        theme::mix(sk.pal.text3, sk.pal.text, selected.max(hv)),
        1.7,
        sk.pal.card_alt,
    );
    if resp.hovered() {
        sk.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

pub(super) fn wrap_lines(ui: &egui::Ui, text: &str, font: &egui::FontId, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut w = 0.0f32;
        for ch in para.chars() {
            let cw = ui.fonts(|f| f.glyph_width(font, ch));
            if w + cw > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
                w = 0.0;
            }
            line.push(ch);
            w += cw;
        }
        out.push(line);
    }
    out
}

// ---------------------------------------------------------------------------
// 纹理缓存：系统图标 + 从归档读出的图片
// ---------------------------------------------------------------------------

pub(super) fn pv_tex(app: &App, name: &str) -> Option<egui::TextureHandle> {
    app.pv.tex.get(name).cloned()
}

pub(super) fn sys_tex(app: &mut App, ctx: &egui::Context, ext: &str) -> Option<egui::TextureHandle> {
    if !app.pv.sys.contains_key(ext) {
        let (rgba, w, h) = crate::shellicon::icon_rgba(ext)?;
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let t = ctx.load_texture(format!("pvsys-{ext}"), img, egui::TextureOptions::LINEAR);
        app.pv.sys.insert(ext.to_string(), t);
    }
    app.pv.sys.get(ext).cloned()
}
