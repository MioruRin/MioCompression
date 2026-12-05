import io

p = 'src/app/view/chrome.rs'
s = io.open(p, encoding='utf-8', newline='').read()


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (a[:70], s.count(a))
    s = s.replace(a, b)


rep('''        let resp = oui.interact(r, egui::Id::new(("more-item", i)), Sense::click());
        let h = widgets::anim_bool(&ctx, resp.id.with("h"), resp.hovered(), 0.10);
        if h > 0.001 {
            painter.rect_filled(
                r,
                CornerRadius::same(8),
                theme::mix(Color32::TRANSPARENT, p.card_alt, h),
            );
        }''', '''        let resp = oui.interact(r, egui::Id::new(("more-item", i)), Sense::click());
        // 指针自己判命中：弹层在 Foreground 层，行边缘的 hovered() 会来回跳，
        // 动画反复重启就成了「闪」。渐变只走 alpha，不经过黑色。
        let hot = ctx.pointer_latest_pos().is_some_and(|q| r.contains(q));
        let h = widgets::anim_bool(&ctx, resp.id.with("h"), hot, 0.12);
        if h > 0.001 {
            painter.rect_filled(r, CornerRadius::same(8), widgets::fade(p.card_alt, h));
        }''')

rep('''                    theme::mix(Color32::TRANSPARENT, p.card_alt, h),''',
    '''                    widgets::fade(p.card_alt, h),''')

rep('''            let a = if running {
                0.55 + 0.45 * (time * 4.0).sin().abs()
            } else {
                1.0
            };''', '''            let a = if running {
                // 呼吸点按 33ms 催帧；跟着进度的 80ms 走会一格一格跳
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
                0.55 + 0.45 * (time * 4.0).sin().abs()
            } else {
                1.0
            };''')

io.open(p, 'w', encoding='utf-8', newline='').write(s)
print('ok')
