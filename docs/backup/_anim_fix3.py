import io


def rd(p):
    return io.open(p, encoding='utf-8', newline='').read()


def wr(p, s):
    io.open(p, 'w', encoding='utf-8', newline='').write(s)


def rep(s, a, b, n=1):
    assert s.count(a) == n, (a[:70], s.count(a))
    return s.replace(a, b)


# ---- 换页淡入：动画期间自己催帧，否则鼠标不动就停在半透明 ----
p = 'src/app/view/mod.rs'
s = rd(p)
s = rep(s, '''                        let t = app.page_anim();
                        ui.set_opacity(t);''', '''                        let t = app.page_anim();
                        // 0.18s 的淡入靠时间算，必须自己催帧：鼠标不动时
                        // 没有输入事件，帧就停在半透明那一格，直到下次动鼠标才跳完
                        if t < 1.0 {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(16));
                        }
                        ui.set_opacity(t);''')
wr(p, s)

# ---- 弹窗淡入 ----
p = 'src/app/view/modals.rs'
s = rd(p)
s = rep(s, '''    let dt = t0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(1.0);
    let a = (dt / 0.16).clamp(0.0, 1.0);''', '''    let dt = t0.map(|t| t.elapsed().as_secs_f32()).unwrap_or(1.0);
    let a = (dt / 0.16).clamp(0.0, 1.0);
    // 淡入是时间驱动的，得自己催帧，不然一帧之后就停在半透明上
    if a < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }''')
wr(p, s)

# ---- 轻提示：淡入淡出同样自己催帧 ----
p = 'src/app/view/overlay.rs'
s = rd(p)
s = rep(s, '''    if a <= 0.0 {
        return;
    }''', '''    if a <= 0.0 {
        return;
    }
    // 淡入 / 淡出都按时间算，交给自己催帧，否则收尾会「停一下再消失」
    if a < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }''')
wr(p, s)

# ---- 任务窗口：进度条流光是 0.6 周/秒，80ms 一帧会一格一格跳 ----
p = 'src/app/taskwin.rs'
s = rd(p)
s = rep(s, '''        if running && shown < 0.999 {
            // 高光扫过：告诉用户「还在动」，而不是卡住了
            let phase = (ui.input(|i| i.time) as f32 * 0.6).fract();''', '''        if running && shown < 0.999 {
            // 高光扫过：告诉用户「还在动」，而不是卡住了。
            // 进度线程 80ms 才刷一次，这里自己按 33ms 催，扫过才顺
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
            let phase = (ui.input(|i| i.time) as f32 * 0.6).fract();''')
wr(p, s)
print('ok')
