//! 文件选择器的请求、窗口归属、异步返回与结果分发。
use super::*;

/// 应用内选择器这次是为什么打开的：结果回来后按这个分发。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingPick {
    /// 只改输出目录（「压缩到…」/「解压到…」/「更改」）
    BrowseOut,
    SfxIcon,
    /// 往输入列表里加文件
    AddInputs,
    /// 往输入列表里加文件夹
    AddFolders,
    /// 预览窗口的「解压到…」：选完目录后解出选中的条目
    PreviewExtract,
    SingleExtract,
    /// 预览窗口的「添加」：选完文件后加入当前归档的暂存区
    PreviewAdd,
    PreviewOpen,
    OpenArchive,
    ToolFiles(usize),
}

impl App {
    /// 请求打开系统对话框。真正的调用放在下一帧开头，避免在绘制中途弹模态窗口。
    pub(super) fn pick(&mut self, what: PendingPick) {
        if self.ui.pick_job.is_none() && self.ui.pickq.is_none() {
            self.ui.pickq = Some(what);
        }
    }

    /// 打开系统对话框并收结果。
    pub(super) fn run_pick(&mut self, ctx: &mioui::Context) {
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
        let title = if matches!(what, PendingPick::PreviewOpen | PendingPick::OpenArchive) {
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
                PendingPick::OpenArchive | PendingPick::PreviewOpen | PendingPick::ToolFiles(_) => {
                    sysdlg::Picked::Files(
                        sysdlg::pick_file(owner, &start, &title)
                            .into_iter()
                            .collect(),
                    )
                }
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
        ctx: &mioui::Context,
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
            (
                PendingPick::OpenArchive | PendingPick::PreviewOpen,
                sysdlg::Picked::Files(mut files),
            ) => {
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
