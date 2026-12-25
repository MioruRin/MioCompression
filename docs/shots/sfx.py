"""从 standalone_roundtrip 的真实样包读取界面，截图版与发布版使用隔离的构建目录。"""
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
PACK = ROOT / "packforge"
OUT = ROOT / "docs/shots/_scratch/sfx"
SFX = PACK / "sfx"
EXE = SFX / "target/visual/release/mio-sfx.exe"

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("MIO_", "EFRAME_"))}
    env["MIO_SFX_TEST_OUT"] = str(OUT)
    subprocess.run(["cargo", "test", "--locked", "--bins", "standalone_roundtrip"], env=env,
                   cwd=PACK, check=True)
    subprocess.run(["cargo", "build", "--locked", "--release", "--features", "shot",
                    "--target-dir", "target/visual"], cwd=SFX, check=True)
    for state in ("plain", "encrypted", "conflict", "progress", "done", "failed"):
        for theme in ("light", "dark"):
            sample = "true" if state in ("encrypted", "failed") else "false"
            env.update(MIO_SFX_SAMPLE=str(OUT / f"example-{sample}.exe"), MIO_THEME=theme,
                       MIO_SFX_STATE=state, EFRAME_SCREENSHOT_TO=str(OUT / f"{state}-{theme}.png"))
            subprocess.run([EXE], env=env, cwd=SFX, check=True, timeout=20)
            print(state, theme, flush=True)


if __name__ == "__main__":
    main()
