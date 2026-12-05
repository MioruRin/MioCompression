//! 引擎层：任务编排、进度上报、线程池管理。

pub mod algo;
pub mod archive;
pub mod csa;
pub mod rar;
pub mod selftest;
pub mod sys;

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use algo::Algo;

// ---------------------------------------------------------------------------
// 进度
// ---------------------------------------------------------------------------

pub struct Progress {
    total: AtomicU64,
    done: AtomicU64,
    cancel: AtomicBool,
    phase: Mutex<String>,
    started: Mutex<Option<Instant>>,
    files_done: AtomicUsize,
    files_total: AtomicUsize,
    /// 逐文件状态行。任务窗口直接读这一份，不再自己猜「现在在做什么」。
    /// 只保留最近 [`ROW_CAP`] 行：几万个文件的任务里，用户真正看得上的是尾部。
    rows: Mutex<std::collections::VecDeque<Row>>,
    /// 行列表的版本号：变了才需要重新拷贝快照，省掉每帧克隆。
    row_ver: AtomicU64,
    /// 下一个可用的行 id（行被淘汰后 id 不复用，索引不会指错）
    row_seq: AtomicU64,
    /// 当前正在处理的文件（单文件进度用）
    cur: Mutex<Option<(String, u64, u64)>>,
}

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
    pub fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Skipped | Self::Failed)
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

impl Progress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            total: AtomicU64::new(0),
            done: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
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
    #[allow(dead_code)] // 进度查询 API，供后续任务详情面板使用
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
}

// ---------------------------------------------------------------------------
// 平台无关的「按偏移写入」
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn write_at(f: &fs::File, buf: &[u8], off: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut written = 0usize;
    while written < buf.len() {
        let n = f.seek_write(&buf[written..], off + written as u64)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "写入 0 字节",
            ));
        }
        written += n;
    }
    Ok(())
}

#[cfg(unix)]
pub fn write_at(f: &fs::File, buf: &[u8], off: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    let mut written = 0usize;
    while written < buf.len() {
        let n = f.write_at(&buf[written..], off + written as u64)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "写入 0 字节",
            ));
        }
        written += n;
    }
    Ok(())
}

static CUR_THREADS: AtomicUsize = AtomicUsize::new(1);

pub fn current_threads() -> usize {
    CUR_THREADS.load(Ordering::Relaxed).max(1)
}

// ---------------------------------------------------------------------------
// 任务
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Compress,
    Extract,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Csa,
    Zip,
    Tar,
    Raw,
}

impl Format {
    #[allow(dead_code)] // 格式显示名，供后续导出/日志使用
    pub fn label(self) -> &'static str {
        match self {
            Format::Csa => "MioCompression .csa",
            Format::Zip => "ZIP",
            Format::Tar => "TAR 归档",
            Format::Raw => "单文件流",
        }
    }
    /// 该格式最终落盘的扩展名（csa/zip 固定，tar/raw 由算法决定）
    pub fn ext(self, algo: Algo) -> String {
        match self {
            Format::Csa => "csa".into(),
            Format::Zip => "zip".into(),
            Format::Tar => match algo.stream_ext() {
                "" => "tar".into(),
                e => format!("tar.{e}"),
            },
            Format::Raw => algo.ext().into(),
        }
    }
}

#[derive(Clone)]
pub struct JobOptions {
    pub mode: Mode,
    pub format: Format,
    pub algo: Algo,
    pub level: i32,
    pub block_mb: u32,
    pub threads: usize,
    pub verify: bool,
    pub inputs: Vec<PathBuf>,
    pub out_dir: PathBuf,
    pub password: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct Summary {
    pub in_bytes: u64,
    pub out_bytes: u64,
    pub files: usize,
    pub seconds: f64,
    /// 任务结束时记录的输出目录。
    ///
    /// 「打开输出目录」用它而不是让前端重新算：前端重算会读到用户任务期间改过的
    /// 输出路径设置，打开的就不是刚才落盘的位置。
    pub dest: std::path::PathBuf,
    /// 解压时每个包的顶级目录，与输入包一一对应（见 `archive::top_dir`）；
    /// 压缩时为空。单个包解压完「打开文件夹」进这里，多个包则退回 `dest`。
    pub tops: Vec<std::path::PathBuf>,
}

#[derive(Debug)]
pub enum Event {
    Log(String),
    Finished(Result<Summary, String>),
}

// ---------------------------------------------------------------------------
// 同名冲突：后台线程 ↔ 界面的询问闸门
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConflictAct {
    Overwrite,
    Skip,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct ConflictReq {
    /// 撞名的那个目标路径
    pub path: PathBuf,
    /// true = 压缩输出文件；false = 解压出来的文件（界面据此换措辞）
    pub compress: bool,
}

struct ConflictInner {
    req: Option<ConflictReq>,
    ans: Option<(ConflictAct, bool)>,
    remembered: Option<ConflictAct>,
}

/// 后台线程撞到同名文件时在这里排队，界面每帧取一次请求并回传决定。
///
/// 不用「先跳过再补写」那种无状态方案：用户要的是**当场决定**，
/// 而且「剩余文件同样处理」必须让后续文件不再打断。
pub struct Conflicts {
    inner: Mutex<ConflictInner>,
    cv: Condvar,
}

impl Conflicts {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(ConflictInner {
                req: None,
                ans: None,
                remembered: None,
            }),
            cv: Condvar::new(),
        })
    }

    /// 后台线程调用：登记请求并阻塞，直到界面给出决定（或任务被取消）。
    pub fn ask(&self, req: ConflictReq, prog: &Progress) -> ConflictAct {
        let mut g = self.inner.lock().unwrap();
        if let Some(a) = g.remembered {
            return a;
        }
        let prev = prog.phase();
        prog.set_phase("等待确认同名文件…");
        g.req = Some(req);
        self.cv.notify_all();

        let mut act = ConflictAct::Cancel;
        loop {
            if let Some((a, all)) = g.ans.take() {
                if all {
                    g.remembered = Some(a);
                }
                act = a;
                break;
            }
            if prog.cancelled() {
                break;
            }
            // 超时轮询而非无限等待：用户点顶栏「取消」时不用再等一次回传
            let (ng, _) = self.cv.wait_timeout(g, Duration::from_millis(80)).unwrap();
            g = ng;
        }
        g.req = None;
        if !prog.cancelled() {
            prog.set_phase(&prev);
        }
        act
    }

    /// 界面每帧调用：取出待处理的冲突（没有则为 None）。
    pub fn take(&self) -> Option<ConflictReq> {
        self.inner.lock().unwrap().req.clone()
    }

    /// 界面回传决定。`apply_all` 为真时本次任务余下的冲突都按同一方式处理。
    pub fn answer(&self, act: ConflictAct, apply_all: bool) {
        let mut g = self.inner.lock().unwrap();
        g.req = None;
        g.ans = Some((act, apply_all));
        self.cv.notify_all();
    }
}

/// 目标文件已存在时问一次：覆盖 → 原路径；跳过 → None；取消 → 中止任务。
pub(crate) fn ask_dst(
    conflicts: &Conflicts,
    prog: &Progress,
    dst: PathBuf,
    compress: bool,
) -> Result<Option<PathBuf>> {
    // 用 symlink_metadata：断链的符号链接也算「已存在」，不能默默跟过去写
    if fs::symlink_metadata(&dst).is_err() {
        return Ok(Some(dst));
    }
    match conflicts.ask(
        ConflictReq {
            path: dst.clone(),
            compress,
        },
        prog,
    ) {
        ConflictAct::Overwrite => Ok(Some(dst)),
        ConflictAct::Skip => Ok(None),
        ConflictAct::Cancel => bail!("已取消"),
    }
}

pub struct Job {
    pub prog: Arc<Progress>,
    pub conflicts: Arc<Conflicts>,
    pub rx: Receiver<Event>,
    #[allow(dead_code)] // 保留句柄以便将来精确 join；当前用 Event::Finished 判定结束
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Job {
    pub fn cancel(&self) {
        self.prog.cancel();
    }
    #[allow(dead_code)] // 与 Event::Finished 并行的完成判定，保留给批处理场景
    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().map(|h| h.is_finished()).unwrap_or(true)
    }
}

fn walk_size(p: &Path) -> u64 {
    if p.is_file() {
        return fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    }
    let mut s = 0;
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            s += walk_size(&e.path());
        }
    }
    s
}

pub fn start(opts: JobOptions) -> Job {
    let prog = Progress::new();
    let conflicts = Conflicts::new();
    let (tx, rx) = channel();
    let p2 = prog.clone();
    let c2 = conflicts.clone();
    let handle = std::thread::Builder::new()
        .name("miocompression-worker".into())
        .spawn(move || {
            let summary = run_job(&opts, &p2, &tx, &c2);
            let _ = tx.send(Event::Finished(match summary {
                Ok(s) => Ok(s),
                Err(e) => Err(format!("{e:#}")),
            }));
        })
        .ok();
    Job {
        prog,
        conflicts,
        rx,
        handle,
    }
}

fn run_job(
    opts: &JobOptions,
    prog: &Arc<Progress>,
    tx: &Sender<Event>,
    conflicts: &Conflicts,
) -> Result<Summary> {
    let t0 = Instant::now();
    if opts.inputs.is_empty() {
        bail!("没有输入文件");
    }
    CUR_THREADS.store(opts.threads.max(1), Ordering::Relaxed);
    fs::create_dir_all(&opts.out_dir)
        .with_context(|| format!("无法创建输出目录 {}", opts.out_dir.display()))?;

    // 统计输入总量（用于进度条）
    let in_total: u64 = opts.inputs.iter().map(|p| walk_size(p)).sum();
    prog.set_total(in_total);
    prog.set_files(0, opts.inputs.len());

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(opts.threads.max(1))
        .thread_name(|i| format!("pf-worker-{i}"))
        .build()
        .context("创建线程池失败")?;

    // 压缩等级只对压缩任务有意义；解压时算法与等级均由归档头部决定，不能校验
    let level = if opts.mode == Mode::Compress {
        algo::require_level(opts.algo, opts.level)?
    } else {
        opts.level
    };
    let mut in_bytes = 0u64;
    let mut out_bytes = 0u64;
    let mut files = 0usize;
    // 任务输出目录：压缩和解压都是 opts.out_dir
    let dest = opts.out_dir.clone();
    // 每个解压的包各记一个「完成后要打开的目录」，由 archive::extract 回填
    let mut tops: Vec<std::path::PathBuf> = Vec::new();

    match opts.mode {
        Mode::Compress => {
            let multi = opts.inputs.len() > 1 || opts.inputs[0].is_dir();
            let stem = if multi {
                opts.inputs[0]
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "archive".into())
            } else {
                archive::base_stem(&opts.inputs[0])
            };

            match opts.format {
                Format::Csa => {
                    let name = format!("{stem}.csa");
                    // 先问冲突再动手：跳过时不必白建一遍 tar
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let (src, is_tar, tmp) = if multi {
                            let t = archive::build_tar(&opts.inputs, prog)?;
                            prog.add_total(fs::metadata(&t).map(|m| m.len()).unwrap_or(0));
                            (t.clone(), true, Some(t))
                        } else {
                            (opts.inputs[0].clone(), false, None)
                        };
                        let copt = csa::CsaOptions {
                            algo: opts.algo,
                            level,
                            block_size: (opts.block_mb.max(1) as usize) * 1024 * 1024,
                            threads: opts.threads.max(1),
                            is_tar,
                            hash: opts.verify,
                        };
                        // 单文件直压没有 tar 层，输出这一行得自己登记，
                        // 否则任务窗口在编码阶段会静默几十秒
                        let row = (!is_tar).then(|| {
                            let nm = opts.inputs[0]
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "数据".into());
                            let id = prog.push_row(nm, in_total);
                            prog.touch_row(id);
                            id
                        });
                        let n = csa::compress(&pool, &src, &dst, &copt, prog)?;
                        if let Some(id) = row {
                            prog.set_row(id, RowState::Done, "");
                        }
                        prog.clear_current();
                        out_bytes += n;
                        if let Some(t) = tmp {
                            let _ = fs::remove_file(t);
                        }
                        let _ = tx.send(Event::Log(format!(
                            "✔ {} → {}",
                            opts.inputs[0].display(),
                            dst.file_name().unwrap_or_default().to_string_lossy()
                        )));
                        files += 1;
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{name}")));
                    }
                }
                Format::Zip => {
                    let name = format!("{stem}.zip");
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let n = archive::create_zip(
                            &opts.inputs,
                            &dst,
                            level,
                            prog,
                            // ZIP 是唯一带标准加密的输出格式；其它格式带着密码却悄悄不加密才是事故
                            opts.password.as_deref().filter(|s| !s.is_empty()),
                        )?;
                        out_bytes += n;
                        files += 1;
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{name}")));
                    }
                }
                Format::Tar => {
                    let ext = opts.algo.stream_ext();
                    let name = if ext.is_empty() {
                        format!("{stem}.tar")
                    } else {
                        format!("{stem}.tar.{ext}")
                    };
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let tmp = archive::build_tar(&opts.inputs, prog)?;
                        let tar_len = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
                        prog.add_total(tar_len);
                        let row = prog.push_row(format!("压缩流 → {name}"), tar_len);
                        prog.touch_row(row);
                        let n = archive::compress_stream_to(
                            opts.algo,
                            level,
                            opts.threads,
                            &tmp,
                            &dst,
                            prog,
                        )?;
                        prog.set_row(row, RowState::Done, "");
                        prog.clear_current();
                        out_bytes += n;
                        let _ = fs::remove_file(&tmp);
                        files += 1;
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{name}")));
                    }
                }
                Format::Raw => {
                    // 单文件流：没有归档层，一个输入文件对应一个压缩流。
                    // 文件夹必须先 tar，所以这里直接拒绝，而不是偷偷改成 tar。
                    if multi {
                        bail!("单文件流格式只能压缩单个文件；文件夹或多项输入请选 TAR 归档或 .csa");
                    }
                    let src = &opts.inputs[0];
                    if opts.algo == Algo::Store {
                        bail!("「仅存储」没有压缩流可言；想要不压缩的打包请选 TAR 归档");
                    }
                    let name = format!("{stem}.{}", opts.algo.stream_ext());
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let row = prog.push_row(
                            src.file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "数据".into()),
                            in_total,
                        );
                        prog.touch_row(row);
                        let n = archive::compress_stream_to(
                            opts.algo,
                            level,
                            opts.threads,
                            src,
                            &dst,
                            prog,
                        )?;
                        prog.set_row(row, RowState::Done, "");
                        prog.clear_current();
                        out_bytes += n;
                        files += 1;
                        let _ = tx.send(Event::Log(format!(
                            "✔ {} → {}",
                            src.display(),
                            dst.file_name().unwrap_or_default().to_string_lossy()
                        )));
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{name}")));
                    }
                }
            }
        }
        Mode::Extract => {
            for (i, input) in opts.inputs.iter().enumerate() {
                if prog.cancelled() {
                    bail!("已取消");
                }
                let name = input
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                // 目标目录由 archive::extract 依归档内部结构决定：
                // 已含统一顶级目录则就地展开，否则新建同名子目录。
                // 完成后要打开的目录也由它一并回填，和落盘位置用同一个判定。
                let before = archive::dir_size(&opts.out_dir);
                let mut top = std::path::PathBuf::new();
                let n = archive::extract(
                    &pool,
                    input,
                    &opts.out_dir,
                    prog,
                    opts.password.as_deref().filter(|s| !s.is_empty()),
                    conflicts,
                    &mut top,
                )?;
                tops.push(top);
                // 用目标目录体积差值统计真实解出字节数（各容器内部计数口径不同）
                out_bytes += archive::dir_size(&opts.out_dir).saturating_sub(before);
                files += n;
                prog.set_files(i + 1, opts.inputs.len());
                let _ = tx.send(Event::Log(format!("✔ 解压 {} → {} 个文件", name, n)));
            }
        }
    }

    in_bytes += in_total;
    prog.clear_current();
    prog.finish();
    Ok(Summary {
        in_bytes,
        out_bytes,
        files,
        seconds: t0.elapsed().as_secs_f64(),
        dest,
        tops,
    })
}

#[cfg(test)]
mod conflict_tests {
    use super::*;

    fn temp_target(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mio-conflict-{tag}.txt"));
        fs::write(&p, b"x").unwrap();
        p
    }

    /// 后台阻塞等待、界面回传决定、「剩余同样处理」记住决定——三条都要成立
    #[test]
    fn answer_is_delivered_and_remembered() {
        let gate = Conflicts::new();
        let prog = Progress::new();
        let dst = temp_target("overwrite");
        let g2 = gate.clone();
        let p2 = prog.clone();
        let d2 = dst.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let first = ask_dst(&g2, &p2, d2.clone(), false).unwrap().is_some();
            let second = ask_dst(&g2, &p2, d2, false).unwrap().is_some();
            let _ = tx.send((first, second));
        });

        let mut pending = None;
        for _ in 0..200 {
            pending = gate.take();
            if pending.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let req = pending.expect("后台没有登记冲突请求");
        assert!(!req.compress);
        gate.answer(ConflictAct::Overwrite, true);

        let (first, second) = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("后台没有在收到决定后继续");
        assert!(first && second, "覆盖应当返回原路径，且第二次不再询问");
        let _ = fs::remove_file(dst);
    }

    /// 取消要能让后台立刻返回 Cancel，而不是继续干等
    #[test]
    fn cancel_unblocks_worker() {
        let gate = Conflicts::new();
        let prog = Progress::new();
        let dst = temp_target("cancel");
        let g2 = gate.clone();
        let p2 = prog.clone();
        let d2 = dst.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let act = gate_ask(&g2, &p2, d2);
            let _ = tx.send(act);
        });
        for _ in 0..200 {
            if gate.take().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        gate.answer(ConflictAct::Cancel, false);
        let act = rx.recv_timeout(Duration::from_secs(5)).expect("取消后后台仍卡住");
        assert_eq!(act, ConflictAct::Cancel);
        let _ = fs::remove_file(dst);
    }

    fn gate_ask(g: &Conflicts, p: &Progress, dst: PathBuf) -> ConflictAct {
        match ask_dst(g, p, dst, false) {
            Ok(_) => ConflictAct::Overwrite,
            Err(_) => ConflictAct::Cancel,
        }
    }
}
