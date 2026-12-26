//! 提权任务的进程间协议：作业文件 + 状态文件。
//!
//! 目标目录不可写时（Program Files、公共桌面等），父进程用 `runas` 起一个**同一个 exe** 的
//! 子进程去做这次任务（压缩或解压），自己保留窗口显示进度。两边靠两个临时文件通信：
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
use std::sync::atomic::{AtomicBool, Ordering};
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
    /// 这个提权任务是压缩还是解压。之前这里没有 mode，子进程一律按解压跑，
    /// 于是「压缩失败 → 提权重试」会变成一个解压任务，把普通文件当归档展开。
    pub mode: super::Mode,
    pub format: super::Format,
    pub algo: super::algo::Algo,
    pub level: i32,
    pub block_mb: u32,
    /// 7z / ZIP 分卷大小（MB），0 = 不分卷
    pub sfx_icon: String,
    pub sfx_title: String,
    pub sfx_desktop: bool,
    pub codec: u32,
    pub volume_mb: u32,
    /// 7z 头加密（-hp）
    pub head_encrypt: bool,
    /// 7z 固实（-ms）
    pub solid: bool,
    /// 7z 字典大小（MB，-md）
    pub dict_mb: u32,
    pub threads: usize,
    pub verify: bool,
    /// 输出文件名（整名、已带扩展名）。`None` = 引擎按输入推导（命令行 / 自检）
    pub out_name: Option<String>,
    pub inputs: Vec<PathBuf>,
    pub out_dir: PathBuf,
    pub password: Option<String>,
    pub skip: bool,
    pub route: super::conflicts::Route,
    pub overwrite: bool,
}

impl Default for JobSpec {
    fn default() -> Self {
        Self {
            mode: super::Mode::Extract,
            format: super::Format::Csa,
            algo: super::algo::Algo::Zstd,
            level: 0,
            block_mb: 4,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: super::sys::recommended_threads().max(1),
            verify: true,
            out_name: None,
            inputs: Vec::new(),
            out_dir: PathBuf::new(),
            password: None,
            skip: false,
            route: Default::default(),
            overwrite: false,
        }
    }
}

impl JobSpec {
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut s = String::new();
        let mut line = |k: &str, v: &str| {
            s.push_str(k);
            s.push(SEP);
            s.push_str(v);
            s.push('\n');
        };
        // 旧作业文件没有这些行：读的时候按解压 / CSA / Zstd 兜底，
        // 所以这个格式是向后兼容的，不要求父子进程版本一致。
        line(
            "mode",
            match self.mode {
                super::Mode::Compress => "compress",
                super::Mode::Extract => "extract",
                // 校验是只读任务，不会提权；写出来只为 match 完整
                super::Mode::Verify => "verify",
            },
        );
        line("fmt", self.format.code());
        line("algo", &self.algo.id().to_string());
        line("lvl", &self.level.to_string());
        line("blk", &self.block_mb.to_string());
        line("sfx_icon", &self.sfx_icon);
        line("sfx_title", &self.sfx_title);
        line("sfx_desktop", if self.sfx_desktop { "1" } else { "0" });
        line("codec", &self.codec.to_string());
        line("vol", &self.volume_mb.to_string());
        line("hp", if self.head_encrypt { "1" } else { "0" });
        line("sld", if self.solid { "1" } else { "0" });
        line("dic", &self.dict_mb.to_string());
        line("thr", &self.threads.to_string());
        line("vrf", if self.verify { "1" } else { "0" });
        if let Some(n) = &self.out_name {
            if !n.trim().is_empty() {
                line("name", n);
            }
        }
        for i in &self.inputs {
            line("in", &i.to_string_lossy());
        }
        line("out", &self.out_dir.to_string_lossy());
        line("route", &format!("{:?}", self.route));
        if self.overwrite {
            line("overwrite", "1");
        }
        if let Some(p) = &self.password {
            if !p.is_empty() {
                line("pw", p);
            }
        }
        if self.skip {
            s.push_str("skip\n");
        }
        write_atomic(path, s.as_bytes())
    }

    pub fn read(path: &Path) -> std::io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut spec = JobSpec::default();
        for line in text.lines() {
            match line.split_once(SEP) {
                Some(("mode", v)) => {
                    spec.mode = if v.eq_ignore_ascii_case("compress") {
                        super::Mode::Compress
                    } else {
                        super::Mode::Extract
                    }
                }
                Some(("fmt", v)) => {
                    spec.format = match v {
                        "exe" => super::Format::Sfx,
                        "zip" => super::Format::Zip,
                        "7z" => super::Format::SevenZ,
                        "tar" => super::Format::Tar,
                        "raw" => super::Format::Raw,
                        _ => super::Format::Csa,
                    }
                }
                Some(("algo", v)) => {
                    if let Some(a) = v.parse::<u8>().ok().and_then(super::algo::Algo::from_id) {
                        spec.algo = a;
                    }
                }
                Some(("lvl", v)) => {
                    if let Ok(n) = v.parse() {
                        spec.level = n;
                    }
                }
                Some(("blk", v)) => {
                    if let Ok(n) = v.parse::<u32>() {
                        spec.block_mb = n;
                    }
                }
                Some(("sfx_icon", v)) => spec.sfx_icon = v.to_owned(),
                Some(("sfx_title", v)) => spec.sfx_title = v.to_owned(),
                Some(("sfx_desktop", v)) => spec.sfx_desktop = v == "1",
                Some(("codec", v)) => spec.codec = v.parse().unwrap_or(0),
                Some(("vol", v)) => {
                    if let Ok(n) = v.parse::<u32>() {
                        spec.volume_mb = n;
                    }
                }
                Some(("hp", v)) => spec.head_encrypt = v.trim() == "1",
                Some(("sld", v)) => spec.solid = v.trim() != "0",
                Some(("dic", v)) => {
                    if let Ok(n) = v.parse::<u32>() {
                        spec.dict_mb = n;
                    }
                }
                Some(("thr", v)) => {
                    if let Ok(n) = v.parse::<usize>() {
                        spec.threads = n.max(1);
                    }
                }
                Some(("vrf", v)) => spec.verify = v != "0",
                Some(("name", v)) => spec.out_name = Some(v.to_string()),
                Some(("in", v)) => spec.inputs.push(PathBuf::from(v)),
                Some(("route", v)) => {
                    use super::conflicts::Route;
                    spec.route = match v {
                        "Direct" => Route::Direct,
                        "Folders" => Route::Folders,
                        "Sources" => Route::Sources,
                        "SourceFolders" => Route::SourceFolders,
                        "Smart" => Route::Smart,
                        "SourceSmart" => Route::SourceSmart,
                        _ => Route::Direct,
                    };
                }
                Some(("overwrite", "1")) => spec.overwrite = true,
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
    /// 输入字节、输出字节、文件数与秒数，不能从多阶段任务进度反推。
    pub stats: Option<(u64, u64, usize, f64)>,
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
        let out = encode(&prog.snapshot());
        let _ = write_atomic(&self.path, out.as_bytes());
    }

    /// 写结语并停止发布。结语**带上最后一帧快照**：发布线程 100ms 一轮，
    /// 任务收尾那一瞬间的「已完成」状态十有八九还没写出去；只写结语行的话，
    /// 父进程拿到的永远是中途那一帧（行还在转圈、文件数还是 0）。
    pub fn finish(&self, fin: &Final, prog: Option<&Progress>) {
        let mut tops = String::new();
        for t in &fin.tops {
            tops.push(SEP);
            tops.push_str(&t.to_string_lossy());
        }
        // 结语行：F  失败编码（无失败为 0）  目标目录  失败明细（路径 / 说明）  顶级目录…
        let mut out = format!(
            "F{SEP}{}{SEP}{}{SEP}{}{}\n",
            fin.fail.as_ref().map(|f| f.code()).unwrap_or("0"),
            fin.dest.to_string_lossy(),
            fin.fail.as_ref().map(detail_of).unwrap_or_default(),
            tops
        );
        if let Some((input, output, files, seconds)) = fin.stats {
            out.push_str(&format!(
                "T{SEP}{input}{SEP}{output}{SEP}{files}{SEP}{seconds}\n"
            ));
        }
        if let Some(Fail::Batch(items)) = &fin.fail {
            for (index, cause) in items {
                let detail = detail_of(cause).replace([SEP, '\n', '\r'], " ");
                out.push_str(&format!(
                    "B{SEP}{index}{SEP}{}{SEP}{detail}\n",
                    cause.code()
                ));
            }
        }
        if let Some(p) = prog {
            out.push_str(&encode(&p.snapshot()));
        }
        let _ = write_atomic(&self.path, out.as_bytes());
    }

    /// 登记一条冲突请求，等父进程回答。`None` = 任务被取消。
    pub fn ask(
        &self,
        id: u64,
        path: &Path,
        compress: bool,
        prog: &Progress,
    ) -> Option<(ConflictAct, bool)> {
        let prompt = self.ask_path();
        write_atomic(
            &prompt,
            format!("{id}{SEP}{}{SEP}{}", compress as u8, path.to_string_lossy()).as_bytes(),
        )
        .ok()?;
        // Retire the current prompt on both answer and cancellation.
        struct PendingPrompt(PathBuf);
        impl Drop for PendingPrompt {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _prompt = PendingPrompt(prompt);
        let ans = self.ans_path();
        loop {
            if prog.cancelled() || self.cancelled() {
                return None;
            }
            if let Ok(s) = fs::read_to_string(&ans) {
                if let Some((i, a, all)) = parse_ans(&s) {
                    if i == id {
                        let _ = fs::remove_file(&ans);
                        return Some((a, all != 0));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    /// 父进程是否要求取消
    pub fn cancelled(&self) -> bool {
        self.cancel_path().exists()
    }

    // ---- 父进程侧 ----

    /// 读最新状态：`(快照, 结语)`。
    ///
    /// 两个值同一份文件里：子进程结束时把最后一帧快照写在结语行后面，
    /// 所以**必须先还原快照再收尾**，否则界面停在「进行中」、汇总只有 0 个文件。
    /// 快照在 `Any` 之前从未发布过时为 `None`。
    pub fn read(&self) -> (Option<Snapshot>, Option<Final>) {
        let text = fs::read_to_string(&self.path).unwrap_or_default();
        let mut snap = Snapshot::default();
        let mut any = false;
        let mut fin = None;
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
                    fin = Some(Final {
                        fail,
                        dest: f.get(2).map(PathBuf::from).unwrap_or_default(),
                        tops,
                        stats: None,
                    });
                }
                Some("T") if f.len() == 5 => {
                    if let (Some(end), Ok(input), Ok(output), Ok(files), Ok(seconds)) = (
                        &mut fin,
                        f[1].parse(),
                        f[2].parse(),
                        f[3].parse(),
                        f[4].parse(),
                    ) {
                        end.stats = Some((input, output, files, seconds));
                    }
                }
                Some("B") if f.len() == 4 && f[2] != "B" => {
                    if let (
                        Some(Final {
                            fail: Some(Fail::Batch(items)),
                            ..
                        }),
                        Ok(index),
                    ) = (&mut fin, f[1].parse::<usize>())
                    {
                        items.push((index, Fail::from_code(f[2], f[3])));
                    }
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
                    snap.cur = Some((
                        f[3].to_string(),
                        f[1].parse().unwrap_or(0),
                        f[2].parse().unwrap_or(0),
                    ));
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
        (any.then_some(snap), fin)
    }

    /// 父进程读子进程挂起的冲突请求：`(id, 路径, 是否压缩输出)`
    pub fn next_ask(&self, previous: u64) -> Option<(u64, PathBuf, bool)> {
        let s = fs::read_to_string(self.ask_path()).ok()?;
        let f: Vec<&str> = s.trim_end().split(SEP).collect();
        if f.len() < 3 {
            return None;
        }
        let id = f[0].parse().ok()?;
        (id > previous).then(|| (id, PathBuf::from(f[2]), f[1] == "1"))
    }

    /// 父进程回传决定
    pub fn answer(&self, id: u64, act: ConflictAct, all: bool) -> std::io::Result<()> {
        let a = match act {
            ConflictAct::Overwrite => 0,
            ConflictAct::Skip => 1,
            ConflictAct::Cancel => 2,
        };
        write_atomic(
            &self.ans_path(),
            format!("{id}{SEP}{a}{SEP}{}", all as u8).as_bytes(),
        )
    }

    /// 父进程要求取消
    pub fn cancel(&self) {
        let _ = fs::File::create(self.cancel_path());
    }

    /// 清掉全部协议文件
    pub fn cleanup(&self) {
        for p in [
            &self.path,
            &self.ask_path(),
            &self.ans_path(),
            &self.cancel_path(),
        ] {
            let _ = fs::remove_file(p);
        }
    }
}

/// 快照的文本形式。发布线程和结语共用这一份，避免两处格式漂移。
fn encode(s: &Snapshot) -> String {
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
    out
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
            report.finish(
                &Final {
                    fail: Some(Fail::Other(format!("读取作业文件失败：{e}"))),
                    dest: PathBuf::new(),
                    tops: Vec::new(),
                    stats: None,
                },
                None,
            );
            return false;
        }
    };
    // 作业文件里有密码：子进程读完立刻删，别在临时目录里过夜
    let _ = fs::remove_file(job_path);
    let dest = spec.out_dir.clone();

    // 冲突转交父进程：工作线程在钩子里阻塞等答复。
    // 进度句柄由 start_with 创建，这里用 OnceLock 事后塞进去给钩子用。
    let conflicts = Conflicts::routed(spec.route);
    if spec.skip {
        conflicts.set_policy(Some(ConflictAct::Skip));
    } else if spec.overwrite {
        conflicts.set_policy(Some(ConflictAct::Overwrite));
    }
    let prog_slot: Arc<OnceLock<Arc<Progress>>> = Arc::new(OnceLock::new());
    {
        let rep = report.clone();
        let slot = prog_slot.clone();
        // The two files carry one question at a time, even for parallel jobs.
        // A queued conflict can arrive before Conflicts has recorded "apply to all".
        let channel = std::sync::Mutex::new((0u64, None));
        conflicts.set_hook(Some(Arc::new(move |req| {
            let mut state = channel.lock().ok()?;
            if let Some(act) = state.1 {
                return Some((act, true));
            }
            state.0 += 1;
            let prog = slot.get().cloned().unwrap_or_else(Progress::new);
            let answer = rep.ask(state.0, &req.path, req.compress, &prog);
            if let Some((act, true)) = answer {
                state.1 = Some(act);
            }
            answer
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
    report.finish(
        &Final {
            fail: result.as_ref().err().cloned(),
            stats: result
                .as_ref()
                .ok()
                .map(|s| (s.in_bytes, s.out_bytes, s.files, s.seconds)),
            dest: result.as_ref().map(|s| s.dest.clone()).unwrap_or(dest),
            tops: result.as_ref().map(|s| s.tops.clone()).unwrap_or_default(),
        },
        Some(prog.as_ref()),
    );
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
    super::JobOptions {
        mode: spec.mode,
        format: spec.format,
        algo: spec.algo,
        level: spec.level,
        block_mb: spec.block_mb,
        sfx_icon: spec.sfx_icon.clone(),
        sfx_title: spec.sfx_title.clone(),
        sfx_desktop: spec.sfx_desktop,
        codec: spec.codec,
        volume_mb: spec.volume_mb,
        head_encrypt: spec.head_encrypt,
        solid: spec.solid,
        dict_mb: spec.dict_mb,
        threads: spec.threads.max(1),
        verify: spec.verify,
        inputs: spec.inputs.clone(),
        out_dir: spec.out_dir.clone(),
        // 压缩的整名跟着作业文件过来；解压不需要（落点由包内结构决定）
        out_name: spec.out_name.clone(),
        password: spec.password.clone(),
        entries: None,
    }
}

#[cfg(test)]
mod spec_tests {
    use super::*;
    use crate::engine::algo::Algo;
    use crate::engine::{Format, Mode};

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mio-spec-{tag}-{}.job", std::process::id()));
        let _ = fs::remove_file(&p);
        p
    }

    #[test]
    fn a_conflict_is_not_shown_again_after_answer_or_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let rep = Report::new(dir.path().join("test.state"));
        let target = dir.path().join("new file.txt");
        let prog = Progress::new();
        fs::write(rep.ask_path(), format!("7{SEP}0{SEP}{}", target.display())).unwrap();
        assert!(rep.next_ask(6).is_some());
        assert!(rep.next_ask(7).is_none());
        rep.answer(7, ConflictAct::Skip, true).unwrap();
        assert_eq!(
            rep.ask(7, &target, false, &prog),
            Some((ConflictAct::Skip, true))
        );
        assert!(rep.next_ask(0).is_none());
        rep.cancel();
        assert!(rep.ask(8, &target, false, &prog).is_none());
        assert!(!rep.ask_path().exists());
        let unavailable = Report::new(dir.path().join("file/state"));
        fs::write(dir.path().join("file"), "").unwrap();
        assert!(unavailable.answer(1, ConflictAct::Skip, false).is_err());
        assert!(unavailable.ask(1, &target, false, &prog).is_none());
    }

    #[test]
    fn compress_spec_roundtrip() {
        let p = tmp("compress");
        let spec = JobSpec {
            mode: Mode::Compress,
            format: Format::Zip,
            algo: Algo::Brotli,
            level: 7,
            block_mb: 8,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 50,
            head_encrypt: true,
            solid: false,
            dict_mb: 128,
            threads: 6,
            verify: false,
            out_name: Some("测试 备份.zip".into()),
            inputs: vec![PathBuf::from(r"C:\a\b.txt"), PathBuf::from(r"C:\a\c")],
            out_dir: PathBuf::from(r"C:\out"),
            password: Some(" pw-123 ".into()),
            skip: false,
            route: Default::default(),
            overwrite: false,
        };
        spec.write(&p).unwrap();
        let got = JobSpec::read(&p).unwrap();
        let _ = fs::remove_file(&p);

        assert!(matches!(got.mode, Mode::Compress));
        assert!(matches!(got.format, Format::Zip));
        assert_eq!(got.algo.id(), Algo::Brotli.id());
        assert_eq!((got.level, got.block_mb, got.threads), (7, 8, 6));
        assert_eq!(got.volume_mb, 50);
        assert!(got.head_encrypt);
        assert!(!got.solid);
        assert_eq!(got.dict_mb, 128);
        assert!(!got.verify);
        assert_eq!(got.out_name.as_deref(), Some("测试 备份.zip"));
        assert_eq!(got.inputs.len(), 2);
        assert_eq!(got.out_dir, PathBuf::from(r"C:\out"));
        assert_eq!(got.password.as_deref(), Some(" pw-123 "));

        let opts = opts_of(&got);
        assert!(matches!(opts.mode, Mode::Compress));
        assert!(matches!(opts.format, Format::Zip));
        assert_eq!(opts.out_name.as_deref(), Some("测试 备份.zip"));
    }

    #[test]
    fn final_keeps_last_snapshot() {
        // 回归：结语行以前整份覆盖状态文件，父进程永远读不到最后一帧，
        // 界面停在「进行中」、汇总 0 个文件。现在结语必须带着最后一帧。
        let p = tmp("final").with_extension("state");
        let rep = Report::new(p.clone());
        let prog = Progress::new();
        prog.set_total(1331);
        prog.add_done(1331);
        prog.set_files(1, 1);
        let id = prog.push_row("MioCompression.lnk", 1331);
        prog.set_row(id, RowState::Done, "");
        rep.finish(
            &Final {
                fail: None,
                stats: Some((1331, 702, 43, 0.25)),
                dest: PathBuf::from(r"C:\Users\Public\Desktop"),
                tops: Vec::new(),
            },
            Some(&prog),
        );

        let (snap, fin) = rep.read();
        let snap = snap.expect("结语里必须带最后一帧快照");
        assert_eq!(snap.done, 1331);
        assert_eq!(snap.files_done, 1);
        assert_eq!(snap.rows.len(), 1);
        assert_eq!(snap.rows[0].state, RowState::Done);
        let end = fin.unwrap();
        assert!(end.fail.is_none());
        assert_eq!(end.stats, Some((1331, 702, 43, 0.25)));
        rep.cleanup();
    }

    #[test]
    fn batch_report_keeps_archive_indexes_and_password_errors() {
        let rep = Report::new(tmp("batch"));
        let fail = Fail::Batch(vec![
            (1, Fail::WrongPassword),
            (3, Fail::Other("坏包".into())),
        ]);
        rep.finish(
            &Final {
                fail: Some(fail.clone()),
                dest: PathBuf::new(),
                tops: vec![],
                stats: None,
            },
            None,
        );
        assert_eq!(rep.read().1.unwrap().fail, Some(fail));
        rep.cleanup();
    }

    #[test]
    fn legacy_spec_defaults_to_extract() {
        let p = tmp("legacy");
        let mut s = String::new();
        s.push_str("in\x1fC:\\a\\b.zip\n");
        s.push_str("out\x1fC:\\out\n");
        fs::write(&p, s).unwrap();
        let got = JobSpec::read(&p).unwrap();
        let _ = fs::remove_file(&p);

        assert!(matches!(got.mode, Mode::Extract));
        assert!(matches!(got.format, Format::Csa));
        assert_eq!(got.algo.id(), Algo::Zstd.id());
        assert!(got.verify);
        assert!(got.out_name.is_none());
    }
}
