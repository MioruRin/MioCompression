//! A non-modal empty state with two independent recovery paths.
use super::{
    buttons::{button_at, BtnKind},
    icons::Ic,
    motion::icon_intent,
    paper::{illustration, Paper},
    theme, Pal,
};
use crate::*;

pub struct Recovery<'a> {
    pub art: Paper,
    pub title: &'a str,
    pub description: &'a str,
    pub primary: (&'a str, Ic),
    pub secondary: (&'a str, Ic),
}

impl Recovery<'_> {
    /// The host owns the actions. Background and illustration never take focus.
    pub fn show(&self, ui: &Ui, p: &Pal, bounds: Rect) -> [Response; 2] {
        let paint = ui
            .painter()
            .with_clip_rect(bounds.intersect(ui.clip_rect()));
        let width = (bounds.width() - 32.).clamp(1., 500.);
        let full = self.description.trim();
        let font = theme::ui(13.);
        let wrapped = paint.layout(full.to_string(), font.clone(), p.text2, width);
        let mut lines: Vec<String> = wrapped
            .rows
            .iter()
            .take(3)
            .map(|r| r.glyphs.iter().map(|g| g.chr).collect())
            .collect();
        let overflow = wrapped.rows.len() > lines.len();
        if overflow {
            if let Some(line) = lines.last_mut() {
                line.push('…');
                *line = ellipsize(ui, line, &font, width);
            }
        }
        let stack = bounds.width() < 312.;
        let height = bounds.height();
        let has_art = height >= 288.;
        let middle = bounds.center() - vec2(0., (height * 0.038).min(30.));
        let scale = (height / 590.).clamp(1., 1.18);
        let art_h = if has_art { 94. * scale + 28. } else { 0. };
        let detail_h = lines.len() as f32 * 20.;
        let buttons_h = if stack { 84. } else { 38. };
        let top = middle.y - (art_h + 32. + detail_h + 22. + buttons_h) * 0.5;
        let title_y = top + art_h + 11.;
        let info_y = title_y + 29.;
        let y = top + art_h + 32. + detail_h + 22. + 19.;
        let button_width = |text: &str, font| (paint.text_width(text, &font) + 60.).max(116.);
        let left = button_width(self.primary.0, theme::semibold(14.));
        let right = button_width(self.secondary.0, theme::ui(13.));
        let button = |x, y, w| Rect::from_center_size(pos2(x, y), vec2(w, 38.));
        let (a, b) = if stack {
            let w = left.max(right).min(width);
            (button(middle.x, y, w), button(middle.x, y + 46., w))
        } else {
            (
                button(middle.x - (right + 12.) / 2., y, left),
                button(middle.x + (left + 12.) / 2., y, right),
            )
        };
        let id = ui.id().with("recovery");
        let primary = button_at(
            ui,
            p,
            a,
            id.with("open"),
            self.primary.0,
            self.primary.1,
            BtnKind::Primary,
        );
        let secondary = button_at(
            ui,
            p,
            b,
            id.with("retry"),
            self.secondary.0,
            self.secondary.1,
            BtnKind::Secondary,
        );
        if has_art {
            illustration(
                &paint,
                p,
                pos2(middle.x, top + 47. * scale),
                scale,
                self.art,
                icon_intent(&primary).max(icon_intent(&secondary)),
            );
        }
        paint.text(
            pos2(middle.x, title_y),
            Align2::CENTER_CENTER,
            self.title,
            theme::semibold(18.),
            p.text,
        );
        for (i, line) in lines.iter().enumerate() {
            paint.text(
                pos2(middle.x, info_y + 20. * i as f32),
                Align2::CENTER_CENTER,
                line,
                font.clone(),
                p.text2,
            );
        }
        if overflow {
            let region = Rect::from_center_size(
                pos2(middle.x, info_y - 10. + detail_h / 2.),
                vec2(width, detail_h),
            );
            ui.interact(region, id.with("details"), Sense::hover())
                .on_hover_text(full);
        }
        [primary, secondary]
    }
}
