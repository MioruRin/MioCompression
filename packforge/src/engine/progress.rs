//! 进度上报：后台线程写，界面线程读。
//!
//! 全部是原子计数 + 两把短锁，读写都不阻塞；
//! 逐文件状态行只保留最近 [`ROW_CAP`] 行，并带版本号供界面按需拷贝。

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 单行的处理状态。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowState {
    /// 已排进队列，尚未开始
    Queued,
    /// 正在读写
    Active,
    Done,
    /// 因同名跳过（不算失败，但要能看见）
    Skipped,
    Failed,
}

impl RowState {
    pub fn code(self) -> u8 {
        match self {
            Self::Queued => 0,
            Self::Active => 1,
            Self::Done => 2,
            Self::Skipped => 3,
            Self::Failed => 4,
        }
    }
    pub fn from_code(c: u8) -> Self {
        match c {
            1 => Self::Active,
            2 => Self::Done,
            3 => Self::Skipped,
            4 => Self::Failed,
            _ => Self::Queued,
        }
    }
}

/// 任务窗口里的一行：一个文件。
#[derive(Clone, Debug)]
pub struct Row {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub state: RowState,
    /// 失败原因 / 跳过原因，正常时为空
    pub note: String,
}

/// 行列表上限。超过就从头淘汰，界面永远看得到最新进度。
pub const ROW_CAP: usize = 600;

pub struct Progress {
    total: AtomicU64,
    done: AtomicU64,
    cancel: AtomicBool,
    paused: Mutex<bool>,
    resume: std::sync::Condvar,
    phase: Mutex<String>,
    started: Mutex<Option<Instant>>,
    files_done: AtomicUsize,
    files_total: AtomicUsize,
    rows: Mutex<std::collections::VecDeque<Row>>,
    /// 行列表的版本号：变了才需要重新拷贝快照，省掉每帧克隆。
    row_ver: AtomicU64,
    /// 下一个可用的行 id（行被淘汰后 id 不复用，索引不会指错）
    row_seq: AtomicU64,
    /// 当前正在处理的文件（单文件进度用）
    cur: Mutex<Option<(String, u64, u64)>>,
}

impl Progress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            total: AtomicU64::new(0),
            done: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            paused: Mutex::new(false),
            resume: std::sync::Condvar::new(),
            phase: Mutex::new(String::from("准备中…")),
            started: Mutex::new(Some(Instant::now())),
            files_done: AtomicUsize::new(0),
            files_total: AtomicUsize::new(0),
            rows: Mutex::new(std::collections::VecDeque::new()),
            row_ver: AtomicU64::new(0),
            row_seq: AtomicU64::new(0),
            cur: Mutex::new(None),
        })
    }
    pub fn set_total(&self, v: u64) {
        self.total.store(v, Ordering::Relaxed);
    }
    /// 只调高总量，绝不调低。解压时真实体积往往要边干边才知道，
    /// 用「至少这么多」把估算逐步修正过来，进度条才不会提前满格。
    pub fn set_total_floor(&self, v: u64) {
        self.total.fetch_max(v, Ordering::Relaxed);
    }
    /// 收尾：让进度条正好停在 100%，而不是停在估算值与实际值的差值上。
    pub fn finish(&self) {
        let d = self.done();
        if d > 0 {
            self.total.fetch_max(d, Ordering::Relaxed);
        }
    }
    pub fn add_total(&self, v: u64) {
        self.total.fetch_add(v, Ordering::Relaxed);
    }
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }
    pub fn add_done(&self, v: u64) {
        self.done.fetch_add(v, Ordering::Relaxed);
    }
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }
    pub fn ratio(&self) -> f32 {
        let t = self.total();
        if t == 0 {
            return 0.0;
        }
        (self.done() as f32 / t as f32).clamp(0.0, 1.0)
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.set_paused(false);
    }
    pub fn paused(&self) -> bool {
        *self.paused.lock().unwrap()
    }
    pub fn set_paused(&self, value: bool) {
        let mut paused = self.paused.lock().unwrap();
        *paused = value && !self.cancelled();
        if !*paused {
            self.resume.notify_all();
        }
    }
    pub(super) fn checkpoint(&self) {
        let mut paused = self.paused.lock().unwrap();
        while *paused && !self.cancelled() {
            paused = self.resume.wait(paused).unwrap();
        }
    }
    pub fn set_phase(&self, s: &str) {
        *self.phase.lock().unwrap() = s.to_string();
    }
    pub fn phase(&self) -> String {
        self.phase.lock().unwrap().clone()
    }
    pub fn elapsed(&self) -> f64 {
        self.started
            .lock()
            .unwrap()
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0)
    }
    /// 字节/秒
    pub fn speed(&self) -> f64 {
        let e = self.elapsed();
        if e <= 0.05 {
            return 0.0;
        }
        self.done() as f64 / e
    }
    pub fn eta(&self) -> Option<f64> {
        let sp = self.speed();
        if sp <= 1.0 {
            return None;
        }
        let remain = self.total().saturating_sub(self.done());
        Some(remain as f64 / sp)
    }
    pub fn set_files(&self, done: usize, total: usize) {
        self.files_done.store(done, Ordering::Relaxed);
        self.files_total.store(total, Ordering::Relaxed);
    }
    pub fn files(&self) -> (usize, usize) {
        (
            self.files_done.load(Ordering::Relaxed),
            self.files_total.load(Ordering::Relaxed),
        )
    }

    // -- 逐文件状态行 ------------------------------------------------------

    /// 登记一个待处理的文件，返回行 id。任务窗口立刻就能看到「排队中」。
    pub fn push_row(&self, name: impl Into<String>, size: u64) -> u64 {
        let id = self.row_seq.fetch_add(1, Ordering::Relaxed);
        let mut rows = self.rows.lock().unwrap();
        while rows.len() >= ROW_CAP {
            rows.pop_front();
        }
        rows.push_back(Row {
            id,
            name: name.into(),
            size,
            state: RowState::Queued,
            note: String::new(),
        });
        self.row_ver.fetch_add(1, Ordering::Relaxed);
        id
    }

    /// 改一行的状态。行已被淘汰时静默忽略——界面少一行不算错。
    pub fn set_row(&self, id: u64, state: RowState, note: &str) {
        let mut rows = self.rows.lock().unwrap();
        // 绝大多数调用针对刚压进去的那几行，从尾部找最快
        if let Some(r) = rows.iter_mut().rev().find(|r| r.id == id) {
            r.state = state;
            r.note = note.to_string();
            self.row_ver.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// 把一行标成「正在处理」，并把它设为当前文件。
    /// 起始字节数记在这里，单文件进度条就能按「本文件已处理多少」算。
    pub fn touch_row(&self, id: u64) {
        let start = self.done();
        let mut cur = None;
        {
            let mut rows = self.rows.lock().unwrap();
            if let Some(r) = rows.iter_mut().rev().find(|r| r.id == id) {
                r.state = RowState::Active;
                cur = Some((r.name.clone(), start, r.size));
            }
        }
        *self.cur.lock().unwrap() = cur;
        self.row_ver.fetch_add(1, Ordering::Relaxed);
    }

    pub fn clear_current(&self) {
        *self.cur.lock().unwrap() = None;
    }

    pub fn current(&self) -> Option<(String, u64, u64)> {
        self.cur.lock().unwrap().clone()
    }

    pub fn row_ver(&self) -> u64 {
        self.row_ver.load(Ordering::Relaxed)
    }

    /// 拷贝一份快照给界面。调用方应按 [`row_ver`] 节流，别每帧都调。
    pub fn rows(&self) -> Vec<Row> {
        self.rows.lock().unwrap().iter().cloned().collect()
    }

    /// 界面每帧调用：行列表自上次之后没变就返回 None，变了才给新快照。
    /// `ver` 由调用方持有，第一次调用应传 0 以强制取一次。
    pub fn rows_if_changed(&self, ver: &mut u64) -> Option<Vec<Row>> {
        let now = self.row_ver();
        if now == *ver {
            return None;
        }
        *ver = now;
        Some(self.rows())
    }

    // -- 跨进程镜像（提权任务时父进程用它还原子进程的进度）-----------------

    /// 导出一份可序列化的快照。
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            total: self.total(),
            done: self.done(),
            phase: self.phase(),
            elapsed_ms: (self.elapsed() * 1000.0) as u64,
            files_done: self.files().0,
            files_total: self.files().1,
            rows: self.rows(),
            cur: self.current(),
        }
    }

    /// 用快照整体覆盖当前状态。
    pub fn restore(&self, s: &Snapshot) {
        self.total.store(s.total, Ordering::Relaxed);
        self.done.store(s.done, Ordering::Relaxed);
        self.set_files(s.files_done, s.files_total);
        *self.phase.lock().unwrap() = s.phase.clone();
        *self.started.lock().unwrap() =
            Some(Instant::now() - Duration::from_millis(s.elapsed_ms.min(1 << 30)));
        {
            let mut rows = self.rows.lock().unwrap();
            *rows = s.rows.iter().cloned().collect();
        }
        *self.cur.lock().unwrap() = s.cur.clone();
        self.row_ver.fetch_add(1, Ordering::Relaxed);
    }
}

/// [`Progress`] 的可序列化镜像，用于在进程间传递进度。
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub total: u64,
    pub done: u64,
    pub phase: String,
    pub elapsed_ms: u64,
    pub files_done: usize,
    pub files_total: usize,
    pub rows: Vec<Row>,
    pub cur: Option<(String, u64, u64)>,
}
#[test]
fn paused_zip_and_csa_resume_and_cancel() {
    use super::{algo::Algo, csa, fsutil::TempFile, zipwrite};
    use std::time::Duration;
    let src = TempFile::new("pause-src");
    std::fs::write(src.path(), vec![4u8; 131072]).unwrap();
    for zip in [true, false] {
        for cancel in [false, true] {
            let p = Progress::new();
            p.set_paused(true);
            let dst = TempFile::new("pause-dst");
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .unwrap();
            std::thread::scope(|scope| {
                let worker = scope.spawn(|| {
                    if zip {
                        zipwrite::write_zip(&pool, &[src.path().into()], dst.path(), 5, &p)
                    } else {
                        csa::compress(
                            &pool,
                            src.path(),
                            dst.path(),
                            &csa::CsaOptions {
                                algo: Algo::Zstd,
                                level: 3,
                                threads: 1,
                                block_size: 65536,
                                is_tar: false,
                                hash: false,
                            },
                            &p,
                        )
                    }
                });
                std::thread::sleep(Duration::from_millis(40));
                assert!(!worker.is_finished());
                if cancel {
                    p.cancel();
                } else {
                    p.set_paused(false);
                }
                assert_eq!(worker.join().unwrap().is_err(), cancel);
            });
        }
    }
}
