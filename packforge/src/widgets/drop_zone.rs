//! 文件拖放区域和覆盖层共享的绘制逻辑。
use super::*;
use egui::vec2;
/// Draw the folder and its two sheets in logical points, at the viewport's native DPI.
#[path = "paper.rs"]
mod paper;
use paper::illustration;
pub use paper::Paper;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddSource {
    Files,
    Folder,
}

/// 插画也可以打开文件选择器。键盘焦点只经过下方两个按钮，按视觉顺序排列。
pub fn empty_input(ui: &mut Ui, p: &Pal, extract: bool, keys: [&str; 2]) -> Option<AddSource> {
    let rect = ui.available_rect_before_wrap();
    if rect.height() < theme::CONTROL_H {
        return None;
    }
    let large = rect.height() >= 258.;
    let with_title = rect.height() >= 108.;
    let center = rect.center() - vec2(0., (rect.height() * 0.046).min(30.));
    let y = if large {
        center.y + 86.
    } else if with_title {
        center.y + 24.
    } else {
        rect.center().y
    };
    let target = |x| {
        Rect::from_center_size(
            Pos2::new(x, y),
            vec2(if extract { 148. } else { 122. }, 38.),
        )
    };
    let file = target(center.x - if extract { 0. } else { 67. });
    let dir = target(center.x + 67.);
    let id = ui.id().with("empty-input");
    // Only the illustration and headline open the picker. The rest
    // of the workspace remains a drop target without a click action.
    let art = Rect::from_center_size(
        egui::pos2(center.x, y - if large { 91. } else { 49. }),
        vec2(
            if extract { 146. } else { 174. },
            if large { 152. } else { 34. },
        ),
    )
    .intersect(rect)
    .with_max_y(file.top() - 4.);
    let mut open_files = false;
    if with_title {
        let back = ui
            .interact(art, id, Sense::CLICK)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        open_files = back.clicked();
        if large {
            illustration(
                &ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())),
                p,
                center - vec2(0., 49.),
                (rect.width().min(rect.height()) / 598.).clamp(1., 1.16),
                if extract {
                    Paper::Archive
                } else {
                    Paper::Folder
                },
                action_motion(&back),
            );
        }
        let label = if extract {
            "拖入压缩包"
        } else {
            "拖入文件或文件夹"
        };
        ui.painter().text(
            Pos2::new(center.x, y - 49.),
            Align2::CENTER_CENTER,
            label,
            theme::semibold(18.),
            p.text,
        );
    }
    let file_label = if extract {
        "添加压缩包"
    } else {
        "添加文件"
    };
    open_files |= add_button(ui, p, file, AddSource::Files, file_label, BtnKind::Primary)
        .on_hover_text(format!("{file_label}   {}", keys[0]))
        .clicked();
    let open_folder = !extract
        && add_button(
            ui,
            p,
            dir,
            AddSource::Folder,
            "添加文件夹",
            BtnKind::Secondary,
        )
        .on_hover_text(format!("添加文件夹   {}", keys[1]))
        .clicked();
    ui.advance_cursor_after_rect(rect);
    if open_files {
        Some(AddSource::Files)
    } else if open_folder {
        Some(AddSource::Folder)
    } else {
        None
    }
}

fn add_button(
    ui: &Ui,
    p: &Pal,
    r: Rect,
    source: AddSource,
    label: &str,
    kind: BtnKind,
) -> Response {
    let id = ui.id().with(("add", source == AddSource::Files));
    let hit = ui.interact(r, id, Sense::click());
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let ic = if source == AddSource::Folder {
        Ic::FolderPlus
    } else {
        Ic::FilePlus
    };
    paint_button(
        ui.painter(),
        r,
        p,
        label,
        Some(ic),
        kind,
        ButtonState {
            hover: action_motion(&hit),
            press: press_motion(&hit),
            intent: icon_intent(&hit),
            enabled: ui.is_enabled(),
        },
    );
    focus_ring(ui, p, &hit);
    hit.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn preview_paper(ui: &Ui, p: &Pal, r: Rect) {
    let brush = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    illustration(
        &brush,
        p,
        r.center() - vec2(0., 20.),
        (r.width() / 435.).clamp(0.50, 0.68),
        Paper::Preview,
        0.,
    );
}
pub fn dashed(p: &egui::Painter, r: Rect, radius: f32, stroke: Stroke) {
    const DASH: f32 = 6.0;
    const GAP: f32 = 4.0;
    const STEP: f32 = 1.2;

    let (l, t, rr, b) = (r.left(), r.top(), r.right(), r.bottom());
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut path: Vec<Pos2> = Vec::new();
    // 顺时针：上边 → 右上角 → 右边 → 右下角 → 下边 → 左下角 → 左边 → 左上角
    let mut x = l + rad;
    while x < rr - rad {
        path.push(Pos2::new(x, t));
        x += STEP;
    }
    push_arc(&mut path, Pos2::new(rr - rad, t + rad), rad, -90.0, 0.0);
    let mut y = t + rad;
    while y < b - rad {
        path.push(Pos2::new(rr, y));
        y += STEP;
    }
    push_arc(&mut path, Pos2::new(rr - rad, b - rad), rad, 0.0, 90.0);
    let mut x = rr - rad;
    while x > l + rad {
        path.push(Pos2::new(x, b));
        x -= STEP;
    }
    push_arc(&mut path, Pos2::new(l + rad, b - rad), rad, 90.0, 180.0);
    let mut y = b - rad;
    while y > t + rad {
        path.push(Pos2::new(l, y));
        y -= STEP;
    }
    push_arc(&mut path, Pos2::new(l + rad, t + rad), rad, 180.0, 270.0);
    path.push(Pos2::new(l + rad, t));

    let mut acc = 0.0f32;
    let mut on = true;
    let mut seg: Vec<Pos2> = vec![path[0]];
    for w in path.windows(2) {
        acc += w[0].distance(w[1]);
        if on {
            seg.push(w[1]);
        }
        let limit = if on { DASH } else { GAP };
        if acc >= limit {
            if on && seg.len() >= 2 {
                p.add(egui::Shape::line(std::mem::take(&mut seg), stroke));
            }
            seg.clear();
            seg.push(w[1]);
            acc = 0.0;
            on = !on;
        }
    }
    if on && seg.len() >= 2 {
        p.add(egui::Shape::line(seg, stroke));
    }
}

fn push_arc(path: &mut Vec<Pos2>, c: Pos2, rad: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() / 6.0).ceil().max(2.0) as usize;
    for i in 0..=steps {
        let a = (from + (to - from) * (i as f32 / steps as f32)).to_radians();
        path.push(Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin()));
    }
}

/// The drop surface is informational. Paint only in the receiving workspace.
pub fn drop_target(
    ctx: &Context,
    p: &Pal,
    hovering: bool,
    action: &str,
    hint: &str,
    chrome: f32,
    extract: bool,
) {
    let key = Id::new("drop-target");
    let t = motion(ctx, key, hovering, Motion::Hover);
    if t <= 0. {
        return;
    }
    let (action, hint) = ctx.data_mut(|d| {
        if hovering {
            d.insert_temp(key.with("copy"), (action.to_owned(), hint.to_owned()));
        }
        d.get_temp::<(String, String)>(key.with("copy"))
            .unwrap_or_default()
    });
    let screen = ctx.screen_rect();
    let r = current_area(ctx)
        .filter(|r| r.height() > 225.)
        .unwrap_or_else(|| screen.with_min_y(screen.top() + chrome).shrink(16.));
    let mut brush = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, key));
    brush.set_opacity(t);
    let card = r.shrink(2.);
    brush.rect_filled(card, theme::PANEL_RADIUS, theme::mix(p.bg, p.mark, 0.025));
    dashed(
        &brush,
        card,
        theme::PANEL_RADIUS as f32,
        Stroke::new(1.35, theme::mix(p.bg, p.mark, 0.52)),
    );
    let center = card.center() + vec2(0., 4. * (1. - t));
    illustration(
        &brush,
        p,
        center - vec2(0., 48.),
        1.,
        if extract {
            Paper::Archive
        } else {
            Paper::Folder
        },
        t,
    );
    brush.text(
        center + vec2(0., 32.),
        Align2::CENTER_CENTER,
        action,
        theme::semibold(18.),
        p.text,
    );
    brush.text(
        center + vec2(0., 59.),
        Align2::CENTER_CENTER,
        hint,
        theme::ui(12.),
        p.text2,
    );
}

/// File tools use the same keyboard, drag and pointer affordance for every mode.
pub fn empty_action(
    ui: &mut Ui,
    p: &Pal,
    art: Paper,
    action: &str,
    title: &str,
    hint: &str,
) -> Response {
    let height = if art == Paper::Vault {
        (ui.clip_rect().height() * 0.59).clamp(202., 372.)
    } else {
        let base = (ui.clip_rect().height() * 0.36).clamp(162., 284.);
        base + match art {
            Paper::Manifest | Paper::Checklist => 74.,
            Paper::Volumes | Paper::Archive => 42.,
            _ => 0.,
        }
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let center = r.center();
    let x = center.x - 54.;
    let region = r.shrink2(vec2(1., 6.));
    let hit = ui.interact(region, ui.id().with("empty-action"), Sense::click());
    hit.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), action)
    });
    let t = action_motion(&hit);
    let paint = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));

    let surface = theme::mix(p.bg, p.surface, 0.55);
    paint.rect_filled(
        region,
        theme::PANEL_RADIUS,
        theme::mix(surface, p.sel, t * 0.7),
    );
    if t > 0.001 {
        dashed(
            &paint,
            region,
            theme::PANEL_RADIUS as f32,
            Stroke::new(1., fade(p.field, t)),
        );
    }
    let scale = if r.width() < 620. { 0.8 } else { 0.94 };
    illustration(&paint, p, Pos2::new(x - 104., center.y - 2.), scale, art, t);
    paint.text(
        Pos2::new(x, center.y - 43.),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(18.),
        p.text,
    );
    paint.text(
        Pos2::new(x, center.y - 14.),
        Align2::LEFT_CENTER,
        hint,
        theme::ui(12.),
        p.text3,
    );
    let target = Rect::from_min_size(Pos2::new(x, center.y + 12.), vec2(126., 36.));
    paint_button(
        &paint,
        target,
        p,
        action,
        Some(if art == Paper::Vault {
            Ic::Plus
        } else {
            Ic::Folder
        }),
        if art == Paper::Vault {
            BtnKind::Primary
        } else {
            BtnKind::Secondary
        },
        ButtonState {
            hover: t,
            press: press_motion(&hit),
            intent: icon_intent(&hit),
            enabled: ui.is_enabled(),
        },
    );
    focus_ring(ui, p, &hit);
    hit.on_hover_cursor(egui::CursorIcon::PointingHand)
}
