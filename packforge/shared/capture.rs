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

/// Physical input must not alter fixtures. The caller adds scripted input after this hook.
pub fn isolate(input: &mut mioui::RawInput) {
    if scripted() {
        clear_external(input);
    }
}
fn clear_external(input: &mut mioui::RawInput) {
    input
        .events
        .retain(|e| matches!(e, mioui::Event::Screenshot { .. }));
    input.modifiers = Default::default();
    input.dropped_files.clear();
    input.hovered_files.clear();
}
#[test]
fn capture_keeps_host_image_and_drops_physical_hover() {
    let mut input = mioui::RawInput::default();
    input
        .events
        .push(mioui::Event::PointerMoved(mioui::pos2(40., 82.)));
    input.events.push(mioui::Event::Screenshot {
        image: std::sync::Arc::new(mioui::ColorImage::from_rgba_unmultiplied([1, 1], &[0; 4])),
    });
    input.modifiers = mioui::Modifiers::CTRL;
    clear_external(&mut input);
    assert!(matches!(
        input.events.as_slice(),
        [mioui::Event::Screenshot { .. }]
    ));
    assert!(!input.modifiers.ctrl);
}

pub struct Scripted;
impl mioui::extensions::InputPolicy for Scripted {
    fn accepts(&self, _: mioui::extensions::InputChannel) -> bool {
        false
    }
}
pub fn scripted() -> bool {
    std::env::var_os("MIO_SCREENSHOT_TO").is_some()
        || std::env::var_os("MIO_POPUP_SHOT").is_some()
        || (std::env::var_os("MIO_RENDER_PROBE").is_some()
            && std::env::var_os("MIO_LIVE_INPUT").is_none())
}
