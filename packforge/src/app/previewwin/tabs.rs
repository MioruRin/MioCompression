use super::*;
#[derive(Default)]
pub(crate) struct Tabs {
    pub(super) inactive: Vec<PvWin>,
    // The active window lives in app.pv; this is its gap in the visual order.
    pub(super) active: usize,
}
fn exchange(pv: &mut PvWin, mut next: PvWin) -> PvWin {
    pv.drag = None;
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

pub(super) fn nested(app: &mut App, path: PathBuf, name: String, ctx: &mioui::Context) {
    if app.pv.nested_rx.is_some() {
        return;
    }
    app.pv.nested_rx = Some(mio_services::archives::nested(
        path,
        name,
        app.pw.password.clone(),
        crate::app::wake(ctx),
    ));
}
pub(super) fn poll_nested(app: &mut App, can: bool) {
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
                Err(e) => app.pv.toast.post(e, true),
            }
        }
    }
}
pub(super) fn select(app: &mut App, activate: Option<usize>, remove: Option<usize>) {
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
