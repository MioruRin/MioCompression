//! 输入队列：添加 / 删除 / 清空、后台统计体积、拖放

use super::*;

mod selection;
pub(super) use selection::{InputEdit, Remove};
use std::collections::HashSet;

pub(super) struct VolumeInfo {
    label: String,
    kind: String,
    bytes: u64,
}

pub(super) struct InputSize {
    path: PathBuf,
    size: u64,
    volume: Option<VolumeInfo>,
}

impl App {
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
        let kind = widgets::file_kind(&name, self.ui.page != Page::Extract && p.is_dir());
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
            self.invalidate_preview();
        }
    }

    fn invalidate_preview(&mut self) {
        if self.ui.page == Page::Extract {
            self.desk.directory_cache = None;
            self.files.preview = None;
            self.files.preview_rx = None;
        }
    }

    fn size_pending(&self, paths: Vec<PathBuf>) {
        let tx = self.files.size_tx.clone();
        let ctx = self.files.size_ctx.clone();
        let extract = self.ui.page == Page::Extract;
        std::thread::spawn(move || {
            for path in paths {
                let size = crate::engine::fsutil::tree_size(&path);
                let volume = if extract {
                    engine::archive::volume_set(&path).map(|v| VolumeInfo {
                        label: v.label(),
                        kind: v.kind(),
                        bytes: v
                            .parts
                            .iter()
                            .filter_map(|p| std::fs::metadata(p).ok())
                            .map(|m| m.len())
                            .sum(),
                    })
                } else {
                    None
                };
                if tx.send(InputSize { path, size, volume }).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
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

    pub(super) fn take_dropped(&mut self, ctx: &mioui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if self.desk.modal_open()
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
}
