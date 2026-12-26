use crate::engine::convert;
use mio_services::tools::{Report, ToolIntent, Tools as Model};
use std::path::{Path, PathBuf};
#[cfg(feature = "shot")]
use {mio_services::tools::Record, std::fs};
#[derive(Default)]
pub(super) struct Tools {
    model: Model,
    reveal_password: bool,
    reveal_result: bool,
}
impl Tools {
    pub fn mode(&self) -> usize {
        self.model.mode
    }
    fn reset(&mut self) {
        self.reveal_password = false;
        self.reveal_result = false
    }
    fn submit(&mut self, intent: ToolIntent, ctx: &mioui::Context) {
        if !self.busy()
            && matches!(
                intent,
                ToolIntent::Clear | ToolIntent::Switch(_) | ToolIntent::Start
            )
        {
            self.reset()
        }
        self.model.submit(intent, &super::wake(ctx));
    }
    pub(super) fn screen(&mut self) -> ToolScreen<'_> {
        ToolScreen::bind(self)
    }
    pub(super) fn drop_files(
        &mut self,
        paths: Vec<PathBuf>,
        ctx: &mioui::Context,
    ) -> Result<(), &'static str> {
        self.model.drop_files(paths, &super::wake(ctx))?;
        self.reset();
        Ok(())
    }
    pub(super) fn accept_selection(
        &mut self,
        mode: usize,
        paths: Vec<PathBuf>,
        ctx: &mioui::Context,
    ) {
        self.reset();
        self.model.accept_selection(mode, paths, &super::wake(ctx))
    }
    pub(super) fn mask_password(&mut self) {
        self.reveal_password = false
    }
    pub fn poll(&mut self) {
        let was = self.model.busy();
        self.model.poll();
        if was && !self.model.busy() {
            self.reveal_result = true
        }
    }
    pub fn busy(&self) -> bool {
        self.model.busy()
    }
    pub fn cancel(&self) {
        self.model.cancel()
    }
}
#[cfg(feature = "shot")]
fn sample(t: &mut Model) {
    if std::env::var_os("MIO_TOOL_DEMO").is_some() && t.paths.is_empty() {
        let first = std::env::var("MIO_INPUTS")
            .ok()
            .and_then(|v| v.split(';').next().map(str::to_owned))
            .unwrap_or_default();
        if !first.is_empty() {
            t.paths = vec![PathBuf::from(first)];
            if t.mode < 2 {
                t.paths.push(PathBuf::from("README.md"));
            }
            t.sizes = t
                .paths
                .iter()
                .map(|p| fs::metadata(p).ok().map(|m| m.len()))
                .collect();
        }
    }
    if std::env::var_os("MIO_TOOL_REPORT").is_some() {
        t.report = Report {
            summary: "已计算 2 个文件".into(),
            output: None,
            rows: t
                .paths
                .iter()
                .map(|path| Record {
                    path: path.clone(),
                    status: "",
                    issue: false,
                    hashes: Some(["9f2c41d0b7a6e5c8".repeat(4), "41ab90e2c7f1d3a5".repeat(4)]),
                })
                .collect(),
            failed: false,
        };
    }
}

mod panel;
pub(super) use panel::{panel, tabs};

mod access {
    use super::*;
    pub(in crate::app) struct ToolScreen<'a>(&'a mut Tools);
    impl<'a> ToolScreen<'a> {
        pub(super) fn bind(t: &'a mut Tools) -> Self {
            Self(t)
        }
    }
    impl ToolScreen<'_> {
        pub(super) fn submit(&mut self, intent: ToolIntent, ctx: &mioui::Context) {
            self.0.submit(intent, ctx)
        }
        pub(super) fn busy(&self) -> bool {
            self.0.busy()
        }
        pub(super) fn comparing(&self) -> bool {
            self.0.model.comparing()
        }
        pub(super) fn volume_kind(&self, index: usize) -> Option<convert::VolumeKind> {
            self.0.model.volume_kind(index)
        }
        pub(super) fn can_start(&self) -> bool {
            self.0.model.can_start()
        }
        pub(super) fn mode(&self) -> usize {
            self.0.model.mode
        }
        pub(super) fn format(&self) -> usize {
            self.0.model.format
        }
        pub(super) fn paths(&self) -> &[PathBuf] {
            &self.0.model.paths
        }
        pub(super) fn sizes(&self) -> &[Option<u64>] {
            &self.0.model.sizes
        }
        pub(super) fn report(&self) -> &Report {
            &self.0.model.report
        }
        pub(super) fn destination(&self) -> Option<PathBuf> {
            self.0.model.destination()
        }
        pub(super) fn expected_mut(&mut self) -> &mut String {
            &mut self.0.model.expected
        }
        pub(super) fn password(&mut self) -> (&mut String, &mut bool) {
            (&mut self.0.model.password, &mut self.0.reveal_password)
        }
        pub(super) fn reveal_result(&mut self) -> bool {
            std::mem::take(&mut self.0.reveal_result)
        }
        pub(super) fn progress(&self) -> Option<crate::app::boundary::ProgressView> {
            self.0.model.progress()
        }
        #[cfg(feature = "shot")]
        pub(super) fn sample(&mut self) {
            super::sample(&mut self.0.model)
        }
        #[cfg(feature = "shot")]
        pub(super) fn fixture_mode(&mut self) {
            if let Ok(v) = std::env::var("MIO_TOOL_MODE") {
                self.0.model.mode = v.parse::<usize>().unwrap_or_default().min(4);
            }
        }
    }
}
pub(super) use access::ToolScreen;
