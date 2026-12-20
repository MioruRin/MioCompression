//! 输入队列：添加 / 删除 / 清空、后台统计体积、系统对话框结果分发、拖放

use super::*;

impl App {
    /// 当前页面正在编辑的文件队列。UI 侧一律按页面分流，
    /// 压缩页和解压页各有各的列表，互不影响。
    pub(super) fn list(&self) -> &Vec<PathBuf> {
        if self.ui.page == Page::Extract {
            &self.files.ext_inputs
        } else {
            &self.files.comp_inputs
        }
    }

    pub(super) fn total_input(&self) -> u64 {
        self.list().iter().map(|p| self.size_of(p)).sum()
    }

    /// 解压页上的分卷归档：整组卷的信息。压缩页上不认——那里一卷就是一卷。
    pub(super) fn volume_of(
        &self,
        p: &std::path::Path,
    ) -> Option<crate::engine::archive::VolumeSet> {
        if self.ui.page != Page::Extract {
            return None;
        }
        crate::engine::archive::volume_set(p)
    }

    /// 队列行的显示名与类型说明。分卷归档是一个归档而不是好几个文件：
    /// 名字用归档本名，类型里带卷数，体积按整组合计。
    pub(super) fn input_label(&self, p: &std::path::Path) -> (String, String) {
        if let Some(v) = self.volume_of(p) {
            return (v.label(), v.kind());
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string());
        let kind = if p.is_dir() {
            "文件夹".to_string()
        } else {
            p.extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                .unwrap_or_default()
        };
        (name, kind)
    }

    /// 体积。解压页上的分卷按整组合计：几十上百个卷逐个查文件属性不算便宜，
    /// 结果缓存两秒。
    pub(super) fn size_of(&self, p: &std::path::Path) -> u64 {
        if let Some(v) = self.volume_of(p) {
            use std::cell::RefCell;
            thread_local! {
                static VOL: RefCell<std::collections::HashMap<PathBuf, (u64, Instant)>> =
                    RefCell::new(std::collections::HashMap::new());
            }
            return VOL.with(|m| {
                if let Some((n, t)) = m.borrow().get(p) {
                    if t.elapsed() < std::time::Duration::from_secs(2) {
                        return *n;
                    }
                }
                let n: u64 = v
                    .parts
                    .iter()
                    .filter_map(|q| std::fs::metadata(q).ok())
                    .map(|md| md.len())
                    .sum();
                m.borrow_mut().insert(p.to_path_buf(), (n, Instant::now()));
                n
            });
        }
        self.files.sizes.get(p).copied().unwrap_or(0)
    }

    pub(super) fn add_inputs(&mut self, list: Vec<PathBuf>) {
        let extract = self.ui.page == Page::Extract;
        let mut fresh: Vec<PathBuf> = Vec::new();
        for p in list {
            if extract && !p.is_file() {
                self.toast(
                    if p.is_dir() {
                        "已跳过文件夹。请在压缩页添加文件夹，或选择要解压的归档。"
                    } else {
                        "已跳过无法访问的文件"
                    },
                    true,
                );
                continue;
            }
            // 解压页上分卷归档按整组算一个归档：拖进来几个卷都只留一行，记主卷
            // （`.zip` / `.001`），解压与预览都从它进
            let p = if extract {
                crate::engine::archive::volume_set(&p)
                    .map(|v| v.main)
                    .unwrap_or(p)
            } else {
                p
            };
            if extract
                && matches!(crate::engine::archive::sniff(&p),Ok(d) if d.container==crate::engine::archive::Container::Unknown)
            {
                self.toast("已跳过无法识别的文件，请选择压缩包", true);
                continue;
            }
            let dst = if extract {
                &mut self.files.ext_inputs
            } else {
                &mut self.files.comp_inputs
            };
            if !dst.iter().any(|x| x == &p) {
                dst.push(p.clone());
                fresh.push(p);
            }
        }
        if !fresh.is_empty() {
            self.size_pending(fresh);
        }
        if self.opt.same_dir {
            let first = if extract {
                self.files.ext_inputs.first()
            } else {
                self.files.comp_inputs.first()
            };
            if let Some(parent) = first.and_then(|p| p.parent()) {
                self.opt.out_dir = parent.display().to_string();
            }
        }
        // 输入变了，归档预览跟着失效
        self.desk.directory_cache = None;
        self.files.preview = None;
        self.files.preview_rx = None;
    }

    /// 把一批输入交给后台线程统计体积。
    ///
    /// 以前在 UI 线程同步递归：拖进一个几万文件的大目录，窗口要僵住好几秒，
    /// Windows 还会把它判成「未响应」。现在先入队显示（体积暂为 0），统计完再回填。
    pub(super) fn size_pending(&mut self, paths: Vec<PathBuf>) {
        let tx = self.files.size_tx.clone();
        std::thread::spawn(move || {
            for p in paths {
                let n = crate::engine::fsutil::tree_size(&p);
                let _ = tx.send((p, n));
            }
        });
    }

    /// 收后台统计结果。有新结果就让界面重画一次。
    pub(super) fn poll_sizes(&mut self, ctx: &egui::Context) {
        let mut got = false;
        while let Ok((p, n)) = self.files.size_rx.try_recv() {
            self.files.sizes.insert(p, n);
            got = true;
        }
        if got {
            ctx.request_repaint();
        }
    }

    pub(super) fn remove_input(&mut self, i: usize) {
        let dst = if self.ui.page == Page::Extract {
            &mut self.files.ext_inputs
        } else {
            &mut self.files.comp_inputs
        };
        if i < dst.len() {
            let p = dst.remove(i);
            self.files.sizes.remove(&p);
            self.desk.directory_cache = None;
            self.files.preview = None;
            self.files.preview_rx = None;
        }
    }

    /// 清空**当前页**的队列。体积缓存只删这一页的条目：
    /// 以前连另一页的缓存一起清掉，切回去时所有文件的大小都显示成 0。
    pub(super) fn clear_inputs(&mut self) {
        let (dst, keep) = if self.ui.page == Page::Extract {
            (&mut self.files.ext_inputs, &self.files.comp_inputs)
        } else {
            (&mut self.files.comp_inputs, &self.files.ext_inputs)
        };
        let removed = std::mem::take(dst);
        for p in &removed {
            // 另一页还引用着同一个路径时保留它的大小
            if !keep.iter().any(|x| x == p) {
                self.files.sizes.remove(p);
            }
        }
        self.desk.directory_cache = None;
        self.files.preview = None;
        self.files.preview_rx = None;
    }

    /// 右键「压缩」：把这一批路径放进压缩页并立刻开始。
    ///
    /// 归档本身也能压：输出名由 `out_file_name` 避开同名，
    /// 所以「把 zip 再压一层」和「把压缩包和普通文件一起压」都走得通。
    pub(super) fn compress_now(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if self.busy() {
            self.toast("有任务正在运行，完成后再试", true);
            return;
        }
        self.ui.page = Page::Compress;
        self.clear_inputs();
        self.add_inputs(paths);
        self.start(ctx);
    }

    /// 右键「解压到此处」：解到归档所在目录，包内结构原样保留。
    pub(super) fn extract_archive_here(&mut self, path: PathBuf) {
        if self.busy() {
            self.toast("有任务正在运行，完成后再试", true);
            return;
        }
        let dest = path
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| path.clone());
        let pw = self.pw.password.as_str();
        let opts = JobOptions {
            mode: Mode::Extract,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            sfx_icon: self.opt.sfx_icon.clone(),
            sfx_title: self.opt.sfx_title.clone(),
            sfx_desktop: self.opt.sfx_desktop,
            codec: self.opt.codec,
            volume_mb: self.opt.vol_mb,
            head_encrypt: self.opt.head_encrypt,
            solid: self.opt.solid,
            dict_mb: self.opt.dict_mb,
            threads: self.opt.threads.max(1),
            verify: self.opt.verify,
            inputs: vec![path],
            out_dir: dest,
            out_name: None,
            password: (!pw.is_empty()).then(|| self.pw.password.clone()),
            entries: None,
        };
        let extraction = std::mem::take(&mut self.desk.extraction);
        let policy = self.desk.conflict.take();
        self.begin_job(opts, Mode::Extract);
        self.desk.extraction = extraction;
        self.desk.conflict = policy;
    }

    /// 解压页的归档内容预览：输入只有单个归档时读一次目录结构并缓存。
    pub(super) fn ensure_preview(&mut self, ctx: &egui::Context) {
        // 收后台批次：大归档边扫边填，不阻塞界面
        if let Some(rx) = self.files.preview_rx.take() {
            let mut keep = None;
            if let Some((_, data)) = self.files.preview.as_mut() {
                let mut count = 0;
                loop {
                    match rx.try_recv() {
                        Ok(m) => {
                            count += 1;
                            self.desk.directory_cache = None;
                            if data.absorb(m) {
                                break;
                            }
                            if count >= 16 {
                                keep = Some(rx);
                                break;
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            keep = Some(rx);
                            break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            // 一条都没送到就断了：标记失败，避免界面一直显示 0 项
                            if matches!(data, preview::Preview::List { items, .. } if items.is_empty())
                            {
                                *data =
                                    preview::Preview::Failed("读取归档失败：后台线程已退出".into());
                            }
                            break;
                        }
                    }
                }
            }
            if let Some(rx) = keep {
                self.files.preview_rx = Some(rx);
            }
        }

        let one = match (self.list().len(), self.list().first()) {
            (1, Some(p)) => p.clone(),
            _ => {
                self.desk.directory_cache = None;
                self.files.preview = None;
                self.files.preview_rx = None;
                return;
            }
        };
        if matches!(&self.files.preview, Some((p, _)) if p == &one) {
            if self.files.preview_rx.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        // 换了归档：先摆一个空列表，再让后台逐批填
        let (tx, rx) = std::sync::mpsc::channel();
        let path = one.clone();
        let password = (!self.pw.password.is_empty()).then(|| self.pw.password.clone());
        std::thread::spawn(move || preview::load_stream(path, password, tx));
        self.desk.directory_cache = None;
        self.files.preview = Some((
            one,
            preview::Preview::List {
                items: Vec::new(),
                files: 0,
                bytes: 0,
                more: false,
            },
        ));
        self.files.preview_rx = Some(rx);
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    pub(super) fn take_dropped(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if !self.quick
                && self.ui.page != Page::Extract
                && self.files.comp_inputs.is_empty()
                && dropped.iter().all(|p| {
                    matches!(
                        preview::kind_of(&p.to_string_lossy(), false),
                        preview::Kind::Archive
                    ) && p.is_file()
                })
            {
                self.ui.page = Page::Compress;
                self.desk.dropped = dropped;
                return;
            }
            self.add_inputs(dropped);
            // 在解压页拖入文件时保持当前页，否则切到压缩页
            if self.ui.page != Page::Extract {
                self.ui.page = Page::Compress;
            }
        }
    }

    /// 请求打开系统对话框。真正的调用放在下一帧开头，避免在绘制中途弹模态窗口。
    pub(super) fn pick(&mut self, what: PendingPick) {
        if self.ui.pick_job.is_none() && self.ui.pickq.is_none() {
            self.ui.pickq = Some(what);
        }
    }

    /// 打开系统对话框并收结果。
    pub(super) fn run_pick(&mut self, ctx: &egui::Context) {
        if let Some((what, owner, rx)) = self.ui.pick_job.take() {
            let picked = match rx.try_recv() {
                Ok(picked) => Some(picked),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.ui.pick_job = Some((what, owner, rx));
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
            };
            // 对话框关闭后只刷新原所属窗口，避免结果落到已关闭的归档。
            let current = self.pick_owner(what);
            if current == Some(owner) {
                if let Some(picked) = picked {
                    self.apply_pick(ctx, what, picked);
                }
            }
            ctx.request_repaint();
            return;
        }
        let Some(what) = self.ui.pickq.take() else {
            return;
        };
        let Some(owner) = self.pick_owner(what) else {
            return;
        };
        let start = if matches!(
            what,
            PendingPick::PreviewOpen | PendingPick::PreviewExtract | PendingPick::PreviewAdd
        ) {
            self.pv
                .path
                .as_ref()
                .and_then(|p| p.parent().map(PathBuf::from))
                .unwrap_or_else(|| self.resolve_out())
        } else if matches!(what, PendingPick::ToolFiles(_)) {
            PathBuf::new()
        } else if what == PendingPick::SfxIcon {
            std::path::Path::new(&self.opt.sfx_icon)
                .parent()
                .map(PathBuf::from)
                .unwrap_or_default()
        } else if what == PendingPick::BrowseOut {
            self.resolve_out()
        } else {
            self.list()
                .first()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| self.resolve_out())
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        let title = if what == PendingPick::PreviewOpen {
            "打开归档"
        } else if let PendingPick::ToolFiles(mode) = what {
            if mode == 2 {
                "选择校验清单"
            } else {
                "选择文件"
            }
        } else if what == PendingPick::PreviewExtract {
            "解压到…"
        } else if what == PendingPick::PreviewAdd {
            "选择要添加的文件"
        } else if self.ui.page == Page::Extract {
            "选择要解压的归档"
        } else {
            "选择要压缩的文件"
        }
        .to_string();
        std::thread::spawn(move || {
            let picked = match what {
                PendingPick::SfxIcon => {
                    sysdlg::Picked::Files(sysdlg::pick_icon(owner, &start).into_iter().collect())
                }
                PendingPick::AddInputs
                | PendingPick::PreviewAdd
                | PendingPick::ToolFiles(0 | 1) => {
                    sysdlg::Picked::Files(sysdlg::pick_files(owner, &start, &title))
                }
                PendingPick::PreviewOpen | PendingPick::ToolFiles(_) => sysdlg::Picked::Files(
                    sysdlg::pick_file(owner, &start, &title)
                        .into_iter()
                        .collect(),
                ),
                _ => sysdlg::Picked::Folder(sysdlg::pick_folder(owner, &start)),
            };
            let _ = tx.send(picked);
            ctx2.request_repaint();
        });
        self.ui.pick_job = Some((what, owner, rx));
    }

    fn pick_owner(&self, what: PendingPick) -> Option<isize> {
        match what {
            PendingPick::PreviewOpen | PendingPick::PreviewExtract | PendingPick::PreviewAdd => {
                if !self.pv.open {
                    return None;
                }
                self.pv.hwnd.or(self.sys.hwnd)
            }
            _ => self.sys.hwnd,
        }
    }

    /// 对话框的结果落回状态。
    pub(super) fn apply_pick(
        &mut self,
        ctx: &egui::Context,
        what: PendingPick,
        picked: sysdlg::Picked,
    ) {
        match (what, picked) {
            (PendingPick::AddInputs, sysdlg::Picked::Files(files)) => {
                if !files.is_empty() {
                    self.add_inputs(files);
                    if self.ui.page != Page::Extract {
                        self.ui.page = Page::Compress;
                    }
                }
            }
            (PendingPick::AddFolders, sysdlg::Picked::Folder(Some(d))) => {
                self.add_inputs(vec![d]);
                if self.ui.page != Page::Extract {
                    self.ui.page = Page::Compress;
                }
            }
            (PendingPick::SfxIcon, sysdlg::Picked::Files(files)) => {
                if let Some(path) = files.first() {
                    let value = path.to_string_lossy().into_owned();
                    match crate::engine::sfx_icon::load(&value) {
                        Ok(_) => self.opt.sfx_icon = value,
                        Err(e) => self.toast(e.to_string(), true),
                    }
                }
            }
            (PendingPick::BrowseOut, sysdlg::Picked::Folder(Some(d))) => {
                if self.quick {
                    // 快捷模式选的位置只属于这次任务
                    self.taskwin.qout = d.display().to_string();
                } else {
                    self.opt.out_dir = d.display().to_string();
                    self.opt.same_dir = false;
                }
            }
            (PendingPick::SingleExtract, sysdlg::Picked::Folder(folder)) => {
                if let (Some((path, name)), Some(dest)) = (self.desk.single.take(), folder) {
                    self.extract_selection(path, vec![name], dest);
                }
            }
            (PendingPick::PreviewExtract, sysdlg::Picked::Folder(Some(d))) => {
                self.pv_extract(d);
            }
            (PendingPick::ToolFiles(mode), sysdlg::Picked::Files(files)) => {
                self.tools.accept_selection(mode, files, ctx);
            }
            (PendingPick::PreviewOpen, sysdlg::Picked::Files(mut files)) => {
                if let Some(path) = files.pop() {
                    super::previewwin::open(self, path);
                }
            }
            (PendingPick::PreviewAdd, sysdlg::Picked::Files(files)) => {
                super::previewwin::stage_adds(self, files);
            }
            _ => {}
        }
    }
}
