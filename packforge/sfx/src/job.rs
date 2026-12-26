//! 自解压任务状态与后台消息，渲染层无需解析状态文案。
use super::{Choice, Package, Work};
use anyhow::{ensure, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};

type Question = (PathBuf, bool, mpsc::Sender<(Choice, bool)>);

use crate::unpack::{Outcome, Report};
#[derive(Default)]
pub struct Job {
    stop: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<Report>>,
    questions: Option<mpsc::Receiver<Question>>,
    pending: Option<Question>,
    pub all: bool,
    pub status: String,
    pub progress: f32,
    pub outcome: Outcome,
}

pub fn blocker(dest: &str, encrypted: bool, password: &str) -> Option<&'static str> {
    let path = Path::new(dest.trim());
    if !path.is_absolute() || path.parent().is_none() {
        Some("请选择目标文件夹，或输入完整的文件夹路径")
    } else if encrypted && password.is_empty() {
        Some("此归档已加密，请输入解压密码")
    } else {
        None
    }
}

impl Job {
    pub fn prompt(&self) -> Option<(&Path, bool)> {
        self.pending
            .as_ref()
            .map(|(path, replace, _)| (path.as_path(), *replace))
    }
    pub fn saving(&self) -> bool {
        self.busy() && self.progress >= 0.98
    }
    #[cfg(feature = "shot")]
    pub fn sample(&mut self) {
        match std::env::var("MIO_SFX_STATE").as_deref() {
            Ok("done") => self.outcome = Outcome::Completed(2),
            Ok("conflict") => {
                self.pending = Some((
                    PathBuf::from(r"D:\项目归档\设计文件\使用说明.txt"),
                    true,
                    mpsc::channel().0,
                ))
            }
            Ok("progress") => {
                self.rx = Some(mpsc::channel().1);
                self.status = "正在解压  18 / 30".into();
                self.progress = 0.6;
            }
            Ok("failed") => self.outcome = Outcome::Failed("密码不正确，请重新输入".into()),
            _ => {}
        }
    }
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn stopping(&self) -> bool {
        self.busy() && self.stop.load(Ordering::Relaxed)
    }
    pub fn cancel(&mut self) {
        if self.busy() && !self.saving() {
            self.stop.store(true, Ordering::Relaxed);
            self.pending = None;
        }
    }
    pub fn answer(&mut self, c: Choice) {
        if let Some((_, replace, tx)) = self.pending.take() {
            let choice = if !replace && c == Choice::Overwrite {
                Choice::Cancel
            } else {
                c
            };
            let _ = tx.send((choice, self.all));
            if choice == Choice::Cancel {
                self.cancel();
            }
        }
        self.all = false;
    }
    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        loop {
            let outcome = match rx.try_recv() {
                Ok(Report::Progress(text, value)) => {
                    self.status = text;
                    self.progress = value;
                    continue;
                }
                Ok(Report::Finished(result)) => result,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Outcome::Failed("解压任务意外中断，请重试".into())
                }
            };
            self.outcome = outcome;
            self.rx = None;
            self.questions = None;
            self.pending = None;
            self.status.clear();
            return;
        }
        if self.pending.is_none() && !self.stopping() {
            self.pending = self.questions.as_ref().and_then(|q| q.try_recv().ok());
        }
    }
    pub fn start(&mut self, path: PathBuf, dest: PathBuf, pw: String, mode: Option<Choice>) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (ask, questions) = mpsc::channel();
        *self = Self {
            rx: Some(rx),
            questions: Some(questions),
            status: "正在校验归档…".into(),
            ..Default::default()
        };
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<usize> {
                ensure!(
                    dest.is_absolute() && (!dest.exists() || dest.is_dir()),
                    "请选择有效的目标文件夹"
                );
                let parent = dest
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("请选择有效路径"))?;
                crate::unpack::check_parents(&dest)?;
                fs::create_dir_all(parent)?;
                let tmp = tempfile::tempdir_in(parent)?;
                let work = Work {
                    stop: stop.clone(),
                    tx: tx.clone(),
                    root: tmp.path().to_owned(),
                };
                let mut saved = mode;
                work.unpack(Package::open(&path)?, &pw, &dest, |target, replace| {
                    if let Some(c) = saved {
                        if replace || c != Choice::Overwrite {
                            return c;
                        }
                    }
                    let (tx, rx) = mpsc::channel();
                    if ask.send((target.to_owned(), replace, tx)).is_err() {
                        return Choice::Cancel;
                    }
                    while !stop.load(Ordering::Relaxed) {
                        match rx.recv_timeout(std::time::Duration::from_millis(80)) {
                            Ok((c, all)) => {
                                if all {
                                    saved = Some(c);
                                }
                                return c;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            _ => {}
                        }
                    }
                    Choice::Cancel
                })
            })();

            let outcome = match result {
                Ok(n) => Outcome::Completed(n),
                Err(_) if stop.load(Ordering::Relaxed) => Outcome::Cancelled,
                Err(e) => Outcome::Failed(e.to_string()),
            };
            let _ = tx.send(Report::Finished(outcome));
        });
    }
}

#[test]
fn destination_and_password_are_validated_before_work() {
    assert!(blocker("", false, "").is_some());
    assert!(blocker("relative", false, "").is_some());
    assert!(blocker(r"C:\", false, "").is_some());
    assert!(blocker(r"C:\output", true, "").is_some());
    assert!(blocker(r"C:\output", true, "  ").is_none());
    assert!(blocker(r"C:\output", false, "").is_none());
}
#[test]
fn progress_text_cannot_signal_success() {
    let (tx, rx) = mpsc::channel();
    let mut job = Job {
        rx: Some(rx),
        ..Default::default()
    };
    let _ = tx.send(Report::Progress("解压完成".into(), 0.4));
    drop(tx);
    job.poll();
    assert!(!job.busy());
    assert!(matches!(job.outcome, Outcome::Failed(_)));
}
#[test]
fn cancellation_releases_conflict_and_commit_cannot_be_interrupted() {
    let (tx, rx) = mpsc::channel();
    let mut job = Job {
        rx: Some(rx),
        ..Default::default()
    };
    let (send, recv) = mpsc::channel();
    job.pending = Some((PathBuf::new(), true, send));
    job.answer(Choice::Cancel);
    assert!(job.stopping());
    assert!(matches!(recv.try_recv(), Ok((Choice::Cancel, false))));
    let _ = tx.send(Report::Finished(Outcome::Cancelled));
    job.poll();
    assert_eq!(job.outcome, Outcome::Cancelled);
    let (_tx, rx) = mpsc::channel();
    job.rx = Some(rx);
    job.stop = Arc::default();
    job.progress = 0.98;
    job.cancel();
    assert!(!job.stopping());
}
