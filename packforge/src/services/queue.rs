use crate::engine::{self, Format, Mode};
use engine::{conflicts::Route, ConflictAct};
use std::collections::VecDeque;
use std::path::PathBuf;

#[derive(Clone)]
pub struct PendingJob {
    pub(crate) id: u64,
    pub opts: engine::JobOptions,
    pub route: Route,
    pub policy: Option<ConflictAct>,
    pub(crate) elevated: bool,
    pub open_after: bool,
    pub save_note: Option<String>,
    pub name: String,
}

pub(crate) struct FailedBatch {
    pub record: PendingJob,
    pub items: Vec<(usize, engine::Fail)>,
}

impl FailedBatch {
    pub(super) fn password_request(&self, index: Option<usize>) -> Option<bool> {
        let index = index?;
        let (_, reason) = self.items.iter().find(|(i, _)| *i == index)?;
        Self::password_requirement(reason)
    }
    pub(super) fn password_requirement(reason: &engine::Fail) -> Option<bool> {
        match reason {
            engine::Fail::NeedPassword => Some(false),
            engine::Fail::WrongPassword => Some(true),
            _ => None,
        }
    }
    pub fn retry(&self, only: Option<usize>) -> Option<PendingJob> {
        let mut opts = self.record.opts.clone();
        opts.inputs = self
            .items
            .iter()
            .filter(|(i, _)| only.is_none_or(|index| *i == index))
            .filter_map(|(i, _)| self.record.opts.inputs.get(*i).cloned())
            .collect();
        if opts.inputs.is_empty() {
            return None;
        }
        if self.record.route.per_source() {
            opts.out_dir = opts.inputs[0].parent()?.to_path_buf();
        }
        let mut record = PendingJob::new(opts, self.record.route, self.record.policy);
        record.elevated = self.record.elevated;
        record.open_after = self.record.open_after;
        record.save_note = self.record.save_note.clone();
        Some(record)
    }

    pub fn resolve(&mut self, inputs: &[PathBuf]) {
        self.items
            .retain(|(i, _)| !inputs.contains(&self.record.opts.inputs[*i]));
    }
}

impl PendingJob {
    pub fn new(opts: engine::JobOptions, route: Route, policy: Option<ConflictAct>) -> Self {
        let name = opts
            .out_name
            .clone()
            .unwrap_or_else(|| match opts.inputs.as_slice() {
                [src] => src
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                inputs => format!("{} 个归档", inputs.len()),
            });
        static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            opts,
            route,
            policy,
            open_after: false,
            save_note: None,
            elevated: false,
            name,
        }
    }

    pub(super) fn should_reveal_output(&self) -> bool {
        self.open_after && matches!(self.opts.mode, Mode::Compress | Mode::Extract)
    }

    pub fn with_password(mut self, password: String) -> Self {
        self.opts.password = Some(password);
        self
    }
}

#[derive(Default)]
pub(crate) struct Queue {
    pub waiting: VecDeque<PendingJob>,
    pub hold: bool,
}

impl Queue {
    pub(crate) fn next(&mut self, busy: bool) -> Option<PendingJob> {
        if self.waiting.is_empty() {
            self.hold = false;
        }
        if busy || self.hold {
            return None;
        }
        self.waiting.pop_front()
    }
    fn shift(&mut self, index: usize, delta: isize) {
        if let Some(to) = index.checked_add_signed(delta) {
            if index < self.waiting.len() && to < self.waiting.len() {
                let job = self.waiting.remove(index).unwrap();
                self.waiting.insert(to, job);
            }
        }
    }
}

#[test]
fn queue_order_hold_remove_and_snapshot() {
    let mut q = Queue::default();
    for level in [2, 3, 4] {
        let mut record = crate::tasks::tests::extraction(vec!["a.zip".into()], "dest".into());
        record.opts.level = level;
        q.waiting.push_back(record);
    }
    q.shift(0, 2);
    assert_eq!(
        q.waiting.iter().map(|r| r.opts.level).collect::<Vec<_>>(),
        vec![3, 4, 2]
    );
    q.shift(2, -2);
    q.shift(2, -1);
    q.waiting.remove(0);
    assert!(q.next(true).is_none());
    q.hold = true;
    assert!(q.next(false).is_none());
    q.hold = false;
    assert_eq!(q.next(false).unwrap().opts.level, 4);
    assert_eq!(q.next(false).unwrap().opts.level, 3);
    assert!(q.next(false).is_none());
}

#[derive(Clone, Copy)]
pub enum QueueIntent {
    Hold(bool),
    Shift(u64, isize),
    Remove(u64),
}
impl Queue {
    pub(super) fn submit(&mut self, op: QueueIntent) {
        match op {
            QueueIntent::Hold(v) => self.hold = v && !self.waiting.is_empty(),
            QueueIntent::Shift(id, d) => {
                if let Some(i) = self.waiting.iter().position(|r| r.id == id) {
                    self.shift(i, d)
                }
            }
            QueueIntent::Remove(id) => {
                if let Some(i) = self.waiting.iter().position(|r| r.id == id) {
                    self.waiting.remove(i);
                }
                if self.waiting.is_empty() {
                    self.hold = false;
                }
            }
        }
    }
}
pub struct Order<'a> {
    pub id: u64,
    pub name: &'a str,
    pub mode: Mode,
    pub format: Format,
    pub out_dir: &'a std::path::Path,
}
/// A public queue row never carries JobOptions or a password.
#[derive(Clone)]
pub struct Ticket {
    pub id: u64,
    pub name: String,
    pub mode: Mode,
    pub format: Format,
    pub out_dir: PathBuf,
}
impl PendingJob {
    pub fn ticket(&self) -> Ticket {
        Ticket {
            id: self.id,
            name: self.name.clone(),
            mode: self.opts.mode,
            format: self.opts.format,
            out_dir: self.opts.out_dir.clone(),
        }
    }
}
impl Ticket {
    pub fn order(&self) -> Order<'_> {
        Order {
            id: self.id,
            name: &self.name,
            mode: self.mode,
            format: self.format,
            out_dir: &self.out_dir,
        }
    }
}

#[derive(Clone)]
pub struct Failures {
    pub inputs: Vec<PathBuf>,
    pub items: Vec<(usize, engine::Fail)>,
}
impl Failures {
    pub fn password_requirement(reason: &engine::Fail) -> Option<bool> {
        FailedBatch::password_requirement(reason)
    }
}
impl FailedBatch {
    pub(crate) fn view(&self) -> Failures {
        Failures {
            inputs: self.record.opts.inputs.clone(),
            items: self.items.clone(),
        }
    }
}

#[test]
fn only_output_jobs_reveal_a_folder_when_requested() {
    let mut job = crate::tasks::tests::extraction(vec!["a.zip".into()], "dest".into());
    for mode in [Mode::Extract, Mode::Compress, Mode::Verify] {
        job.opts.mode = mode;
        job.open_after = false;
        assert!(!job.should_reveal_output());
        job.open_after = true;
        assert_eq!(job.should_reveal_output(), mode != Mode::Verify);
    }
}

#[test]
fn queue_intents_bind_to_identity_and_expire_when_removed() {
    let mut queue = Queue::default();
    for name in ["a.zip", "b.zip"] {
        queue.waiting.push_back(crate::tasks::tests::extraction(
            vec![name.into()],
            "dest".into(),
        ));
    }
    let first = queue.waiting[0].id;
    let second = queue.waiting[1].id;
    queue.submit(QueueIntent::Hold(true));
    queue.submit(QueueIntent::Shift(first, 1));
    assert_eq!(queue.waiting[0].id, second);
    queue.submit(QueueIntent::Remove(first));
    queue.submit(QueueIntent::Remove(first));
    queue.submit(QueueIntent::Shift(first, -1));
    assert_eq!(queue.waiting[0].id, second);
    assert!(queue.hold);
    queue.submit(QueueIntent::Remove(second));
    assert!(!queue.hold);
    queue.submit(QueueIntent::Hold(true));
    assert!(!queue.hold);
}
