use super::*;

/// 归档菜单、工具栏和键盘共用同一套选择语义。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Verify,
    Add,
    Delete,
    Open,
    Extract,
    ExtractHere,
    Rename,
}
impl Action {
    pub(super) fn run(self, app: &mut App, ctx: &egui::Context) {
        if app.pv.applying.is_some() {
            return;
        }
        match self {
            Self::Verify => {
                if let Some(src) = app.pv.path.clone() {
                    app.start_verify(src)
                }
            }
            Self::Add if app.pv.editable => app.pick(PendingPick::PreviewAdd),
            Self::Open if app.pv.sel.len() == 1 => {
                let name = app.pv.sel[0].clone();
                if app.pv.has_selected_dir() {
                    enter_dir(app, name);
                } else {
                    app.pv_open_item(name, ctx);
                }
            }
            _ if app.pv.sel.is_empty() || app.pv.has_selected_dir() => (),
            Self::Extract => app.pick(PendingPick::PreviewExtract),
            Self::ExtractHere => app.pv_extract_here(),
            Self::Delete if app.pv.editable => stage_selected_delete(app),
            Self::Rename if app.pv.editable => begin_rename(app),
            _ => (),
        }
    }
}

pub(super) fn menu(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(pos) = app.pv.menu else { return };
    let count = app.pv.sel.len();
    let folder = app.pv.has_selected_dir();
    if count == 0 || (folder && count != 1) {
        app.pv.menu = None;
        if count != 0 {
            app.pv.toast = Some((
                "请单独选择文件夹，或只选择文件".into(),
                Instant::now(),
                false,
            ));
        }
        return;
    }
    let header = if count == 1 {
        preview::base_of(&app.pv.sel[0]).to_owned()
    } else {
        format!("已选择 {count} 项")
    };
    let mut items = Vec::new();
    if folder {
        items.push((Action::Open, ("进入目录", Some(Ic::Folder), "Enter")));
    } else {
        items.push((Action::ExtractHere, ("解压到此处", Some(Ic::Extract), "")));
        items.push((Action::Extract, ("解压到…", Some(Ic::Folder), "")));
        if count == 1 {
            items.push((Action::Open, ("打开文件", Some(Ic::Play), "Enter")));
        }
        if app.pv.editable {
            if count == 1 {
                items.push((Action::Rename, ("重命名…", Some(Ic::Pencil), "F2")));
            }
            items.push((Action::Delete, ("暂存删除", Some(Ic::Trash), "")));
        }
    }
    let labels: Vec<_> = items.iter().map(|it| it.1).collect();
    let (open, choice) = widgets::popup_menu(ctx, p, pos, &header, &labels);
    if !open {
        app.pv.menu = None;
    }
    if let Some(i) = choice {
        items[i].0.run(app, ctx);
    }
}

/// 拖出：先把选中的文件解到临时目录（拖放只能指向真实存在的文件），
/// 再交给系统拖放；拖到资源管理器 / 别的程序就相当于「解压到目标位置」。
pub(super) fn drag_out(app: &mut App, ctx: &egui::Context, names: Vec<String>) {
    if app.pv.applying.is_some() {
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let files: Vec<String> = names
        .into_iter()
        .filter(|n| {
            !n.is_empty()
                && !app.pv.subdirs.iter().any(|d| d == n)
                && !app.pv.rows.iter().any(|it| it.is_dir && &it.name == n)
        })
        .collect();
    if files.is_empty() {
        app.pv.toast = Some((
            "请进入文件夹，选择要拖出的文件".into(),
            Instant::now(),
            true,
        ));
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "miocompression-drag-{}-{stamp}",
        std::process::id()
    ));
    if std::fs::create_dir_all(&dir).is_err() {
        app.pv.toast = Some(("拖出失败：临时目录不可写".into(), Instant::now(), true));
        return;
    }
    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    let prog = crate::engine::Progress::new();
    let conflicts = crate::engine::conflicts::Conflicts::with_policy(
        crate::engine::conflicts::ConflictAct::Overwrite,
    );
    if let Err(e) = crate::engine::archive::extract_entries(
        &path,
        &dir,
        &files,
        pw.as_deref(),
        &prog,
        &conflicts,
    ) {
        app.pv.toast = Some((format!("拖出失败：{e:#}"), Instant::now(), true));
        return;
    }
    let got: Vec<PathBuf> = files
        .iter()
        .filter_map(|n| {
            let rel = crate::engine::fsutil::safe_rel(std::path::Path::new(
                &crate::engine::rewrite::norm(n),
            ))?;
            let p = dir.join(rel);
            p.exists().then_some(p)
        })
        .collect();
    if got.is_empty() {
        app.pv.toast = Some(("拖出失败：没有解出任何文件".into(), Instant::now(), true));
        return;
    }
    if !crate::app::dragout::run(app.pv.hwnd.unwrap_or(0), &got) {
        app.pv.toast = Some(("拖出失败：系统没有接受拖放".into(), Instant::now(), true));
    }
    ctx.request_repaint();
}

/// 把选中项标成待删除。目录按前缀整棵删，和重写时的口径一致。
fn stage_selected_delete(app: &mut App) {
    if !app.pv.editable {
        return;
    }
    let names = app.pv.ordered_sel();
    if names.is_empty() {
        app.pv.toast = Some(("先选中要删除的文件".into(), Instant::now(), true));
        app.pv.menu = None;
        return;
    }
    let n = names.len();
    for name in names {
        app.pv.stage(Change::Delete(name));
    }
    app.pv.toast = Some((
        format!("已暂存 {n} 个删除 · 点「应用改动」才写入"),
        Instant::now(),
        false,
    ));
    app.pv.menu = None;
}

/// 拖入 / 「添加」选中的文件进当前目录的暂存区。
pub(in crate::app) fn stage_adds(app: &mut App, files: Vec<PathBuf>) {
    if !app.pv.editable || !matches!(app.pv.data, preview::Preview::List { .. }) {
        app.pv.toast = Some(("当前归档无法添加文件".into(), Instant::now(), true));
        return;
    }
    if files.is_empty() {
        return;
    }
    let dir = app.pv.dir.clone();
    let n = files.len();
    for src in files {
        let Some(base) = src.file_name().map(|s| s.to_string_lossy().to_string()) else {
            continue;
        };
        if base.is_empty() {
            continue;
        }
        let dest = if dir.is_empty() {
            base
        } else {
            format!("{dir}/{base}")
        };
        app.pv.stage(Change::Add { src, dest });
    }
    app.pv.toast = Some((
        format!("已加入暂存 · {n} 个文件 · 点「应用改动」后写入归档"),
        Instant::now(),
        false,
    ));
}

/// 归档内某个条目的暂存状态标签。
pub(super) fn staged_mark(app: &App, name: &str) -> Option<&'static str> {
    for c in app.pv.staged() {
        match c {
            Change::Delete(n) if crate::engine::rewrite::hit(n, name) => return Some("待删除"),
            Change::Rename { from, .. } if crate::engine::rewrite::hit(from, name) => {
                return Some("已改名")
            }
            _ => {}
        }
    }
    None
}

fn begin_rename(app: &mut App) {
    if !app.pv.editable
        || app.pv.applying.is_some()
        || app.pv.sel.len() != 1
        || app.pv.has_selected_dir()
    {
        return;
    }
    let from = app.pv.sel[0].clone();
    app.pv.rename = Some(Rename {
        text: preview::base_of(&from).to_string(),
        from,
        bad: false,
    });
}

/// 与其余对话框共用模态遮罩，确认只暂存改名。
pub(super) fn rename_dialog(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some(mut rn) = app.pv.rename.take() else {
        return;
    };
    let mut cancel = false;
    let mut accept = false;
    let response = widgets::dialog(ctx, p, "archive-rename", "重命名", |ui| {
        ui.add(egui::Label::new(&rn.from).truncate())
            .on_hover_text(&rn.from);
        let field = widgets::line_edit(
            ui,
            p,
            egui::TextEdit::singleline(&mut rn.text)
                .margin(theme::FIELD_PAD)
                .desired_width(f32::INFINITY),
        );
        if field.changed() {
            rn.bad = false;
        }
        if rn.bad {
            ui.colored_label(p.err, "请输入有效文件名，不含路径或特殊字符。");
        } else {
            widgets::description(ui, p, "确认后暂存改名，应用改动时写入归档。");
        }
        accept = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        widgets::dialog_actions(ui, |ui| {
            accept |= widgets::button(ui, p, "确认改名", None, true, true, 34.).clicked();
            cancel = widgets::button(ui, p, "取消", None, false, true, 34.).clicked();
        });
    });
    if cancel || response.should_close() {
        return;
    }
    if accept {
        let name = rn.text.trim();
        if name.is_empty()
            || name.ends_with('.')
            || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
            || name.chars().any(char::is_control)
        {
            rn.bad = true;
        } else {
            let dir = rn.from.rfind('/').map_or("", |i| &rn.from[..=i]);
            let to = format!("{dir}{name}");
            if rn.from != to {
                app.pv.stage(Change::Rename { from: rn.from, to });
                app.pv.toast = Some(("已暂存改名".into(), Instant::now(), false));
            }
            return;
        }
    }
    app.pv.rename = Some(rn);
}

/// 在同一目录创建备份，复制成功后再替换旧备份。
fn backup_archive(path: &std::path::Path) -> anyhow::Result<()> {
    use crate::engine::{fsutil::TempFile, space};
    let mut bak = path.as_os_str().to_os_string();
    bak.push(".bak");
    let dest = PathBuf::from(bak);
    let dir = dest.parent().unwrap_or(std::path::Path::new("."));
    space::ensure(dir, std::fs::metadata(path)?.len(), "归档备份目录")?;
    let tmp = TempFile::beside(&dest);
    std::fs::copy(path, tmp.path())?;
    tmp.commit(&dest)?;
    Ok(())
}

#[test]
fn backup_failure_leaves_source_and_existing_destination_intact() {
    let dir = std::env::temp_dir().join(format!("mio-bak-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let src = dir.join("test.7z");
    let bak = dir.join("test.7z.bak");
    std::fs::write(&src, b"archive").unwrap();
    std::fs::create_dir(&bak).unwrap();
    assert!(backup_archive(&src).is_err());
    assert!(bak.is_dir());
    assert_eq!(std::fs::read(&src).unwrap(), b"archive");
    std::fs::remove_dir(&bak).unwrap();
    backup_archive(&src).unwrap();
    assert_eq!(std::fs::read(&bak).unwrap(), b"archive");
    std::fs::remove_dir_all(dir).unwrap();
}

/// 「应用改动」：后台重写归档。成功才清空暂存，失败原文件不动。
pub(super) fn apply_changes(app: &mut App, ctx: &egui::Context) {
    if app.pv.applying.is_some() {
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let changes: Vec<Change> = app.pv.staged().to_vec();
    if changes.is_empty() {
        return;
    }
    // 分卷归档：重写只认单文件，动任何一卷都会把整组写坏，直接挡掉
    if crate::engine::archive::volume_set(&path).is_some() {
        app.pv.toast = Some((
            "分卷归档暂不支持应用改动，请先合并成一卷".into(),
            Instant::now(),
            true,
        ));
        return;
    }
    // 前端先挡一道：不支持的格式不必起线程再失败
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "zip" && ext != "7z" {
        app.pv.toast = Some((
            "这种格式暂不支持应用改动（当前支持 ZIP / 7z）".into(),
            Instant::now(),
            true,
        ));
        return;
    }
    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    let backup = app.ui.prefs.apply_backup;
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx2 = ctx.clone();
    app.pv.applying = Some("正在应用改动…".into());
    app.pv.apply_rx = Some(rx);
    std::thread::spawn(move || {
        if backup {
            if let Err(e) = backup_archive(&path) {
                let _ = tx.send(Err(format!("未能创建备份，已停止写回：{e:#}")));
                ctx2.request_repaint();
                return;
            }
        }
        let prog = crate::engine::Progress::new();
        let r = crate::engine::rewrite::apply(&path, &changes, pw.as_deref(), &prog)
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(r);
        ctx2.request_repaint();
    });
}

pub(super) fn toast(app: &mut App, ctx: &egui::Context, p: &Pal) {
    let Some((msg, t0, bad)) = app.pv.toast.clone() else {
        return;
    };
    if t0.elapsed() > Duration::from_secs(3) {
        app.pv.toast = None;
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(80));
    let screen = ctx.screen_rect();
    let font = theme::ui(11.5);
    let w = ctx.fonts(|f| {
        f.layout_no_wrap(msg.clone(), font.clone(), Color32::WHITE)
            .size()
            .x
    }) + 28.0;
    let r = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.bottom() - 52.0),
        Vec2::new(w, 30.0),
    );
    let ui = crate::layout::overlay_ui(ctx, "pv-toast", r.expand(8.0));
    let painter = ui.painter();
    painter.rect_filled(
        r,
        CornerRadius::same(theme::RADIUS),
        if bad {
            theme::mix(p.card, p.warn, 0.18)
        } else {
            p.card
        },
    );
    painter.rect_stroke(
        r,
        CornerRadius::same(theme::RADIUS),
        Stroke::new(1.0, if bad { p.warn } else { p.border }),
        StrokeKind::Inside,
    );
    painter.text(
        r.center(),
        Align2::CENTER_CENTER,
        msg,
        font,
        if bad { p.warn } else { p.text },
    );
}

// ---------------------------------------------------------------------------
// 动作：解压选中项 / 默认程序打开
// ---------------------------------------------------------------------------

impl App {
    /// 「解压到此处」：归档所在目录。只解选中的文件，保留包内结构。
    pub(in crate::app) fn pv_extract_here(&mut self) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let dest = path
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| path.clone());
        self.pv_extract(dest);
    }

    /// 用当前选中项起一次解压任务；目标目录由调用方给。
    pub(in crate::app) fn pv_extract(&mut self, dest: PathBuf) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let names = self.pv.ordered_sel();
        self.extract_selection(path, names, dest);
    }
    pub(in crate::app) fn extract_selection(
        &mut self,
        path: PathBuf,
        names: Vec<String>,
        dest: PathBuf,
    ) {
        if self.busy() {
            self.toast("请等待当前任务完成", true);
            return;
        }
        if names.is_empty() {
            self.pv.toast = Some(("先选中要解出的文件".into(), Instant::now(), true));
            return;
        }
        let opts = crate::engine::JobOptions {
            mode: crate::engine::Mode::Extract,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            sfx_icon: self.opt.sfx_icon.clone(),
            sfx_title: self.opt.sfx_title.clone(),
            sfx_desktop: self.opt.sfx_desktop,
            codec: self.opt.codec,
            volume_mb: self.opt.vol_mb,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: self.opt.threads.max(1),
            verify: self.opt.verify,
            inputs: vec![path],
            out_dir: dest,
            out_name: None,
            password: (!self.pw.password.is_empty()).then(|| self.pw.password.clone()),
            entries: Some(names),
        };
        self.begin_job(opts, crate::engine::Mode::Extract);
        self.pv.menu = None;
    }

    /// 双击文件：解到临时目录，再交给系统默认程序。
    pub(in crate::app) fn pv_open_item(&mut self, name: String, ctx: &egui::Context) {
        let Some(path) = self.pv.path.clone() else {
            return;
        };
        let pw = self.pw.password.clone();
        if matches!(preview::kind_of(&name, false), Kind::Archive) {
            tabs::nested(self, path, name, ctx);
            return;
        }
        let dest = std::env::temp_dir().join("MioCompression").join("preview");
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        self.pv.toast = Some((
            format!("正在解出 {}…", preview::base_of(&name)),
            Instant::now(),
            false,
        ));
        self.pv.open_rx = Some(rx);
        std::thread::spawn(move || {
            let prog = crate::engine::Progress::new();
            let conflicts =
                crate::engine::Conflicts::with_policy(crate::engine::ConflictAct::Overwrite);
            let res = crate::engine::archive::extract_entries(
                &path,
                &dest,
                std::slice::from_ref(&name),
                (!pw.is_empty()).then_some(pw.as_str()),
                &prog,
                &conflicts,
            );
            let msg = match res {
                Ok(_) => {
                    // 落点就是「临时目录 + 归档内相对路径」
                    let mut target = dest.clone();
                    for seg in name.split('/').filter(|s| !s.is_empty()) {
                        target.push(seg);
                    }
                    crate::sysdlg::open_path(&target);
                    Ok(format!("已用默认程序打开 {}", preview::base_of(&name)))
                }
                Err(e) => Err(format!("{e:#}")),
            };
            let _ = tx.send(msg);
            ctx2.request_repaint();
        });
    }
}
