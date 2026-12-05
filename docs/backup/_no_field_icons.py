import io, re

root = 'C:/Users/mioru/Desktop/MioCompression/packforge/src/'


def rw(path, fn):
    s = io.open(path, encoding='utf-8').read()
    s2 = fn(s)
    io.open(path, 'w', encoding='utf-8', newline='\n').write(s2)
    print(path.split('/')[-1], 'changed' if s2 != s else 'SAME')


def once(s, a, b):
    assert s.count(a) == 1, (a[:60], s.count(a))
    return s.replace(a, b)


ICON_BLOCK = re.compile(
    r'[ \t]*widgets::icon\(\n[ \t]*&(self|sk)\.?p?ainter\(\),\n[^\n]*\n[^\n]*\n[^\n]*\n(?:[^\n]*\n){0,6}?[ \t]*\);\n',
)
#   Pos2::new(r.left() + self.w(17.0), r.center().y),
#   15.0,
#   ic,
#   ..., 1.7, card_alt,
# );


def layout(s):
    # ---- path_field ----
    i = s.index('    /// 路径框：')
    j = s.index('    /// 可编辑字段：')
    seg = s[i:j]
    seg = once(seg, '        ic: Ic,\n', '')
    seg = re.sub(
        r'        widgets::icon\(\n            &self\.painter\(\),\n            Pos2::new\(r\.left\(\) \+ self\.w\(17\.0\), r\.center\(\)\.y\),\n            15\.0,\n            ic,\n            self\.pal\.text3,\n            1\.7,\n            self\.pal\.card_alt,\n        \);\n',
        '', seg, count=1)
    assert 'widgets::icon' not in seg
    seg = once(seg, '- 26.0;', '- 12.0;')
    seg = once(seg, '            x + 26.0,', '            x + 12.0,')
    seg = once(seg, '路径框：图标 + 单行路径', '路径框：单行路径')
    s = s[:i] + seg + s[j:]

    # ---- edit_field ----
    i = s.index('    /// 可编辑字段：')
    j = s.index('    /// 绝对定位的滚动列表')
    seg = s[i:j]
    seg = once(seg, '        ic: Ic,\n', '')
    seg = re.sub(
        r'        widgets::icon\(\n            &self\.painter\(\),\n            Pos2::new\(r\.left\(\) \+ self\.w\(17\.0\), r\.center\(\)\.y\),\n            15\.0,\n            ic,\n            if focused \{\n                self\.pal\.text2\n            \} else \{\n                self\.pal\.text3\n            \},\n            1\.7,\n            self\.pal\.card_alt,\n        \);\n',
        '', seg, count=1)
    assert 'widgets::icon' not in seg
    seg = once(seg, 'Pos2::new(r.left() + self.w(24.0), r.top() + 5.0)', 'Pos2::new(r.left() + self.w(10.0), r.top() + 5.0)')
    seg = once(seg, '可编辑字段：图标 + 单行输入', '可编辑字段：单行输入')
    seg = once(seg, '        // 图标那一段也要能进编辑：TextEdit 只占文字区，点左边会落空\n',
               '        // 框内文字区以外的地方点了也要进编辑：TextEdit 只占文字区\n')
    seg = once(seg, '图标与按钮之间', '左边与按钮之间')
    s = s[:i] + seg + s[j:]

    # ---- dropdown ----
    i = s.index('    /// 下拉选择。')
    k = s.find('    pub fn ', s.index('pub fn dropdown(', i) + 10)
    j = len(s) if k < 0 else k
    seg = s[i:j]
    seg = once(seg, '        ic: Option<Ic>,\n', '')
    seg = once(seg, '触发器与输入框同一家族（图标 + 当前项 + 右侧箭头）', '触发器与输入框同一家族（当前项 + 右侧箭头）')
    seg = once(seg, '与 edit_field 同一套底 / 描边 / 图标', '与 edit_field 同一套底 / 描边')
    seg = once(seg, 'let mut tx = r.left() + self.w(17.0);', 'let tx = r.left() + self.w(12.0);')
    seg = re.sub(
        r'        if let Some\(i\) = ic \{\n            widgets::icon\(\n(?:[^\n]*\n){8}            tx \+= self\.w\(9\.0\);\n        \}\n',
        '', seg, count=1)
    assert 'if let Some(i) = ic' not in seg and 'ic: Option<Ic>' not in seg, seg[:200]
    s = s[:i] + seg + s[j:]
    return s


rw(root + 'layout.rs', layout)


def strip_arg(s):
    """把 sk.path_field / edit_field / dropdown 调用里的 Ic 实参删掉。"""
    out = []
    pos = 0
    n = 0
    pat = re.compile(r'\.(path_field|edit_field|dropdown)\(')
    while True:
        m = pat.search(s, pos)
        if not m:
            out.append(s[pos:])
            break
        start = m.end()
        depth = 1
        k = start
        while depth:
            c = s[k]
            if c == '(':
                depth += 1
            elif c == ')':
                depth -= 1
            k += 1
        inner = s[start:k - 1]
        # 顶层实参
        args = []
        d = 0
        cur = ''
        for c in inner:
            if c in '([{':
                d += 1
            elif c in ')]}':
                d -= 1
            if c == ',' and d == 0:
                args.append(cur)
                cur = ''
            else:
                cur += c
        args.append(cur)
        new = [a for a in args if not re.fullmatch(r'\s*(Some\()?Ic::\w+\)?\s*', a)]
        if len(new) != len(args) - 1:
            # dropdown 的参数都应命中一次
            raise SystemExit('no Ic arg in: ' + inner[:120])
        n += 1
        out.append(s[pos:start])
        out.append(','.join(new))
        pos = k - 1
    print('  calls:', n)
    return ''.join(out)


for f in ('app/taskwin.rs', 'app/view/compress.rs', 'app/view/extract.rs'):
    rw(root + f, strip_arg)
