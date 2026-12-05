# -*- coding: utf-8 -*-
"""逐屏渲染全部 1:1 截图到 design/render/，并拼一张总览图。"""
import os
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFont

EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
TMP = r"C:\Users\mioru\AppData\Local\Temp\mioshots"
OUT = "design/render"
KEYS = [
    ("compress", "压缩 · 空状态"),
    ("compress2", "压缩 · 已选文件"),
    ("extract0", "解压 · 空状态"),
    ("extract", "解压 · 已选归档"),
    ("vault", "密码库"),
    ("engine", "引擎与硬件"),
    ("integrate", "系统集成"),
    ("about", "关于"),
    ("light", "浅色主题"),
    ("more", "导航 · 更多"),
    ("drop", "拖拽落点"),
    ("toast_ok", "轻提示 · 成功"),
    ("toast_err", "轻提示 · 失败"),
    ("pick_files", "弹窗 · 选择文件"),
    ("pick_folder", "弹窗 · 选择文件夹"),
    ("pick_new", "弹窗 · 新建文件夹"),
    ("conflict", "弹窗 · 同名冲突"),
    ("pw_add", "弹窗 · 添加密码"),
    ("pw_pick", "弹窗 · 选择常用密码"),
    ("pw_pick_empty", "弹窗 · 密码库为空"),
    ("task_run", "任务窗口 · 进行中"),
    ("task_done", "任务窗口 · 完成"),
    ("task_fail", "任务窗口 · 失败"),
]

os.makedirs(OUT, exist_ok=True)
os.makedirs(TMP, exist_ok=True)

for k, _ in KEYS:
    subprocess.run([sys.executable, "design/gen.py", "shot", k], check=True,
                   stdout=subprocess.DEVNULL)
    shot = os.path.join(TMP, "p_%s.png" % k)
    if os.path.exists(shot):
        os.remove(shot)
    subprocess.run([EDGE, "--headless", "--disable-gpu", "--hide-scrollbars",
                    "--force-device-scale-factor=1.5", "--window-size=1180,820",
                    "--screenshot=%s" % shot,
                    "file:///C:/Users/mioru/Desktop/MioCompression/packforge/design/_shot.html"],
                   check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    Image.open(shot).save(os.path.join(OUT, "%s.png" % k))
    print("rendered", k)

imgs = [Image.open(os.path.join(OUT, "%s.png" % k)).convert("RGB") for k, _ in KEYS]

cell_w = 700
pad = 20
label_h = 30
cols = 2
rows = (len(imgs) + cols - 1) // cols
cell_h = int(imgs[0].size[1] * cell_w / imgs[0].size[0])
W = cols * cell_w + (cols + 1) * pad
H = rows * (cell_h + label_h) + (rows + 1) * pad
sheet = Image.new("RGB", (W, H), (7, 8, 11))
d = ImageDraw.Draw(sheet)
font = ImageFont.truetype("res/MiSans-Medium.ttf", 18)
for i, (img, (_, label)) in enumerate(zip(imgs, KEYS)):
    r, c = divmod(i, cols)
    x = pad + c * (cell_w + pad)
    y = pad + r * (cell_h + label_h + pad)
    d.text((x + 2, y), label, font=font, fill=(150, 157, 172))
    sheet.paste(img.resize((cell_w, cell_h), Image.LANCZOS), (x, y + label_h))

sheet.save(os.path.join(OUT, "all.png"))
print("sheet", sheet.size)
