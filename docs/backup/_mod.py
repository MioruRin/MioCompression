"""弹窗：收紧留白；密码追问框展开密码库时按钮落到底部。"""
import pathlib

B = pathlib.Path(__file__).resolve().parent
SRC = B.parent.parent / "packforge" / "src"


def sub(rel, old, new, count=1):
    p = SRC / rel
    s = p.read_text(encoding="utf-8")
    n = s.count(old)
    assert n == count, f"{rel}: expected {count}, found {n}: {old[:70]!r}"
    p.write_text(s.replace(old, new), encoding="utf-8", newline="")
    print("ok", rel, old[:40].replace("\n", " "))


# ---- 任务窗口底栏：闭包体缩进（已应用，跳过）----
T = "app/taskwin.rs"
print("skip footer indent")

M = "app/view/modals.rs"
# 添加密码 / 密码追问：按钮上提（原先按钮下面还垫着 34 的空白）
sub(M, "172.0, 212.0, 76.0", "172.0, 194.0, 76.0", 2)
sub(M, "264.0, 212.0, 116.0", "264.0, 194.0, 116.0", 2)

# 添加密码：错误提示行、卡高
sub(M, 'Pos2::new(sk.x(7.0), sk.y(168.0)),\n                    13.0,\n                    94,',
        'Pos2::new(sk.x(7.0), sk.y(164.0)),\n                    13.0,\n                    94,')
sub(M, 'sk.text(20.0, 168.0, Align2::LEFT_CENTER, e.clone(), theme::ui(12.0), p.err);\n            }\n\n            // 底栏按钮统一靠右',
        'sk.text(20.0, 164.0, Align2::LEFT_CENTER, e.clone(), theme::ui(12.0), p.err);\n            }\n\n            // 底栏按钮统一靠右')
sub(M, "        Vec2::new(420.0, 286.0),", "        Vec2::new(420.0, 246.0),")

# 密码追问：按钮 y 随密码库列表下移
sub(M, 'sk.rect(172.0, 194.0, 76.0, 32.0), "取消", None, false)\n                .clicked()\n            {\n                close = true;\n            }\n            if sk\n                .mbtn(sk.rect(264.0, 194.0, 116.0, 32.0), "继续解压"',
        'sk.rect(172.0, btn_y, 76.0, 32.0), "取消", None, false)\n                .clicked()\n            {\n                close = true;\n            }\n            if sk\n                .mbtn(sk.rect(264.0, btn_y, 116.0, 32.0), "继续解压"')

old = '''    // 展开时卡片向下长高：一行 34，最多露 4 行，多的给一句「去密码库页」
    // 展开后固定 4 行高度，超出的在卡内滚
    const VIS: usize = 4;
    const RH: f32 = 34.0;
    let list_h = if ask.pick {
        if vault.is_empty() {
            48.0
        } else {
            24.0 + VIS as f32 * RH
        }
    } else {
        0.0
    };
'''
new = '''    // 「密码库」展开时，常用密码列表插在复选框和按钮之间，按钮被推到底部。
    // 一行 34，固定露 4 行，超出的在卡内滚
    const VIS: usize = 4;
    const RH: f32 = 34.0;
    let (list_h, btn_y) = if !ask.pick {
        (0.0, 214.0)
    } else if vault.is_empty() {
        (48.0, 266.0)
    } else {
        (VIS as f32 * RH, 224.0 + VIS as f32 * RH + 14.0)
    };
'''
sub(M, old, new)
sub(M, "        Vec2::new(420.0, 298.0 + list_h),", "        Vec2::new(420.0, btn_y + 52.0),")
sub(M, '''            sk.text(
                0.0,
                262.0,
                Align2::LEFT_CENTER,
                "选择常用密码",''', '''            sk.text(
                0.0,
                210.0,
                Align2::LEFT_CENTER,
                "选择常用密码",''')
sub(M, '''                    0.0,
                    288.0,
                    Align2::LEFT_CENTER,
                    "密码库还是空的。勾选「存入常用密码库」解压一次即可收录。",''', '''                    0.0,
                    240.0,
                    Align2::LEFT_CENTER,
                    "密码库还是空的。勾选「存入常用密码库」解压一次即可收录。",''')
sub(M, 'let list = sk.rect(0.0, 276.0, 380.0, VIS as f32 * RH);', 'let list = sk.rect(0.0, 224.0, 380.0, VIS as f32 * RH);')
sub(M, '''                    8.0,
                    ry + 15.0,''', '''                    8.0,
                    r.center().y - sk.o.y,''')
sub(M, '''                    372.0,
                    ry + 15.0,''', '''                    372.0,
                    r.center().y - sk.o.y,''')

# 密码库选择框：行内文字垂直居中
sub(M, 'sk.text(8.0, ry + 17.0, Align2::LEFT_CENTER, pw, theme::mono(12.5), p.text2);',
        'sk.text(8.0, r.center().y - sk.o.y, Align2::LEFT_CENTER, pw, theme::mono(12.5), p.text2);')
sub(M, '''            sk.text(
                392.0,
                ry + 17.0,''', '''            sk.text(
                392.0,
                r.center().y - sk.o.y,''')

# 关闭确认框：按钮与卡高收紧
sub(M, "        Vec2::new(440.0, 192.0),", "        Vec2::new(440.0, 132.0),")
sub(M, "sk.rect(118.0, 100.0, 150.0, 32.0),", "sk.rect(118.0, 80.0, 150.0, 32.0),")
sub(M, "sk.rect(284.0, 100.0, 116.0, 32.0),", "sk.rect(284.0, 80.0, 116.0, 32.0),")

# 冲突弹窗：按钮与卡高收紧
sub(M, "        Vec2::new(470.0, 268.0),", "        Vec2::new(470.0, 240.0),")
sub(M, "sk.rect(110.0, 196.0, 86.0, 32.0),", "sk.rect(110.0, 188.0, 86.0, 32.0),")
sub(M, "sk.rect(212.0, 196.0, 86.0, 32.0),", "sk.rect(212.0, 188.0, 86.0, 32.0),")
sub(M, "sk.rect(314.0, 196.0, 116.0, 32.0),", "sk.rect(314.0, 188.0, 116.0, 32.0),")
print("all ok")
