//! UI-independent application state machine. UI drafts are the only writable inputs.
use crate::{
    job::{blocker, Job},
    unpack::{Choice, Outcome},
};
use mio_file_ports::FileManager;
use std::{path::PathBuf, sync::Arc};
pub enum Intent {
    Start,
    Close,
    Cancel,
    Answer(Choice),
    Browse,
    Reveal,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Stay,
    Wait,
    Close,
}
pub struct Status<'a> {
    pub prompt: Option<(&'a std::path::Path, bool)>,
    pub outcome: &'a Outcome,
    pub status: &'a str,
    pub progress: f32,
    pub busy: bool,
    pub stopping: bool,
    pub saving: bool,
}
/// A one-pass projection. A dismissal takes priority over an action in the same pass.
pub struct Panel<'a> {
    pub path: &'a std::path::Path,
    pub encrypted: bool,
    pub state: Status<'a>,
    pub dest: &'a mut String,
    pub pw: &'a mut String,
    pub all: &'a mut bool,
    pub mode: &'a mut Option<Choice>,
    intent: Option<Intent>,
}
impl Panel<'_> {
    pub fn submit(&mut self, intent: Intent) {
        if self.intent.is_none() || matches!(intent, Intent::Close) {
            self.intent = Some(intent);
        }
    }
    pub fn finish(self) -> Option<Intent> {
        self.intent
    }
    pub fn blocked(&self) -> Option<&'static str> {
        blocker(self.dest, self.encrypted, self.pw)
    }
    pub fn destination_problem(&self) -> Option<&'static str> {
        blocker(self.dest, false, "")
    }
}

pub struct Workflow {
    files: Arc<dyn FileManager>,
    path: PathBuf,
    dest: String,
    pw: String,
    encrypted: bool,
    mode: Option<Choice>,
    all: bool,
    job: Job,
}
impl Workflow {
    pub fn new(files: Arc<dyn FileManager>, path: PathBuf, dest: String, encrypted: bool) -> Self {
        Self {
            files,
            path,
            dest,
            encrypted,
            pw: String::new(),
            mode: None,
            all: false,
            job: Job::default(),
        }
    }
    pub fn panel(&mut self) -> Panel<'_> {
        Panel {
            path: &self.path,
            encrypted: self.encrypted,
            dest: &mut self.dest,
            pw: &mut self.pw,
            mode: &mut self.mode,
            all: &mut self.all,
            state: Status {
                stopping: self.job.stopping(),
                saving: self.job.saving(),
                busy: self.job.busy(),
                prompt: self.job.prompt(),
                outcome: &self.job.outcome,
                status: &self.job.status,
                progress: self.job.progress,
            },
            intent: None,
        }
    }
    pub fn tick(&mut self) -> bool {
        self.job.poll();
        #[cfg(feature = "shot")]
        self.job.sample();
        self.job.busy()
    }
    pub fn blocked(&self) -> Option<&'static str> {
        blocker(&self.dest, self.encrypted, &self.pw)
    }
    pub fn submit(&mut self, intent: Intent) -> Exit {
        match intent {
            Intent::Close if self.job.busy() => {
                self.job.cancel();
                return Exit::Wait;
            }
            Intent::Close => return Exit::Close,
            Intent::Cancel => self.job.cancel(),
            Intent::Answer(choice) if self.job.prompt().is_some() => {
                self.job.all = std::mem::take(&mut self.all);
                self.job.answer(choice);
            }
            Intent::Reveal if matches!(self.job.outcome, Outcome::Completed(_)) => {
                if self
                    .files
                    .open(std::path::Path::new(self.dest.trim()))
                    .is_err()
                {
                    self.job.status = "无法打开文件夹，请复制路径后在资源管理器中打开".into();
                }
            }
            Intent::Browse if !self.job.busy() => {
                if let Some(dir) = self.files.choose_destination() {
                    self.dest = dir.display().to_string();
                }
            }
            Intent::Start
                if !self.job.busy()
                    && self.blocked().is_none()
                    && !matches!(self.job.outcome, Outcome::Completed(_)) =>
            {
                self.all = false;
                self.job.start(
                    self.path.clone(),
                    self.dest.trim().into(),
                    std::mem::take(&mut self.pw),
                    self.mode,
                );
            }
            _ => {}
        }
        Exit::Stay
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    pub(super) struct Fake;
    impl FileManager for Fake {
        fn open(&self, _: &std::path::Path) -> std::io::Result<()> {
            Err(std::io::ErrorKind::NotFound.into())
        }
        fn locate(&self, _: &std::path::Path) -> std::io::Result<()> {
            unreachable!()
        }
        fn choose_destination(&self) -> Option<PathBuf> {
            Some(r"C:\out".into())
        }
    }
    #[test]
    fn validate_intents_even_if_a_control_is_bypassed() {
        let mut w = Workflow::new(Arc::new(Fake), PathBuf::new(), String::new(), true);
        w.submit(Intent::Browse);
        assert_eq!(w.dest, r"C:\out");
        assert!(w.blocked().is_some());
        w.submit(Intent::Start);
        assert!(!w.job.busy());
        w.submit(Intent::Reveal);
        assert!(w.job.status.is_empty());
        w.job.outcome = Outcome::Completed(1);
        w.submit(Intent::Reveal);
        assert!(!w.job.status.is_empty());
        assert_eq!(w.submit(Intent::Close), Exit::Close);
    }
}

#[test]
fn drawing_collects_one_intent_without_dispatching_or_erasing_input() {
    let mut w = Workflow::new(Arc::new(tests::Fake), PathBuf::new(), String::new(), true);
    let mut panel = w.panel();
    panel.pw.push_str("draft");
    panel.submit(Intent::Browse);
    panel.submit(Intent::Start);
    panel.submit(Intent::Close);
    assert!(matches!(panel.finish(), Some(Intent::Close)));
    assert_eq!(w.pw, "draft");
    assert!(w.dest.is_empty());
    assert!(w.panel().finish().is_none());
}
