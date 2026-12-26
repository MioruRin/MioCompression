//! Privileged execution uses the same task protocol as local jobs.
use super::Host;
use crate::{
    engine::{self, ConflictAct, Fail, Progress, Summary},
    queue,
};
use std::{
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

/// 探测输出目录是否可写。失败返回 true 表示需要管理员权限。
pub(super) fn out_needs_admin(record: &queue::PendingJob) -> bool {
    if record.route.per_source() {
        return record
            .opts
            .inputs
            .iter()
            .filter_map(|x| x.parent())
            .any(check_output);
    }
    check_output(&record.opts.out_dir)
}
fn check_output(out: &std::path::Path) -> bool {
    if let Err(e) = std::fs::create_dir_all(out) {
        return e.kind() == std::io::ErrorKind::PermissionDenied;
    }
    tempfile::Builder::new()
        .prefix(".mio-uac-")
        .tempfile_in(out)
        .is_err_and(|e| {
            e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(5)
        })
}

struct Process {
    handle: isize,
    host: Arc<dyn Host>,
}
impl Drop for Process {
    fn drop(&mut self) {
        if self.handle != 0 {
            self.host.close_process(self.handle);
        }
    }
}
pub(super) struct Remote {
    report: engine::elevate::Report,
    launch: mpsc::Receiver<Result<Process, u32>>,
    process: Option<Process>,
    _session: tempfile::TempDir,
    t0: Instant,
    pub ask_id: u64,
}
impl Remote {
    pub fn request(host: Arc<dyn Host>, record: &queue::PendingJob) -> Result<Self, String> {
        let session = tempfile::Builder::new()
            .prefix("mio-uac-")
            .tempdir()
            .map_err(|e| format!("无法创建提权作业目录：{e}"))?;
        let job_path = session.path().join("request.job");
        let report_path = session.path().join("request.state");
        // 提权跑的是「这次任务」，不是固定的解压：压缩失败转提权时，
        // 格式 / 算法 / 等级 / 输出名必须一起带过去，否则子进程只能按输入猜。
        let o = &record.opts;
        let spec = engine::elevate::JobSpec {
            mode: o.mode,
            format: o.format,
            algo: o.algo,
            level: o.level,
            block_mb: o.block_mb,
            sfx_icon: o.sfx_icon.clone(),
            sfx_title: o.sfx_title.clone(),
            sfx_desktop: o.sfx_desktop,
            codec: o.codec,
            volume_mb: o.volume_mb,
            head_encrypt: o.head_encrypt,
            solid: o.solid,
            dict_mb: o.dict_mb,
            threads: o.threads,
            verify: o.verify,
            out_name: o.out_name.clone(),
            inputs: o.inputs.clone(),
            out_dir: o.out_dir.clone(),
            password: o.password.clone(),
            skip: record.policy == Some(ConflictAct::Skip),
            overwrite: record.policy == Some(ConflictAct::Overwrite),
            route: record.route,
        };

        spec.write(&job_path)
            .map_err(|e| format!("无法创建提权作业文件：{e}"))?;
        let args = vec![
            "--extract-job".into(),
            job_path.display().to_string(),
            "--report".into(),
            report_path.display().to_string(),
        ];

        let (tx, launch) = mpsc::channel();
        std::thread::Builder::new()
            .name("elevation".into())
            .spawn(move || {
                let result = host
                    .elevate_process(&args)
                    .map(|handle| Process { handle, host });
                let _ = tx.send(result);
            })
            .map_err(|e| format!("无法启动权限请求：{e}"))?;
        Ok(Self {
            report: engine::elevate::Report::new(report_path),
            launch,
            process: None,
            _session: session,
            t0: Instant::now(),
            ask_id: 0,
        })
    }
    pub fn exited(&self) -> bool {
        self.process
            .as_ref()
            .is_some_and(|p| p.host.process_exited(p.handle))
    }
    pub fn started(&self) -> bool {
        self.process.is_some()
    }
    pub fn cancel(&self) {
        self.report.cancel()
    }
    pub fn answer(&self, act: ConflictAct, all: bool) -> std::io::Result<()> {
        self.report.answer(self.ask_id, act, all)
    }
    pub fn question(&mut self) -> Option<engine::ConflictReq> {
        let (id, path, compress) = self.report.next_ask(self.ask_id)?;
        self.ask_id = id;
        Some(engine::ConflictReq { path, compress })
    }
    pub fn tick(&mut self, progress: &Progress) -> Option<Result<Summary, Fail>> {
        let starting = self.process.is_none();
        if starting {
            match self.launch.try_recv() {
                Ok(Ok(p)) if p.handle != 0 => self.process = Some(p),
                Ok(Err(1223)) => {
                    return Some(Err(Fail::Other(
                        "权限不足：已取消 UAC 提权，无法写入目标目录".into(),
                    )))
                }
                Ok(Err(code)) => {
                    return Some(Err(Fail::Other(format!(
                        "权限不足：提权失败（错误 {code}），无法写入目标目录"
                    ))))
                }
                Err(mpsc::TryRecvError::Empty) => return None,
                _ => return Some(Err(Fail::Other("提权请求已中断".into()))),
            }
        }
        // Read after observing exit so a final atomic rename cannot be missed.
        let p = self.process.as_ref()?;
        let exited = p.host.process_exited(p.handle);
        let (snap, fin) = self.report.read();
        if starting {
            self.t0 = Instant::now()
                .checked_sub(Duration::from_millis(
                    snap.as_ref().map_or(0, |s| s.elapsed_ms.min(1 << 30)),
                ))
                .unwrap_or_else(Instant::now);
        }
        if let Some(s) = snap {
            progress.restore(&s)
        }
        let Some(fin) = fin else {
            return exited.then(|| Err(Fail::Other("提权进程意外退出，未完成".into())));
        };
        if let Some(f) = fin.fail {
            return Some(Err(f));
        }
        let (in_bytes, out_bytes, files, seconds) = fin.stats.unwrap_or_else(|| {
            let s = progress.snapshot();
            (
                s.total,
                s.done,
                s.files_done,
                self.t0.elapsed().as_secs_f64(),
            )
        });
        Some(Ok(Summary {
            in_bytes,
            out_bytes,
            files,
            seconds,
            dest: fin.dest,
            tops: fin.tops,
            hashes: None,
        }))
    }
}
#[test]
fn permission_probe_never_truncates_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let previous = dir
        .path()
        .join(format!(".mio-uac-{}.tmp", std::process::id()));
    std::fs::write(&previous, b"untouched").unwrap();
    assert!(!check_output(dir.path()));
    assert_eq!(std::fs::read(previous).unwrap(), b"untouched");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
