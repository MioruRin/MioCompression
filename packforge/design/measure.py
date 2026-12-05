# -*- coding: utf-8 -*-
"""从渲染图量出区块边界，换算回 CSS 像素，用来核对设计稿。"""
import sys
from PIL import Image

path = sys.argv[1]
col_css = float(sys.argv[2]) if len(sys.argv) > 2 else 800.0
im = Image.open(path).convert("RGB")
scale = im.size[0] / 1180.0
x = int(col_css * scale)

prev = None
runs = []
start = 0
for y in range(im.size[1]):
    c = im.getpixel((x, y))
    if prev is None:
        prev = c
        continue
    if c != prev:
        runs.append((start, y - 1, prev))
        start = y
        prev = c
runs.append((start, im.size[1] - 1, prev))

print("scale=%.3f  column=%dpx (css %.0f)" % (scale, x, col_css))
for a, b, c in runs:
    h = b - a + 1
    if h * scale < 2:  # 忽略 1px 抗锯齿行
        continue
    print("css %7.1f .. %7.1f  (%5.1f)  #%02X%02X%02X"
          % (a / scale, (b + 1) / scale, h / scale, *c))
