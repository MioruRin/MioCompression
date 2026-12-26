use super::*;

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

pub(super) fn wrap_lines(
    ui: &mioui::Ui,
    text: &str,
    font: &mioui::FontId,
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

pub(super) fn pv_tex(app: &ArchiveScreen, name: &str) -> Option<mioui::TextureHandle> {
    app.tex().get(name).cloned()
}

pub(super) fn sys_tex(
    app: &mut ArchiveScreen,
    ctx: &mioui::Context,
    ext: &str,
) -> Option<mioui::TextureHandle> {
    app.system_texture(ctx, ext)
}
