import io

p = 'src/app/view/modals.rs'
s = io.open(p, encoding='utf-8', newline='').read()


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (a[:70], s.count(a))
    s = s.replace(a, b)


# 密码列表行：命中自己按指针算，别让 hovered() 一帧有一帧没有
rep('''                let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);''',
    '''                let hot = sk
                    .ui
                    .ctx()
                    .pointer_latest_pos()
                    .is_some_and(|q| r.contains(q));
                let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), hot, 0.12);''')

rep('''            let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), resp.hovered(), 0.1);''',
    '''            let hot = sk
                .ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|q| r.contains(q));
            let hv = widgets::anim_bool(sk.ui.ctx(), resp.id.with("h"), hot, 0.12);''')

io.open(p, 'w', encoding='utf-8', newline='').write(s)
print('ok')
