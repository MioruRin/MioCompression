use super::*;
use crate::engine::{archive, fsutil, ConflictAct, Conflicts, Progress};
type Nested = Result<(tempfile::TempDir, PathBuf), String>;
#[derive(Default)]
pub(crate) struct Tabs {
    inactive: Vec<PvWin>,
    // The active window lives in app.pv; this is its gap in the visual order.
    active: usize,
}
fn exchange(pv: &mut PvWin, mut next: PvWin) -> PvWin {
    next.placed = pv.placed;
    next.geom = pv.geom;
    next.panel = pv.panel;
    next.side = pv.side;
    next.hwnd = pv.hwnd;
    next.focus_requested = true;
    std::mem::replace(pv, next)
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
    if let Some(i) = old {
        activate_tab(&mut app.tabs, &mut app.pv, i);
    } else {
        let next = PvWin::new(&app.ui.prefs);
        let previous = exchange(&mut app.pv, next);
        app.tabs.inactive.insert(app.tabs.active, previous);
        app.tabs.active = app.tabs.inactive.len();
    }
    old.is_some()
}
fn activate_tab(tabs: &mut Tabs, pv: &mut PvWin, i: usize) {
    let slot = i + usize::from(i >= tabs.active);
    let next = tabs.inactive.remove(i);
    let old = exchange(pv, next);
    tabs.inactive
        .insert(tabs.active - usize::from(i < tabs.active), old);
    tabs.active = slot;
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
                        let active = app.tabs.active;
                        let count = app.tabs.inactive.len();
                        for slot in 0..=count {
                            if slot != 0 {
                                ui.separator();
                            }
                            let on = slot == active;
                            let v = if on {
                                &app.pv
                            } else {
                                &app.tabs.inactive[slot - usize::from(slot > active)]
                            };
                            let hit = widgets::archive_tab(ui, &pal, &v.name, slot, on);
                            if on
                                && ui.data(|d| {
                                    d.get_temp::<usize>(egui::Id::new("archive-active"))
                                        != Some(slot)
                                })
                            {
                                ui.data_mut(|d| {
                                    d.insert_temp(egui::Id::new("archive-active"), slot)
                                });
                                hit.scroll_to_me(None);
                            }
                            if hit
                                .on_hover_text(if on {
                                    if v.temp.is_some() {
                                        "内层归档 · 只读".to_string()
                                    } else {
                                        "当前归档".to_string()
                                    }
                                } else {
                                    v.path
                                        .as_ref()
                                        .map(|s| s.display().to_string())
                                        .unwrap_or_default()
                                })
                                .clicked()
                                && !on
                            {
                                activate = Some(slot - usize::from(slot > active));
                            }
                            if count > 0
                                && widgets::quiet_action(ui, &pal, "×", false)
                                    .on_hover_text("关闭归档")
                                    .clicked()
                            {
                                remove = Some(slot);
                            }
                        }
                    });
                });
            });
        if let Some(i) = activate {
            activate_tab(&mut app.tabs, &mut app.pv, i);
        }
        if let Some(slot) = remove {
            let active = app.tabs.active;
            if slot == active {
                let new = active.min(app.tabs.inactive.len() - 1);
                let next = app.tabs.inactive.remove(new);
                exchange(&mut app.pv, next);
                app.tabs.active = new;
            } else {
                app.tabs.inactive.remove(slot - usize::from(slot > active));
                app.tabs.active -= usize::from(slot < active);
            }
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

#[test]
fn switching_archives_preserves_order() {
    let window = |name: &str| {
        let mut v = PvWin::new(&Default::default());
        v.name = name.into();
        v
    };
    let mut pv = window("a");
    let mut tabs = Tabs {
        inactive: vec![window("b"), window("c")],
        active: 0,
    };
    for (i, slot) in [(1, 2), (1, 1), (0, 0), (0, 1)] {
        activate_tab(&mut tabs, &mut pv, i);
        assert_eq!(tabs.active, slot);
        let mut names = tabs
            .inactive
            .iter()
            .map(|v| v.name.as_str())
            .collect::<Vec<_>>();
        names.insert(slot, &pv.name);
        assert_eq!(names, ["a", "b", "c"]);
    }
}
