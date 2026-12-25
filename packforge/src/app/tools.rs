use crate::engine::{error::check, Progress};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
};
mod hashes;
use crate::engine::{convert, Format};
#[derive(Default)]
pub(super) struct Tools {
    pub(super) mode: usize,
    paths: Vec<PathBuf>,
    sizes: Vec<Option<u64>>,
    size_rx: Option<mpsc::Receiver<Vec<Option<u64>>>>,
    expected: String,
    password: String,
    format: usize,
    report: String,
    running: Option<(Arc<Progress>, mpsc::Receiver<String>)>,
}
impl Tools {
    pub(super) fn accept_selection(
        &mut self,
        mode: usize,
        paths: Vec<PathBuf>,
        ctx: &egui::Context,
    ) {
        if !paths.is_empty() && self.mode == mode && !self.busy() {
            self.set_paths(paths, ctx.clone());
            self.report.clear();
        }
    }

    pub(super) fn drop_files(
        &mut self,
        paths: Vec<PathBuf>,
        ctx: &egui::Context,
    ) -> Result<(), &'static str> {
        if self.busy() {
            return Err("请等待工具任务完成");
        }
        if self.mode >= 2 && paths.len() != 1 {
            return Err("此工具一次只能处理一个文件");
        }
        if paths.iter().any(|p| !p.is_file()) {
            return Err("请选择文件，不能添加文件夹或无法访问的路径");
        }
        self.accept_selection(self.mode, paths, ctx);
        Ok(())
    }

    fn set_paths(&mut self, paths: Vec<PathBuf>, ctx: egui::Context) {
        self.paths = paths;
        self.sizes.clear();
        self.size_rx = None;
        if self.paths.is_empty() {
            return;
        }
        let files = self.paths.clone();
        let (tx, rx) = mpsc::channel();
        self.size_rx = Some(rx);
        std::thread::spawn(move || {
            let sizes = files
                .iter()
                .map(|path| fs::metadata(path).ok().map(|m| m.len()))
                .collect();
            if tx.send(sizes).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.size_rx {
            match rx.try_recv() {
                Ok(sizes) => {
                    self.sizes = sizes;
                    self.size_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.size_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((_, rx)) = &self.running {
            self.report = match rx.try_recv() {
                Ok(s) => s,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => "工具任务异常结束".into(),
            };
            self.running = None;
        }
    }
    pub fn cancel(&self) {
        if let Some((p, _)) = &self.running {
            p.cancel()
        }
    }
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }
    fn start(&mut self, ctx: egui::Context) {
        let (tx, rx) = mpsc::channel();
        let p = Progress::new();
        self.running = Some((p.clone(), rx));
        self.report.clear();
        let paths = self.paths.clone();
        let mode = self.mode;
        let expected = self.expected.clone();
        let pw = self.password.clone();
        let format = [Format::Zip, Format::SevenZ, Format::Tar, Format::Csa][self.format];
        std::thread::spawn(move || {
            let result = match mode {
                0 => hashes::compute(&paths, &expected, false, &p),
                1 => hashes::compute(&paths, "", true, &p),
                2 => hashes::verify_list(&paths[0], &p),
                3 => convert::convert(&paths[0], format, &pw, &p)
                    .map(|dst| format!("已转换 {}", dst.display())),
                _ => convert::merge(&paths[0], &pw, &p)
                    .map(|dst| format!("已合并 {}", dst.display())),
            };
            let _ = tx.send(result.unwrap_or_else(|e| format!("失败 · {e:#}")));
            ctx.request_repaint();
        });
    }
}
mod panel;
pub(super) use panel::panel;

#[test]
fn tool_file_sizes_follow_latest_selection() {
    let ctx = egui::Context::default();
    let mut tools = Tools::default();
    tools.set_paths(vec![PathBuf::from("Cargo.lock")], ctx.clone());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    tools.set_paths(vec![path.clone(), path.join("missing")], ctx.clone());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while tools.size_rx.is_some() && std::time::Instant::now() < end {
        tools.poll();
        std::thread::yield_now();
    }
    assert_eq!(
        tools.sizes,
        vec![Some(fs::metadata(path).unwrap().len()), None]
    );
    tools.set_paths(Vec::new(), ctx);
    assert!(tools.sizes.is_empty());
}
