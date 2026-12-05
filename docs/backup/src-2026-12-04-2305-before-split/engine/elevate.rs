//! 提权解压的进程间协议：作业文件 + 状态文件。
//!
//! 目标目录不可写时（Program Files 等），父进程用 `runas` 起一个**同一个 exe** 的子进程
//! 去做解压，自己保留窗口显示进度。两边靠两个临时文件通信：
//!
//! * **作业文件**（[`JobSpec`]）：父写子读。输入、输出目录、密码都在里面——
//!   `runas` 起的进程不继承父进程环境块，环境变量传不过去；
//!   而密码放进命令行会被任务管理器 / 进程列表看到。
//! * **状态文件**（[`Report`]）：子写父读。子进程每 ~100ms 原子重写一份进度快照，
//!   父进程读出来还原进度条与文件列表；同名冲突经 `.ask` / `.ans` 两个小文件转交；
//!   `.cancel` 文件出现即视为用户点了取消。
//!
//! 文本格式、`\x1f` 分隔（文件名里不会出现这个字符），不引第三方序列化库。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use super::conflicts::{ConflictAct, Conflicts};
use super::error::Fail;
use super::fsutil::write_atomic;
use super::progress::{Progress, Row, RowState, Snapshot};

const SEP: char = '\x1f';

// ---------------------------------------------------------------------------
// 作业文件
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct JobSpec {
    pub inputs: Vec<PathBuf>,
    pub out_dir: PathBuf,
    pub password: Option<String>,
    pub skip: bool,
}

impl JobSpec {
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut s = String::new();
        for i in &self.inputs {
            s.push_str("in"); s.push(SEP); s.push_str(&i.to_string_lossy()); s.push('\n');
        }
        s.push_str("out"); s.push(SEP); s.push_str(&self.out_dir.to_string_lossy()); s.push('\n');
        if let Some(p) = &self.password {
            if !p.trim().is_empty() {
                s.push_str("pw"); s.push(SEP); s.push_str(p); s.push('\n');
            }
        }
        if self.skip {
            s.push_str("skip\n");
        }
        write_atomic(path, s.as_bytes())
    }

    pub fn read(path: &Path) -> std::io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut spec = JobSpec {
            inputs: Vec::new(),
            out_dir: PathBuf::new(),
            password: None,
            skip: false,
        };
        for line in text.lines() {
            match line.split_once(SEP) {
                Some(("in", v)) => spec.inputs.push(PathBuf::from(v)),
                Some(("out", v)) => spec.out_dir = PathBuf::from(v),
                Some(("pw", v)) => spec.password = Some(v.to_string()),
                _ => {
                    if line == "skip" {
                        spec.skip = true;
                    }
                }
            }
        }
        Ok(spec)
    }
}

// ---------------------------------------------------------------------------
// 状态文件
// ---------------------------------------------------------------------------

/// 子进程完成任务后的结语
#[derive(Debug, Clone)]
pub struct Final {
    /// 任务为什么没做完（类型化，不再是字符串）
    pub fail: Option<Fail>,
    /// 输出目录与每个包的顶级目录（成功时有意义）
    pub dest: PathBuf,
    pub tops: Vec<PathBuf>,
}

/// 状态文件的读写句柄。`path` 是主状态文件，`.ask` / `.ans` / `.cancel` 由它派生。
#[derive(Clone)]
pub struct Report {
    path: PathBuf,
}

impl Report {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
    pub fn ask_path(&self) -> PathBuf {
        self.path.with_extension("ask")
    }
    fn ans_path(&self) -> PathBuf {
        self.path.with_extension("ans")
    }
    fn cancel_path(&self) -> PathBuf {
        self.path.with_extension("cancel")
    }

    // ---- 子进程侧 ----

    /// 发布一份进度快照（原子替换）。
    pub fn publish(&self, prog: &Progress) {
        let s = prog.snapshot();
        let mut out = String::with_capacity(64 + s.rows.len() * 48);
        out.push_str(&format!(
            "S{SEP}{}{SEP}{}{SEP}{}{SEP}{}{SEP}{}{SEP}{}\n",
            s.total, s.done, s.files_done, s.files_total, s.elapsed_ms, s.phase
        ));
        if let Some((name, start, size)) = &s.cur {
            out.push_str(&format!("C{SEP}{start}{SEP}{size}{SEP}{name}\n"));
        }
        for r in &s.rows {
            out.push_str(&format!(
                "R{SEP}{}{SEP}{}{SEP}{}{SEP}{}{SEP}{}\n",
                r.id,
                r.state.code(),
                r.size,
                r.name,
                r.note
            ));
        }
        let _ = write_atomic(&self.path, out.as_bytes());
    }

    /// 写结语并停止发布
    pub fn finish(&self, fin: &Final) {
        let mut tops = String::new();
        for t in &fin.tops {
            tops.push(SEP);
            tops.push_str(&t.to_string_lossy());
        }
        // 结语行：F  失败编码（无失败为 0）  目标目录  失败明细（路径 / 说明）  顶级目录…
        let line = format!(
            "F{SEP}{}{SEP}{}{SEP}{}{}\n",
            fin.fail.as_ref().map(|f| f.code()).unwrap_or("0"),
            fin.dest.to_string_lossy(),
            fin.fail.as_ref().map(|f| detail_of(f)).unwrap_or_default(),
            tops
        );
        let _ = write_atomic(&self.path, line.as_bytes());
    }

    /// 登记一条冲突请求，等父进程回答。`None` = 任务被取消。
    pub fn ask(&self, id: u64, path: &Path, compress: bool, prog: &Progress) -> Option<(ConflictAct, bool)> {
        let _ = write_atomic(
            &self.ask_path(),
            format!("{id}{SEP}{}{SEP}{}", compress as u8, path.to_string_lossy()).as_bytes(),
        );
        let ans = self.ans_path();
        loop {
            if let Ok(s) = fs::read_to_string(&ans) {
                if let Some((i, a, all)) = parse_ans(&s) {
                    if i == id {
                        let _ = fs::remove_file(&ans);
                        return Some((a, all != 0));
                    }
                }
            }
            if prog.cancelled() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    /// 父进程是否要求取消
    pub fn cancelled(&self) -> bool {
        self.cancel_path().exists()
    }

    // ---- 父进程侧 ----

    /// 读最新快照。`Ok(None)` = 文件还没写出来；结语行已出现时返回 `Err(fin)`。
    pub fn read(&self) -> std::result::Result<Option<Snapshot>, Final> {
        let text = fs::read_to_string(&self.path).unwrap_or_default();
        let mut snap = Snapshot::default();
        let mut any = false;
        for line in text.lines() {
            let f: Vec<&str> = line.split(SEP).collect();
            match f.first().copied() {
                Some("F") => {
                    let mut tops = Vec::new();
                    for t in f.iter().skip(4) {
                        if !t.is_empty() {
                            tops.push(PathBuf::from(t));
                        }
                    }
                    let fail = match f.get(1).copied() {
                        Some(c) if c != "0" => {
                            Some(Fail::from_code(c, f.get(3).copied().unwrap_or("")))
                        }
                        _ => None,
                    };
                    return Err(Final {
                        fail,
                        dest: f.get(2).map(PathBuf::from).unwrap_or_default(),
                        tops,
                    });
                }
                Some("S") => {
                    any = true;
                    if f.len() >= 7 {
                        let num = |i: usize| -> u64 { f[i].parse().unwrap_or(0) };
                        snap.total = num(1);
                        snap.done = num(2);
                        snap.files_done = num(3) as usize;
                        snap.files_total = num(4) as usize;
                        snap.elapsed_ms = num(5);
                        snap.phase = f[6].to_string();
                    }
                }
                Some("C") if f.len() >= 4 => {
                    snap.cur = Some((f[3].to_string(), f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0)));
                }
                Some("R") if f.len() >= 6 => {
                    snap.rows.push(Row {
                        id: f[1].parse().unwrap_or(0),
                        state: RowState::from_code(f[2].parse().unwrap_or(0)),
                        size: f[3].parse().unwrap_or(0),
                        name: f[4].to_string(),
                        note: f[5].to_string(),
                    });
                }
                _ => {}
            }
        }
        Ok(any.then_some(snap))
    }

    /// 父进程读子进程挂起的冲突请求：`(id, 路径, 是否压缩输出)`
    pub fn take_ask(&self) -> Option<(u64, PathBuf, bool)> {
        let s = fs::read_to_string(self.ask_path()).ok()?;
        let f: Vec<&str> = s.trim_end().split(SEP).collect();
        if f.len() < 3 {
            return None;
        }
        Some((f[0].parse().ok()?, PathBuf::from(f[2]), f[1] == "1"))
    }

    /// 父进程回传决定
    pub fn answer(&self, id: u64, act: ConflictAct, all: bool) {
        let a = match act {
            ConflictAct::Overwrite => 0,
            ConflictAct::Skip => 1,
            ConflictAct::Cancel => 2,
        };
        let _ = write_atomic(&self.ans_path(), format!("{id}{SEP}{a}{SEP}{}", all as u8).as_bytes());
    }

    /// 父进程要求取消
    pub fn cancel(&self) {
        let _ = fs::File::create(self.cancel_path());
    }

    /// 清掉全部协议文件
    pub fn cleanup(&self) {
        for p in [&self.path, &self.ask_path(), &self.ans_path(), &self.cancel_path()] {
            let _ = fs::remove_file(p);
        }
    }
}

fn parse_ans(s: &str) -> Option<(u64, ConflictAct, u8)> {
    let f: Vec<&str> = s.trim_end().split(SEP).collect();
    let id = f.first()?.parse().ok()?;
    let act = match f.get(1)?.parse::<u8>().ok()? {
        0 => ConflictAct::Overwrite,
        1 => ConflictAct::Skip,
        _ => ConflictAct::Cancel,
    };
    let all = f.get(2)?.parse().ok()?;
    Some((id, act, all))
}

// ---------------------------------------------------------------------------
// 子进程：按作业文件跑完一个解压任务
// ---------------------------------------------------------------------------

/// 命令行入口 `--extract-job <作业文件> --report <状态文件>` 走这里：
/// 没有界面，进度全部写进状态文件，同名冲突转交父进程决定。
pub fn run_job_file(job_path: &Path, report_path: &Path) -> bool {
    let report = Report::new(report_path.to_path_buf());
    let spec = match JobSpec::read(job_path) {
        Ok(s) => s,
        Err(e) => {
            report.finish(&Final {
                fail: Some(Fail::Other(format!("读取作业文件失败：{e}"))),
                dest: PathBuf::new(),
                tops: Vec::new(),
            });
            return false;
        }
    };
    // 作业文件里有密码：子进程读完立刻删，别在临时目录里过夜
    let _ = fs::remove_file(job_path);
    let dest = spec.out_dir.clone();

    // 冲突转交父进程：工作线程在钩子里阻塞等答复。
    // 进度句柄由 start_with 创建，这里用 OnceLock 事后塞进去给钩子用。
    let conflicts = Conflicts::new();
    let prog_slot: Arc<OnceLock<Arc<Progress>>> = Arc::new(OnceLock::new());
    {
        let rep = report.clone();
        let slot = prog_slot.clone();
        let next = Arc::new(AtomicU64::new(1));
        conflicts.set_hook(Some(Arc::new(move |req| {
            let id = next.fetch_add(1, Ordering::Relaxed);
            let prog = slot.get().cloned().unwrap_or_else(Progress::new);
            rep.ask(id, &req.path, req.compress, &prog)
        })));
    }

    let job = super::start_with(opts_of(&spec), conflicts);
    let prog = job.prog.clone();
    let _ = prog_slot.set(prog.clone());

    // 发布线程：每 ~100ms 刷一次状态文件，顺带看父进程有没有要求取消
    let stop = Arc::new(AtomicBool::new(false));
    let publisher = {
        let stop = stop.clone();
        let rep = report.clone();
        let prog = prog.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                rep.publish(&prog);
                if rep.cancelled() {
                    prog.cancel();
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        })
    };

    let result = loop {
        match job.rx.recv_timeout(Duration::from_millis(100)) {
            Ok(super::Event::Log(_)) => {}
            Ok(super::Event::Finished(r)) => break r,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break Err(super::Fail::Cancelled),
        }
    };
    stop.store(true, Ordering::Relaxed);
    let _ = publisher.join();
    let ok = result.is_ok();
    report.finish(&Final {
        fail: result.as_ref().err().cloned(),
        dest: result.as_ref().map(|s| s.dest.clone()).unwrap_or(dest),
        tops: result.as_ref().map(|s| s.tops.clone()).unwrap_or_default(),
    });
    ok
}

/// 结语行里随失败编码一起传的明细：AccessDenied 传路径，Other 传说明。
fn detail_of(fail: &Fail) -> String {
    match fail {
        Fail::AccessDenied(p) => p.clone(),
        Fail::Other(m) => m.clone(),
        _ => String::new(),
    }
}

fn opts_of(spec: &JobSpec) -> super::JobOptions {
    use super::{algo::Algo, Format, Mode};
    super::JobOptions {
        mode: Mode::Extract,
        format: Format::Csa,
        algo: Algo::Zstd,
        level: 0,
        block_mb: 4,
        threads: super::sys::recommended_threads().max(1),
        verify: true,
        inputs: spec.inputs.clone(),
        out_dir: spec.out_dir.clone(),
        password: spec.password.clone(),
    }
}
