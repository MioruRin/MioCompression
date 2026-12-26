"""Run a prebuilt shot,console binary against isolated preferences. No desktop input."""
import argparse
import os
import re
import statistics
import zipfile
import pathlib
import subprocess
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SCRATCH = HERE / "_scratch" / "render-probe"
EXE = ROOT / "packforge/target/release/MioCompression.exe"


def run(exe, scene, parent, live):
    mode = "warp" if scene == "warp" else "auto"
    hz = 60 if scene == "limit" else 0
    adapter = "999999" if scene == "fallback" else ""
    with tempfile.TemporaryDirectory(dir=parent) as tmp:
        env = {k: v for k, v in os.environ.items() if not k.startswith("MIO_")}
        root = pathlib.Path(tmp)
        env.update(APPDATA=str(root / "roaming"), LOCALAPPDATA=str(root / "local"),
                   MIO_THEME="light", MIO_RENDER_PROBE="1")
        if live:
            env["MIO_LIVE_INPUT"] = "1"
        if scene == "engine":
            env.update(MIO_PAGE="engine")
        if scene == "archive":
            env.update(MIO_PREVIEW=str(parent / "sample.zip"), MIO_PVSHOT="1", MIO_WAIT_CONTENT="1")
        if scene == "multi":
            env.update(MIO_PREVIEW=str(parent / "sample.zip"), MIO_TASK="done")
        if scene == "task":
            env.update(MIO_TASK="run", MIO_TASKSHOT="1")
        config = root / "roaming/MioCompression/ui.cfg"
        config.parent.mkdir(parents=True)
        config.write_text(f"render_mode={mode}\ngpu_adapter={adapter}\nframe_limit={hz}\n", encoding="utf-8")
        result = subprocess.run([exe], cwd=ROOT, env=env, capture_output=True, check=True,
                                timeout=15, text=True, encoding="utf-8")
        print(exe.name, scene, result.stdout.strip(), flush=True)
        samples = re.search(r"\bsamples=(\d+)", result.stdout)
        if not samples or not int(samples[1]) or f"cap={hz} " not in result.stdout or "update_p95_us=" not in result.stdout:
            raise RuntimeError("Build the release binary with --features shot,console first")
        if (mode == "warp" and "software: true" not in result.stdout) or (
                adapter and "fallback: true" not in result.stdout):
            raise RuntimeError("Unexpected rendering mode")

        if scene != "task":
            if re.search(r"\binternal_only=[1-9]", result.stdout):
                raise RuntimeError("Static scene updated without an external event")
            if "idle_commits=0 " not in result.stdout:
                raise RuntimeError("Unexpected idle commit. Check for input or display changes.")
            if "idle_updates=0 " not in result.stdout:
                print(f"Check {scene} for external wake-ups during the idle sample.", flush=True)
        metrics = ("median_us", "p95_us", "update_median_us", "update_p95_us")
        return tuple(int(re.search(rf"\b{field}=(\d+)", result.stdout)[1]) for field in metrics)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live-input", action="store_true", help="Allow real input and report its contribution")
    parser.add_argument("--suite", action="store_true", help="Also profile settings, 5000 entries, three windows and an active task")
    parser.add_argument("--exe", type=pathlib.Path, default=EXE)
    parser.add_argument("--compare", type=pathlib.Path, help="Run another instrumented executable before each scene")
    parser.add_argument("--repeat", type=int, default=1,
                        help="Alternate binary order and summarize the per-run medians and P95s")
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as folder:
        parent = pathlib.Path(folder)
        scenes = ["main", "limit", "warp", "fallback"]
        if args.suite:
            scenes += ["engine", "archive", "multi", "task"]
            with zipfile.ZipFile(parent / "sample.zip", "w") as entries:
                for n in range(5000):
                    entries.writestr(f"项目资料 Report_{n:05}_多语言样例-2026-08-19.txt", "test")
        exes = [exe.resolve() for exe in (args.compare, args.exe) if exe]
        for scene in scenes:
            results = {exe: [] for exe in exes}
            for i in range(args.repeat):
                for exe in (exes if i % 2 == 0 else reversed(exes)):
                    results[exe].append(run(exe, scene, parent, args.live_input))
            if args.repeat > 1:
                for exe, runs in results.items():
                    interval, tail, update, slow = map(statistics.median, zip(*runs))
                    print("summary", exe.name, scene, f"runs={len(runs)}",
                          f"interval_us={interval}/{tail}", f"update_us={update}/{slow}", flush=True)


if __name__ == "__main__":
    main()
