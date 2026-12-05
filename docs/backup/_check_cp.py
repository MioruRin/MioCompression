import io
from fontTools.ttLib import TTFont

s = io.open("src/widgets.rs", encoding="utf-8", newline="").read()
BS = chr(92)
pairs = []
for line in s.splitlines():
    t = line.strip()
    if t.startswith("Ic::") and "=> '" in t:
        name = t.split("=>")[0].replace("Ic::", "").strip()
        ch = t.split("'")[1]
        if ch.startswith(BS + "u{"):
            pairs.append((name, int(ch[3:-1], 16)))
print("mappings", len(pairs))
f = TTFont("res/icons.ttf")
cmap = set(f.getBestCmap())
print("missing:", [p for p in pairs if p[1] not in cmap])
print("unique", len({c for _, c in pairs}), "glyphs", len(cmap))
