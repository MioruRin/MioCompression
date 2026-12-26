//! Shot-only adapter. Image encoding and file paths belong to the application.
pub fn capture(ctx: &mioui::Context) -> bool {
    let Some(path) = std::env::var_os("MIO_SCREENSHOT_TO") else {
        return false;
    };
    if let Some(image) = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            mioui::Event::Screenshot { image } => Some(image.clone()),
            _ => None,
        })
    }) {
        let pixels: Vec<_> = image
            .pixels
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect();
        image::save_buffer(
            std::path::PathBuf::from(path),
            &pixels,
            image.width() as u32,
            image.height() as u32,
            image::ColorType::Rgba8,
        )
        .expect("save UI capture");
        ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
        return true;
    }
    if ctx.cumulative_pass_nr() >= 3 {
        ctx.send_viewport_cmd(mioui::ViewportCommand::Screenshot(()));
    }
    ctx.request_repaint();
    false
}
