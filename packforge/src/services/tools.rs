use crate::engine::{error::check, Progress};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
};
#[path = "hashes.rs"]
mod hashes;
#[derive(Default)]
pub struct Report {
    pub summary: String,
    pub output: Option<PathBuf>,
    pub rows: Vec<Record>,
    pub failed: bool,
}
pub struct Record {
    pub path: PathBuf,
    pub status: &'static str,
    pub issue: bool,
    pub hashes: Option<[String; 2]>,
}
impl Report {
    fn message(summary: String, failed: bool) -> Self {
        Self {
            summary,
            failed,
            ..Self::default()
        }
    }
    fn completed(verb: &str, dst: PathBuf) -> Self {
        Self {
            summary: format!("{verb}  {}", dst.display()),
            output: Some(dst),
            ..Default::default()
        }
    }
    fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn is_empty(&self) -> bool {
        self.summary.is_empty() && self.rows.is_empty()
    }
    pub fn copy_text(&self) -> String {
        let mut s = self.summary.clone();
        for row in &self.rows {
            s.push('\n');
            s.push_str(&row.path.to_string_lossy());
            if !row.status.is_empty() {
                s.push_str(" · ");
                s.push_str(row.status);
            }
            if let Some([sha, b3]) = &row.hashes {
                s.push_str(&format!("\nSHA-256  {sha}\nBLAKE3  {b3}"));
            }
        }
        s
    }
}

use crate::engine::{convert, Format};
#[derive(Default)]
pub struct Tools {
    pub mode: usize,
    pub paths: Vec<PathBuf>,
    pub sizes: Vec<Option<u64>>,
    size_rx: Option<mpsc::Receiver<Vec<Option<u64>>>>,
    pub expected: String,
    pub password: String,
    pub format: usize,
    pub report: Report,
    running: Option<(Arc<Progress>, mpsc::Receiver<Report>)>,
}
pub enum ToolIntent {
    Clear,
    Invalidate,
    Format(usize),
    Switch(usize),
    Cancel,
    Start,
    Export,
}
impl Tools {
    pub fn submit(&mut self, intent: ToolIntent, ctx: &crate::Wake) {
        match intent {
            ToolIntent::Cancel => self.cancel(),
            _ if self.busy() => (),
            ToolIntent::Switch(mode) if mode < 5 => self.switch(mode, ctx),
            ToolIntent::Clear => {
                self.set_paths(Vec::new(), ctx.clone());
                self.report.clear();
            }
            ToolIntent::Invalidate => self.report.clear(),
            ToolIntent::Format(i) if i < 4 => {
                self.format = i;
                self.report.clear();
            }
            ToolIntent::Start if !self.can_start() => (),
            ToolIntent::Switch(_) | ToolIntent::Format(_) => (),
            ToolIntent::Start => self.start(ctx.clone()),
            ToolIntent::Export => self.export_snapshot(ctx.clone()),
        }
    }

    pub fn comparing(&self) -> bool {
        self.mode == 0 && !self.expected.trim().is_empty()
    }
    pub fn volume_kind(&self, index: usize) -> Option<convert::VolumeKind> {
        self.paths
            .get(index)
            .and_then(|path| convert::volume_kind(path))
    }
    pub fn can_start(&self) -> bool {
        let compare = self.comparing();
        !self.paths.is_empty()
            && self.mode < 5
            && (!compare || self.paths.len() == 1)
            && (self.mode != 4 || self.volume_kind(0).is_some())
    }
    fn destination_format(&self) -> Format {
        [Format::Zip, Format::SevenZ, Format::Tar, Format::Csa][self.format]
    }
    pub fn destination(&self) -> Option<PathBuf> {
        let path = self.paths.first()?;
        match self.mode {
            1 => Some(path.with_file_name(hashes::LIST_NAME)),
            3 => Some(convert::conversion_target(path, self.destination_format())),
            4 => convert::merge_target(path),
            _ => None,
        }
    }

    pub fn accept_selection(&mut self, mode: usize, paths: Vec<PathBuf>, ctx: &crate::Wake) {
        if !paths.is_empty() && self.mode == mode && !self.busy() {
            self.set_paths(paths, ctx.clone());
            self.report.clear();
        }
    }

    pub fn drop_files(
        &mut self,
        paths: Vec<PathBuf>,
        ctx: &crate::Wake,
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

    fn set_paths(&mut self, paths: Vec<PathBuf>, ctx: crate::Wake) {
        self.paths = paths;
        self.sizes.clear();
        self.size_rx = None;
        if self.paths.is_empty() {
            return;
        }
        let files = self.paths.clone();
        self.size_rx = Some(crate::background(ctx, move || {
            files
                .iter()
                .map(|p| fs::metadata(p).ok().map(|m| m.len()))
                .collect()
        }));
    }

    pub fn progress(&self) -> Option<crate::tasks::ProgressView> {
        self.running
            .as_ref()
            .map(|(p, _)| crate::tasks::ProgressView::read(p.clone()))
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
                Err(_) => Report::message("工具任务异常结束".into(), true),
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
    fn switch(&mut self, next: usize, ctx: &crate::Wake) {
        if next == self.mode || self.busy() {
            return;
        }
        if next > 1 || self.mode > 1 {
            self.set_paths(Vec::new(), ctx.clone());
        }
        self.report.clear();
        self.password.clear();
        self.expected.clear();
        self.mode = next;
    }
    fn export_snapshot(&mut self, ctx: crate::Wake) {
        if self.busy() || self.report.rows.is_empty() {
            return;
        }
        let mut snapshot = std::mem::take(&mut self.report);
        self.launch(ctx, move |p| {
            snapshot.failed = false;
            if let Err(e) = hashes::save_manifest(&mut snapshot, p) {
                snapshot.failed = true;
                snapshot.summary = format!("{e:#}");
            }
            Ok(snapshot)
        });
    }
    fn launch(
        &mut self,
        ctx: crate::Wake,
        run: impl FnOnce(&Arc<Progress>) -> Result<Report> + Send + 'static,
    ) {
        let p = Progress::new();
        let worker = p.clone();
        self.running = Some((
            p,
            crate::background(ctx, move || {
                run(&worker).unwrap_or_else(|e| Report::message(format!("{e:#}"), true))
            }),
        ));
    }
    fn start(&mut self, ctx: crate::Wake) {
        self.report.clear();
        let paths = self.paths.clone();
        let mode = self.mode;
        let expected = self.expected.clone();
        let pw = self.password.clone();
        let format = self.destination_format();
        self.launch(ctx, move |p| match mode {
            0 => hashes::compute(&paths, &expected, false, p),
            1 => hashes::compute(&paths, "", true, p),
            2 => hashes::verify_list(&paths[0], p),
            3 => convert::convert(&paths[0], format, &pw, p)
                .map(|dst| Report::completed("已转换", dst)),
            _ => convert::merge(&paths[0], &pw, p).map(|dst| Report::completed("已合并", dst)),
        });
    }
}
#[test]
fn tool_file_sizes_follow_latest_selection() {
    let ctx = std::sync::Arc::new(|| {}) as crate::Wake;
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

#[test]
fn switching_verification_modes_retains_only_compatible_files() {
    let ctx = std::sync::Arc::new(|| {}) as crate::Wake;
    let mut tools = Tools {
        paths: vec!["input.zip".into()],
        expected: "test".into(),
        ..Default::default()
    };
    tools.switch(1, &ctx);
    assert_eq!(tools.paths.len(), 1);
    assert!(tools.expected.is_empty());
    tools.switch(2, &ctx);
    assert!(tools.paths.is_empty());
    tools.paths.push("SHA256SUMS.txt".into());
    tools.switch(3, &ctx);
    assert!(tools.paths.is_empty());
}

#[test]
fn tool_start_revalidates_empty_and_invalid_selection() {
    let mut t = Tools::default();
    let ctx = std::sync::Arc::new(|| {}) as crate::Wake;
    t.submit(ToolIntent::Switch(usize::MAX), &ctx);
    t.submit(ToolIntent::Format(usize::MAX), &ctx);
    assert_eq!((t.mode, t.format), (0, 0));
    for mode in 0..5 {
        t.mode = mode;
        t.submit(ToolIntent::Start, &ctx);
        assert!(!t.busy());
    }
    t.paths = vec!["plain.txt".into()];
    assert!(!t.can_start());
    t.mode = 0;
    t.expected = "abc".into();
    t.paths.push("second.txt".into());
    assert!(!t.can_start());
}
