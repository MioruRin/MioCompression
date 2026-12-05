import io

p = 'src/app/view/modals.rs'
s = io.open(p, encoding='utf-8').read()


def rep(a, b, n=1):
    global s
    assert s.count(a) == n, (a, s.count(a))
    s = s.replace(a, b)


# 卡高 +20：按钮下方留出与内边距相同的 20（原先按钮贴死卡片底边）
rep('Vec2::new(420.0, 246.0)', 'Vec2::new(420.0, 266.0)')          # pw_add
rep('Vec2::new(440.0, 176.0)', 'Vec2::new(440.0, 196.0)')          # pw_pick 空
rep('Vec2::new(440.0, 134.0 + list_h)', 'Vec2::new(440.0, 154.0 + list_h)')
rep('sk.rect(324.0, 92.0, 76.0, 32.0)', 'sk.rect(324.0, 112.0, 76.0, 32.0)')
rep('Vec2::new(440.0, 132.0)', 'Vec2::new(440.0, 152.0)')          # close_confirm
rep('Vec2::new(470.0, 240.0)', 'Vec2::new(470.0, 260.0)')          # conflict

# pw_ask：收紧复选框与常用密码列表之间的空白
rep('''        214.0
    } else if vault.is_empty() {
        266.0
    } else {
        224.0 + VIS as f32 * RH + 14.0
    };''', '''        214.0
    } else if vault.is_empty() {
        248.0
    } else {
        200.0 + VIS as f32 * RH + 16.0
    };''')
rep('Vec2::new(420.0, btn_y + 52.0)', 'Vec2::new(420.0, btn_y + 72.0)')

old_err = '''            if let Some(e) = &ask.error {
                widgets::icon(
                    &sk.painter(),
                    Pos2::new(sk.x(7.0), sk.y(186.0)),
                    13.0,
                    Ic::Warn,
                    p.err,
                    1.8,
                    p.card,
                );
                sk.text(20.0, 186.0, Align2::LEFT_CENTER, e.clone(), theme::ui(12.0), p.err);
            }
'''
new_err = '''            // 出错原因占 186 这一行；展开常用密码时标题也在这一行，原因改靠右
            if let Some(e) = &ask.error {
                if !ask.pick {
                    widgets::icon(
                        &sk.painter(),
                        Pos2::new(sk.x(7.0), sk.y(186.0)),
                        13.0,
                        Ic::Warn,
                        p.err,
                        1.8,
                        p.card,
                    );
                    sk.text(20.0, 186.0, Align2::LEFT_CENTER, e.clone(), theme::ui(12.0), p.err);
                } else {
                    sk.text(380.0, 186.0, Align2::RIGHT_CENTER, e.clone(), theme::ui(12.0), p.err);
                }
            }
'''
rep(old_err, new_err)
rep('''                210.0,
                Align2::LEFT_CENTER,
                "选择常用密码",''', '''                186.0,
                Align2::LEFT_CENTER,
                "选择常用密码",''')
rep('''                    240.0,
                    Align2::LEFT_CENTER,
                    "密码库还是空的''', '''                    216.0,
                    Align2::LEFT_CENTER,
                    "密码库还是空的''')
rep('sk.rect(0.0, 224.0, 380.0, VIS as f32 * RH)', 'sk.rect(0.0, 200.0, 380.0, VIS as f32 * RH)')

# 列表里右侧文字让开贴右缘的滚动条
rep('''                    372.0,
                    r.center().y - sk.o.y,''', '''                    360.0,
                    r.center().y - sk.o.y,''')
rep('''                392.0,
                r.center().y - sk.o.y,''', '''                380.0,
                r.center().y - sk.o.y,''')

io.open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('ok')
