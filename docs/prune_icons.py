import io

p = r"C:\Users\mioru\Desktop\MioCompression\packforge\src\icons.rs"
lines = io.open(p, encoding="utf-8").read().split("\n")

# (start, end) 1-based inclusive，表示要删掉的行
cuts = [(916, 959), (876, 897), (654, 702), (568, 578), (347, 378), (318, 346), (263, 317), (76, 105)]
for s, e in cuts:  # 自下而上，序号不互相影响
    del lines[s - 1:e]

io.open(p, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("lines now", len(lines))
