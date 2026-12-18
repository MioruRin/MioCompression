use super::*;
use crate::engine::{archive, fsutil, ConflictAct, Conflicts, Progress};
type Nested = Result<(tempfile::TempDir, PathBuf), String>;
#[derive(Default)]
pub(crate) struct Tabs {
    inactive: Vec<PvWin>,
}
fn exchange(app: &mut App, mut next: PvWin) -> PvWin {
    next.placed = app.pv.placed;
    next.geom = app.pv.geom;
    next.panel = app.pv.panel;
    next.side = app.pv.side;
    next.hwnd = app.pv.hwnd;
    next.focus_requested = true;
    std::mem::replace(&mut app.pv, next)
}
pub(super) fn prepare(app: &mut App, path: &PathBuf) -> bool {
    if !app.pv.open || app.pv.path.as_ref() == Some(path) {
        return false;
    }
    let old = app
        .tabs
        .inactive
        .iter()
        .position(|v| v.path.as_ref() == Some(path));
    let next = old
        .map(|i| app.tabs.inactive.remove(i))
        .unwrap_or_else(|| PvWin::new(&app.ui.prefs));
    let previous = exchange(app, next);
    app.tabs.inactive.push(previous);
    old.is_some()
}
fn extract(path: PathBuf, name: String, pw: String) -> Nested {
    let rel = fsutil::safe_rel(std::path::Path::new(&name)).ok_or("无效的归档路径")?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    archive::extract_entries(
        &path,
        dir.path(),
        &[name],
        (!pw.is_empty()).then_some(pw.as_str()),
        &Progress::new(),
        &Conflicts::with_policy(ConflictAct::Skip),
    )
    .map_err(|e| format!("{e:#}"))?;
    let file = dir.path().join(rel);
    if !file.is_file()
        || !file.canonicalize().is_ok_and(|p| {
            dir.path()
                .canonicalize()
                .is_ok_and(|root| p.starts_with(root))
        })
    {
        return Err("无法定位内层归档".into());
    }
    Ok((dir, file))
}
pub(super) fn nested(app: &mut App, path: PathBuf, name: String, ctx: &egui::Context) {
    if app.pv.nested_rx.is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    app.pv.nested_rx = Some(rx);
    let ctx = ctx.clone();
    let pw = app.pw.password.clone();
    std::thread::spawn(move || {
        let _ = tx.send(extract(path, name, pw));
        ctx.request_repaint();
    });
}
pub(super) fn bar(app: &mut App, ui: &mut egui::Ui) {
    let can = app.pv.staged.is_empty() && app.pv.applying.is_none();
    if app.pv.nested_rx.is_some() {
        ui.label("正在打开内层归档…");
        if can {
            let msg = app.pv.nested_rx.as_ref().unwrap().try_recv();
            if !matches!(msg, Err(std::sync::mpsc::TryRecvError::Empty)) {
                app.pv.nested_rx = None;
                match msg.unwrap_or_else(|_| Err("解出失败".into())) {
                    Ok((dir, file)) => {
                        open(app, file);
                        app.pv.temp = Some(dir);
                        app.pv.editable = false;
                    }
                    Err(e) => app.pv.toast = Some((e, Instant::now(), true)),
                }
            }
        }
    }
    let pal = app.scoped_pal("archive");
    ui.horizontal(|ui| {
        let mut activate = None;
        let mut remove = None;
        egui::ScrollArea::horizontal()
            .id_salt("tabs")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(68., 30.), Sense::hover());
                    let clicked =
                        widgets::ghost_action_at(ui, r, &pal, Ic::Plus, "打开", false, can)
                            .clicked();
                    if clicked {
                        app.pick(PendingPick::PreviewOpen);
                    }
                    ui.add_enabled_ui(can, |ui| {
                        widgets::text_toggle(ui, &pal, &app.pv.name, true).on_hover_text(
                            if app.pv.temp.is_some() {
                                "内层归档 · 只读"
                            } else {
                                "当前归档"
                            },
                        );
                        if !app.tabs.inactive.is_empty()
                            && widgets::quiet_action(ui, &pal, "×", false)
                                .on_hover_text("关闭归档")
                                .clicked()
                        {
                            let next = app.tabs.inactive.pop().unwrap();
                            exchange(app, next);
                        }
                        for (i, v) in app.tabs.inactive.iter().enumerate() {
                            ui.separator();
                            if widgets::text_toggle(ui, &pal, &v.name, false)
                                .on_hover_text(v.path.as_ref().unwrap().display().to_string())
                                .clicked()
                            {
                                activate = Some(i)
                            }
                            if widgets::quiet_action(ui, &pal, "×", false)
                                .on_hover_text("关闭归档")
                                .clicked()
                            {
                                remove = Some(i)
                            }
                        }
                    });
                });
            });
        if let Some(i) = activate {
            let next = app.tabs.inactive.remove(i);
            let prev = exchange(app, next);
            app.tabs.inactive.insert(i, prev);
        }
        if let Some(i) = remove {
            app.tabs.inactive.remove(i);
        }
    });
}
#[test]
fn nested_zip() {
    use std::io::{Cursor, Write};
    fn zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
        z.finish().unwrap().into_inner()
    }
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("outer.zip");
    let inner = zip("data.txt", b"test");
    std::fs::write(&path, zip("sub/in.zip", &inner)).unwrap();
    let (dir, file) = extract(path, "sub/in.zip".into(), String::new()).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), inner);
    drop(dir);
    assert!(!file.exists());
}
