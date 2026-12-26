//! 文件表头、列宽、单元格与行尾操作。
use super::*;

pub fn file_kind(name: &str, folder: bool) -> String {
    if folder {
        return "文件夹".into();
    }
    let ext = crate::preview::ext_of(name);
    if ext.is_empty() || ext.chars().all(|c| c.is_ascii_digit()) {
        "文件".into()
    } else {
        ext.to_uppercase()
    }
}

pub fn file_icon(name: &str, folder: bool) -> Ic {
    use crate::preview::Kind;
    match crate::preview::kind_of(name, folder) {
        Kind::Folder => Ic::Folder,
        Kind::Image => Ic::Image,
        Kind::Text => Ic::Doc,
        Kind::Video => Ic::Video,
        Kind::Audio => Ic::Music,
        Kind::Archive => Ic::Zip,
        Kind::File => Ic::File,
    }
}

// ---- 文件表：与归档管理列表（previewwin::table）同一款式 ----------------------
/// The leading glyph identifies the item, while actions stay neutral and unframed.
pub fn entry_glyph(painter: &mioui::Painter, p: &Pal, at: Pos2, ic: Ic) {
    object(painter, p, at, 19., ic);
}

pub const FILE_ROW_H: f32 = 36.0;
pub const FILE_HEAD_H: f32 = 30.0;
const FILE_KIND_W: f32 = 54.0;
const FILE_SIZE_W: f32 = 76.0;
/// 文件行默认列位：名称（含图标与动作区）。供表头与行共用，保证列线对齐。
pub fn file_cols(right: f32, actions_w: f32) -> (f32, f32) {
    let size_r = right - actions_w - 6.;
    (size_r - FILE_SIZE_W - 14. - FILE_KIND_W, size_r)
}

/// 文件表表头：名称 / 类型 / 大小。底色、字号与列位都和归档管理表头一致。
pub fn file_head(ui: &mut Ui, p: &Pal, actions_w: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(mioui::vec2(w, FILE_HEAD_H), Sense::hover());
    paint_file_head(ui, p, rect, actions_w);
}

pub fn table_header(ui: &Ui, p: &Pal, r: Rect) {
    ui.painter().rect_filled(
        r.shrink2(mioui::vec2(0., 1.)),
        theme::RADIUS,
        theme::mix(p.bg, p.text, if p.dark { 0.049 } else { 0.032 }),
    );
}
pub fn paint_file_head(ui: &Ui, p: &Pal, rect: Rect, actions_w: f32) {
    let (kind_x, size_r) = file_cols(rect.right(), actions_w);
    let painter = ui.painter();
    table_header(ui, p, rect);
    let cy = rect.center().y;
    let font = theme::ui(12.);
    painter.text(
        Pos2::new(rect.left() + 40., cy),
        Align2::LEFT_CENTER,
        "名称",
        font.clone(),
        p.text3,
    );
    if rect.width() >= 418. {
        painter.text(
            Pos2::new(kind_x, cy),
            Align2::LEFT_CENTER,
            "类型",
            font.clone(),
            p.text3,
        );
    }
    painter.text(
        Pos2::new(size_r, cy),
        Align2::RIGHT_CENTER,
        "大小",
        font,
        p.text3,
    );
}

/// 文件行底：悬停浅底 + 底部内缩 16 的发丝线（同归档管理列表），返回悬停进度。
pub fn file_row_bg(ui: &Ui, p: &Pal, rect: Rect) -> f32 {
    file_surface(ui, p, rect, false)
}

pub fn file_surface(ui: &Ui, p: &Pal, rect: Rect, selected: bool) -> f32 {
    let state = Feedback::for_region(
        ui.ctx(),
        ui.next_auto_id().with("frow"),
        ui.rect_contains_pointer(rect),
        selected,
    );
    let painter = ui.painter();
    state.paint(
        painter,
        p,
        rect.shrink2(mioui::vec2(0., 1.)),
        SurfaceRole::Item,
    );
    let t = state.hover;
    painter.rect_filled(
        Rect::from_min_size(
            rect.left_bottom() + mioui::vec2(40., -1.),
            mioui::vec2((rect.width() - 40.).max(0.), 1.),
        ),
        theme::RADIUS,
        theme::mix(p.bg, p.divider, 0.32),
    );
    t
}

pub struct FileEntry<'a> {
    pub icon: Ic,
    pub name: &'a str,
    pub kind: &'a str,
    pub size: &'a str,
}

/// 与表头使用同一列宽，调用方只指定行尾操作区。
/// Input and result objects use the same name and location axes. Dense
/// tables keep the smaller one-line version in file_cells.
pub use controls::SOURCE_H;
pub fn source_label(ui: &Ui, p: &Pal, r: Rect, ic: Ic, name: &str, detail: &str) -> bool {
    source_location(ui, p, r, ic, name, "", detail)
}

/// Measure the prefix independently so a long location can never eat the
/// format, operation or size. Treat the path as opaque user data.
pub fn source_location(
    ui: &Ui,
    p: &Pal,
    r: Rect,
    ic: Ic,
    name: &str,
    kind: &str,
    path: &str,
) -> bool {
    let width = (r.width() - controls::LABEL_START - 8.).max(1.);
    let font = theme::semibold(14.);
    let title = compact_filename(ui, name, &font, width);
    let hint = theme::ui(12.);
    let prefix = if kind.is_empty() || path.is_empty() {
        kind.to_string()
    } else {
        format!("{kind}   ·   ")
    };
    let room = width - ui.painter().text_width(&prefix, &hint);
    let (detail, cropped) = if room < 36. {
        (
            ellipsize(ui, kind, &hint, width),
            !path.is_empty() || room < 0.,
        )
    } else {
        let shown = if path.contains(['/', '\\']) {
            compact_destination(ui, path, &hint, room)
        } else {
            ellipsize(ui, path, &hint, room)
        };
        (format!("{prefix}{shown}"), shown != path)
    };
    controls::object_row(ui, p, r, ic, &title, &detail, font);
    title != name || cropped
}

pub fn input_item(ui: &Ui, p: &Pal, r: Rect, entry: FileEntry<'_>, path: &std::path::Path) -> bool {
    let parent = path
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""))
        .to_string_lossy()
        .replace('/', "\\");
    let mut region = r;
    let summary = if r.width() >= 332. {
        ui.painter().text(
            r.right_center() - Vec2::new(8., 0.),
            Align2::RIGHT_CENTER,
            entry.size,
            theme::mono(11.5),
            p.text2,
        );
        region.max.x -= 86.;
        entry.kind.to_string()
    } else {
        format!("{}   ·   {}", entry.kind, entry.size)
    };
    source_location(ui, p, region, entry.icon, entry.name, &summary, &parent)
}

pub fn file_cells(ui: &Ui, p: &Pal, rect: Rect, actions: f32, entry: FileEntry<'_>) -> bool {
    annotated_file_cells(ui, p, rect, actions, entry, None)
}
pub fn annotated_file_cells(
    ui: &Ui,
    p: &Pal,
    rect: Rect,
    actions: f32,
    entry: FileEntry<'_>,
    note: Option<(&str, Color32)>,
) -> bool {
    let (kind_x, size_r) = file_cols(rect.right(), actions);
    let FileEntry {
        icon: ic,
        name,
        kind,
        size,
    } = entry;
    let painter = ui.painter();
    let cy = rect.center().y;
    entry_glyph(painter, p, Pos2::new(rect.left() + 20., cy), ic);
    let show_kind = rect.width() >= 418.;
    let name_end = if show_kind {
        kind_x
    } else {
        size_r - FILE_SIZE_W
    };
    let name_w = (name_end - 12. - (rect.left() + 40.)).max(1.);
    let title_y = if let Some((message, ink)) = note {
        let font = theme::ui(12.);
        let detail = ellipsize(ui, message, &font, name_w);
        painter.text(
            Pos2::new(rect.left() + 40., cy + 8.5),
            Align2::LEFT_CENTER,
            detail,
            font,
            ink,
        );
        cy - 8.
    } else {
        cy
    };
    let nf = theme::ui(13.);
    let shown = compact_filename(ui, name, &nf, name_w);
    painter.text(
        Pos2::new(rect.left() + 40., title_y),
        Align2::LEFT_CENTER,
        &shown,
        nf,
        p.text,
    );
    if show_kind && !kind.is_empty() {
        let kf = theme::ui(12.);
        let ks = ellipsize(ui, kind, &kf, FILE_KIND_W);
        painter.text(Pos2::new(kind_x, cy), Align2::LEFT_CENTER, ks, kf, p.text2);
    }
    if !size.is_empty() {
        painter.text(
            Pos2::new(size_r, cy),
            Align2::RIGHT_CENTER,
            size,
            theme::mono(11.5),
            p.text2,
        );
    }
    shown != name
}

pub fn file_action(
    ui: &mut Ui,
    p: &Pal,
    ic: Option<Ic>,
    label: &str,
    row: f32,
    active: bool,
) -> Response {
    let (r, res) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
    res.widget_info(|| mioui::WidgetInfo::labeled(mioui::WidgetType::Button, true, label));
    let hot = active || res.hovered() || res.has_focus();
    let t = motion(ui.ctx(), res.id.with("hot"), hot, Motion::Hover);
    let down = motion(
        ui.ctx(),
        res.id.with("press"),
        res.is_pointer_button_down_on(),
        Motion::Press,
    );
    let remove = matches!(ic, Some(Ic::Close));
    let idle = theme::mix(p.text3, p.text2, row);
    let color = theme::mix(idle, if remove { p.err } else { p.accent }, t);
    let bg = theme::alpha(if remove { p.err } else { p.accent }, 28);
    let r = r.translate(mioui::vec2(0., down));
    ui.painter().rect_filled(r, theme::RADIUS, fade(bg, t));
    if let Some(ic) = ic {
        icon(ui.painter(), r.center(), 16., ic, color, 1.5, p.surface);
    } else {
        for dx in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(r.center() + mioui::vec2(dx, 0.), 1.5, color);
        }
    }
    res.on_hover_cursor(mioui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

/// Shared by the task window and batch file tools.
pub fn digest_row(ui: &mut Ui, p: &Pal, label: &str, value: &str) {
    let layout = digest_layout(ui.available_width());
    let rect = ui
        .allocate_exact_size(Vec2::new(ui.available_width(), layout.0), Sense::hover())
        .0;
    let key = ui.id().with(("digest", label, value));
    let ack = acknowledged(ui, key, false);
    let start = rect.left_center();
    let (title, body) = if layout.1 {
        (start, start + mioui::vec2(82., 0.))
    } else {
        (start - mioui::vec2(0., 10.), start + mioui::vec2(0., 10.))
    };
    let font = theme::mono(11.5);
    let value_w = ui.painter().text_width(value, &font);
    let copy_x = if layout.1 {
        (body.x + value_w + 26.).min(rect.right() - 15.)
    } else {
        rect.right() - 15.
    };
    let copy = Rect::from_center_size(Pos2::new(copy_x, rect.center().y), Vec2::splat(30.));
    let mut action = pane(ui, key, copy);
    if file_action(
        &mut action,
        p,
        Some(if ack { Ic::Check } else { Ic::Copy }),
        if ack { "已复制" } else { "复制校验值" },
        0.,
        false,
    )
    .clicked()
    {
        ui.ctx().copy_text(value.to_owned());
        acknowledged(ui, key, true);
    }
    ui.painter().text(
        title,
        Align2::LEFT_CENTER,
        label,
        theme::semibold(12.),
        p.text2,
    );
    let short = ellipsize(ui, value, &font, (copy.left() - body.x - 8.).max(1.));
    let painted = ui
        .painter()
        .text(body, Align2::LEFT_CENTER, &short, font, p.text);
    if short != value {
        ui.interact(painted, key, Sense::hover())
            .on_hover_text(value);
    }
}

pub fn digest_layout(width: f32) -> (f32, bool) {
    if width >= 594. {
        (34., true)
    } else {
        (52., false)
    }
}
