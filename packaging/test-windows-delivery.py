"""Run the actual release worker and CLI against disposable local data without a UAC prompt."""
import argparse
from pathlib import Path
import os
import subprocess
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SEP = "\x1f"


def require(condition, detail):
    if not condition:
        raise RuntimeError(detail)


def test(exe, root):
    env = {k: v for k, v in os.environ.items() if not k.startswith("MIO_")}
    env.update(APPDATA=str(root / "roaming"), LOCALAPPDATA=str(root / "local"),
               TEMP=str(root), TMP=str(root))

    def start(*args):
        return subprocess.Popen([exe, *args], cwd=root, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW)

    def finish(proc, expected):
        try:
            output, errors = proc.communicate(timeout=20)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            raise
        require(proc.returncode == expected, (proc.returncode, expected, errors[-250:]))
        return output

    original = "归档内容".encode() * 1500
    name = "报告 01.txt"
    source = root / name
    source.write_bytes(original)
    archive = root / "数据 样例.zip"
    target = root / "还原 目录"
    target.mkdir()
    dest = target / name
    job, report = root / "请求.job", root / "响应.state"
    ask, ans, cancel = [report.with_suffix(ext) for ext in (".ask", ".ans", ".cancel")]

    def request(src, out, **options):
        fields = {"in": src, "out": out, "route": "Direct", "thr": "2", **options}
        job.write_text("".join(f"{key}{SEP}{val}\n" for key, val in fields.items()), encoding="utf-8")

    def run(label, action=None, code="0", apply_all=False):
        for path in (ask, ans, cancel, report):
            path.unlink(missing_ok=True)
        with start("--extract-job", job, "--report", report) as proc:
            try:
                if action is not None:
                    until = time.monotonic() + 10
                    while not ask.exists() and proc.poll() is None and time.monotonic() < until:
                        time.sleep(.01)
                    require(ask.exists(), f"{label}: missing conflict request")
                    seq, compress, path = ask.read_text(encoding="utf-8").split(SEP)
                    require(not job.exists(), "Consumed job was not retired")
                    allowed = (dest, second) if apply_all else (dest,)
                    require(compress == "0" and Path(path) in allowed, (label, compress, path))
                    if action == "cancel":
                        cancel.touch()
                    else:
                        # A delayed answer for a different operation must not be consumed.
                        ans.write_text(SEP.join(["0", "0", "0"]), encoding="utf-8")
                        time.sleep(.16)
                        require(proc.poll() is None, "Worker incorrectly accepted a stale response")
                        ans.write_text(SEP.join([seq, str(action), str(int(apply_all))]), encoding="utf-8")
                finish(proc, 0 if code == "0" else 1)
            finally:
                if proc.poll() is None:
                    proc.kill()
        first = report.read_text(encoding="utf-8").splitlines()[0].split(SEP)
        require(first[:2] == ["F", code], (label, first[:2]))
        require(not job.exists(), f"{label}: job left behind")
        require(not ask.exists(), f"{label}: stale conflict prompt")
        print("PASS", label)

    request(source, root, mode="compress", fmt="zip", name=archive.name)
    run("compress")
    with zipfile.ZipFile(archive) as z:
        require(z.read(name) == original and z.testzip() is None, "ZIP payload")
    require(finish(start("--list", archive), 0), "CLI list")
    request(archive, target)
    run("extract")
    require(dest.read_bytes() == original, "extract bytes")
    for label, action, code in (("conflict skip", 1, "0"), ("conflict overwrite", 0, "0"),
                               ("conflict cancel", 2, "C"), ("cancel marker", "cancel", "C")):
        dest.write_bytes(b"original destination")
        request(archive, target)
        run(label, action, code)
        require(dest.read_bytes() == (original if action == 0 else b"original destination"), label)

    second = target / "报告 02.txt"
    group = root / "多项同名.zip"
    with zipfile.ZipFile(group, "w") as z:
        z.writestr(name, original)
        z.writestr(second.name, b"second")
    for label, action in (("skip all", 1), ("overwrite all", 0)):
        dest.write_bytes(b"old 1")
        second.write_bytes(b"old 2")
        request(group, target)
        run(label, action, apply_all=True)
        expected = (b"old 1", b"old 2") if action else (original, b"second")
        require((dest.read_bytes(), second.read_bytes()) == expected, label)

    request(root / "missing.zip", target)
    run("missing input", code="O")
    request(root / "missing.zip", target)
    sentinel = root / "not a report.txt"
    sentinel.write_bytes(b"preserve")
    finish(start("--extract-job", job, "-o", sentinel), 2)
    require(job.exists() and sentinel.read_bytes() == b"preserve", "misdirected status file")
    print("PASS invalid worker arguments")
    require(source.read_bytes() == original, "input altered")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "packforge/target/release/MioCompression.exe")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("Requires Windows")
    with tempfile.TemporaryDirectory(prefix="Mio test ") as folder:
        test(args.exe.resolve(), Path(folder))
