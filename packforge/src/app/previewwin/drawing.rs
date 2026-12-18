use super::*;

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

pub(super) fn wrap_lines(
    ui: &egui::Ui,
    text: &str,
    font: &egui::FontId,
    width: f32,
) -> Vec<String> {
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

pub(super) fn sys_tex(
    app: &mut App,
    ctx: &egui::Context,
    ext: &str,
) -> Option<egui::TextureHandle> {
    if !app.pv.sys.contains_key(ext) {
        let (rgba, w, h) = crate::shellicon::icon_rgba(ext)?;
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let t = ctx.load_texture(format!("pvsys-{ext}"), img, egui::TextureOptions::LINEAR);
        app.pv.sys.insert(ext.to_string(), t);
    }
    app.pv.sys.get(ext).cloned()
}
