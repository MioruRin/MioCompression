//! 任务编排：把 [`JobOptions`] 交给工作线程，产出 [`Summary`]。
//!
//! 这一层只负责「先做什么后做什么」与进度口径；
//! 具体的编码 / 解码在 `csa` / `archive` / `zipwrite` 里。

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};

use super::algo::Algo;
use super::archive;
use super::conflicts::{ask_dst, Conflicts};
use super::csa;
use super::error::{check, Fail};
use super::fsutil::{tree_size, TempFile};
use super::progress::{Progress, RowState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Compress,
    Extract,
    /// 只校验归档并计算哈希，不写任何文件
    Verify,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Csa,
    Zip,
    Sfx,
    SevenZ,
    Tar,
    Raw,
}

impl Format {
    /// 该格式最终落盘的扩展名（csa/zip/7z 固定，tar/raw 由算法决定）
    pub fn ext(self, algo: Algo) -> String {
        match self {
            Format::Csa => "csa".into(),
            Format::Sfx => "exe".into(),
            Format::Zip => "zip".into(),
            Format::SevenZ => "7z".into(),
            Format::Tar => match algo.stream_ext() {
                "" => "tar".into(),
                e => format!("tar.{e}"),
            },
            Format::Raw => algo.ext().into(),
        }
    }

    /// 偏好 / 提权作业文件里的短代码，与 `app::format_from_code` 互逆
    pub fn code(self) -> &'static str {
        match self {
            Format::Csa => "csa",
            Format::Sfx => "exe",
            Format::Zip => "zip",
            Format::SevenZ => "7z",
            Format::Tar => "tar",
            Format::Raw => "raw",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Csa => "CSA",
            Format::Sfx => "EXE",
            Format::Zip => "ZIP",
            Format::SevenZ => "7z",
            Format::Tar => "TAR",
            Format::Raw => "单文件流",
        }
    }

    /// 该格式实际可调的压缩等级范围。
    ///
    /// ZIP 与 7z 的编码器由格式固定（Deflate / LZMA2），等级只按 0–9 给；
    /// 不能借用当前所选算法的范围：LZ4 / Snappy / Store 的范围是 0..0，
    /// 借用会把 ZIP 压成 0 级、把 7z 夹成 Copy 仅存储。
    pub fn level_range(self, algo: Algo) -> (i32, i32) {
        match self {
            Format::Sfx | Format::Zip | Format::SevenZ => (0, 9),
            Format::Csa | Format::Tar | Format::Raw => algo.level_range(),
        }
    }

    /// 等级是否可调。固定等级的算法返回 false，界面保留滑杆但右端显示「—」。
    pub fn has_level(self, algo: Algo) -> bool {
        let (lo, hi) = self.level_range(algo);
        lo != hi
    }

    /// 线程数是否会真的改变编码行为。
    ///
    /// CSA / ZIP / 7z 的并行来自分块池、并行 Deflate 与 7-Zip 的 `mt`；
    /// TAR 与单文件流只有原生多线程的编码器（当前是 Zstd）吃线程参数，
    /// 其余编码器的流式封装都是单线程——这种时候不画线程行，免得给了假开关。
    pub fn uses_threads(self, algo: Algo) -> bool {
        match self {
            Format::Csa | Format::Sfx | Format::Zip | Format::SevenZ => true,
            Format::Tar | Format::Raw => algo.native_mt(),
        }
    }

    /// 自定义分卷允许的单卷上限（MB）。
    ///
    /// ZIP 的 WinZip 分卷按 32 位卷内偏移校验，4 GiB 会多出一字节，卡在 4095 MB；
    /// 7z 的 `.001` 是纯字节切分，给到 64 GB 足够覆盖常见场景。
    pub fn vol_max_mb(self) -> u32 {
        match self {
            Format::Zip => 4095,
            _ => 65_536,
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
    /// 自解压程序图标路径，空值使用默认图标
    pub sfx_icon: String,
    pub sfx_title: String,
    pub sfx_desktop: bool,
    pub codec: u32,
    pub volume_mb: u32,
    /// 7z 头加密（`-hp`）：文件名也一起加密，必须有密码
    pub head_encrypt: bool,
    /// 7z 固实（`-ms`）：多文件共享字典
    pub solid: bool,
    /// 7z 字典大小（MB，`-md`）
    pub dict_mb: u32,
    pub threads: usize,
    pub verify: bool,
    pub inputs: Vec<PathBuf>,
    pub out_dir: PathBuf,
    /// 前端算好的输出文件名（已带扩展名）。`None` = 按输入推导，
    /// 命令行与自检走这条路；界面永远给出完整名字，两边才不会各算一套。
    pub out_name: Option<String>,
    pub password: Option<String>,
    /// 只解这些条目（预览窗口里选中的文件）；`None` = 整包解压。
    /// 条目名是归档内的完整路径，解压时保留目录结构。
    pub entries: Option<Vec<String>>,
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
    pub dest: PathBuf,
    /// 解压时每个包的顶级目录，与输入包一一对应（见 `archive::top_dir`）；
    /// 压缩时为空。单个包解压完「打开文件夹」进这里，多个包则退回 `dest`。
    pub tops: Vec<PathBuf>,
    /// 校验任务算出的哈希（名称 + 十六进制值），其它任务为 None
    pub hashes: Option<Vec<(String, String)>>,
}

/// 解压一个包的结果：各容器自己数出来的文件数与字节数，
/// 不再用「解压前后目录体积差」估算（那个口径对同名覆盖会算错）。
#[derive(Debug, Default, Clone, Copy)]
pub struct Outcome {
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug)]
pub enum Event {
    Log(String),
    Finished(Result<Summary, Fail>),
}

pub struct Job {
    pub prog: Arc<Progress>,
    pub conflicts: Arc<Conflicts>,
    pub rx: Receiver<Event>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Job {
    pub fn cancel(&self) {
        self.prog.cancel();
    }
    pub fn is_finished(&self) -> bool {
        self.handle
            .as_ref()
            .map(|h| h.is_finished())
            .unwrap_or(true)
    }
}

/// 启动一个任务（同名冲突交给界面询问）。
pub fn start(opts: JobOptions) -> Job {
    start_with(opts, Conflicts::new())
}

/// 用指定的冲突闸门启动任务。命令行 / 提权子进程传 `Conflicts::with_policy(..)`，
/// 没有界面也不会卡在「等待确认」上。
pub fn start_with(opts: JobOptions, conflicts: Arc<Conflicts>) -> Job {
    start_notified(opts, conflicts, || {})
}

pub(crate) fn start_notified(
    opts: JobOptions,
    conflicts: Arc<Conflicts>,
    finished: impl FnOnce() + Send + 'static,
) -> Job {
    struct Notify<F: FnOnce()>(Option<F>);
    impl<F: FnOnce()> Drop for Notify<F> {
        fn drop(&mut self) {
            if let Some(f) = self.0.take() {
                f();
            }
        }
    }
    // Also notify on worker panic or spawn failure. Drop the sender before
    // the notification so an empty channel is distinguishable from a lost job.
    let notify = Notify(Some(finished));
    let prog = Progress::new();
    let (tx, rx) = channel();
    let p2 = prog.clone();
    let c2 = conflicts.clone();
    let handle = std::thread::Builder::new()
        .name("miocompression-worker".into())
        .spawn(move || {
            let _finished = notify;
            let events = tx;
            let summary = run_job(&opts, &p2, &events, &c2, false);
            let _ = events.send(Event::Finished(summary.map_err(|e| Fail::classify(&e))));
        })
        .ok();
    Job {
        prog,
        conflicts,
        rx,
        handle,
    }
}

/// 流式压缩的小包装：失败时把这一行标红，成功时不动（调用方还要写别的状态）。
fn stream_row(row: &u64, f: impl FnOnce() -> Result<u64>, prog: &Progress) -> Result<u64> {
    match f() {
        Ok(n) => Ok(n),
        Err(e) => {
            prog.set_row(*row, RowState::Failed, &format!("{e:#}"));
            Err(e)
        }
    }
}

fn extract_one(
    opts: &JobOptions,
    input: &std::path::Path,
    pool: &rayon::ThreadPool,
    prog: &Arc<Progress>,
    conflicts: &Conflicts,
) -> Result<(super::Outcome, PathBuf)> {
    let root = if conflicts.route.per_source() {
        input.parent().unwrap_or(&opts.out_dir)
    } else {
        &opts.out_dir
    };
    let base = if conflicts.route.creates_folder() {
        let stem = archive::base_stem(input);
        let dir = if stem.trim_matches([' ', '.']).is_empty() {
            "output"
        } else {
            &stem
        };
        let mut candidate = root.join(dir);
        for i in 2.. {
            match std::fs::create_dir(&candidate) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    candidate = root.join(format!("{dir} ({i})"));
                }
                Err(e) => return Err(e.into()),
            }
        }
        candidate
    } else {
        root.to_path_buf()
    };
    let mut top = PathBuf::new();
    let r = archive::extract(
        pool,
        input,
        &base,
        prog,
        opts.password.as_deref().filter(|s| !s.is_empty()),
        conflicts,
        &mut top,
    );
    let outcome = match r {
        Ok(r) => r,
        Err(e) => {
            if conflicts.route.creates_folder() {
                let _ = std::fs::remove_dir(&base);
            }
            return Err(e);
        }
    };
    let dest = if conflicts.route.smart() { top } else { base };
    Ok((outcome, dest))
}

pub(super) fn run_job(
    opts: &JobOptions,
    prog: &Arc<Progress>,
    tx: &Sender<Event>,
    conflicts: &Conflicts,
    preserve_names: bool,
) -> Result<Summary> {
    let t0 = Instant::now();
    if opts.inputs.is_empty() {
        return Err(Fail::other("没有输入文件"));
    }
    std::fs::create_dir_all(&opts.out_dir)
        .with_context(|| format!("无法创建输出目录 {}", opts.out_dir.display()))?;

    // 统计输入总量（用于进度条）
    let in_total: u64 = opts.inputs.iter().map(|p| tree_size(p)).sum();
    prog.set_total(in_total);
    prog.set_files(0, opts.inputs.len());

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(opts.threads.max(1))
        .thread_name(|i| format!("pf-worker-{i}"))
        .build()
        .context("创建线程池失败")?;

    // 压缩等级只对压缩任务有意义；解压时算法与等级均由归档头部决定，不能校验。
    // 范围按「格式」给：ZIP / 7z 的编码器固定，不能借用所选算法的 0..0 把等级夹成 0。
    let level = if opts.mode == Mode::Compress {
        let (lo, hi) = opts.format.level_range(opts.algo);
        if opts.format.has_level(opts.algo) && !(lo..=hi).contains(&opts.level) {
            return Err(Fail::other(format!(
                "{} 的压缩等级必须在 {}..={} 之间",
                opts.format.label(),
                lo,
                hi
            )));
        }
        opts.level.clamp(lo, hi)
    } else {
        opts.level
    };
    // Input for output jobs is measured on disk. Verify reports the logical
    // bytes it checked, excluding the separate pass over the container for hashing.
    let mut in_bytes = in_total;
    let mut out_bytes = 0u64;
    let mut files = 0usize;
    // 任务输出目录：压缩和解压都是 opts.out_dir
    let dest = opts.out_dir.clone();
    // 每个解压的包各记一个「完成后要打开的目录」，由 archive::extract 回填
    let mut tops: Vec<PathBuf> = Vec::new();
    let mut hashes: Option<Vec<(String, String)>> = None;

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

            // 前端填了文件名就照它落盘（整名已带扩展名），否则按输入推导。
            // 名字只在这一处决定，四个分支不会再各拼一套。
            let named = |ext: &str| -> String {
                match opts.out_name.as_deref().map(str::trim) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => format!("{stem}.{ext}"),
                }
            };

            match opts.format {
                Format::Csa => {
                    let name = named("csa");
                    let name = if opts.volume_mb > 0 {
                        format!("{name}.001")
                    } else {
                        name
                    };
                    // 先问冲突再动手：跳过时不必白建一遍 tar
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let (src, is_tar, tmp) = if multi || preserve_names {
                            let t = archive::build_tar(&opts.inputs, prog)?;
                            prog.add_total(
                                std::fs::metadata(t.path()).map(|m| m.len()).unwrap_or(0),
                            );
                            (t.path().to_path_buf(), true, Some(t))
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
                        // 先写临时文件再改名：失败 / 取消时目标目录不会留半截产物
                        let part = TempFile::beside(&dst);
                        let n = csa::compress(&pool, &src, part.path(), &copt, prog)?;
                        if opts.volume_mb > 0 {
                            archive::split_volumes(
                                part.path(),
                                &dst,
                                u64::from(opts.volume_mb) << 20,
                                prog,
                            )?;
                            part.discard();
                        } else {
                            part.commit(&dst)?;
                        }
                        if let Some(id) = row {
                            prog.set_row(id, RowState::Done, "");
                        }
                        prog.clear_current();
                        out_bytes += n;
                        if let Some(t) = tmp {
                            t.discard();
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
                Format::Sfx => {
                    let name = named("exe");
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        anyhow::ensure!(!opts.inputs.iter().any(|p| p == &dst), "不能覆盖源文件");
                        out_bytes += super::sfx::create(opts, &pool, &dst, level, prog)?;
                        files += 1;
                        let _ = tx.send(Event::Log(format!("✔ 自解压程序 → {}", dst.display())));
                    }
                }
                Format::Zip => {
                    let name = named("zip");
                    let split = opts.volume_mb > 0;
                    // 分卷以最后一卷 `.zip` 落名，同名检查也按它来
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let part = TempFile::beside(&dst);
                        let n = archive::create_zip_method(
                            &pool,
                            &opts.inputs,
                            part.path(),
                            level,
                            prog,
                            // ZIP 是唯一带标准加密的输出格式；其它格式带着密码却悄悄不加密才是事故
                            opts.password.as_deref().filter(|s| !s.is_empty()),
                            opts.codec,
                        )?;
                        if split {
                            archive::split_zip_volumes(
                                part.path(),
                                &dst,
                                opts.volume_mb as u64 * 1024 * 1024,
                                prog,
                            )?;
                            part.discard();
                        } else {
                            part.commit(&dst)?;
                        }
                        out_bytes += n;
                        files += 1;
                        let _ = tx.send(Event::Log(if split {
                            format!(
                                "✔ ZIP 分卷（{} MB/卷，WinZip 格式）→ {}",
                                opts.volume_mb,
                                dst.file_name().unwrap_or_default().to_string_lossy()
                            )
                        } else {
                            format!(
                                "✔ ZIP → {}",
                                dst.file_name().unwrap_or_default().to_string_lossy()
                            )
                        }));
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{name}")));
                    }
                }
                Format::SevenZ => {
                    let name = named("7z");
                    let split = opts.volume_mb > 0;
                    // 分卷时落盘的是 `.001`，同名检查也按它来
                    let probe = if split {
                        format!("{name}.001")
                    } else {
                        name.clone()
                    };
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&probe), true)? {
                        // 先写临时文件再改名：编码失败或取消时不留半截包
                        let part = TempFile::beside(&dst);
                        let n = crate::engine::native::create_encoded(
                            &opts.inputs,
                            part.path(),
                            crate::engine::native::SevenZOptions {
                                level,
                                threads: opts.threads.max(1),
                                password: opts.password.as_deref().filter(|s| !s.is_empty()),
                                header_encrypt: opts.head_encrypt,
                                solid: opts.solid,
                                dict_mb: opts.dict_mb,
                            },
                            prog,
                            opts.codec,
                            false,
                        )?;
                        if split {
                            archive::split_volumes(
                                part.path(),
                                &dst,
                                opts.volume_mb as u64 * 1024 * 1024,
                                prog,
                            )?;
                            part.discard();
                        } else {
                            part.commit(&dst)?;
                        }
                        out_bytes += n;
                        files += 1;
                        let _ = tx.send(Event::Log(if split {
                            format!(
                                "✔ 7z 分卷（{} MB/卷）→ {}",
                                opts.volume_mb,
                                dst.file_name().unwrap_or_default().to_string_lossy()
                            )
                        } else {
                            format!(
                                "✔ 7z → {}",
                                dst.file_name().unwrap_or_default().to_string_lossy()
                            )
                        }));
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{probe}")));
                    }
                }
                Format::Tar => {
                    let ext = opts.algo.stream_ext();
                    let suffix = if ext.is_empty() {
                        "tar".to_string()
                    } else {
                        format!("tar.{ext}")
                    };
                    let name = named(&suffix);
                    let name = if opts.volume_mb > 0 {
                        format!("{name}.001")
                    } else {
                        name
                    };
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let tmp = archive::build_tar(&opts.inputs, prog)?;
                        let tar_len = std::fs::metadata(tmp.path()).map(|m| m.len()).unwrap_or(0);
                        prog.add_total(tar_len);
                        let row = prog.push_row(format!("压缩流 → {name}"), tar_len);
                        prog.touch_row(row);
                        let part = TempFile::beside(&dst);
                        let n = stream_row(
                            &row,
                            || {
                                archive::compress_stream_to(
                                    opts.algo,
                                    level,
                                    opts.threads,
                                    tmp.path(),
                                    part.path(),
                                    prog,
                                )
                            },
                            prog,
                        )?;
                        if opts.volume_mb > 0 {
                            archive::split_volumes(
                                part.path(),
                                &dst,
                                u64::from(opts.volume_mb) << 20,
                                prog,
                            )?;
                            part.discard();
                        } else {
                            part.commit(&dst)?;
                        }
                        prog.set_row(row, RowState::Done, "");
                        prog.clear_current();
                        out_bytes += n;
                        tmp.discard();
                        files += 1;
                    } else {
                        let _ = tx.send(Event::Log(format!("跳过同名输出：{name}")));
                    }
                }
                Format::Raw => {
                    // 单文件流：没有归档层，一个输入文件对应一个压缩流。
                    // 文件夹必须先 tar，所以这里直接拒绝，而不是偷偷改成 tar。
                    if multi {
                        return Err(Fail::other(
                            "单文件流格式只能压缩单个文件；文件夹或多项输入请选 TAR 归档或 .csa",
                        ));
                    }
                    let src = &opts.inputs[0];
                    if opts.algo == Algo::Store {
                        return Err(Fail::other(
                            "「仅存储」没有压缩流可言；想要不压缩的打包请选 TAR 归档",
                        ));
                    }
                    let name = named(opts.algo.stream_ext());
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let row = prog.push_row(
                            src.file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "数据".into()),
                            in_total,
                        );
                        prog.touch_row(row);
                        let part = TempFile::beside(&dst);
                        let n = stream_row(
                            &row,
                            || {
                                archive::compress_stream_to(
                                    opts.algo,
                                    level,
                                    opts.threads,
                                    src,
                                    part.path(),
                                    prog,
                                )
                            },
                            prog,
                        )?;
                        part.commit(&dst)?;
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
        Mode::Verify => {
            let src = opts.inputs.first().context("没有选择要校验的归档")?.clone();
            let report = crate::engine::verify::test_and_hash(
                &src,
                opts.password.as_deref().filter(|s| !s.is_empty()),
                prog,
            )?;
            in_bytes = report.bytes;
            out_bytes = report.bytes;
            files = report.files;
            hashes = Some(vec![
                ("SHA-256".to_string(), report.sha256),
                ("BLAKE3".to_string(), report.blake3),
            ]);
            prog.set_files(1, 1);
            let _ = tx.send(Event::Log(format!(
                "✔ 校验通过：{} 个文件，哈希已计算",
                files
            )));
        }
        Mode::Extract => {
            let mut failures = Vec::new();
            for (i, input) in opts.inputs.iter().enumerate() {
                check(prog)?;
                let name = input
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                // 只解选中的条目：落点就是用户给的目标目录（「解压到此处」= 归档所在目录），
                // 不再按包内结构另建一层——用户已经用眼睛挑过文件了
                if let Some(entries) = &opts.entries {
                    let r = archive::extract_entries(
                        input,
                        &opts.out_dir,
                        entries,
                        opts.password.as_deref().filter(|s| !s.is_empty()),
                        prog,
                        conflicts,
                    )?;
                    tops.push(opts.out_dir.clone());
                    out_bytes += r.bytes;
                    files += r.files;
                    prog.set_files(i + 1, opts.inputs.len());
                    let _ = tx.send(Event::Log(format!("✔ 从 {} 解出 {} 个文件", name, r.files)));
                    continue;
                }
                match extract_one(opts, input, &pool, prog, conflicts) {
                    Ok((outcome, dest)) => {
                        tops.push(dest);
                        out_bytes += outcome.bytes;
                        files += outcome.files;
                        let _ = tx.send(Event::Log(format!(
                            "✔ 解压 {name} → {} 个文件",
                            outcome.files
                        )));
                    }
                    Err(err) => {
                        check(prog)?;
                        let cause = Fail::classify(&err);
                        if cause.is_cancel() || opts.inputs.len() == 1 {
                            return Err(err);
                        }
                        let _ = tx.send(Event::Log(format!("✘ {name}：{cause}")));
                        failures.push((i, cause));
                    }
                }
                prog.clear_current();
                prog.set_files(i + 1, opts.inputs.len());
            }
            check(prog)?;
            if !failures.is_empty() {
                return Err(Fail::Batch(failures).into());
            }
        }
    }

    prog.clear_current();
    prog.finish();
    Ok(Summary {
        in_bytes,
        out_bytes,
        files,
        seconds: t0.elapsed().as_secs_f64(),
        dest,
        tops,
        hashes,
    })
}

/// 输出文件名这条链的回归：界面把整名塞进 `out_name` 后，引擎必须照它落盘；
/// 留空时才回落到「输入名 + 扩展名」。
#[cfg(test)]
mod name_tests {
    use super::*;
    use std::time::Duration;

    fn finish(job: Job) -> Result<Summary> {
        loop {
            match job.rx.recv_timeout(Duration::from_secs(120)) {
                Ok(Event::Log(_)) => {}
                Ok(Event::Finished(r)) => return r.map_err(|e| anyhow::anyhow!("{e}")),
                Err(e) => panic!("任务没在 120s 内结束: {e}"),
            }
        }
    }

    fn case(tag: &str, name: Option<&str>) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mio-name-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        let input = dir.join("in");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::write(input.join("a.txt"), vec![b'x'; 200_000]).unwrap();
        let out = dir.join("out");
        let opts = JobOptions {
            mode: Mode::Compress,
            format: Format::Zip,
            algo: Algo::Deflate,
            level: 3,
            block_mb: 4,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: 2,
            verify: false,
            inputs: vec![input],
            out_dir: out.clone(),
            out_name: name.map(str::to_string),
            password: None,
            entries: None,
        };
        finish(start(opts)).unwrap();
        (dir, out)
    }

    #[test]
    fn numeric_volume_jobs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let data = vec![8u8; 1_300_000];
        let src = root.join("source.bin");
        std::fs::write(&src, &data).unwrap();
        for (format, name) in [(Format::Tar, "a.tar"), (Format::Csa, "b.csa")] {
            let out = root.join("packs");
            finish(start(JobOptions {
                mode: Mode::Compress,
                format,
                algo: Algo::Store,
                level: 0,
                block_mb: 1,
                sfx_icon: String::new(),
                sfx_title: String::new(),
                sfx_desktop: false,
                codec: 0,
                volume_mb: 1,
                head_encrypt: false,
                solid: false,
                dict_mb: 16,
                threads: 2,
                verify: true,
                inputs: vec![src.clone()],
                out_dir: out.clone(),
                out_name: Some(name.into()),
                password: None,
                entries: None,
            }))
            .unwrap();
            let first = out.join(format!("{name}.001"));
            assert_eq!(first.metadata().unwrap().len(), 1 << 20);
            let second = first.with_extension("002");
            assert!(second.exists());
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(2)
                .build()
                .unwrap();
            let dest = root.join(name);
            archive::extract(
                &pool,
                &second,
                &dest,
                &Progress::new(),
                None,
                &Conflicts::with_policy(super::super::ConflictAct::Overwrite),
                &mut PathBuf::new(),
            )
            .unwrap();
            let output = std::fs::read_dir(&dest)
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            assert_eq!(std::fs::read(output).unwrap(), data);
        }
    }
    #[test]
    fn extraction_destinations_and_conflicts() {
        use super::super::conflicts::{ConflictAct, Route};
        let (dir, out) = case("destinations", Some("archive.zip"));
        let target = dir.join("results");
        let run = |route, policy| {
            let gate = Conflicts::routed(route);
            gate.set_policy(Some(policy));
            finish(start_with(
                JobOptions {
                    mode: Mode::Extract,
                    format: Format::Zip,
                    algo: Algo::Deflate,
                    level: 5,
                    block_mb: 4,
                    sfx_icon: String::new(),
                    sfx_title: String::new(),
                    sfx_desktop: false,
                    codec: 0,
                    volume_mb: 0,
                    head_encrypt: false,
                    solid: true,
                    dict_mb: 16,
                    threads: 2,
                    verify: false,
                    inputs: vec![out.join("archive.zip")],
                    out_dir: target.clone(),
                    out_name: None,
                    password: None,
                    entries: None,
                },
                gate,
            ))
            .unwrap()
        };
        run(Route::Smart, ConflictAct::Skip);
        assert!(target.join("in/a.txt").is_file());
        assert!(!target.join("archive").exists());
        run(Route::Folders, ConflictAct::Skip);
        assert!(target.join("archive/in/a.txt").is_file());
        run(Route::Folders, ConflictAct::Skip);
        assert!(target.join("archive (2)/in/a.txt").is_file());
        run(Route::SourceFolders, ConflictAct::Skip);
        assert!(out.join("archive/in/a.txt").is_file());
        run(Route::Sources, ConflictAct::Skip);
        assert!(out.join("in/a.txt").is_file());
        run(Route::Direct, ConflictAct::Skip);
        let f = target.join("in/a.txt");
        std::fs::write(&f, b"keep").unwrap();
        run(Route::Direct, ConflictAct::Skip);
        assert_eq!(std::fs::read(&f).unwrap(), b"keep");
        run(Route::Direct, ConflictAct::Overwrite);
        assert_eq!(std::fs::metadata(&f).unwrap().len(), 200000);
    }

    #[test]
    fn custom_name_is_written_verbatim() {
        let (_dir, out) = case("custom", Some("测试 备份.zip"));
        assert!(out.join("测试 备份.zip").is_file(), "自定义名没有落盘");
        assert!(!out.join("in.zip").exists(), "不该再按输入推导一个");
    }

    #[test]
    fn empty_name_falls_back_to_input_stem() {
        let (_dir, out) = case("auto", None);
        assert!(out.join("in.zip").is_file(), "留空没有回落到输入名");
    }
}

/// 参数归属：等级与线程必须按「格式」判定，不能借用当前所选算法的范围。
#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn zip_and_7z_use_their_own_level_range() {
        for f in [Format::Zip, Format::SevenZ] {
            // 旧实现借用 algo.level_range()：Store / LZ4 的 0..0 会把等级夹成 0
            assert_eq!(f.level_range(Algo::Store), (0, 9), "{f:?}");
            assert_eq!(f.level_range(Algo::Lz4), (0, 9), "{f:?}");
            assert!(f.has_level(Algo::Store), "{f:?}");
        }
        assert_eq!(Format::Csa.level_range(Algo::Store), (0, 0));
        assert!(!Format::Csa.has_level(Algo::Store));
        assert_eq!(Format::Raw.level_range(Algo::Zstd), (1, 22));
    }

    #[test]
    fn threads_only_where_they_change_encoding() {
        assert!(Format::Csa.uses_threads(Algo::Snappy));
        assert!(Format::Zip.uses_threads(Algo::Lz4));
        assert!(Format::SevenZ.uses_threads(Algo::Store));
        // 流式封装只有 Zstd 吃线程；其余编码器单线程，界面不画线程行
        assert!(Format::Tar.uses_threads(Algo::Zstd));
        assert!(!Format::Tar.uses_threads(Algo::Lz4));
        assert!(Format::Raw.uses_threads(Algo::Zstd));
        assert!(!Format::Raw.uses_threads(Algo::Brotli));
    }

    #[test]
    fn custom_volume_limits_follow_format() {
        // ZIP 的 32 位卷内偏移放不下 4 GiB，自定义上限卡在 4095 MB；7z 没有这个限制
        assert_eq!(Format::Zip.vol_max_mb(), 4095);
        assert_eq!(Format::SevenZ.vol_max_mb(), 65_536);
    }

    #[test]
    fn zip_level_is_not_clamped_by_algo() {
        let dir = std::env::temp_dir().join("mio-zip-level");
        let _ = std::fs::remove_dir_all(&dir);
        let input = dir.join("in");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::write(input.join("a.txt"), vec![b'x'; 400_000]).unwrap();
        let out = dir.join("out");
        let opts = JobOptions {
            mode: Mode::Compress,
            format: Format::Zip,
            // 选了没有等级概念的算法，等级仍按 ZIP 的 0–9 生效
            algo: Algo::Store,
            level: 7,
            block_mb: 4,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: 2,
            verify: false,
            inputs: vec![input],
            out_dir: out.clone(),
            out_name: None,
            password: None,
            entries: None,
        };
        let job = start(opts);
        loop {
            match job.rx.recv_timeout(std::time::Duration::from_secs(120)) {
                Ok(Event::Log(_)) => {}
                Ok(Event::Finished(r)) => {
                    r.unwrap_or_else(|e| panic!("ZIP 任务失败：{e}"));
                    break;
                }
                Err(e) => panic!("任务没在 120s 内结束: {e}"),
            }
        }
        let len = std::fs::metadata(out.join("in.zip")).unwrap().len();
        assert!(len < 100_000, "ZIP 被夹成 0 级后没有真正压缩：{len} 字节");
    }
}
