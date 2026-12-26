use super::*;

// ---------------------------------------------------------------------------
// 右：预览栏
// ---------------------------------------------------------------------------

pub(super) fn draw_panel(app: &mut App, sk: &mut Sk, p: &Pal, r: Rect) {
    let Some(name) = app
        .pv
        .sel
        .first()
        .filter(|_| app.pv.sel.len() == 1)
        .cloned()
    else {
        let cy = r.center().y - 20.0;
        widgets::preview_paper(sk.ui, p, r);
        sk.text(
            r.center().x,
            cy + 56.0,
            Align2::CENTER_CENTER,
            if app.pv.sel.is_empty() {
                "选择一个文件查看预览"
            } else {
                "多选时不显示预览"
            },
            theme::ui(12.),
            p.text3,
        );
        return;
    };
    let found = app
        .pv
        .visible_items()
        .iter()
        .find(|it| it.name == name)
        .map(|it| (it.is_dir, it.size, it.mtime))
        .or_else(|| app.pv.subdirs.contains(&name).then_some((true, 0u64, None)));
    let Some((is_dir, size, mtime)) = found else {
        return;
    };

    let pad = theme::PAGE_INSET;
    let width = r.width() - pad * 2.;
    let limit = (r.height() - 212.).clamp(82., 540.);
    let picture = pv_tex(app, &name);
    let height = if is_dir {
        106.
    } else if let Some(t) = picture.as_ref() {
        let sz = t.size_vec2();
        sz.y * (width / sz.x.max(1.)).min(1.)
    } else if let Some(Peek::Text { text, truncated }) = app.pv.peek.as_ref() {
        // Long items already need scrolling; shape short samples at their actual wrap width.
        if text.len() > 1600 {
            limit
        } else {
            sk.ui
                .painter()
                .layout(
                    text.to_owned(),
                    theme::ui(13.),
                    p.text,
                    (width - 34.).max(10.),
                )
                .size()
                .y
                + if *truncated { 46. } else { 28. }
        }
    } else {
        132.
    };
    let stage = Rect::from_min_size(
        Pos2::new(r.left() + pad, r.top() + pad),
        Vec2::new(r.width() - pad * 2.0, height.clamp(82., limit)),
    );
    // 不再铺一块灰底：图片自己就是内容，图标也只有字形，
    // 大面积 card_alt 只会让右侧看起来像一块没画完的占位板。
    if is_dir {
        widgets::object(&sk.painter(), p, stage.center(), 64., Ic::Folder);
    } else if let Some(t) = picture {
        fit_image_cap(sk, stage, &t, 1.);
    } else if let Some(Peek::Text { text, truncated }) = app.pv.peek.as_ref() {
        // 文本单独给一张卡片底：它需要边界，图片不需要
        sk.fill(stage, theme::RADIUS as f32, p.card);
        sk.stroke(
            stage,
            theme::RADIUS as f32,
            p.divider,
            widgets::controls::hairline_width(sk.ui),
        );
        draw_text_peek(sk, p, stage, &name, text, *truncated);
    } else {
        let kind = preview::kind_of(&name, false);
        let ext = preview::ext_of(&name);
        if let Some(t) = sys_tex(app, sk.ui.ctx(), &ext) {
            // 系统图标的原始尺寸只有 32 px，最多放到 2 倍；再大就是马赛克
            fit_image_cap(sk, stage, &t, 2.0);
        } else {
            widgets::object(
                &sk.painter(),
                p,
                stage.center() - Vec2::new(0., 7.),
                50.,
                kind_icon(kind),
            );
        }
        {
            sk.text(
                stage.center().x,
                stage.bottom() - 14.0,
                Align2::CENTER_CENTER,
                if app.pv.peek.is_none() {
                    "正在读取…"
                } else {
                    "双击可用系统程序打开"
                },
                theme::ui(12.),
                p.text3,
            );
        }
    }

    // 名称 / 元信息
    let mut y = stage.bottom() + 28.0;
    let f = theme::semibold(15.);
    for line in wrap_lines(sk.ui, preview::base_of(&name), &f, r.width() - pad * 2.0)
        .into_iter()
        .take(2)
    {
        sk.text(
            r.left() + pad,
            y,
            Align2::LEFT_CENTER,
            line,
            f.clone(),
            p.text,
        );
        y += 20.0;
    }
    y += 6.0;
    if let Some(m) = staged_mark(app, &name) {
        let pr = Rect::from_min_size(Pos2::new(r.left() + pad, y - 9.0), Vec2::new(112.0, 18.0));
        sk.fill(pr, theme::RADIUS as f32, theme::alpha(p.warn, 42));
        sk.text(
            pr.center().x,
            pr.center().y,
            Align2::CENTER_CENTER,
            format!("已暂存 · {m}"),
            theme::ui(10.0),
            p.warn,
        );
        y += 18.0;
    }
    widgets::rule(sk.ui, p, r.left() + pad, r.right() - pad, y - 3.);
    y += 17.;
    let meta_font = theme::ui(12.);
    let rows = [
        ("类型", preview::type_label(&name, is_dir)),
        (
            "大小",
            if is_dir {
                "—".to_string()
            } else {
                widgets::human_bytes(size)
            },
        ),
        ("修改时间", preview::fmt_time(mtime)),
    ];
    for (k, v) in rows {
        sk.text(
            r.left() + pad,
            y,
            Align2::LEFT_CENTER,
            k,
            meta_font.clone(),
            p.text3,
        );
        let value = widgets::ellipsize(sk.ui, &v, &meta_font, (width - 56.).max(1.));
        sk.text(
            r.right() - pad,
            y,
            Align2::RIGHT_CENTER,
            &value,
            meta_font.clone(),
            p.text2,
        );
        if value != v {
            let area = Rect::from_min_size(
                Pos2::new(r.left() + pad + 52., y - 12.),
                mioui::vec2(width - 52., 24.),
            );
            sk.ui
                .interact(area, mioui::Id::new(("preview-value", k)), Sense::hover())
                .on_hover_text(v);
        }
        y += 25.0;
    }
    if !name.contains('/') || y + 16. > r.bottom() {
        return;
    }
    let pf = theme::ui(12.);
    y += 6.;
    let folder = name.rsplit_once('/').map_or("", |(dir, _)| dir);
    sk.icon(
        mioui::pos2(r.left() + pad + 7., y),
        14.,
        Ic::Folder,
        p.text3,
        1.3,
        p.bg,
    );
    for line in wrap_lines(sk.ui, folder, &pf, width - 22.)
        .into_iter()
        .take(2)
    {
        sk.text(
            r.left() + pad + 22.,
            y,
            Align2::LEFT_CENTER,
            line,
            pf.clone(),
            p.text3,
        );
        y += 16.0;
    }
}

fn draw_text_peek(sk: &mut Sk, p: &Pal, stage: Rect, name: &str, text: &str, truncated: bool) {
    let pad = 12.0;
    let inner = stage.shrink2(Vec2::new(pad, pad));
    let clip = Rect::from_min_max(
        inner.min,
        Pos2::new(
            inner.right(),
            inner.bottom() - if truncated { 18. } else { 0. },
        ),
    );
    let mut ui = sk.ui.new_child(
        mioui::UiBuilder::new()
            .max_rect(clip)
            .layout(mioui::Layout::top_down(mioui::Align::Min)),
    );
    ui.set_clip_rect(clip);
    mioui::ScrollArea::vertical()
        .id_salt(("text", name))
        .show(&mut ui, |ui| {
            ui.add(
                mioui::Label::new(
                    mioui::RichText::new(text)
                        .font(theme::ui(13.))
                        .color(p.text),
                )
                .wrap(),
            );
        });
    if truncated {
        sk.text(
            inner.right(),
            inner.bottom() - 6.0,
            Align2::RIGHT_CENTER,
            "内容过长，仅显示开头",
            theme::ui(10.0),
            p.text3,
        );
    }
}

pub(super) fn fit_image(sk: &Sk, dst: Rect, t: &mioui::TextureHandle) {
    fit_image_cap(sk, dst, t, f32::INFINITY);
}

/// 把纹理按比例放进 `dst`。`max_scale` 用来限制放大倍数：
/// 系统类型图标只有 32 px，拉到 300 px 只会得到一团马赛克。
fn fit_image_cap(sk: &Sk, dst: Rect, t: &mioui::TextureHandle, max_scale: f32) {
    let size = t.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (dst.width() / size.x)
        .min(dst.height() / size.y)
        .min(max_scale);
    let shown = Vec2::new(size.x * scale, size.y * scale);
    let img = Rect::from_center_size(dst.center(), shown);
    sk.ui.painter().image(
        t.id(),
        img,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

pub(super) fn kind_icon(k: Kind) -> Ic {
    match k {
        Kind::Folder => Ic::Folder,
        Kind::Image => Ic::Image,
        Kind::Text => Ic::Doc,
        Kind::Video => Ic::Video,
        Kind::Audio => Ic::Music,
        Kind::Archive => Ic::Zip,
        Kind::File => Ic::File,
    }
}
