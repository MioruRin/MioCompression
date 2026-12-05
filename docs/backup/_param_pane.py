import io

p = 'src/app/view/compress.rs'
s = io.open(p, encoding='utf-8', newline='').read()


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (a[:70], s.count(a))
    s = s.replace(a, b)


rep('''    // 列：30 / 1fr / 20 / 46，间距 10
    let lx = 18.0;
    let tx = 58.0;
    let tw = 328.0;
    let vx = 472.0;''', '''    // 列：标签 / 拉杆 / 数值。拉杆和数值都贴到卡片的标准右边距，
    // 数值单独一列右对齐，「自动」不再挤在拉杆尾巴上
    let lx = 18.0;
    let tx = 58.0;
    let sx = 442.0;
    let vx = 472.0;''')

rep('''    let sr = sk.rect(tx, lv_cy - 2.0, tw, 4.0);''',
    '''    let sr = sk.rect(tx, lv_cy - 2.0, sx - tx, 4.0);''')

rep('''    sk.text(
        vx - 56.0,
        lv_cy,
        Align2::RIGHT_CENTER,''', '''    sk.text(
        vx,
        lv_cy,
        Align2::RIGHT_CENTER,''')

rep('''    let sr = sk.rect(tx, th_cy - 2.0, tw, 4.0);''',
    '''    let sr = sk.rect(tx, th_cy - 2.0, sx - tx, 4.0);''')

rep('''    sk.text(vx - 56.0, th_cy, Align2::RIGHT_CENTER, app.opt.threads.to_string(), theme::mono(11.0), p.accent);
    let auto = sk.rect(426.0, th_cy - 12.0, 46.0, 24.0);
    if sk.button(auto, "自动", None, Btn::Card).clicked() {
        app.opt.threads = crate::engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
    }
''', '''    sk.text(vx, th_cy, Align2::RIGHT_CENTER, app.opt.threads.to_string(), theme::mono(11.0), p.accent);
''')

rep('''    sk.text(sw_x + 40.0, bl_cy, Align2::LEFT_CENTER, "BLAKE3", theme::ui(11.5), p.text2);''',
    '''    sk.text(sw_x + 40.0, bl_cy, Align2::LEFT_CENTER, "BLAKE3", theme::ui(11.5), p.text2);
    // 「自动」挪到这一行右端：线程那行的拉杆就能一直拉到标准右边距
    let auto = sk.rect(vx - 46.0, bl_cy - 12.0, 46.0, 24.0);
    if sk.button(auto, "自动", None, Btn::Card).clicked() {
        app.opt.threads = crate::engine::sys::recommended_threads().min(app.sys.hw.logical.max(1));
    }''')

io.open(p, 'w', encoding='utf-8', newline='').write(s)
print('ok')
