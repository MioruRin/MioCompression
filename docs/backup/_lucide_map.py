import io

P = "src/widgets.rs"
s = io.open(P, encoding="utf-8", newline="").read()
CRLF = "\r\n"

MAP = [
    ("Plus", "e13d", "plus"),
    ("Folder", "e0d7", "folder"),
    ("FilePlus", "e0c9", "file-plus"),
    ("File", "e0c0", "file"),
    ("Trash", "e18e", "trash-2"),
    ("Play", "e13c", "play"),
    ("Stop", "e167", "square"),
    ("Archive", "e041", "archive"),
    ("Extract", "e2cd", "archive-restore"),
    ("Cpu", "e0a9", "cpu"),
    ("Info", "e0f9", "info"),
    ("Sun", "e178", "sun"),
    ("Moon", "e11e", "moon"),
    ("Close", "e1b2", "x"),
    ("Check", "e06c", "check"),
    ("Bolt", "e1b4", "zap"),
    ("ChevronDown", "e06d", "chevron-down"),
    ("Gear", "e154", "settings"),
    ("Warn", "e193", "triangle-alert"),
    ("Layers", "e529", "layers"),
    ("Key", "e4a3", "key-round"),
    ("Menu", "e115", "menu"),
    ("ChevronLeft", "e06e", "chevron-left"),
    ("ChevronRight", "e06f", "chevron-right"),
    ("WinMin", "e11c", "minus"),
    ("WinMax", "e167", "square"),
    ("WinRestore", "e09e", "copy"),
    ("Home", "e0f5", "house"),
    ("Desktop", "e11d", "monitor"),
    ("Download", "e0b2", "download"),
    ("Doc", "e0cc", "file-text"),
    ("Image", "e0f6", "image"),
    ("Video", "e321", "file-video"),
    ("Music", "e55e", "file-music"),
    ("Drive", "e0ed", "hard-drive"),
    ("FolderPlus", "e0d9", "folder-plus"),
    ("ArrowUp", "e04a", "arrow-up"),
    ("Zip", "e30d", "file-archive"),
    ("Stream", "e0cf", "files"),
    ("Palette", "e1dd", "palette"),
]

lines = [
    "    /// Lucide 子集里的码位。名称对应关系见 `res/subset_icons.py`：",
    "    /// 换字形只改这张表，不用碰任何调用点。",
    "    pub fn ch(self) -> char {",
    "        match self {",
]
for name, cp, luc in MAP:
    rhs = "Ic::%s => '\\u{%s}'," % (name, cp)
    lines.append("            " + rhs.ljust(30) + "// " + luc)
lines += ["        }", "    }", "}", ""]
new_block = CRLF.join(lines) + CRLF

start = s.index("    /// Remix Icon 子集里的码位。")
end = s.index("/// 在给定尺寸内居中绘制图标")
end = s.rindex(CRLF, 0, end) + len(CRLF)
s = s[:start] + new_block + s[end:]

old_tail = (
    "    // Remix 字形在 24 网格里四周留了约 2 的空隙，视觉边长只有字号的 0.83；" + CRLF
    + "    // 乘 1.15 让 size 回到「看上去这么大」的语义，与自绘时代的取值对齐。"
)
new_tail = (
    "    // Lucide 字形在 24 网格里四周留了约 2.5 的空隙，视觉边长约字号的 0.85；" + CRLF
    + "    // 0.92 让 size 回到「看上去这么大」的语义——和 Remix 时代 1.15×0.68 的观感对齐。" + CRLF
    + "    // 字形自然压在基线上（descent 为 0），垂直方向交给字体 tweak，不再额外下移。"
)
assert old_tail in s, "tail not found"
s = s.replace(old_tail, new_tail)

s = s.replace("theme::icon(size * 1.15)", "theme::icon(size * 0.92)")

io.open(P, "w", encoding="utf-8", newline="").write(s)
print("ok")
