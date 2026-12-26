"""Exercise the Windows idle probe without moving the cursor or taking focus.

Run on a quiet desktop against a shot,console build. Only the child process's
visible main window receives the test messages. No keyboard or global input.
"""
import argparse
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

from render_probe import EXE, ROOT, SCRATCH

user = c.WinDLL("user32", use_last_error=True)


def find_window(proc):
    found = []

    @c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def collect(handle, _):
        hwnd = w.HWND(handle)
        pid, rect = w.DWORD(), w.RECT()
        user.GetWindowThreadProcessId(hwnd, c.byref(pid))
        if (pid.value == proc.pid and user.IsWindowVisible(hwnd)
                and user.GetClientRect(hwnd, c.byref(rect)) and rect.right > 360):
            found.append(hwnd)
        return True

    deadline = time.monotonic() + 8
    while time.monotonic() < deadline and proc.poll() is None:
        user.EnumWindows(collect, 0)
        if found:
            return found[0]
        time.sleep(.01)
    raise RuntimeError("Cannot find the test window")


def exercise(exe, tmp, mode):
    env = {k: v for k, v in os.environ.items() if not k.startswith("MIO_")}
    env.update(APPDATA=tmp, LOCALAPPDATA=tmp, MIO_RENDER_PROBE="1", MIO_THEME="light")
    if mode != "isolated":
        env["MIO_LIVE_INPUT"] = "1"
    with subprocess.Popen([exe], cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True,
                          encoding="utf-8", creationflags=subprocess.CREATE_NO_WINDOW) as proc:
        try:
            hwnd = find_window(proc)

            def post(n):
                pid = w.DWORD()
                user.GetWindowThreadProcessId(hwnd, c.byref(pid))
                if proc.poll() is not None or pid.value != proc.pid:
                    raise RuntimeError("Test window replaced")
                # WM_MOUSELEAVE or two alternating client coordinates, entirely local.
                msg, pos = (0x2A3, 0) if mode == "leave" else (0x200, (210 << 16) + 220 + n % 2)
                if not user.PostMessageW(hwnd, msg, 0, pos):
                    raise c.WinError(c.get_last_error())

            post(0)  # settle the pointer before the probe's idle interval [2.8, 3.8)
            time.sleep(3.00)
            for n in range(1, 40):
                post(n)
                time.sleep(.013)
            output = proc.communicate(timeout=8)[0]
        finally:
            if proc.poll() is None:
                proc.kill()
    values = {k: int(v) for k, v in re.findall(r"\b(\w+)=(\d+)", output)}
    print(mode, output.partition("before_idle")[0].strip(), flush=True)
    if proc.returncode or values.get("internal_only") != 0:
        raise RuntimeError("Probe failed or unexpected internal activity")
    if mode == "live":
        if not values.get("motion"):
            raise RuntimeError("Valid pointer motion was lost")
    elif values["pointer"] or values["idle_commits"]:
        raise RuntimeError("Unexpected pointer work. Keep real input still during this test.")
    if mode == "isolated" and values["isolated_inputs"] < 39:
        raise RuntimeError("Input replay was not isolated or missed the sampling interval")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=EXE)
    args = parser.parse_args()
    SCRATCH.mkdir(parents=True, exist_ok=True)
    for scenario in ("leave", "isolated", "live"):
        with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
            exercise(args.exe.resolve(), temp, scenario)
