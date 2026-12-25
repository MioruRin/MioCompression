//! 同一套层级指示、目录行和可折叠的路径栏。返回用户意图，不持有文件系统状态。
use super::*;

pub const TREE_ROW_H: f32 = 34.;
const STEP: f32 = 18.;

pub struct TreeNode<'a> {
    pub path: &'a str,
    pub label: &'a str,
    pub depth: usize,
    pub expanded: Option<bool>,
    pub current: bool,
    pub focused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeAction {
    Open,
    Toggle,
}

fn indent(width: f32, depth: usize) -> f32 {
    // 在窄侧栏里渐进压缩缩进，给深层文件夹保留可读宽度。
    let budget = (width - 116.).max(0.);
    let step = STEP.min((budget / 4.).max(12.));
    (step * depth as f32).min(budget)
}

pub fn tree_item(ui: &mut Ui, p: &Pal, row: Rect, node: TreeNode<'_>) -> Option<TreeAction> {
    let id = ui.id().with(("tree", node.path));
    let r = row.shrink2(Vec2::new(10., 1.5));
    let x = r.left() + 6. + indent(r.width(), node.depth);
    let cy = row.center().y;
    let hit = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    hit.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            node.current,
            node.label,
        )
    });
    let hover = action_motion(&hit);
    let painter = ui.painter();
    let arrow = Rect::from_center_size(Pos2::new(x + 10., cy), Vec2::new(22., 30.));
    let inside =
        |pos: Option<Pos2>| node.expanded.is_some() && pos.is_some_and(|pt| arrow.contains(pt));
    let over = hit.hovered() && inside(hit.hover_pos());
    let active = node.current;
    let ink = if active {
        p.text
    } else {
        theme::mix(p.text2, p.text, hover)
    };
    if active {
        painter.add(selection(p, r, 1.));
    } else {
        painter.rect_filled(r, theme::RADIUS, fade(p.hover, hover));
    }
    let mut previous = -1.;
    for level in 0..node.depth.min(8) {
        let guide = indent(r.width(), level);
        let end = indent(r.width(), level + 1);
        if end - guide < 6. || guide == previous {
            break;
        }
        previous = guide;
        let gx = r.left() + 16. + guide;
        let near = level + 1 == node.depth;
        let strength = if near {
            if p.dark {
                34
            } else {
                21
            }
        } else if p.dark {
            19
        } else {
            12
        };
        if !active {
            painter.vline(
                gx,
                row.y_range(),
                Stroke::new(controls::hairline_width(ui), theme::alpha(p.text, strength)),
            );
        }
    }
    if let Some(open) = node.expanded {
        let phase = motion(ui.ctx(), id.with("expanded"), open, Motion::Expand);
        let t = motion(ui.ctx(), id.with("arrow-hover"), over, Motion::Hover);
        painter.rect_filled(
            arrow.shrink2(Vec2::new(1., 5.)),
            theme::RADIUS,
            fade(
                if active {
                    theme::alpha(p.text, 20)
                } else {
                    p.hover_strong
                },
                t,
            ),
        );
        chevron(
            ui,
            arrow.center(),
            theme::mix(p.text3, ink, if active || open { 1. } else { hover }),
            phase,
        );
    }
    object(
        painter,
        p,
        Pos2::new(x + 31., cy),
        17.,
        if node.depth == 0 { Ic::Zip } else { Ic::Folder },
    );
    let font = if active || node.depth == 0 {
        theme::semibold(13.)
    } else {
        theme::ui(13.)
    };
    let name = ellipsize(ui, node.label, &font, (r.right() - x - 54.).max(1.));
    painter
        .with_clip_rect(r.intersect(painter.clip_rect()))
        .text(
            Pos2::new(x + 46., cy),
            Align2::LEFT_CENTER,
            &name,
            font,
            ink,
        );
    if node.focused || hit.has_focus() {
        painter.rect_stroke(
            r.expand(1.),
            theme::RADIUS,
            Stroke::new(1., p.accent),
            StrokeKind::Inside,
        );
    }
    let clicked = hit.clicked();
    let toggle = inside(hit.interact_pointer_pos());
    if name != node.label && !over {
        hit.on_hover_text(if node.depth == 0 {
            node.label
        } else {
            node.path
        });
    }
    clicked.then_some(if toggle {
        TreeAction::Toggle
    } else {
        TreeAction::Open
    })
}

const SEP: f32 = 18.;
const MORE: f32 = 30.;

/// 先为当前目录留出空间，再从末尾添加能完整显示的上级目录。
fn tail_start(widths: &[f32], room: f32) -> usize {
    if widths.len() < 2 || widths.iter().sum::<f32>() + SEP * widths.len() as f32 <= room {
        return 0;
    }
    let mut left = room - MORE - SEP;
    let mut start = widths.len() - 1;
    for (i, w) in widths.iter().enumerate().rev() {
        left -= SEP + w;
        if left < 0. {
            break;
        }
        start = i;
    }
    start
}

fn crumb(
    ui: &mut Ui,
    p: &Pal,
    r: Rect,
    label: &str,
    full: &str,
    current: bool,
    index: usize,
) -> Response {
    let response = ui.interact(
        r,
        ui.id().with(("crumb", index)),
        if current {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if !current {
        ui.painter()
            .rect_filled(r, theme::RADIUS, fade(p.hover, action_motion(&response)));
        focus_ring(ui, p, &response);
    }
    let font = if current {
        theme::semibold(13.)
    } else {
        theme::ui(13.)
    };
    let short = ellipsize(ui, label, &font, (r.width() - 12.).max(1.));
    ui.painter().with_clip_rect(r).text(
        r.center(),
        Align2::CENTER_CENTER,
        &short,
        font,
        if current { p.text } else { p.text2 },
    );
    let response = if current {
        response
    } else {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    };
    if short != label {
        response.on_hover_text(full)
    } else {
        response
    }
}

/// 输入、返回路径都用归档格式（根为 ""，无末尾斜线）。隐藏的祖先都可直接跳转。
pub fn breadcrumbs(ui: &mut Ui, p: &Pal, r: Rect, root: &str, path: &str) -> Option<String> {
    let path = path.trim_end_matches('/');
    let mut parts = Vec::new();
    let mut offset = 0;
    for label in path.split('/') {
        let end = offset + label.len();
        if !label.is_empty() {
            parts.push((label, &path[..end]));
        }
        offset = end + 1;
    }
    let measure = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.into(), theme::semibold(13.), p.text)
            .size()
            .x
            .ceil()
            + 14.
    };
    let widths: Vec<_> = parts.iter().map(|(name, _)| measure(name)).collect();
    let cap = if parts.is_empty() {
        r.width()
    } else {
        (r.width() * 0.36).clamp(56., 215.)
    };
    let root_w = cap.min(measure(root));
    let start = tail_start(&widths, r.width() - root_w);
    let cell =
        |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, r.center().y - 14.), Vec2::new(w, 28.));
    let sep = |ui: &Ui, x: f32| chevron(ui, Pos2::new(x + SEP * 0.5, r.center().y), p.text3, 0.);
    if crumb(
        ui,
        p,
        cell(r.left(), root_w),
        root,
        root,
        parts.is_empty(),
        0,
    )
    .clicked()
        && !parts.is_empty()
    {
        return Some(String::new());
    }
    let mut x = r.left() + root_w;
    let mut jump = None;
    if start > 0 {
        sep(ui, x);
        let hit = crumb(
            ui,
            p,
            cell(x + SEP, MORE),
            "…",
            "查看上级目录",
            false,
            usize::MAX,
        );
        let id = ui.id().with(("ancestors", path));
        if hit.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        #[cfg(feature = "shot")]
        if std::env::var("MIO_OPEN").as_deref() == Ok("ancestors") {
            ui.memory_mut(|m| m.open_popup(id));
        }
        let (cursor, accept) = controls::menu_keyboard(ui, id, start - 1, start);
        if let Some(index) = cursor.filter(|_| accept) {
            ui.memory_mut(|m| m.close_popup());
            return Some(parts[index].1.to_owned());
        }
        egui::popup::popup_below_widget(
            ui,
            id,
            &hit,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_width(242.);
                ui.spacing_mut().item_spacing.y = 0.;
                let mut area = egui::ScrollArea::vertical();
                if let Some(i) = cursor {
                    area = area.vertical_scroll_offset(i.saturating_sub(4) as f32 * MENU_ROW);
                }
                area.max_height(8. * MENU_ROW)
                    .show_rows(ui, MENU_ROW, start, |ui, range| {
                        for i in range {
                            let (name, path) = parts[i];
                            let (r, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), MENU_ROW),
                                Sense::hover(),
                            );
                            let mut row = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(r.with_min_x(r.left() + indent(r.width() - 44., i))),
                            );
                            if menu_item(&mut row, p, name, Some(Ic::Folder), cursor == Some(i))
                                .on_hover_text(path)
                                .clicked()
                            {
                                jump = Some(path.to_owned());
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                    });
            },
        );
        x += MORE + SEP;
    }
    for i in start..parts.len() {
        sep(ui, x);
        x += SEP;
        let (label, full) = parts[i];
        let w = widths[i].min((r.right() - x).max(0.));
        if crumb(ui, p, cell(x, w), label, full, i + 1 == parts.len(), i + 1).clicked()
            && i + 1 != parts.len()
        {
            jump = Some(full.to_owned());
        }
        x += w;
    }
    jump
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deep_paths_reserve_room_for_the_leaf() {
        assert_eq!(tail_start(&[], 300.), 0);
        assert_eq!(tail_start(&[82., 80., 76.], 300.), 0);
        assert_eq!(tail_start(&[82., 80., 76.], 260.), 1);
        assert_eq!(tail_start(&[82., 80., 476.], 190.), 2);
        assert!(indent(136., 100) <= 20.);
    }
}
