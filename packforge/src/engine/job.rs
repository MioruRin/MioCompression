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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Csa,
    Zip,
    SevenZ,
    Tar,
    Raw,
}

impl Format {
    /// 该格式最终落盘的扩展名（csa/zip/7z 固定，tar/raw 由算法决定）
    pub fn ext(self, algo: Algo) -> String {
        match self {
            Format::Csa => "csa".into(),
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
            Format::Zip => "zip",
            Format::SevenZ => "7z",
            Format::Tar => "tar",
            Format::Raw => "raw",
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
    /// 7z / ZIP 分卷大小（MB）。0 = 不分卷；其它格式忽略。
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
        self.handle.as_ref().map(|h| h.is_finished()).unwrap_or(true)
    }
}

/// 启动一个任务（同名冲突交给界面询问）。
pub fn start(opts: JobOptions) -> Job {
    start_with(opts, Conflicts::new())
}

/// 用指定的冲突闸门启动任务。命令行 / 提权子进程传 `Conflicts::with_policy(..)`，
/// 没有界面也不会卡在「等待确认」上。
pub fn start_with(opts: JobOptions, conflicts: Arc<Conflicts>) -> Job {
    let prog = Progress::new();
    let (tx, rx) = channel();
    let p2 = prog.clone();
    let c2 = conflicts.clone();
    let handle = std::thread::Builder::new()
        .name("miocompression-worker".into())
        .spawn(move || {
            let summary = run_job(&opts, &p2, &tx, &c2);
            let _ = tx.send(Event::Finished(summary.map_err(|e| Fail::classify(&e))));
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

fn run_job(
    opts: &JobOptions,
    prog: &Arc<Progress>,
    tx: &Sender<Event>,
    conflicts: &Conflicts,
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

    // 压缩等级只对压缩任务有意义；解压时算法与等级均由归档头部决定，不能校验
    let level = if opts.mode == Mode::Compress {
        super::algo::require_level(opts.algo, opts.level)?
    } else {
        opts.level
    };
    let mut in_bytes = 0u64;
    let mut out_bytes = 0u64;
    let mut files = 0usize;
    // 任务输出目录：压缩和解压都是 opts.out_dir
    let dest = opts.out_dir.clone();
    // 每个解压的包各记一个「完成后要打开的目录」，由 archive::extract 回填
    let mut tops: Vec<PathBuf> = Vec::new();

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
                    // 先问冲突再动手：跳过时不必白建一遍 tar
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let (src, is_tar, tmp) = if multi {
                            let t = archive::build_tar(&opts.inputs, prog)?;
                            prog.add_total(std::fs::metadata(t.path()).map(|m| m.len()).unwrap_or(0));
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
                        part.commit(&dst)?;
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
                Format::Zip => {
                    let name = named("zip");
                    let split = opts.volume_mb > 0;
                    // 分卷以最后一卷 `.zip` 落名，同名检查也按它来
                    if let Some(dst) = ask_dst(conflicts, prog, opts.out_dir.join(&name), true)? {
                        let part = TempFile::beside(&dst);
                        let n = archive::create_zip(
                            &pool,
                            &opts.inputs,
                            part.path(),
                            level,
                            prog,
                            // ZIP 是唯一带标准加密的输出格式；其它格式带着密码却悄悄不加密才是事故
                            opts.password.as_deref().filter(|s| !s.is_empty()),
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
                        let n = archive::create_7z(
                            &opts.inputs,
                            part.path(),
                            level,
                            opts.threads.max(1),
                            opts.password.as_deref().filter(|s| !s.is_empty()),
                            opts.head_encrypt,
                            opts.solid,
                            opts.dict_mb,
                            prog,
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
                                    opts.algo, level, opts.threads, tmp.path(), part.path(), prog,
                                )
                            },
                            prog,
                        )?;
                        part.commit(&dst)?;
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
                                    opts.algo, level, opts.threads, src, part.path(), prog,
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
        Mode::Extract => {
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
                    let _ = tx.send(Event::Log(format!(
                        "✔ 从 {} 解出 {} 个文件",
                        name, r.files
                    )));
                    continue;
                }
                // 目标目录由 archive::extract 依归档内部结构决定：
                // 已含统一顶级目录则就地展开，否则新建同名子目录。
                // 完成后要打开的目录也由它一并回填，和落盘位置用同一个判定。
                let mut top = PathBuf::new();
                let r = archive::extract(
                    &pool,
                    input,
                    &opts.out_dir,
                    prog,
                    opts.password.as_deref().filter(|s| !s.is_empty()),
                    conflicts,
                    &mut top,
                );
                let r = match r {
                    Ok(r) => r,
                    Err(e) => {
                        // 这个包仍然算「处理过」，打开目录才找得到位置
                        tops.push(top);
                        return Err(e);
                    }
                };
                tops.push(top);
                out_bytes += r.bytes;
                files += r.files;
                prog.set_files(i + 1, opts.inputs.len());
                let _ = tx.send(Event::Log(format!("✔ 解压 {} → {} 个文件", name, r.files)));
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
