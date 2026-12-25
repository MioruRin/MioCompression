use super::*;

// ---------------------------------------------------------------------------
// 内容读取（后台）
// ---------------------------------------------------------------------------

pub(super) fn pump(app: &mut App, ctx: &egui::Context) {
    use std::sync::mpsc::TryRecvError;

    // 0) 收「应用改动」的回执
    let mut applied = None;
    if let Some(rx) = &app.pv.apply_rx {
        match rx.try_recv() {
            Ok(r) => applied = Some(r),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => applied = Some(Err("后台线程已退出".to_string())),
        }
    }
    if let Some(r) = applied {
        app.pv.apply_rx = None;
        app.pv.applying = None;
        match r {
            Ok(msg) => {
                app.pv.unstage_all();
                app.pv.extensions = Default::default();
                app.desk.directory_cache = None;
                app.files.preview = None;
                app.files.preview_rx = None;
                app.pv.tex.clear();
                app.pv.texts.clear();
                app.pv.tried.clear();
                app.pv.loading = None;
                if app.desk.after_apply {
                    close(app);
                    return;
                }
                app.pv.toast = Some((msg, Instant::now(), false));
                // 条目变了：重进当前目录拿新列表
                let d = app.pv.dir.clone();
                enter_dir(app, d);
            }
            Err(e) => {
                app.desk.after_apply = false;
                app.desk.quit = false;
                app.pv.toast = Some((e, Instant::now(), true));
            }
        }
    }

    // 0.5) 收搜索结果
    let mut found = None;
    if let Some(rx) = &app.pv.search_rx {
        match rx.try_recv() {
            Ok(v) => found = Some(v),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => found = Some(Vec::new()),
        }
    }
    if let Some(v) = found {
        app.pv.search_rx = None;
        app.pv.hits = Some(v);
        // 结果列表替换了目录内容，旧的高亮容易指到不存在的条目
        app.pv.sel.clear();
    }

    // 1) 收双击打开的回执
    let mut msg = None;
    if let Some(rx) = &app.pv.open_rx {
        match rx.try_recv() {
            Ok(r) => msg = Some(Some(r)),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => msg = Some(None),
        }
    }
    if let Some(r) = msg {
        app.pv.open_rx = None;
        app.pv.toast = Some(match r {
            Some(Ok(m)) => (m, Instant::now(), false),
            Some(Err(e)) => (e, Instant::now(), true),
            None => ("打开失败：后台线程已退出".into(), Instant::now(), true),
        });
    }

    // 2) 收目录分页结果（每次请求只回一页）
    let mut page = None;
    let mut dead = false;
    if let Some(rx) = &app.pv.dir_rx {
        match rx.try_recv() {
            Ok(m) => page = Some(m),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => dead = true,
        }
    }
    if dead {
        app.pv.dir_rx = None;
        // 线程没了就别再自动重试，否则会每帧起一个线程
        app.pv.dir_more = false;
        if app.pv.rows.is_empty() && app.pv.subdirs.is_empty() {
            app.pv.toast = Some(("读取目录失败：后台线程已退出".into(), Instant::now(), true));
        }
    }
    if let Some(m) = page {
        app.pv.dir_rx = None;
        apply_dir(app, m);
    }

    // 3) 收内容读取的结果
    let mut done = None;
    if let Some((name, rx)) = &app.pv.loading {
        match rx.try_recv() {
            Ok(pk) => done = Some((name.clone(), pk)),
            Err(TryRecvError::Empty) => {}
            // 线程崩了也要落回 Meta：否则 loading 永远占着后面的队列，
            // 之后每个文件都会卡在「正在读取…」
            Err(TryRecvError::Disconnected) => done = Some((name.clone(), Peek::Meta)),
        }
    }
    if let Some((name, pk)) = done {
        app.pv.loading = None;
        if let Peek::Image { rgba, w, h } = &pk {
            let img = egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], rgba);
            let t = ctx.load_texture(format!("pv-{name}"), img, egui::TextureOptions::LINEAR);
            // 纹理缓存不设上限会把整包图片都拉进显存：超过 180 张整体清一次，
            // 之后按需重建（看到哪读到哪）
            if app.pv.tex.len() > 180 {
                app.pv.tex.clear();
                app.pv.tried.clear();
            }
            app.pv.tex.insert(name.clone(), t);
        }
        if let Peek::Text { text, truncated } = &pk {
            app.pv
                .texts
                .insert(name.clone(), (text.clone(), *truncated));
        }
        app.pv.tried.insert(name.clone());
        if app.pv.peek_name.as_deref() == Some(name.as_str()) {
            app.pv.peek = Some(pk);
        }
    }

    // 4) 选中项变了：换预览目标
    let sel_name = if app.pv.panel && app.pv.sel.len() == 1 {
        app.pv.sel.first().cloned()
    } else {
        None
    };
    let sel_is_dir = sel_name
        .as_ref()
        .is_some_and(|n| app.pv.subdirs.contains(n))
        || app
            .pv
            .visible_items()
            .iter()
            .find(|it| Some(&it.name) == sel_name.as_ref())
            .is_some_and(|it| it.is_dir);
    let want = if sel_is_dir { None } else { sel_name };
    if app.pv.peek_name != want {
        app.pv.peek_name = want;
        app.pv.peek = None;
    }
    let pending = app.pv.peek_name.clone();
    if let Some(n) = pending {
        if !app.pv.tex.contains_key(&n) {
            let kind = app
                .pv
                .visible_items()
                .iter()
                .find(|it| it.name == n)
                .map(|it| preview::kind_of(&it.name, it.is_dir));
            match kind {
                Some(Kind::Image) | Some(Kind::Video) => {
                    if app.pv.tried.contains(&n) {
                        // 解码失败 / 不支持：别反复重试，也别让「正在读取…」常驻
                        app.pv.peek = Some(Peek::Meta);
                    } else {
                        enqueue(app, &n);
                    }
                }
                Some(Kind::Text) => {
                    if let Some((text, truncated)) = app.pv.texts.get(&n) {
                        if app.pv.peek.is_none() {
                            app.pv.peek = Some(Peek::Text {
                                text: text.clone(),
                                truncated: *truncated,
                            });
                        }
                    } else if app.pv.tried.contains(&n) {
                        app.pv.peek = Some(Peek::Meta);
                    } else {
                        enqueue(app, &n);
                    }
                }
                // 不做内容预览的类型：直接给「元信息」，预览栏用系统图标顶上
                _ => app.pv.peek = Some(Peek::Meta),
            }
        }
    }

    // 4) 起一个读取任务
    if app.pv.loading.is_none() {
        if let Some(name) = app.pv.queue.pop_front() {
            app.pv.queued.remove(&name);
            let found = app
                .pv
                .visible_items()
                .iter()
                .find(|it| it.name == name)
                .map(|it| (it.index, it.size, it.mtime));
            if let Some((idx, sz, mt)) = found {
                let path = app.pv.path.clone();
                let pw = app.pw.password.clone();
                let req = name.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    let it = preview::Item {
                        index: idx,
                        name: req,
                        is_dir: false,
                        size: sz,
                        mtime: mt,
                    };
                    let pk = match &path {
                        Some(p) => {
                            preview::peek::read(p, &it, (!pw.is_empty()).then_some(pw.as_str()))
                        }
                        None => Peek::Meta,
                    };
                    let _ = tx.send(pk);
                    ctx2.request_repaint();
                });
                app.pv.loading = Some((name, rx));
            }
        }
    }
}

/// 把一页目录结果落进来。目录已经切换时旧结果直接丢弃。
fn apply_dir(app: &mut App, msg: preview::DirMsg) {
    match msg {
        preview::DirMsg::Page {
            dir,
            offset,
            items,
            subdirs,
            all_dirs,
            files,
            bytes,
            more,
        } => {
            if dir != app.pv.dir {
                return;
            }
            app.pv.subdirs = subdirs;
            if offset == 0 {
                app.pv.rows.clear();
                if !all_dirs.is_empty() {
                    let mut merged = std::mem::take(&mut app.pv.dirs_all);
                    merged.extend(all_dirs);
                    merged.sort_by(|a, b| a.split('/').cmp(b.split('/')));
                    merged.dedup();
                    // 目录名本身很轻，但极端归档也要有上限
                    merged.truncate(20_000);
                    app.pv.dirs_all = merged;
                }
            }
            if std::mem::take(&mut app.pv.enter_wrapper)
                && dir.is_empty()
                && files == 0
                && app.pv.subdirs.len() == 1
                && app.pv.query.is_empty()
                && app.pv.staged.is_empty()
            {
                let child = app.pv.subdirs[0].clone();
                enter_dir(app, child);
                return;
            }
            app.pv.rows.extend(items);
            app.pv.dir_files = files;
            app.pv.dir_bytes = bytes;
            app.pv.dir_more = more;
            if let Some(name) = app.pv.target.take() {
                if let Some(index) = app.pv.rows.iter().position(|r| r.name == name) {
                    app.pv.reveal_row = Some(app.pv.subdirs.len() + index);
                    app.pv.sel = vec![name.clone()];
                    app.pv.anchor = Some(name);
                } else if more && !app.pv.rows.is_empty() && app.pv.rows.len() < 5000 {
                    app.pv.target = Some(name);
                    let offset = app.pv.rows.len();
                    request_dir(app, offset);
                } else {
                    app.pv.toast = Some((
                        "未找到这项文件，请重新读取目录".into(),
                        Instant::now(),
                        true,
                    ));
                }
            }
        }
        preview::DirMsg::Info { lines, note } => {
            app.pv.data = preview::Preview::Info { lines, note };
        }
        preview::DirMsg::Locked { wrong } => {
            // 目录被加密时列表区换成解锁卡，旧目录内容不能再留着
            app.pv.rows.clear();
            app.pv.subdirs.clear();
            app.pv.dir_files = 0;
            app.pv.dir_bytes = 0;
            app.pv.dir_more = false;
            app.pv.data = preview::Preview::Locked { wrong };
        }
        preview::DirMsg::Failed(e) => {
            app.pv.data = preview::Preview::Failed(e);
        }
    }
}

/// 归档内搜索：后台按目录分页扫一遍归档，按名字（不区分大小写）匹配。
pub(super) fn start_search(app: &mut App, ctx: &egui::Context) {
    app.pv.sel.clear();
    app.pv.anchor = None;
    app.pv.menu = None;
    let q = app.pv.query.trim().to_lowercase();
    let filters = app.pv.filters.clone();
    app.pv.search_token = Default::default();
    let token = std::sync::Arc::downgrade(&app.pv.search_token);
    if q.is_empty() && !filters.active() {
        app.pv.hits = None;
        app.pv.search_rx = None;
        return;
    }
    let Some(path) = app.pv.path.clone() else {
        return;
    };
    let pw = (!app.pw.password.is_empty()).then(|| app.pw.password.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    app.pv.hits = Some(Vec::new());
    app.pv.search_rx = Some(rx);
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        let mut hits: Vec<preview::Item> = Vec::new();
        scan(path, pw, &q, token, |it| filters.push(&mut hits, it));
        filters.finish(&mut hits);
        let _ = tx.send(hits);
        ctx2.request_repaint();
    });
}

pub(super) fn scan(
    path: PathBuf,
    pw: Option<String>,
    q: &str,
    token: std::sync::Weak<()>,
    mut visit: impl FnMut(preview::Item),
) -> bool {
    if preview::visit_zip_if_supported(&path, (!q.is_empty()).then_some(q), |item| {
        if !item.is_dir {
            visit(item);
        }
        token.strong_count() > 0
    }) {
        return true;
    }
    let mut queue = vec![String::new()];
    let mut pages = 0;
    let mut complete = true;
    while let Some(dir) = queue.pop() {
        let mut offset = 0;
        loop {
            if pages >= SEARCH_PAGES || token.strong_count() == 0 {
                return false;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            preview::load_dir(path.clone(), dir.clone(), offset, pw.clone(), tx);
            let Ok(preview::DirMsg::Page {
                items,
                subdirs,
                more,
                ..
            }) = rx.recv()
            else {
                complete = false;
                break;
            };
            if offset == 0 {
                queue.extend(subdirs);
            }
            let n = items.len();
            for item in items {
                if !item.is_dir
                    && (q.is_empty() || preview::base_of(&item.name).to_lowercase().contains(q))
                {
                    visit(item);
                }
            }
            pages += 1;
            if !more || n == 0 {
                break;
            }
            offset += n;
        }
    }
    complete
}

pub(super) fn enqueue(app: &mut App, name: &str) {
    if app.pv.queued.contains(name) || app.pv.tried.contains(name) || app.pv.queue.len() > 24 {
        return;
    }
    let kind = app
        .pv
        .visible_items()
        .iter()
        .find(|it| it.name == name)
        .map(|it| preview::kind_of(&it.name, it.is_dir));
    if matches!(
        kind,
        Some(Kind::Image) | Some(Kind::Text) | Some(Kind::Video)
    ) {
        app.pv.queued.insert(name.to_string());
        app.pv.queue.push_back(name.to_string());
    }
}
