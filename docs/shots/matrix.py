"""视觉基线跑批：python docs/shots/matrix.py <outdir> [dark|light ...]

自动构建 shot 版本，覆盖任务队列、归档管理与窄窗口等用例。
"""
import os, pathlib, subprocess, sys, tempfile, zipfile

HERE = pathlib.Path(__file__).resolve().parent
PROJ = HERE.parent.parent
EXE = PROJ / "packforge" / "target" / "debug" / "MioCompression.exe"
SCRATCH = HERE / "_scratch" / "matrix"
DEMO = SCRATCH / "demo.zip"
TREE = SCRATCH / "项目归档.zip"
DEEP = "设计资料/项目文件/桌面客户端/视觉规范/组件与图标/发布候选/交付文件"
P = str(PROJ).replace("\\", "/")
RES = P + "/packforge/res"
INPUTS = ";".join([RES, RES + "/MiSans-Medium.ttf", P + "/packaging/build.ps1"])
ZIPIN = DEMO.as_posix()


def make_demo():
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(TREE, "w", zipfile.ZIP_DEFLATED) as z:
        for name in ["变更记录.txt", "文档/说明.md", "设计资料/参考/清单.txt", "设计资料/项目文件/导出/交接表.csv",
                     "设计资料/项目文件/桌面客户端/原型/readme.txt", "素材/底图.png", "素材/旧版本/图标.txt",
                     DEEP+"/图标规范.md", DEEP+"/使用说明.txt", DEEP+"/切图/导出清单.txt"]:
            z.writestr(name, "MioCompression")
    (SCRATCH / "Example.exe").write_bytes(b"MZ" + bytes(128))
    (SCRATCH / "incomplete.zip").write_bytes(b"PK\x03\x04" + bytes(12))
    if DEMO.exists():
        return
    with zipfile.ZipFile(DEMO, "w", zipfile.ZIP_DEFLATED) as z:
        entries = [
            ("docs/手册.txt", "使用说明\n" * 40),
            ("docs/notes.md", "# Notes\n\n- item\n"),
            ("docs/changelog.md", "## 0.5.0\n" * 30),
            ("images/StoreLogo.png", (pathlib.Path(RES) / "StoreLogo.png").read_bytes()),
            ("images/banner.png", (pathlib.Path(RES) / "Square150x150Logo.png").read_bytes()),
            ("images/icon.png", (pathlib.Path(RES) / "Square44x44Logo.png").read_bytes()),
            ("images/app.png", (pathlib.Path(RES) / "Square150x150Logo.png").read_bytes()),
            ("data/report.csv", "name,size\n" + "".join(f"file{i}.bin,{i*100}\n" for i in range(80))),
            ("data/config.json", '{"version":"0.5.0"}\n'),
            ("data/log.txt", "line\n" * 200),
            ("archive/readme.txt", "readme\n"),
            ("archive/old.zip", b"not a real zip"),
        ]
        for name, data in entries:
            info = zipfile.ZipInfo(name, (2026, 12, 10, 9, 30, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data)


def shot(out, env, args=(), taskroot=False):
    e = os.environ.copy()
    for k in list(e):
        if k.startswith("MIO_"):
            del e[k]
    e["MIO_NOANIM"] = "1"
    e.update(env)
    if any(k in e for k in ("MIO_OPEN", "MIO_POINTER", "MIO_OPTIONS_SCROLL", "MIO_PAGE_SCROLL")):
        e["MIO_POPUP_SHOT"] = str(out)
    else:
        e["MIO_SCREENSHOT_TO"] = str(out)
    previous = out.stat().st_mtime_ns if out.exists() else None
    if taskroot:
        e["MIO_TASKSHOT"] = "1"
    try:
        # 每一张图都以独立配置启动，避免继承上一场景的主题、窗口尺寸和高级设置。
        with tempfile.TemporaryDirectory(dir=SCRATCH) as profile:
            e["APPDATA"] = str(pathlib.Path(profile) / "roaming")
            e["LOCALAPPDATA"] = str(pathlib.Path(profile) / "local")
            subprocess.run([str(EXE), *args], env=e, cwd=str(PROJ), timeout=40, check=True)
    except subprocess.TimeoutExpired:
        raise SystemExit(f"TIMEOUT {out.name}")
    if not out.is_file() or out.stat().st_mtime_ns == previous:
        raise SystemExit(f"MISSING {out.name}")
    print("ok", out.name, flush=True)


CASES = [
    ("pv-unknown", {"MIO_PREVIEW": (SCRATCH / "Example.exe").as_posix(), "MIO_PVSHOT":"1", "MIO_WAIT_CONTENT":"1"}, False),
    ("pv-unknown-narrow", {"MIO_PREVIEW": RES + "/StoreLogo.png", "MIO_PVSHOT":"1", "MIO_WAIT_CONTENT":"1", "MIO_W":"760", "MIO_H":"580"}, False),
    ("pv-corrupt", {"MIO_PREVIEW": (SCRATCH / "incomplete.zip").as_posix(), "MIO_PVSHOT":"1", "MIO_WAIT_CONTENT":"1"}, False),
    ("queue-active", {"MIO_PAGE": "queue", "MIO_PENDING_DEMO": "1", "MIO_ACTIVE_DEMO": "1"}, False),
    ("queue-paused", {"MIO_PAGE": "queue", "MIO_PENDING_DEMO": "1", "MIO_ACTIVE_DEMO": "1",
                      "MIO_W":"760", "MIO_H":"580", "MIO_PAUSED":"1"}, False),
    ("pv-sort", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT":"1", "MIO_WAIT_CONTENT":"1",
                 "MIO_SEARCH":"png", "MIO_W":"760", "MIO_H":"580", "MIO_OPEN":"result-sort"}, False),
    ("pv-grid-files", {"MIO_PREVIEW": TREE.as_posix(), "MIO_PVSHOT":"1", "MIO_WAIT_CONTENT":"1",
                       "MIO_GRID":"1", "MIO_PV_DIR":DEEP}, False),
    ("single-narrow", {"MIO_W":"760", "MIO_H":"580", "MIO_INPUTS": ZIPIN}, False),
    ("tools-manifest", {"MIO_PAGE":"tools", "MIO_TOOL_MODE":"1", "MIO_TOOL_DEMO":"1", "MIO_INPUTS": ZIPIN}, False),
    ("tools-verify", {"MIO_PAGE":"tools", "MIO_TOOL_MODE":"2", "MIO_TOOL_DEMO":"1", "MIO_INPUTS": RES+"/SHA256SUMS.txt"}, False),
    ("about-narrow", {"MIO_PAGE":"about", "MIO_W":"760", "MIO_H":"580"}, False),
    ("t-paused", {"MIO_TASK":"run", "MIO_PAUSED":"1"}, True),
    ("t-compress-conflict", {"MIO_TASK":"run", "MIO_CONFLICT":"1","MIO_COMPRESS_CONFLICT":"1"}, True),
    ("t-extract", {"MIO_TASK":"run", "MIO_RUN_EXTRACT":"1"}, True),
    ("queue-actions", {"MIO_PAGE":"queue", "MIO_PENDING_DEMO":"1", "MIO_OPEN":"下移"}, False),
    ("vault-hover", {"MIO_PAGE":"vault", "MIO_DEMO_VAULT":"1", "MIO_POINTER":"986,171"},False),
    ("vault-storage", {"MIO_PAGE":"vault", "MIO_DEMO_VAULT":"1", "MIO_VAULT_STORAGE":"1", "MIO_POINTER":"986,423"}, False),
    ("vault-storage-narrow", {"MIO_PAGE":"vault", "MIO_DEMO_VAULT":"1", "MIO_VAULT_STORAGE":"1", "MIO_W":"760", "MIO_H":"640", "MIO_PAGE_SCROLL":"150"},False),
    ("vault-storage-empty", {"MIO_PAGE":"vault", "MIO_VAULT_STORAGE":"1"},False),
    *[("appearance-"+family, {"MIO_PAGE":"appearance","MIO_FILE_ICONS":family},False)
      for family in ("zipper","book","parcel")],
    ("vault-actions", {"MIO_PAGE":"vault", "MIO_DEMO_VAULT":"1", "MIO_OPEN":"显示密码"}, False),
    ("input-actions", {"MIO_W":"760", "MIO_H":"580", "MIO_INPUTS":INPUTS, "MIO_OPEN":"打开文件夹"}, False),
    ("output-actions", {"MIO_W":"760", "MIO_H":"580", "MIO_INPUTS":INPUTS, "MIO_OPEN":"复制路径"}, False),
    ("compress-empty", {}, False),
    ("compress-min-height", {"MIO_W": "760", "MIO_H": "580"}, False),
    ("compress-single", {"MIO_INPUTS": ZIPIN}, False),
    ("compress-wide-empty", {"MIO_W": "1540", "MIO_H": "920"}, False),
    ("tools-report-narrow", {"MIO_PAGE": "tools", "MIO_TOOL_MODE": "0", "MIO_TOOL_DEMO": "1",
                             "MIO_TOOL_REPORT": "1", "MIO_INPUTS": ZIPIN, "MIO_W": "760", "MIO_H": "580"}, False),
    ("tools-report-scroll", {"MIO_PAGE": "tools", "MIO_TOOL_MODE": "0", "MIO_TOOL_DEMO": "1",
                             "MIO_TOOL_REPORT": "1", "MIO_INPUTS": ZIPIN, "MIO_W": "760", "MIO_H": "580",
                             "MIO_PAGE_SCROLL": "9999"}, False),
    ("tools-numbered", {"MIO_PAGE": "tools", "MIO_TOOL_MODE": "4", "MIO_TOOL_DEMO": "1",
                        "MIO_INPUTS": ZIPIN + ".001"}, False),
    ("pv-tabs", {"MIO_PREVIEW": ZIPIN, "MIO_PV_FIRST": TREE.as_posix(), "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1",
                 "MIO_W": "800", "MIO_H": "590"}, False),
    ("vault-empty", {"MIO_PAGE": "vault"}, False),
    ("engine-renderer", {"MIO_PAGE":"engine","MIO_OPEN":"ui-renderer"},False),
    ("engine-adapter", {"MIO_PAGE":"engine","MIO_OPEN":"ui-adapter"},False),
    ("engine-fps-narrow", {"MIO_PAGE":"engine","MIO_W":"760","MIO_H":"580","MIO_OPEN":"ui-fps"},False),
    ("engine-narrow", {"MIO_PAGE": "engine", "MIO_W": "760", "MIO_H": "580"}, False),
    ("integrate-narrow", {"MIO_PAGE": "integrate", "MIO_W": "760", "MIO_H": "580"}, False),
    ("open-archive-hover", {"MIO_W":"760","MIO_H":"580","MIO_POINTER":"546,24"},False),
    ("sfx-options",{"MIO_OPTIONS_WIDTH":"337","MIO_FORMAT":"exe","MIO_ADVANCED":"1","MIO_OPTIONS_SCROLL":"9999"},False),
    ("sfx-options-wide",{"MIO_OPTIONS_WIDTH":"535","MIO_FORMAT":"exe","MIO_ADVANCED":"1","MIO_OPTIONS_SCROLL":"9999"},False),
    ("sfx-destination",{"MIO_FORMAT":"exe","MIO_ADVANCED":"1","MIO_OPTIONS_SCROLL":"9999","MIO_OPEN":"sfx-dest"},False),
    ("format-exe",{"MIO_FORMAT":"exe","MIO_OPEN":"format"},False),
    ("tools-convert",{"MIO_PAGE":"tools","MIO_TOOL_MODE":"3"},False),
    ("tools-select",{"MIO_PAGE":"tools","MIO_TOOL_MODE":"3","MIO_OPEN":"tool-format","MIO_W":"760","MIO_H":"580"},False),
    ("compress-hover", {"MIO_POINTER":"956,553"}, False),
    ("appearance-hover", {"MIO_PAGE":"appearance", "MIO_POINTER":"700,670"}, False),
    ("compress-wide", {"MIO_W": "1540", "MIO_H": "920", "MIO_OPTIONS_WIDTH": "560", "MIO_INPUTS": INPUTS}, False),
    ("compress-min-rail", {"MIO_W": "1000", "MIO_H": "650", "MIO_OPTIONS_WIDTH": "337", "MIO_FORMAT":"exe", "MIO_ADVANCED":"1"}, False),
    ("queue-narrow", {"MIO_PAGE":"queue","MIO_PENDING_DEMO":"1", "MIO_W":"760", "MIO_H":"580"}, False),
    ("tools-narrow", {"MIO_PAGE":"tools", "MIO_TOOL_MODE":"0", "MIO_W":"760", "MIO_H":"580"}, False),
    ("settings-narrow", {"MIO_PAGE":"settings", "MIO_W":"760", "MIO_H":"580"}, False),
    ("drop-inputs", {"MIO_DROP": "1", "MIO_INPUTS": INPUTS}, False),
    ("toast-ok", {"MIO_TOAST": "ok", "MIO_INPUTS": INPUTS}, False),
    ("toast-error", {"MIO_TOAST": "err", "MIO_W": "760", "MIO_H": "580"}, False),
    ("windows-accent", {"MIO_SYSTEM_ACCENT": "1", "MIO_INPUTS": INPUTS}, False),
    ("compress-list", {"MIO_FORMAT": "zip", "MIO_INPUTS": INPUTS,
                       "MIO_COMPW": "hunter2", "MIO_PW2": "hunter2"}, False),
    ("compress-selected", {"MIO_INPUTS": INPUTS, "MIO_SELECT": "1"}, False),
    ("compress-undo", {"MIO_INPUTS": INPUTS, "MIO_REMOVE": "1", "MIO_W": "760", "MIO_H": "580"}, False),
    ("compress-long", {"MIO_QUEUE": "40", "MIO_W": "760", "MIO_H": "580", "MIO_SELECT": "1"}, False),
    ("compress-invalid", {"MIO_INPUTS": INPUTS, "MIO_COMPW": "demo", "MIO_PW2": "wrong"}, False),
    ("extract-narrow", {"MIO_PAGE": "extract", "MIO_INPUTS": ZIPIN, "MIO_PREVIEW_WAIT": "1", "MIO_W": "760", "MIO_H": "580"}, False),
    ("extract-list", {"MIO_PAGE": "extract", "MIO_INPUTS": ZIPIN, "MIO_PREVIEW_WAIT": "1"}, False),
    ("tools-empty", {"MIO_TOOL_MODE":"0","MIO_PAGE":"tools"}, False),
    ("rail-theme-hover", {"MIO_PAGE":"settings", "MIO_POINTER":"130,775"}, False),
    ("rail-settings-hover", {"MIO_POINTER":"58,771"}, False),
    ("tools-drop-hover", {"MIO_PAGE":"tools","MIO_TOOL_MODE":"0","MIO_POINTER":"610,267"},False),
    ("tools-picked", {"MIO_PAGE": "tools", "MIO_TOOL_MODE": "0",
                      "MIO_TOOL_DEMO": "1", "MIO_TOOL_REPORT": "1", "MIO_INPUTS": ZIPIN}, False),
    ("tools-format", {"MIO_PAGE": "tools", "MIO_TOOL_MODE": "3",
                      "MIO_TOOL_DEMO": "1", "MIO_INPUTS": ZIPIN}, False),
    ("menu-format", {"MIO_FORMAT": "zip", "MIO_INPUTS": INPUTS, "MIO_OPEN": "format"}, False),

    ("vault-narrow", {"MIO_PAGE": "vault", "MIO_DEMO_VAULT": "1", "MIO_W": "760", "MIO_H": "580"}, False),
    ("vault", {"MIO_PAGE": "vault", "MIO_DEMO_VAULT": "1"}, False),
    ("engine", {"MIO_PAGE": "engine"}, False),
    ("appearance", {"MIO_PAGE": "appearance"}, False),
    ("appearance-custom", {"MIO_PAGE": "appearance", "MIO_CUSTOM": "1", "MIO_PAGE_SCROLL":"320"}, False),
    ("appearance-picker", {"MIO_PAGE": "appearance", "MIO_CUSTOM": "1", "MIO_PAGE_SCROLL":"320", "MIO_OPEN": "color-picker"}, False),
    ("appearance-narrow", {"MIO_PAGE": "appearance", "MIO_CUSTOM": "1", "MIO_PAGE_SCROLL":"555", "MIO_W": "760", "MIO_H": "680"}, False),
    ("integrate", {"MIO_PAGE": "integrate"}, False),
    ("about", {"MIO_PAGE": "about"}, False),
    *[("pv-selection-" + view, {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1",
       "MIO_WAIT_CONTENT": "1", "MIO_PV_DIR": "docs", "MIO_PV_SELECTION": "docs/changelog.md;docs/手册.txt",
       "MIO_" + view.upper(): "1"}, False) for view in ("grid", "list")],
    ("pv-selection-search", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1",
                              "MIO_SEARCH": "png", "MIO_PV_SELECTION": "images/banner.png"}, False),
    ("pv-list", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1"}, False),
    ("pv-tree", {"MIO_PREVIEW": TREE.as_posix(), "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1",
                 "MIO_PV_DIR": "设计资料/项目文件"}, False),
    ("pv-deep", {"MIO_PREVIEW": TREE.as_posix(), "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1",
                 "MIO_PV_DIR": DEEP, "MIO_W": "800", "MIO_H": "590"}, False),
    ("pv-ancestors", {"MIO_PREVIEW": TREE.as_posix(), "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1",
                 "MIO_PV_DIR": DEEP, "MIO_W": "800", "MIO_H": "590", "MIO_OPEN": "ancestors"}, False),
    ("pv-panel", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1",
                  "MIO_MANUAL_PREVIEW": "1"}, False),
    ("pv-search-narrow", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1",
                          "MIO_WAIT_CONTENT": "1", "MIO_SEARCH": "png", "MIO_W": "760",
                          "MIO_H": "580", "MIO_MANUAL_PREVIEW": "1"}, False),
    ("pv-search", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1",
                   "MIO_WAIT_CONTENT": "1", "MIO_SEARCH": "png"}, False),
    ("t-run", {"MIO_TASK": "run"}, True),
    ("t-done", {"MIO_TASK": "done"}, True),
    ("t-fail", {"MIO_TASK": "fail", "MIO_RUN_EXTRACT":"1"}, True),
    ("q-compress", {"MIO_QUICK": "compress", "MIO_INPUTS": INPUTS}, False),
    ("q-extract", {"MIO_QUICK": "extract", "MIO_INPUTS": ZIPIN}, False),
    ("confirm", {"MIO_CONFIRM": "1"}, False),
    ("compress-narrow", {"MIO_W": "760", "MIO_H": "640"}, False),
    ("pv-narrow", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1",
                   "MIO_W": "860", "MIO_H": "620", "MIO_MANUAL_PREVIEW": "1"}, False),
    ("settings", {"MIO_PAGE": "settings"}, False),
    ("integrate-defaults", {"MIO_PAGE": "integrate", "MIO_ASSOC_TAB": "1"}, False),
    ("extract-empty", {"MIO_PAGE": "extract"}, False),
    ("extract-menu", {"MIO_PAGE": "extract", "MIO_OPEN": "route"}, False),
    ("queue", {"MIO_PAGE": "queue", "MIO_PENDING_DEMO": "1"}, False),
    ("vault-edit", {"MIO_PAGE": "vault", "MIO_MODAL": "1", "MIO_DEMO_VAULT": "1"}, False),
    ("vault-picker", {"MIO_PAGE": "extract", "MIO_PICKER": "1", "MIO_DEMO_VAULT": "1"}, False),
    ("t-verify", {"MIO_TASK": "verify"}, True),
    ("t-password", {"MIO_PWASK": "ask", "MIO_TASK": "run"}, True),
    ("t-conflict", {"MIO_CONFLICT": "1", "MIO_TASK": "run", "MIO_RUN_EXTRACT":"1"}, True),
    ("pv-grid", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1", "MIO_GRID": "1"}, False),
    ("pv-staged", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_PV_WAIT": "1", "MIO_PV_STAGE": "2"}, False),
    ("pv-text", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1", "MIO_ENTRY": "docs/notes.md", "MIO_MANUAL_PREVIEW": "1"}, False),
    ("pv-image", {"MIO_PREVIEW": ZIPIN, "MIO_PVSHOT": "1", "MIO_WAIT_CONTENT": "1", "MIO_ENTRY": "images/banner.png", "MIO_MANUAL_PREVIEW": "1"}, False),
    ("t-password-picker", {"MIO_PWASK": "pick", "MIO_TASK": "fail", "MIO_DEMO_VAULT": "1"}, True),
    *[(f"compress-{fmt}", {"MIO_FORMAT": fmt, "MIO_ADVANCED": "1", "MIO_INPUTS": ZIPIN}, False)
      for fmt in ("7z", "exe", "csa", "tar", "raw")],
    *[(f"tools-{mode}", {"MIO_PAGE": "tools", "MIO_TOOL_MODE": str(mode)}, False)
      for mode in (1, 2, 4)],
]


def main():
    subprocess.run(["cargo", "build", "--locked", "--features", "shot"],
                   cwd=PROJ / "packforge", check=True)
    make_demo()
    outdir = HERE / (sys.argv[1] if len(sys.argv) > 1 else "matrix")
    themes = sys.argv[2:] or ["dark", "light"]
    outdir.mkdir(parents=True, exist_ok=True)
    only = os.environ.get("ONLY", "")
    for th in themes:
        for tag, env, taskroot in CASES:
            if only and only not in tag:
                continue
            e = dict(env)
            e["MIO_THEME"] = th
            shot(outdir / f"{tag}-{th}.png", e, taskroot=taskroot)


if __name__ == "__main__":
    main()
