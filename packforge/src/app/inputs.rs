//! 输入队列：添加 / 删除 / 清空、后台统计体积、拖放

use super::*;

mod selection;
pub(super) use selection::{InputEdit, Remove};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) enum DropIntent {
    Browse,
    Extract,
    Repack,
    Dismiss,
}
impl App {
    pub(super) fn resolve_drop(&mut self, intent: DropIntent) {
        if self.work.dropped.is_empty() {
            return;
        }
        match intent {
            DropIntent::Dismiss => self.work.dropped.clear(),
            DropIntent::Browse if self.work.dropped.len() == 1 => {
                let path = self.work.dropped.remove(0);
                previewwin::open(self, path);
            }
            DropIntent::Browse => (),
            DropIntent::Extract | DropIntent::Repack => {
                self.ui.page = if matches!(intent, DropIntent::Extract) {
                    Page::Extract
                } else {
                    Page::Compress
                };
                let paths = std::mem::take(&mut self.work.dropped);
                self.add_inputs(paths);
            }
        }
    }
}

pub(super) use mio_services::inputs::{InputSize, VolumeInfo};
impl App {
    pub(super) fn input_is_folder(&self, p: &std::path::Path) -> bool {
        self.ui.page != Page::Extract && self.files.folders.contains(p)
    }
    pub(super) fn first_input_is_folder(&self) -> bool {
        self.list().first().is_some_and(|p| self.input_is_folder(p))
    }
    fn classify_inputs(&mut self, paths: &[PathBuf]) {
        if self.ui.page == Page::Extract {
            return;
        }
        for path in paths {
            if let Some(kind) = mio_services::inputs::metadata(path) {
                if kind.is_dir() {
                    self.files.folders.insert(path.clone());
                }
                if kind.is_file() {
                    self.files.input_files.insert(path.clone());
                }
            }
        }
    }
    pub(super) fn list(&self) -> &Vec<PathBuf> {
        if self.ui.page == Page::Extract {
            &self.files.ext_inputs
        } else {
            &self.files.comp_inputs
        }
    }

    pub(super) fn edit(&self) -> &InputEdit {
        if self.ui.page == Page::Extract {
            &self.files.ext_edit
        } else {
            &self.files.comp_edit
        }
    }

    pub(super) fn edit_mut(&mut self) -> &mut InputEdit {
        if self.ui.page == Page::Extract {
            &mut self.files.ext_edit
        } else {
            &mut self.files.comp_edit
        }
    }

    pub(super) fn input_total_label(&self) -> String {
        let total: Option<u64> = self.list().iter().map(|p| self.size_of(p)).sum();
        total
            .map(widgets::human_bytes)
            .unwrap_or_else(|| "正在统计…".into())
    }

    pub(super) fn input_label(&self, p: &std::path::Path) -> (String, String) {
        if self.ui.page == Page::Extract {
            if let Some(v) = self.files.volumes.get(p) {
                return (v.label.clone(), v.kind.clone());
            }
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string());
        let kind = widgets::file_kind(&name, self.input_is_folder(p));
        (name, kind)
    }

    /// 绘制时不再扫描分卷或遍历目录。未完成的统计与 0 字节分开显示。
    pub(super) fn size_of(&self, p: &std::path::Path) -> Option<u64> {
        if self.ui.page == Page::Extract {
            if let Some(v) = self.files.volumes.get(p) {
                return Some(v.bytes);
            }
        }
        self.files.sizes.get(p).copied()
    }

    pub(super) fn add_inputs(&mut self, list: Vec<PathBuf>) {
        let extract = self.ui.page == Page::Extract;
        let mut fresh: Vec<PathBuf> = Vec::new();
        for p in list {
            let p = match mio_services::inputs::accept(p, extract) {
                Ok(p) => p,
                Err(e) => {
                    self.toast(e, true);
                    continue;
                }
            };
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
            self.classify_inputs(&fresh);
            self.size_pending(fresh);
            self.invalidate_preview();
        }
    }

    pub(super) fn unlock_preview(&mut self) {
        if !self.pw.password.is_empty()
            && matches!(
                self.files.preview,
                Some((_, preview::Preview::Locked { .. }))
            )
        {
            self.invalidate_preview();
            self.sys.wake.request_repaint();
        }
    }
    pub(super) fn choose_entry_destination(&mut self, name: String) {
        if self.busy() || self.pending.pick_job.is_some() {
            self.toast("请先完成当前操作", true);
            return;
        }
        if self.ui.page != Page::Extract
            || self.list().as_slice() != std::slice::from_ref(&self.work.source)
        {
            return;
        }
        self.work.single = Some((self.work.source.clone(), name));
        self.pick(PendingPick::SingleExtract);
    }
    fn invalidate_preview(&mut self) {
        if self.ui.page == Page::Extract {
            self.work.directory_cache = Default::default();
            self.files.preview = None;
            self.files.preview_rx = None;
        }
    }

    fn size_pending(&self, paths: Vec<PathBuf>) {
        let tx = self.files.size_tx.clone();
        let ctx = self.files.size_ctx.clone();
        let extract = self.ui.page == Page::Extract;
        mio_services::inputs::measure(paths, extract, tx, super::wake(&ctx));
    }
    pub(super) fn poll_sizes(&mut self) {
        let Ok(first) = self.files.size_rx.try_recv() else {
            return;
        };
        let f = &mut self.files;
        let ext: HashSet<_> = f.ext_inputs.iter().collect();
        let comp: HashSet<_> = f.comp_inputs.iter().collect();
        for InputSize { path, size, volume } in std::iter::once(first).chain(f.size_rx.try_iter()) {
            if ext.contains(&path) {
                if let Some(volume) = volume {
                    f.volumes.insert(path.clone(), volume);
                }
            }
            if ext.contains(&path) || comp.contains(&path) {
                f.sizes.insert(path, size);
            }
        }
    }

    fn inputs_removed(&mut self) {
        self.ui.page_labels.clear();
        let f = &mut self.files;
        let ext: HashSet<_> = f.ext_inputs.iter().collect();
        let comp: HashSet<_> = f.comp_inputs.iter().collect();
        f.folders.retain(|p| comp.contains(p));
        f.input_files.retain(|p| comp.contains(p));
        f.sizes.retain(|p, _| ext.contains(p) || comp.contains(p));
        f.volumes.retain(|p, _| ext.contains(p));
        self.invalidate_preview();
    }

    pub(super) fn remove_inputs(&mut self, action: Remove) {
        let f = &mut self.files;
        if self.ui.page == Page::Extract {
            f.ext_edit.remove(&mut f.ext_inputs, action);
        } else {
            f.comp_edit.remove(&mut f.comp_inputs, action);
        }
        self.inputs_removed();
    }

    pub(super) fn undo_inputs(&mut self) {
        let f = &mut self.files;
        let paths = if self.ui.page == Page::Extract {
            f.ext_edit.undo(&mut f.ext_inputs)
        } else {
            f.comp_edit.undo(&mut f.comp_inputs)
        };
        if !paths.is_empty() {
            self.classify_inputs(&paths);
            self.size_pending(paths);
            self.invalidate_preview();
        }
    }

    /// 载入其他任务时，清单和撤销记录一起重置。
    pub(super) fn clear_inputs(&mut self) {
        if self.ui.page == Page::Extract {
            self.files.ext_inputs.clear();
        } else {
            self.files.comp_inputs.clear();
        }
        *self.edit_mut() = Default::default();
        self.inputs_removed();
    }

    /// 右键「压缩」：把这一批路径放进压缩页并立刻开始。
    ///
    /// 归档本身也能压：输出名由 `out_file_name` 避开同名，
    /// 所以「把 zip 再压一层」和「把压缩包和普通文件一起压」都走得通。
    pub(super) fn compress_now(&mut self, ctx: &mioui::Context, paths: Vec<PathBuf>) {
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
        let opts = self
            .opt
            .job(Mode::Extract, vec![path], dest, None, &self.pw.password);
        let extraction = std::mem::take(&mut self.desk.extraction);
        let policy = self.desk.conflict.take();
        self.begin_job(opts, Mode::Extract);
        self.desk.extraction = extraction;
        self.desk.conflict = policy;
    }

    /// 解压页的归档内容预览：输入只有单个归档时读一次目录结构并缓存。
    pub(super) fn ensure_preview(&mut self, ctx: &mioui::Context) {
        // 收后台批次：大归档边扫边填，不阻塞界面
        if let Some(rx) = self.files.preview_rx.take() {
            let mut keep = None;
            if let Some((_, data)) = self.files.preview.as_mut() {
                let mut count = 0;
                loop {
                    match rx.try_recv() {
                        Ok(m) => {
                            count += 1;
                            self.work.directory_cache = Default::default();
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
                self.work.directory_cache = Default::default();
                self.files.preview = None;
                self.files.preview_rx = None;
                return;
            }
        };
        if self.work.source != one {
            self.work.source = one.clone();
            self.desk.folder.clear();
            self.desk.query.clear();
            self.work.directory_cache = Default::default();
        }
        if matches!(&self.files.preview, Some((p, _)) if p == &one) {
            if self.files.preview_rx.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        // 换了归档：先摆一个空列表，再让后台逐批填
        let path = one.clone();
        let password = (!self.pw.password.is_empty()).then(|| self.pw.password.clone());
        let rx = mio_services::archives::listing(path, password, super::wake(ctx));
        self.work.directory_cache = Default::default();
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

    // Hover classification is deliberately lexical. Check the filesystem only on commit.
    pub(super) fn offers_archive_actions<'a>(
        &self,
        paths: impl IntoIterator<Item = Option<&'a std::path::Path>>,
    ) -> bool {
        if self.quick
            || matches!(self.ui.page, Page::Tools | Page::Extract)
            || !self.files.comp_inputs.is_empty()
        {
            return false;
        }
        let mut paths = paths.into_iter().peekable();
        paths.peek().is_some()
            && paths.all(|p| p.is_some_and(|p| is_archive_name(&p.to_string_lossy())))
    }
    pub(super) fn input_is_archive(&self, path: &std::path::Path, name: &str) -> bool {
        !self.input_is_folder(path) && (self.ui.page == Page::Extract || is_archive_name(name))
    }
    pub(super) fn take_dropped(&mut self, ctx: &mioui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if self.desk.modal_open(&self.work)
                || self.ui.confirm_close
                || self.pw.pw_edit.is_some()
                || self.pw.picker
            {
                return;
            }
            if self.ui.page == Page::Tools {
                if let Err(message) = self.tools.drop_files(dropped, ctx) {
                    self.toast(message, true);
                }
                return;
            }
            if self.offers_archive_actions(dropped.iter().map(|path| Some(path.as_path())))
                && dropped.iter().all(|path| path.is_file())
            {
                self.ui.page = Page::Compress;
                self.work.dropped = dropped;
                return;
            }
            self.add_inputs(dropped);
            // 在解压页拖入文件时保持当前页，否则切到压缩页
            if self.ui.page != Page::Extract {
                self.ui.page = Page::Compress;
            }
        }
    }
}

fn is_archive_name(name: &str) -> bool {
    matches!(preview::kind_of(name, false), preview::Kind::Archive)
}
#[test]
fn archive_hover_and_list_use_the_same_classification() {
    for name in ["资料.ZIP", "file.7z", "sample.tar"] {
        assert!(is_archive_name(name) && is_archive_name(&format!("C:/dir/{name}")));
    }
    assert!(!is_archive_name("name.zip.txt"));
}
