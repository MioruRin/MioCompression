"""Check the MioCompression / MioUI boundary without a sibling checkout (Python 3.11+)."""
from pathlib import Path
import re
from hashlib import sha256
import tomllib
import subprocess

BASE = Path(__file__).resolve().parents[1] / "packforge"
UI = BASE / "vendor/mioui"
errors = []
counts = {}


def rust(relative):
    p = BASE / relative
    if not p.exists():
        raise FileNotFoundError(p)
    return set(p.rglob("*.rs")) if p.is_dir() else {p}


def read(path):
    return path.read_text(encoding="utf-8-sig")


def check(group, paths, forbidden):
    # Source-level tripwire. Rust compilation and the behavioral suites remain mandatory.
    counts[group] = len(paths)
    rule = re.compile(forbidden)
    for path in sorted(paths):
        for number, line in enumerate(read(path).splitlines(), start=1):
            code = line.split("//", 1)[0].strip()
            if code.startswith(("*", "/*")):
                continue
            if hit := rule.search(code):
                errors.append(f"{path.relative_to(BASE)}:{number} {group} -> {hit.group()}")


native = (r"\b(?:winfx|sysdlg|windows_sys|windows|winreg|rfd|mioui_windows|raw_window_handle)"
          r"\s*::|\bstd::os::|\bcfg!?\s*\(\s*(?:windows|target_os)\b")
device = r"\b(?:D3D11\w*|ID2D\w*|Direct2D|raster::\w+|run_native\s*\()"
blocks = (r"\b(?:fs|thread|process|Command::new|File::open|File::create|OpenOptions::new)\b"
          r"(?=\s*(?:::|\())|\.(?:is_dir|is_file|exists|canonicalize|read_dir|metadata)\s*\(")
work = (r"\b(?:engine::(?:start|archive::|rewrite::apply)|assoc::(?:register|state|unregister)|"
        r"menu::(?:install|uninstall)|update::open_url|shellicon::|shellthumb::|Prefs::load|Vault::(?:open|path))|"
        r"\.(?:start_verify|start_update|answer_conflict|launch_job|extract_archive_here|"
        r"compress_now|set_paused|set_phase|cancel_job|cancel|retry|send|try_recv|remember|"
        r"save|export_snapshot|unstage_all|apply_changes)\s*\(|"
        r"\bapp\.(?:files\.preview_rx|desk\.single|task\.quit_confirmed)\s*=(?!=)")

views = set()
for area in ("src/widgets", "src/widgets.rs", "src/app/view", "src/app/taskwin.rs",
             "src/app/paint.rs", "src/app/tools/panel.rs",
             "sfx/src/view.rs", "sfx/src/fields.rs"):
    views |= rust(area)
archive = rust("src/app/previewwin")
for area in ("access", "actions", "tabs", "session", "loader", "fixtures", "filters/query", "tree_tests", "transfer"):
    archive -= rust(f"src/app/previewwin/{area}.rs")
views |= archive
host_access = (r"\b(?:App|Workflow|Job|PendingJob|PvWin|Receiver|Pending)\b|(?<![:.])\b(?:Task|Tools|Vault)\b|\bworkspace::Work\b"
               r"|\bconvert::volume_kind\b|\bvault::Entry\b|\b(?:platform|window_host|mio_platform)::|\b(?:app|screen|page|host)\.0\b")
check("view", views, "|".join((native, device, blocks, work, host_access)))
check("controller", rust("src/app") | rust("sfx/src/workflow.rs"), native + "|" + device)
domain = rust("src/engine") | rust("src/preview") | rust("src/services") | rust("file-ports/src")
for module in ("services", "platform/adapters", "platform/archive", "platform/web", "assoc", "cli",
               "vault", "icons", "menu", "userchoice", "units", "update", "shellicon", "shellthumb"):
    domain |= rust(f"src/{module}.rs")
domain |= rust("sfx/src/service.rs")
# Controllers submit commands and own presentation state. Native file pickers are host UI.
controllers = rust("src/app") - rust("src/app/picker.rs") - rust("src/app/previewwin/fixtures.rs")
check("dispatch", controllers,
      r"\b(?:std::thread::(?:spawn|Builder)|engine::(?:start(?:_with|_notified)?\b|"
      r"rewrite::apply|archive::(?:extract_entries|sniff|volume_set)|transfer::prepare)|"
      r"preview::(?:load_dir|load_stream|peek::read)|image::load_from_memory)\b")
check("task ownership", controllers, r"\btask\.(?:running|phase)\s*=(?!=)|\bpw\.pw_ask\.take\(\)\.is_some\(\)")
check("page commands", views, r"\b(?:mio_services|mio_sfx_service|mio_file_ports)::|\b(?:jobs|service)\.(?:submit|queue|answer|cancel)\(")
for folder, lib in (("services", "mio-services"), ("sfx/service", "mio-sfx-service"), ("file-ports", "mio-file-ports")):
    package = BASE / folder
    if lib != "mio-file-ports":
        host = package.parent
        dependencies = tomllib.loads(read(host / "Cargo.toml"))["dependencies"]
        if (host / dependencies[lib]["path"]).resolve() != package:
            errors.append(f"{lib}: host must depend on the product service")
    tree = subprocess.run(["cargo", "tree", "--locked", "--edges", "normal,build",
                           "--all-features", "--prefix", "none", "--format", "{p}"],
                          cwd=package, check=True, capture_output=True, encoding="utf-8")
    deps = {line.split()[0] for line in tree.stdout.splitlines() if line.strip()}
    forbidden = {"mio-platform", "miocompression", "mio-sfx", "winit", "egui", "eframe", "rfd",
                 "raw-window-handle", "tiny-skia"}
    for dep in sorted(deps):
        if dep in forbidden or dep.startswith("mioui"):
            errors.append(f"{folder}: window dependency {dep}")
    print(f"{folder}: {len(deps)} packages checked, normal and build edges")

for module in ("job", "unpack", "workflow"):
    domain |= rust(f"sfx/src/{module}.rs")
check("preview", rust("src/preview"), native)
check("domain", domain, r"\b(?:mioui|mioui_windows|widgets|egui|eframe|rfd)::|crate::(?:theme|app)\b")
check("product", rust("src") | rust("sfx/src") | rust("shared"), device)
core = rust("vendor/mioui/src")
draw = {p for p in core if "raster" in p.parts or p.stem == "raster"}
check("UI core", core - draw, native.replace("raw_window_handle", "winapi") +
      r"|\b(?:mio_platform|crate::(?:engine|app)|std::process)::")
check("renderer", draw, r"\b(?:winreg|mioui_windows|mio_platform|crate::(?:engine|app))::")

for folder in [BASE, BASE / "sfx", BASE / "platform", UI, UI / "extensions/windows"]:
    manifest = tomllib.loads(read(folder / "Cargo.toml"))
    deps = dict(manifest.get("dependencies", {}))
    for target in manifest.get("target", {}).values():
        deps.update(target.get("dependencies", {}))
    if folder == UI:
        if {"mioui-windows", "mio-platform", "winreg", "windows-sys"} & deps.keys():
            errors.append("MioUI must not depend on concrete system extensions")
        continue
    if (folder / deps["mioui"]["path"]).resolve() != UI.resolve():
        errors.append(f"{folder}: unexpected MioUI source")
    if folder in (BASE, BASE / "sfx"):
        if ("mioui-windows" in deps or "windows-d2d" in deps["mioui"].get("features", [])
                or (folder / deps["mio-platform"]["path"]).resolve() != BASE / "platform"):
            errors.append(f"{folder}: use the shared host to select the backend")
        if "mio_platform::run(" not in read(folder / "src/main.rs"):
            errors.append(f"{folder}: missing shared host")

# Compare all vendored build inputs with the ledger written by the upstream sync.
ledger = {}
for line in read(UI.parent / "mioui.sha256").splitlines():
    digest, name = line.split("  ", 1)
    ledger[name] = digest
actual = {p.relative_to(UI).as_posix(): sha256(p.read_bytes().replace(b"\r\n", b"\n")).hexdigest()
          for p in UI.rglob("*") if p.is_file()}
selection = read(BASE.parent / "packaging/mioui-desktop.inputs").splitlines()
if set(selection) != ledger.keys() or len(selection) != len(ledger):
    errors.append("MioUI snapshot must match the approved desktop inputs")
for name in selection:
    if (name.startswith("extensions/") and not name.startswith("extensions/windows/")) or (
        name.startswith(("src/design/mobile/", "examples/", "tests/"))
        or name in {"res/mobile.paths", "src/canvas.rs", "src/touch.rs", "src/surface.rs", "src/render/stream.rs"}
    ):
        errors.append(f"Unexpected desktop input: {name}")
for name in sorted(ledger.keys() | actual.keys()):
    if ledger.get(name) != actual.get(name):
        errors.append(f"Unexpected MioUI change: {name}. Sync the upstream source.")

if errors:
    raise SystemExit("\n".join(errors))
print("Architecture checks passed", counts)
