//! 提权任务：目标目录不可写时由子进程代做（压缩或解压），本进程只显示进度、转交决策

use super::*;

impl App {
    /// 探测输出目录是否可写。失败返回 true 表示需要管理员权限。
    pub(super) fn out_needs_admin(record: &view::desk::Record) -> bool {
        if record.route.per_source() {
            return record
                .opts
                .inputs
                .iter()
                .filter_map(|x| x.parent())
                .any(Self::check_output);
        }
        Self::check_output(&record.opts.out_dir)
    }
    fn check_output(out: &std::path::Path) -> bool {
        if std::fs::create_dir_all(out).is_err() {
            return true;
        }
        let probe = out.join(format!(".mio-uac-{}.tmp", std::process::id()));
        let need = match std::fs::write(&probe, b"") {
            Ok(()) => false,
            Err(e) => {
                e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(5)
            }
        };
        let _ = std::fs::remove_file(&probe);
        need
    }

    /// 目标目录写不进去：用同样的输入、同样的模式提权，让**子进程**去做，
    /// 本进程保留窗口显示进度。
    ///
    /// 输入、输出目录、密码和压缩参数都写进一个临时作业文件（`runas` 起的进程
    /// 不继承环境变量，密码又不能进命令行），子进程按状态文件回传进度。
    /// 详见 `engine::elevate::JobSpec`。
    /// `ShellExecuteEx` 放在工作线程：它要等用户在 UAC 对话框上点确认，同步跑会卡住界面。
    pub(super) fn request_elevation(&mut self, ctx: &egui::Context, record: view::desk::Record) {
        if self.task.elev_rx.is_some() || self.task.elev.is_some() {
            return;
        }
        let tag = format!(
            "mio-uac-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir();
        let job_path = dir.join(format!("{tag}.job"));
        let report_path = dir.join(format!("{tag}.state"));
        // 提权跑的是「这次任务」，不是固定的解压：压缩失败转提权时，
        // 格式 / 算法 / 等级 / 输出名必须一起带过去，否则子进程只能按输入猜。
        let o = &record.opts;
        let compress = o.mode == Mode::Compress;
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
        if let Err(e) = spec.write(&job_path) {
            self.toast(format!("无法创建提权作业文件：{e}"), true);
            return;
        }
        // 子进程回的是同一个 mode，但本进程这一侧要靠它决定标题/日志，
        // 所以先记下来：窗口一变成进度页，就没有「当前页」可看了。
        self.task.src = spec.inputs.first().cloned();
        self.task.elev_extract = !compress;
        self.desk.output = spec.out_name.as_ref().map(|n| spec.out_dir.join(n));
        self.desk.current = Some(record);
        let args = vec![
            "--extract-job".into(),
            job_path.display().to_string(),
            "--report".into(),
            report_path.display().to_string(),
        ];
        let owner = self.taskwin.hwnd.or(self.sys.hwnd).unwrap_or(0);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let r = winfx::elevate_process(&args, owner);
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
        self.task.elev_rx = Some(rx);
        self.task.pending_report = Some(report_path);
        self.toast_job("正在请求管理员权限…", false);
    }

    /// UAC 对话框有结果了：拿到进程句柄就把任务窗口摆出来开始显示进度。
    pub(super) fn poll_elev_start(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.task.elev_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(proc_)) => {
                let report = engine::elevate::Report::new(
                    self.task
                        .pending_report
                        .take()
                        .unwrap_or_else(std::env::temp_dir),
                );
                self.begin_elevated(proc_, report);
                ctx.request_repaint();
            }
            Ok(Err(1223)) => {
                // ERROR_CANCELLED：用户在 UAC 上点了「否」
                if let Some(p) = self.task.pending_report.take() {
                    let _ = std::fs::remove_file(p.with_extension("job"));
                }
                self.toast_job("权限不足：已取消 UAC 提权，无法写入目标目录", true);
                ctx.request_repaint();
            }
            Ok(Err(code)) => {
                if let Some(p) = self.task.pending_report.take() {
                    let _ = std::fs::remove_file(p.with_extension("job"));
                }
                self.toast_job(
                    format!("权限不足：提权失败（错误 {code}），无法写入目标目录"),
                    true,
                );
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.task.elev_rx = Some(rx);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.toast_job("提权请求已中断", true);
            }
        }
    }

    /// 提权子进程开始跑了：一切按普通任务的样子摆好，只是进度来自状态文件。
    pub(super) fn begin_elevated(&mut self, proc_: isize, report: engine::elevate::Report) {
        let extract = self.task.elev_extract;
        self.task.run_is_extract = extract;
        self.desk.details = self.quick;
        self.task.run_is_verify = false;
        self.task.last = None;
        self.taskwin.setup = false;
        self.task.prog = Some(Progress::new());
        // 窗口换成进度页的**这一帧**就把子进程已经写下的快照读进来。
        // 不读的话第一帧是空进度（0%），下一帧直接跳到真实进度——
        // 短任务里就是「进度条凭空闪一下」。
        let (snap, fin) = report.read();
        // 子进程的实际耗时：快照里带着它，别把「等 UAC 的几秒」算进去
        let t0 = snap
            .as_ref()
            .map(|s| Instant::now() - std::time::Duration::from_millis(s.elapsed_ms.min(1 << 30)))
            .unwrap_or_else(Instant::now);
        if let (Some(pr), Some(s)) = (&self.task.prog, &snap) {
            pr.restore(s);
        }
        self.task.conflict = None;
        self.task.conflict_apply = false;
        self.task.elev = Some(Elev {
            proc_,
            report,
            ask_id: 0,
            t0,
        });
        self.task.last_ok = false;
        self.task.banner_t0 = Some(Instant::now());
        self.taskwin.open = true;
        self.taskwin.err = None;
        self.taskwin.rows = None;
        // 句柄和位置**不要**清：窗口已经开着，这一帧只是从准备页（或失败页）换成进度页。
        // 置 None 会让下一帧重新找 HWND 并整套重写 DWM 属性（圆角 / 深色边框），
        // 每次都会先用旧帧重画一遍——用户看到的就是那几下「闪回」。
        self.taskwin.only_err = false;
        self.task.log.clear();
        self.task.log.push(
            if extract {
                "已获得管理员权限 · 提权解压开始"
            } else {
                "已获得管理员权限 · 提权压缩开始"
            }
            .into(),
        );
        // UAC 停留的那几秒里子进程可能早就跑完了（小文件尤其明显）：
        // 结语已经到了就直接摆结果页，别先演一帧「100% 进行中」再跳结束。
        // 这一帧的跳变正是用户看到的「闪」。
        if let Some(fin) = fin {
            self.finish_elevated(fin, t0);
            return;
        }
        self.toast_job(
            if extract {
                "已获得管理员权限，正在解压"
            } else {
                "已获得管理员权限，正在压缩"
            },
            false,
        );
    }

    /// 提权任务进行中：读状态文件还原进度，转交同名冲突，子进程退出后收尾。
    pub(super) fn poll_elev(&mut self, ctx: &egui::Context) {
        let Some(elev) = &self.task.elev else {
            return;
        };
        let report = elev.report.clone();
        let proc_ = elev.proc_;
        let t0 = elev.t0;
        let (snap, fin) = report.read();
        // 先把快照落到进度上——结语行带的是最后一帧，收尾时的汇总和「对勾」都靠它
        if let Some(s) = &snap {
            if let Some(pr) = &self.task.prog {
                pr.restore(s);
            }
        }
        if let Some(fin) = fin {
            self.finish_elevated(fin, t0);
            return;
        }
        // 子进程挂起的冲突：交给现有的冲突弹窗
        if self.task.conflict.is_none() {
            if let Some((id, path, compress)) = report.take_ask() {
                self.task.conflict = Some(engine::ConflictReq { path, compress });
                self.task.conflict_apply = false;
                if let Some(e) = self.task.elev.as_mut() {
                    e.ask_id = id;
                }
                self.ui.dlg_t0 = Instant::now();
                self.ask_attention();
            }
        }
        // 进程先于结语退出（被杀 / 崩溃）
        if winfx::process_exited(proc_) {
            // 不在这里 sleep：那会把 UI 线程卡住，DWM 反手就画半帧。
            // 结语是「临时文件 + 原子替换」写出来的，进程退出即代表文件已就位，
            // 直接读一次就是最终版；读不到才是真的意外退出。
            let (snap2, fin2) = report.read();
            if let Some(s) = &snap2 {
                if let Some(pr) = &self.task.prog {
                    pr.restore(s);
                }
            }
            let fin = fin2.unwrap_or(engine::elevate::Final {
                fail: Some(engine::Fail::Other("提权进程意外退出，未完成".into())),
                dest: self.resolve_out(),
                tops: Vec::new(),
                stats: None,
            });
            self.finish_elevated(fin, t0);
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
    }

    /// 提权子进程结束：按普通任务的口径收尾
    pub(super) fn finish_elevated(&mut self, fin: engine::elevate::Final, t0: Instant) {
        if let Some(e) = self.task.elev.take() {
            winfx::close_process(e.proc_);
            e.report.cleanup();
        }
        self.task.gate = None;
        self.task.banner_t0 = None;
        self.task.conflict = None;
        let seconds = t0.elapsed().as_secs_f64();
        match fin.fail {
            Some(fail) => self.finish_fail(fail, true),
            None => {
                let (in_bytes, out_bytes, files, seconds) = fin.stats.unwrap_or_else(|| {
                    let s = self
                        .task
                        .prog
                        .as_ref()
                        .map(|p| p.snapshot())
                        .unwrap_or_default();
                    (s.total, s.done, s.files_done, seconds)
                });
                self.finish_ok(Summary {
                    in_bytes,
                    out_bytes,
                    files,
                    seconds,
                    dest: fin.dest,
                    tops: fin.tops,
                    hashes: None,
                });
            }
        }
    }
}
