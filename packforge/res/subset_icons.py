"""把 Lucide 图标字体裁剪成只含界面用到的字形，生成 res/icons.ttf。

换图标/加图标的流程：
  1. 在 https://lucide.dev/icons 找到名字（例如 `file-archive`）；
  2. 按 `src/widgets.rs::Ic` 的顺序改下面的 `WANT`；
  3. 运行 `python res/subset_icons.py`；
  4. 把脚本打印的码位贴进 `Ic::ch`。

源字体不随仓库保存（1 MB），脚本在缺文件时会自己下载。
Lucide 是 24 网格、2px 描边、upem 1000、ascent 1000 / descent 0（字形压在基线上），
所以 `theme.rs` 里图标字体的 y_offset_factor 与 `widgets::icon` 的放大系数都和 Remix 时代不同。
"""

import json
import os
import subprocess
import sys
import urllib.request

VER = "1.87.0"
BASE = f"https://cdn.jsdelivr.net/npm/lucide-static@{VER}/font/"

# Ic 变体对应的 Lucide 名称，顺序与 src/widgets.rs 中的 match 一致
WANT = [
    "plus", "folder", "file-plus", "file", "trash-2", "pencil", "play", "square",
    "archive", "archive-restore", "cpu", "info", "sun", "moon", "x", "check",
    "zap", "chevron-down", "settings", "triangle-alert", "layers", "key-round",
    "menu", "chevron-left", "chevron-right", "minus", "square", "copy",
    "house", "monitor", "download", "file-text", "image", "file-video",
    "file-music", "hard-drive", "folder-plus", "folder-output", "arrow-up", "file-archive",
    "files", "palette",
    # 预览窗口：视图切换与两侧面板
    "list", "layout-grid", "panel-left", "panel-right",
]


def fetch(name: str) -> None:
    if os.path.exists(name):
        return
    print("下载", name)
    urllib.request.urlretrieve(BASE + name, name)


fetch("codepoints.json")
fetch("lucide.ttf")

cp = json.load(open("codepoints.json", encoding="utf-8"))

missing = [n for n in WANT if n not in cp]
if missing:
    print("字体里没有这些图标：", missing)
    sys.exit(1)

for n in WANT:
    print("    %-18s 0x%04x" % (n, cp[n]))
codes = sorted({cp[n] for n in WANT})
print("字形 %d 个" % len(codes))

# Lucide 的 GSUB 是扩展格式，fontTools 直接子集化会在 compact 阶段崩（AssertionError）；
# 图标字体用不到连字，先把排版表摘掉再裁。
from fontTools.ttLib import TTFont

f = TTFont("lucide.ttf")
for tag in ("GSUB", "GPOS", "GDEF"):
    if tag in f:
        del f[tag]
f.save("lucide-clean.ttf")

subprocess.run(
    [sys.executable, "-m", "fontTools.subset", "lucide-clean.ttf",
     "--unicodes=" + ",".join("0x%04x" % c for c in codes),
     "--output-file=icons.ttf", "--no-hinting", "--desubroutinize",
     "--layout-features="],
    check=True,
)
print("icons.ttf", round(os.path.getsize("icons.ttf") / 1024, 1), "KB")
