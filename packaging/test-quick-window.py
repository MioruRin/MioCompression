"""Exercise the native quick window with temporary data and an in-process test driver.

Only a temporary copy gets the driver. No OS keyboard or mouse input, no changes
to the user's profile, and no test hook in the product binary.
"""
import os
from pathlib import Path
import runpy
import shutil
import subprocess
from tempfile import TemporaryDirectory
import zipfile

HERE = Path(__file__).resolve().parent
HOST = runpy.run_path(str(HERE / "test-ui-isolation.py"))
BASE = HOST["BASE"]
TARGET = BASE / "target"

DRIVER = r"""
impl App {
    fn quick_test(&mut self, ctx: &mioui::Context) {
        use tasks::Phase;
        use std::cell::Cell;
        thread_local! { static STEP: Cell<u8> = const { Cell::new(0) }; }
        let mode = std::env::var("QUICK_TEST").unwrap();
        assert!(self.quick);
        STEP.with(|step| match step.get() {
            0 => {
                assert!(self.taskwin.setup && !self.busy());
                self.opt.open_after = false;
                self.pw.save_pw = false;
                if self.ui.page == Page::Compress {
                    self.set_format(Format::Zip);
                    if mode == "encrypt" {
                        self.desk.encrypt = true;
                        self.pw.comp_pw = "test-only".into();
                        self.pw.comp_pw2 = self.pw.comp_pw.clone();
                    }
                }
                assert_eq!(self.start_blocker(), None);
                self.dispatch(ctx, Command::Start);
                assert_eq!(self.jobs.phase(), Phase::Submitted);
                assert!(self.busy() && !self.running() && !self.can_pause());
                assert!(self.start_blocker().is_some());
                self.dispatch(ctx, Command::Start);
                step.set(1);
            }
            1 if self.pw.pw_ask.is_some() => {
                assert!(mode == "escape" || mode == "dismiss");
                assert_eq!(self.jobs.phase(), Phase::AwaitingPassword);
                assert!(!self.running() && self.busy());
                if mode == "escape" {
                    ctx.input_mut(|i| i.events.push(mioui::Event::Key {
                        key: mioui::Key::Escape, physical_key: None, pressed: true,
                        repeat: false, modifiers: mioui::Modifiers::NONE,
                    }));
                } else {
                    let ask = self.pw.pw_ask.take().unwrap();
                    self.finish_password(ctx, ask, false, true);
                }
                step.set(3);
            }
            1 if !self.busy() => {
                assert!(self.task.last_ok && self.task.last.is_some(), "{:?}", self.task_error);
                assert!(!self.taskwin.setup && self.task.run == 1);
                assert!(self.work.queue.waiting.is_empty());
                if mode == "extract" {
                    assert!(self.can_verify_result());
                    self.task_intent(ctx, TaskIntent::Verify);
                    assert_eq!(self.jobs.phase(), Phase::Submitted);
                    self.task_intent(ctx, TaskIntent::Verify);
                    step.set(2);
                } else {
                    assert!(mode == "compress" || mode == "encrypt");
                    step.set(4);
                }
            }
            2 if !self.busy() => {
                assert!(self.task.run == 2 && self.task.run_is_verify && self.task.last_ok);
                assert!(self.task.last.as_ref().unwrap().hashes.is_some());
                step.set(4);
            }
            3 if !self.busy() => {
                assert!(self.pw.pw_ask.is_none() && !self.jobs.observe().read().needs_password);
                assert_eq!(self.task.run, 1);
                step.set(4);
            }
            4 => {
                assert!(self.work.queue.waiting.is_empty() && !self.busy());
                println!("PASS quick {mode} runs={}", self.task.run);
                self.task.quit_confirmed = true;
                ctx.send_viewport_cmd(mioui::ViewportCommand::Close);
                step.set(5);
            }
            _ => {}
        });
        if STEP.with(|step| step.get() == 4) {
            ctx.request_repaint();
        }
    }
}
"""


def build(tmp):
    HOST["prepare"](tmp)
    manifest = tmp / "Cargo.toml"
    manifest.write_text(manifest.read_text(encoding="utf-8").replace(
        'name = "MioCompression"', 'name = "quick-window-test"'), encoding="utf-8")
    controller = tmp / "src/app/mod.rs"
    source = controller.read_text(encoding="utf-8")
    mark = "        self.poll(ctx);\n"
    if source.count(mark) != 1:
        raise RuntimeError("Review the task notification hook")
    controller.write_text(source.replace(mark, mark + "        self.quick_test(ctx);\n") + DRIVER,
                          encoding="utf-8")
    subprocess.run(["cargo", "build", "--locked", "--target-dir", TARGET], cwd=tmp, check=True)
    exe = tmp / "quick-window-test.exe"
    shutil.copyfile(TARGET / "debug" / exe.name, exe)
    shutil.copyfile(BASE / "native/x64/7z.dll", tmp / "7z.dll")
    return exe


def run(exe, mode, source):
    env = {k: v for k, v in os.environ.items() if not k.startswith("MIO_")}
    folder = source.parent
    env.update(QUICK_TEST=mode, APPDATA=str(folder / "profile"), LOCALAPPDATA=str(folder / "local"),
               TEMP=str(folder), TMP=str(folder))
    op = "--compress" if mode in ("compress", "encrypt") else "--open"
    proc = subprocess.run([exe, op, source], cwd=folder, env=env, capture_output=True,
                          creationflags=subprocess.CREATE_NO_WINDOW, timeout=25)
    marker = f"PASS quick {mode}"
    if proc.returncode or marker.encode() not in proc.stdout:
        raise RuntimeError((mode, proc.returncode, proc.stdout[-500:], proc.stderr[-1000:]))
    print(proc.stdout.decode(errors="replace").strip(), flush=True)


def main():
    with TemporaryDirectory(dir=TARGET) as directory:
        root = Path(directory)
        exe = build(root)
        data = b"quick window round trip\n" * 1000
        name = "测试 01.txt"
        for mode in ("compress", "encrypt"):
            folder = root / mode
            folder.mkdir()
            source = folder / name
            source.write_bytes(data)
            run(exe, mode, source)
            archive, = folder.glob("*.zip")
            if mode == "compress":
                with zipfile.ZipFile(archive) as z:
                    if z.read(name) != data:
                        raise RuntimeError("ZIP differs from the input")
            for action in (("extract",) if mode == "compress" else ("escape", "dismiss")):
                dest = root / action
                dest.mkdir()
                target = dest / archive.name
                shutil.copyfile(archive, target)
                run(exe, action, target)
                output = list(dest.rglob(name))
                if action == "extract":
                    if len(output) != 1 or output[0].read_bytes() != data:
                        raise RuntimeError("Restored data differs from the input")
                elif output:
                    raise RuntimeError("Cancelled prompt wrote an output file")


if __name__ == "__main__":
    main()
