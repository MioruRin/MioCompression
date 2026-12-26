//! One serial coordinator per application. Only the credential prompt goes to
//! the controlling client. Observers see redacted tickets, never job options.
use crate::{
    engine::{
        self, ConflictAct, ConflictReq, Conflicts, Event, Fail, Format, Job, Mode, Progress,
        Summary,
    },
    queue::{FailedBatch, Failures, PendingJob, Queue, QueueIntent, Ticket},
    vault::Vault,
};
use std::{
    cell::Cell,
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
#[path = "elevation.rs"]
mod elevation;

use crate::engine::Row;
pub struct JobKey(std::sync::Weak<Progress>);
impl JobKey {
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}
#[derive(Clone)]
pub struct ProgressView(Arc<Progress>);
impl ProgressView {
    pub fn key(&self) -> JobKey {
        JobKey(Arc::downgrade(&self.0))
    }
    pub fn read(progress: Arc<Progress>) -> Self {
        Self(progress)
    }
    pub fn ratio(&self) -> f32 {
        self.0.ratio()
    }
    pub fn elapsed(&self) -> f64 {
        self.0.elapsed()
    }
    pub fn speed(&self) -> f64 {
        self.0.speed()
    }
    pub fn eta(&self) -> Option<f64> {
        self.0.eta()
    }
    pub fn current(&self) -> Option<(String, u64, u64)> {
        self.0.current()
    }
    pub fn files(&self) -> (usize, usize) {
        self.0.files()
    }
    pub fn done(&self) -> u64 {
        self.0.done()
    }
    pub fn total(&self) -> u64 {
        self.0.total()
    }
    pub fn paused(&self) -> bool {
        self.0.paused()
    }
    pub fn phase(&self) -> String {
        self.0.phase()
    }
    pub fn cancelled(&self) -> bool {
        self.0.cancelled()
    }
    pub fn row_ver(&self) -> u64 {
        self.0.row_ver()
    }
    pub fn rows_if_changed(&self, ver: &mut u64) -> Option<Vec<Row>> {
        self.0.rows_if_changed(ver)
    }
}

pub trait Host: Send + Sync + 'static {
    fn is_admin(&self) -> bool;
    fn elevate_process(&self, args: &[String]) -> Result<isize, u32>;
    fn close_process(&self, handle: isize);
    fn process_exited(&self, handle: isize) -> bool;
    fn reveal(&self, path: &Path);
}
#[derive(Clone, Default)]
pub struct Waiting {
    pub waiting: VecDeque<Ticket>,
    pub hold: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Failed,
    Cancelled,
    Rejected,
}
/// A submission only fences input until its own acknowledgement arrives.
/// The worker owns every transition into Running, including after elevation.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Submitted,
    Authorizing,
    Running,
    AwaitingPassword,
}
#[derive(Clone, Default)]
pub struct Snapshot {
    acknowledged: u64,
    pub revision: u64,
    pub run: u64,
    pub current: Option<Ticket>,
    pub queue: Waiting,
    pub needs_password: bool,
    pub progress: Option<ProgressView>,
    pub outcome: Option<Outcome>,
    pub conflict: bool,
    pub failed: Option<Failures>,
}
impl Snapshot {
    pub fn phase(&self) -> Phase {
        if self.needs_password {
            Phase::AwaitingPassword
        } else if self.progress.is_some() {
            Phase::Running
        } else if self.current.is_some() {
            Phase::Authorizing
        } else {
            Phase::Idle
        }
    }
}
#[derive(Clone, Default)]
pub struct Observer(Arc<Mutex<Snapshot>>);
impl Observer {
    pub fn read(&self) -> Snapshot {
        self.0.lock().unwrap().clone()
    }
}
pub struct Started {
    pub run: u64,
    pub current: Ticket,
    pub source: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub progress: ProgressView,
    pub can_pause: bool,
    pub elevated: bool,
}
pub enum Notice {
    State(Snapshot),
    Started(Box<Started>),
    Finished {
        result: Result<Summary, (String, bool)>,
        name: String,
        complete: bool,
        archive: Option<PathBuf>,
    },
    Password {
        wrong: bool,
        name: String,
        password: String,
        note: String,
    },
    Conflict(u64, ConflictReq),
    Answered,
    Saved(String, bool),
    Message(String, bool),
    Rejected(String),
}
enum Request {
    Submit(Box<PendingJob>, bool),
    Retry(u64, Option<usize>),
    Password(u64, Option<(String, Option<String>)>),
}
enum Cmd {
    Request(u64, Request),
    Queue(QueueIntent),
    Block(bool),
    Cancel(u64),
    Pause(u64, bool),
    Answer(u64, ConflictAct, bool),
    Question(u64),
    Done(u64),
    Shutdown,
}
/// The owning client receives decisions and may attach read-only observers.
/// All commands are serialized, even when no subscriber is reading events.
pub struct Tasks {
    submitted: Cell<u64>,
    acknowledged: Cell<u64>,
    confirmed: Cell<Phase>,
    tx: mpsc::Sender<Cmd>,
    events: mpsc::Receiver<Notice>,
    observer: Observer,
    stopped: mpsc::Receiver<()>,
}
impl Tasks {
    pub fn new(host: Arc<dyn Host>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        let (events_tx, events) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        let observer = Observer::default();
        let machine = Machine {
            host,
            wake,
            tx: tx.clone(),
            events: events_tx,
            observer: observer.clone(),
            queue: Queue::default(),
            active: None,
            failed: None,
            prompt: None,
            blocked: false,
            run: 0,
            acknowledged: 0,
            question: 0,
            asking: false,
            outcome: None,
        };
        std::thread::Builder::new()
            .name("mio-task-service".into())
            .spawn(move || {
                machine.serve(rx);
                let _ = stop.send(());
            })
            .expect("cannot start task coordinator");
        Self {
            submitted: Cell::default(),
            acknowledged: Cell::default(),
            confirmed: Cell::default(),
            tx,
            events,
            observer,
            stopped,
        }
    }
    pub fn observe(&self) -> Observer {
        self.observer.clone()
    }
    pub fn next_notice(&self) -> Option<Notice> {
        self.events
            .try_recv()
            .ok()
            .map(|notice| self.deliver(notice))
    }
    fn deliver(&self, notice: Notice) -> Notice {
        match &notice {
            Notice::State(s) => {
                self.acknowledged.set(s.acknowledged);
                self.confirmed.set(s.phase());
            }
            Notice::Started(_) => self.confirmed.set(Phase::Running),
            Notice::Password { .. } => self.confirmed.set(Phase::AwaitingPassword),
            Notice::Finished { .. } if self.confirmed.get() != Phase::AwaitingPassword => {
                self.confirmed.set(Phase::Idle)
            }
            Notice::Rejected(_) => self.confirmed.set(Phase::Idle),
            _ => {}
        }
        notice
    }
    /// State synchronized with the notices already delivered to this client.
    /// A later submission never obscures a running job or an open prompt.
    pub fn phase(&self) -> Phase {
        match self.confirmed.get() {
            Phase::Idle if self.submitted.get() != self.acknowledged.get() => Phase::Submitted,
            phase => phase,
        }
    }
    pub fn running(&self) -> bool {
        self.phase() == Phase::Running
    }
    fn request(&self, request: Request) {
        let id = self.submitted.get().wrapping_add(1);
        if self.tx.send(Cmd::Request(id, request)).is_ok() {
            self.submitted.set(id);
        }
    }
    pub fn submit(&self, record: PendingJob) {
        self.request(Request::Submit(Box::new(record), false))
    }
    /// An explicit verify or selection request must not silently turn into a queued job.
    pub fn start_now(&self, record: PendingJob) {
        self.request(Request::Submit(Box::new(record), true))
    }
    pub fn queue(&self, intent: QueueIntent) {
        self.send(Cmd::Queue(intent))
    }
    pub fn block_queue(&self, block: bool) {
        self.send(Cmd::Block(block))
    }
    pub fn retry(&self, run: u64, index: Option<usize>) {
        self.request(Request::Retry(run, index))
    }
    pub fn password(&self, run: u64, answer: Option<(String, Option<String>)>) {
        self.request(Request::Password(run, answer))
    }
    pub fn cancel(&self, run: u64) {
        self.send(Cmd::Cancel(run))
    }
    pub fn pause(&self, run: u64, value: bool) {
        self.send(Cmd::Pause(run, value))
    }
    pub fn answer(&self, id: u64, act: ConflictAct, all: bool) {
        self.send(Cmd::Answer(id, act, all))
    }
    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub fn shutdown(&self) {
        self.send(Cmd::Shutdown);
        let _ = self.stopped.recv_timeout(Duration::from_millis(850));
    }
}
impl Drop for Tasks {
    fn drop(&mut self) {
        self.send(Cmd::Shutdown);
    }
}
enum Execution {
    Local(Job),
    Remote(elevation::Remote),
}
struct Active {
    record: PendingJob,
    progress: Arc<Progress>,
    execution: Execution,
}
impl Active {
    fn cancel(&self) {
        self.progress.set_phase("正在取消…");
        match &self.execution {
            Execution::Local(j) => j.cancel(),
            Execution::Remote(r) => r.cancel(),
        }
    }
    fn can_pause(&self) -> bool {
        let o = &self.record.opts;
        !self.record.elevated
            && o.mode == Mode::Compress
            && (o.format == Format::Csa || (o.format == Format::Zip && o.password.is_none()))
    }
}
struct Machine {
    host: Arc<dyn Host>,
    wake: Arc<dyn Fn() + Send + Sync>,
    tx: mpsc::Sender<Cmd>,
    events: mpsc::Sender<Notice>,
    observer: Observer,
    queue: Queue,
    active: Option<Active>,
    failed: Option<FailedBatch>,
    prompt: Option<PendingJob>,
    blocked: bool,
    acknowledged: u64,
    run: u64,
    question: u64,
    asking: bool,
    outcome: Option<Outcome>,
}
impl Machine {
    fn notify(&self, n: Notice) {
        if self.events.send(n).is_ok() {
            (self.wake)()
        }
    }
    fn publish(&self) {
        let mut state = self.observer.0.lock().unwrap();
        *state = Snapshot {
            revision: state.revision + 1,
            acknowledged: self.acknowledged,
            run: self.run,
            current: self.active.as_ref().map(|a| a.record.ticket()),
            queue: Waiting {
                waiting: self.queue.waiting.iter().map(PendingJob::ticket).collect(),
                hold: self.queue.hold,
            },
            needs_password: self.prompt.is_some(),
            progress: self
                .active
                .as_ref()
                .filter(|a| !matches!(&a.execution, Execution::Remote(r) if !r.started()))
                .map(|a| ProgressView::read(a.progress.clone())),
            outcome: self.outcome,
            conflict: self.asking,
            failed: self.failed.as_ref().map(FailedBatch::view),
        };
        let snapshot = state.clone();
        drop(state);
        self.notify(Notice::State(snapshot));
    }
    fn remote(&self) -> bool {
        matches!(
            self.active.as_ref().map(|a| &a.execution),
            Some(Execution::Remote(_))
        )
    }
    fn serve(mut self, rx: mpsc::Receiver<Cmd>) {
        loop {
            // Idle and local jobs sleep indefinitely. Only a live child uses file IPC.
            let cmd = if self.remote() {
                match rx.recv_timeout(Duration::from_millis(40)) {
                    Ok(c) => c,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if !self.tick() {
                            continue;
                        }
                        self.advance();
                        continue;
                    }
                    Err(_) => break,
                }
            } else {
                let Ok(c) = rx.recv() else { break };
                c
            };
            match cmd {
                Cmd::Shutdown => break,
                Cmd::Block(v) => self.blocked = v,
                Cmd::Request(id, request) => {
                    self.acknowledged = id;
                    self.request(request);
                }
                Cmd::Queue(op) => self.queue.submit(op),
                Cmd::Pause(id, value) if id == self.run && !self.asking => {
                    if let Some(a) = &self.active {
                        if a.can_pause() && !a.progress.cancelled() {
                            a.progress.set_paused(value)
                        }
                    }
                }
                Cmd::Cancel(id) if id == self.run => {
                    if let Some(a) = &self.active {
                        a.cancel()
                    }
                }
                Cmd::Question(id) if id == self.run && !self.asking => {
                    if let Some(Active {
                        execution: Execution::Local(j),
                        ..
                    }) = &self.active
                    {
                        if let Some(req) = j.conflicts.take() {
                            self.ask(req)
                        }
                    }
                }
                Cmd::Answer(id, act, all) if self.asking && id == self.question => {
                    if let Some(a) = &self.active {
                        match &a.execution {
                            Execution::Local(j) => j.conflicts.answer(act, all),
                            Execution::Remote(r) => {
                                if let Err(e) = r.answer(act, all) {
                                    if act != ConflictAct::Cancel {
                                        self.notify(Notice::Message(
                                            format!("无法提交冲突处理结果，请重试：{e}"),
                                            true,
                                        ));
                                        continue;
                                    }
                                }
                            }
                        }
                        if act == ConflictAct::Cancel {
                            a.cancel()
                        }
                        self.asking = false;
                        self.notify(Notice::Answered);
                    }
                }
                Cmd::Done(id) if id == self.run => {
                    if let Some(Active {
                        execution: Execution::Local(j),
                        ..
                    }) = &self.active
                    {
                        let result =
                            j.rx.try_iter()
                                .find_map(|e| {
                                    if let Event::Finished(r) = e {
                                        Some(r)
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or_else(|| Err(Fail::Other("任务执行线程意外退出".into())));
                        self.finish(result);
                    }
                }
                _ => continue,
            }
            self.advance()
        }
        if let Some(a) = &self.active {
            a.cancel();
            let since = std::time::Instant::now();
            while since.elapsed() < Duration::from_millis(800) {
                match &a.execution {
                    Execution::Local(j) if j.is_finished() => break,
                    Execution::Remote(r) if !r.started() || r.exited() => break,
                    _ => std::thread::sleep(Duration::from_millis(15)),
                }
            }
        }
        if self.active.take().is_some()
            || self.prompt.take().is_some()
            || !self.queue.waiting.is_empty()
        {
            let mut last = self.observer.0.lock().unwrap();
            *last = Snapshot {
                revision: last.revision + 1,
                run: self.run,
                outcome: Some(Outcome::Cancelled),
                ..Default::default()
            };
        }
    }
    // Always fall through to advance/publish, even for stale or refused requests.
    fn request(&mut self, request: Request) {
        match request {
            Request::Submit(r, immediate) => {
                let busy = self.active.is_some() || self.prompt.is_some() || self.blocked;
                if immediate {
                    if !busy {
                        self.failed = None;
                        self.start(*r)
                    }
                } else {
                    if !busy && self.queue.waiting.is_empty() {
                        self.queue.hold = false
                    }
                    self.queue.waiting.push_back(*r);
                    if busy || self.queue.waiting.len() > 1 || self.queue.hold {
                        self.notify(Notice::Message(
                            format!("已加入队列，等待中 {} 项", self.queue.waiting.len()),
                            false,
                        ));
                    }
                }
            }
            Request::Password(id, answer) if self.run == id => {
                if let (Some(mut r), Some((pw, note))) = (self.prompt.take(), answer) {
                    r.save_note = note;
                    self.start(r.with_password(pw))
                }
            }
            Request::Retry(id, index)
                if id == self.run && self.active.is_none() && self.prompt.is_none() =>
            {
                if let Some(batch) = &self.failed {
                    if let Some(r) = batch.retry(index) {
                        if let Some(wrong) = batch.password_request(index) {
                            self.prompt(r, wrong)
                        } else {
                            self.start(r)
                        }
                    }
                }
            }
            _ => {}
        }
    }
    fn advance(&mut self) {
        while let Some(mut r) = self
            .queue
            .next(self.active.is_some() || self.blocked || self.prompt.is_some())
        {
            self.failed = None;
            if r.opts.mode == Mode::Extract && r.opts.inputs.len() == 1 {
                let p = &r.opts.inputs[0];
                if !engine::archive::sniff(p)
                    .is_ok_and(|d| d.container != engine::archive::Container::Unknown)
                {
                    self.outcome = Some(Outcome::Rejected);
                    self.notify(Notice::Rejected(format!(
                        "「{}」不是压缩包；要压缩它请切到压缩页",
                        r.name
                    )));
                    if !self.queue.waiting.is_empty() {
                        self.queue.hold = true
                    }
                    continue;
                }
            }
            r.elevated = self.needs_admin(&r);
            self.start(r);
        }
        self.publish();
    }
    fn needs_admin(&self, r: &PendingJob) -> bool {
        r.opts.entries.is_none()
            && r.opts.mode != Mode::Verify
            && !self.host.is_admin()
            && elevation::out_needs_admin(r)
    }
    fn start(&mut self, r: PendingJob) {
        self.outcome = None;
        self.run += 1;
        let run = self.run;
        let (execution, progress) = if r.elevated {
            match elevation::Remote::request(self.host.clone(), &r) {
                Ok(remote) => {
                    self.notify(Notice::Message("正在请求管理员权限…".into(), false));
                    (Execution::Remote(remote), Progress::new())
                }
                Err(e) => {
                    self.queue.hold = true;
                    self.outcome = Some(Outcome::Rejected);
                    self.notify(Notice::Rejected(e));
                    return;
                }
            }
        } else {
            let gate = Conflicts::routed(r.route);
            gate.set_policy(r.policy);
            let tx = self.tx.clone();
            gate.on_request(move || {
                let _ = tx.send(Cmd::Question(run));
            });
            let tx = self.tx.clone();
            let job = engine::job::start_notified(r.opts.clone(), gate, move || {
                let _ = tx.send(Cmd::Done(run));
            });
            let progress = job.prog.clone();
            (Execution::Local(job), progress)
        };
        self.active = Some(Active {
            record: r,
            progress,
            execution,
        });
        if !self.remote() {
            self.started()
        }
    }
    fn started(&self) {
        let a = self.active.as_ref().unwrap();
        let r = &a.record;
        self.notify(Notice::Started(Box::new(Started {
            run: self.run,
            current: r.ticket(),
            source: r.opts.inputs.first().cloned(),
            output: r.opts.out_name.as_ref().map(|n| r.opts.out_dir.join(n)),
            progress: ProgressView::read(a.progress.clone()),
            can_pause: a.can_pause(),
            elevated: r.elevated,
        })));
    }
    fn ask(&mut self, q: ConflictReq) {
        self.question += 1;
        self.asking = true;
        self.notify(Notice::Conflict(self.question, q));
    }
    fn tick(&mut self) -> bool {
        let Some(Active {
            execution: Execution::Remote(r),
            progress,
            ..
        }) = &mut self.active
        else {
            return false;
        };
        let waiting = !r.started();
        let result = r.tick(progress);
        let started = r.started();
        let q = (started && !self.asking && result.is_none())
            .then(|| r.question())
            .flatten();
        if waiting && started {
            self.started()
        }
        if let Some(result) = result {
            if !started {
                self.active = None;
                self.queue.hold = true;
                if let Err(e) = result {
                    self.outcome = Some(Outcome::Rejected);
                    self.notify(Notice::Rejected(e.to_string()))
                }
            } else {
                self.finish(result)
            }
            return true;
        }
        if let Some(q) = q {
            self.ask(q);
            return true;
        }
        waiting && started
    }
    fn prompt(&mut self, r: PendingJob, wrong: bool) {
        let source = r.opts.inputs.first();
        let attempted = r.opts.password.as_deref().unwrap_or_default();
        let vault = Vault::load();
        let password = source
            .and_then(|p| vault.matching_archive(p))
            .filter(|e| e.password != attempted)
            .map(|e| e.password.clone())
            .unwrap_or_else(|| attempted.to_owned());
        let note = source
            .map(|p| engine::archive::base_stem(p))
            .unwrap_or_default();
        self.notify(Notice::Password {
            wrong,
            name: r.name.clone(),
            password,
            note,
        });
        self.prompt = Some(r);
    }
    fn finish(&mut self, result: Result<Summary, Fail>) {
        let Some(a) = self.active.take() else { return };
        self.asking = false;
        let mut r = a.record;
        let name = r.name.clone();
        let mut archive = None;
        let result = match result {
            Ok(s) => {
                if let Some(batch) = &mut self.failed {
                    batch.resolve(&r.opts.inputs);
                    if batch.items.is_empty() {
                        self.failed = None;
                    }
                }
                archive = if r.opts.mode == Mode::Compress {
                    r.opts
                        .out_name
                        .as_ref()
                        .map(|n| r.opts.out_dir.join(n))
                        .filter(|p| p.is_file())
                } else {
                    r.opts.inputs.first().filter(|p| p.exists()).cloned()
                };
                if r.should_reveal_output() && self.failed.is_none() {
                    let target = output_folder(&s).unwrap_or_else(|| r.opts.out_dir.clone());
                    let host = self.host.clone();
                    std::thread::spawn(move || host.reveal(&target));
                }
                Ok(s)
            }
            Err(fail) => {
                if matches!(fail, Fail::AccessDenied(_)) && !r.elevated && self.needs_admin(&r) {
                    r.elevated = true;
                    self.start(r);
                    return;
                }
                if !self.queue.waiting.is_empty() {
                    self.queue.hold = true
                }
                let cancelled = fail.is_cancel();
                let msg = if let Fail::Batch(items) = &fail {
                    let total = r.opts.inputs.len();
                    let items: Vec<_> = items
                        .iter()
                        .filter(|(index, _)| *index < total)
                        .cloned()
                        .collect();
                    let count = items.len();
                    self.failed = Some(FailedBatch {
                        record: r.clone(),
                        items,
                    });
                    format!(
                        "共 {total} 个归档，成功 {} 个，未解压 {count} 个",
                        total.saturating_sub(count)
                    )
                } else {
                    if let Some(batch) = &mut self.failed {
                        if !cancelled && r.opts.inputs.len() == 1 {
                            for (i, reason) in &mut batch.items {
                                if batch.record.opts.inputs[*i] == r.opts.inputs[0] {
                                    *reason = fail.clone()
                                }
                            }
                        }
                    }
                    fail.to_string()
                };
                if r.opts.mode == Mode::Extract {
                    if let Some(wrong) = FailedBatch::password_requirement(&fail) {
                        self.prompt(r.clone(), wrong);
                    }
                }
                Err((
                    if cancelled {
                        "任务已取消，未完成的文件没有写入。".into()
                    } else {
                        msg
                    },
                    !cancelled,
                ))
            }
        };
        self.outcome = Some(match &result {
            Ok(_) if self.failed.is_none() => Outcome::Completed,
            Err((_, false)) => Outcome::Cancelled,
            _ => Outcome::Failed,
        });
        let save = result.is_ok() && r.opts.mode == Mode::Extract;
        self.notify(Notice::Finished {
            result,
            name,
            complete: self.failed.is_none(),
            archive,
        });
        if save {
            if let (Some(saved), Some(pw)) =
                (r.save_note, r.opts.password.filter(|p| !p.is_empty()))
            {
                let note = if saved.trim().is_empty() {
                    r.opts
                        .inputs
                        .first()
                        .and_then(|p| p.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "解压密码".into())
                } else {
                    saved.trim().to_string()
                };
                match Vault::load().remember(&pw, &note) {
                    Ok(new) => self.notify(Notice::Saved(saved, new)),
                    Err(e) => {
                        self.notify(Notice::Message(format!("解压完成，密码未保存：{e}"), true))
                    }
                }
            }
        }
    }
}
pub fn output_folder(s: &Summary) -> Option<PathBuf> {
    if let [top] = s.tops.as_slice() {
        if !top.as_os_str().is_empty() && top.is_dir() {
            return Some(top.clone());
        }
    }
    (!s.dest.as_os_str().is_empty()).then(|| s.dest.clone())
}
pub fn recovery_hint(batch: bool, mode: Mode, msg: &str) -> &'static str {
    if batch {
        "在下方处理失败项，已完成的归档不会重复解压。"
    } else if msg.contains("占用") || msg.contains("正在使用") {
        "请关闭占用该文件的程序后重试。"
    } else if msg.contains("空间不足") {
        "请清理磁盘空间或更换输出位置后重试。"
    } else if mode == Mode::Extract {
        "请检查密码、分卷是否齐全，或尝试校验归档。"
    } else if mode == Mode::Verify {
        "请检查密码和分卷，必要时重新获取归档。"
    } else {
        "请检查源文件是否被占用、输出目录是否可写。"
    }
}

#[cfg(test)]
#[path = "task_tests.rs"]
pub(super) mod tests;
