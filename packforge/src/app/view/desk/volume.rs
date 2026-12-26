use super::*;

pub(in crate::app) fn parse(text: &str, format: Format) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>()
        .ok()
        .filter(|&n| n <= format.vol_max_mb())
}

pub(super) fn row(
    ui: &mut Ui,
    p: &Pal,
    format: Format,
    text: &mut String,
    value: &mut u32,
) -> mioui::Response {
    let max = format.vol_max_mb();
    let title = widgets::field_caption(ui, p, "分卷大小 (MB)");
    title
        .clone()
        .on_hover_text("留空或填 0 不分卷。解压时需保留全部分卷。");
    let field = widgets::sized_edit(
        ui,
        p,
        ui.available_width(),
        TextEdit::singleline(text)
            .id_salt(("volume_mb", format.code()))
            .hint_text("不分卷"),
    );
    if let Some(n) = parse(text, format) {
        *value = n;
    } else {
        widgets::field_error(ui, p, field.interact_rect);
        ui.painter().text(
            title.rect.right_center(),
            Align2::RIGHT_CENTER,
            format!("0–{max}"),
            theme::ui(12.),
            p.err,
        );
    }
    field.on_hover_text(format!("请输入 0–{max} 的整数，留空或填 0 不分卷"))
}

#[test]
fn volume_edit_keeps_position_and_draft() {
    use mioui::{Event, RawInput};
    for (format, width, scale) in [(Format::Zip, 222., 1.), (Format::SevenZ, 328., 1.5)] {
        let ctx = mioui::Context::default();
        ctx.set_pixels_per_point(scale);
        let mut text = String::new();
        let mut value = 0;
        let mut frame = |events, focus| {
            let mut bounds = Rect::NOTHING;
            let mut next = Rect::NOTHING;
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    mioui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
                        let field = row(ui, &theme::pal(false), format, &mut text, &mut value);
                        if focus {
                            field.request_focus();
                        }
                        bounds = field.rect;
                        next = ui.label("下一行").rect;
                        assert!(bounds.right() <= ui.max_rect().right());
                    });
                },
            );
            ((bounds, next), text.clone(), value)
        };
        let (rects, _, _) = frame(vec![], false);
        assert_eq!(frame(vec![], true).0, rects);
        for (key, draft, n) in [
            ("5", "5", 5),
            ("0", "50", 50),
            ("0", "500", 500),
            ("000", "500000", 500),
        ] {
            assert_eq!(
                frame(vec![Event::Text(key.into())], false),
                (rects, draft.to_owned(), n)
            );
        }
        assert_eq!(
            frame(
                vec![
                    Event::Key {
                        key: mioui::Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: mioui::Modifiers::COMMAND
                    },
                    Event::Cut
                ],
                false
            ),
            (rects, String::new(), 0)
        );
    }
}
#[test]
fn volume_accepts_only_supported_sizes() {
    assert_eq!(parse("", Format::Zip), Some(0));
    assert_eq!(parse("0", Format::Zip), Some(0));
    assert_eq!(parse("4095", Format::Zip), Some(4095));
    assert_eq!(parse("4096", Format::Zip), None);
    assert_eq!(parse("65536", Format::SevenZ), Some(65536));
    for bad in ["65537", "1.5", "-1", "999999999999", "7 MB"] {
        assert_eq!(parse(bad, Format::SevenZ), None);
    }
}
