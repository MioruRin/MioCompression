"""Compile real page modules in temporary copies, then require specific rustc errors.

No changes to working sources, no deliberately broken Cargo build in the product.
Run after building the SFX stub used by MioCompression.
"""
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

BASE = Path(__file__).resolve().parents[1] / "packforge"
DENIED = {
    "src/app/view/mod.rs": ("Screen", {
        "page.0": "E0616", "page.task": "E0609", "page.jobs": "E0609",
        "page.current().unwrap().opts": "E0609", "page.sys": "E0609",
        "page.desk().queue": "E0609", "page.pw().vault": "E0609",
        "page.vault_rows().next().unwrap().password": "E0609",
        "page.vault_entries()": "E0599",
        "page.current_progress().unwrap().cancel()": "E0599",
        "page.set_running(true)": "E0599",
        "page.progress().unwrap().cancel()": "E0599",
        "page.progress().unwrap().set_paused(true)": "E0599",
        "page.progress().unwrap().0": "E0616",
    }),
    "src/app/previewwin/screen.rs": ("ArchiveScreen", {
        "page.0": "E0616", "page.pv": "E0609", "page.apply_rx": "E0609",
        "page.jobs": "E0609",
    }),
    "src/app/tools/panel.rs": ("ToolScreen", {
        "page.0": "E0616", "page.cancel()": "E0599", "page.model": "E0609",
        "page.progress().unwrap().cancel()": "E0599",
    }),
    "sfx/src/view.rs": ("Screen", {
        "page.model.tick()": "E0599", "page.model.job": "E0609",
    }),
}


def check(root, expected):
    result = subprocess.run(["cargo", "check", "--locked", "--message-format=json",
                             "--target-dir", str(BASE / "target")], cwd=root,
                            capture_output=True, encoding="utf-8")
    errors = set()
    reports = []
    for line in result.stdout.splitlines():
        entry = json.loads(line)
        if entry["reason"] != "compiler-message":
            continue
        message = entry["message"]
        if message["level"] != "error":
            continue
        reports.append(message["rendered"])
        for span in message["spans"]:
            if span["is_primary"]:
                location = (root / span["file_name"]).resolve()
                errors.add((location, span["line_start"], (message["code"] or {}).get("code")))
    if errors != expected or bool(result.returncode) != bool(expected):
        raise SystemExit(f"{result.stderr}\n{''.join(reports)}\nMissing diagnostics: {expected-errors}")


def prepare(tmp):
    for folder in ("src", "shared", "res", "sfx/src"):
        shutil.copytree(BASE / folder, tmp / folder)
    stub = Path("sfx/target/release/mio-sfx.exe")
    (tmp / stub).parent.mkdir(parents=True)
    shutil.copyfile(BASE / stub, tmp / stub)
    for folder in (".", "sfx"):
        source, shadow = BASE / folder, tmp / folder
        shutil.copyfile(source / "Cargo.lock", shadow / "Cargo.lock")
        manifest = (source / "Cargo.toml").read_text(encoding="utf-8")
        manifest = re.sub(r'path = "((?:\.\./)?(?:vendor/mioui|platform|services|service|file-ports|sfx/service))"',
                          lambda match: f'path = "{(source / match[1]).resolve().as_posix()}"', manifest)
        (shadow / "Cargo.toml").write_text(manifest, encoding="utf-8")


def verify(tmp):
    prepare(tmp)
    for folder in (".", "sfx"):
        shadow = tmp / folder
        check(shadow, set())
        expected = set()
        for name, (kind, probes) in DENIED.items():
            if name.startswith("sfx/") != (folder == "sfx"):
                continue
            page = tmp / name
            lines = page.read_text(encoding="utf-8").splitlines()
            lines.append(f"fn isolation_probe(page: &mut {kind}<'_>) {{")
            for expression, code in probes.items():
                lines.append(f"    let _ = &{expression};")
                expected.add((page.resolve(), len(lines), code))
            page.write_text("\n".join(lines) + "\n}\n", encoding="utf-8")
        check(shadow, expected)
        print(f"{folder}: {len(expected)} forbidden operations rejected by rustc")


if __name__ == "__main__":
    (BASE / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=BASE / "target") as tmp:
        verify(Path(tmp))
