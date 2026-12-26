//! Translate input into task intents and project service events onto windows.
use super::*;
use engine::conflicts::Route;
use queue::PendingJob;
use tasks::Notice;
pub(super) struct TaskHost {
    pub desktop: Arc<dyn crate::platform::Desktop>,
    pub files: Arc<dyn mio_platform::FileManager>,
    pub owner: Arc<std::sync::atomic::AtomicIsize>,
}
impl tasks::Host for TaskHost {
    fn is_admin(&self) -> bool {
        self.desktop.is_admin()
    }
    fn elevate_process(&self, args: &[String]) -> Result<isize, u32> {
        self.desktop
            .elevate_process(args, self.owner.load(std::sync::atomic::Ordering::Relaxed))
    }
    fn process_exited(&self, h: isize) -> bool {
        self.desktop.process_exited(h)
    }
    fn close_process(&self, h: isize) {
        self.desktop.close_process(h)
    }
    fn reveal(&self, p: &std::path::Path) {
        // Give the result window time to settle before Explorer takes focus.
        std::thread::sleep(std::time::Duration::from_millis(350));
        let _ = self.files.reveal_dir(p);
    }
}
impl App {
    pub(super) fn cancel_job(&self) {
        self.jobs.cancel(self.task.run)
    }
    pub(super) fn enqueueing(&self) -> bool {
        !self.quick && (self.busy() || !self.work.queue.waiting.is_empty())
    }
    /// 属于任务窗口的轻提示。任务跑起来以后用户盯着的是任务窗口，
    /// 这时把「已取消 / 失败原因 / 密码已入库」弹在主窗口等于没弹。
    pub(super) fn toast_job(&mut self, msg: impl Into<String>, err: bool) {
        self.toast(msg, err);
        self.ui.toast_task = true;
    }

    /// 任务卡住等用户拍板：提醒用户回到画着决策弹窗的那扇窗
    /// （任务窗口开着就是它，否则是兜底承接弹窗的主窗口）。
    ///
    /// 这里**不碰窗口属性**：弹窗是自绘的，不抢激活权，不需要丢旧帧；
    /// 反过来 `refresh()` 里的 `SWP_FRAMECHANGED` 会让 DWM 重算一次圆角与边框，
    /// 本身就够闪一下。窗口是否在前台由 `attention` 自己判断。
    pub(super) fn ask_attention(&self) {
        self.sys
            .desktop
            .attention(self.task_hwnd.or(self.sys.hwnd).unwrap_or(0));
    }

    pub(super) fn start(&mut self, _ctx: &mioui::Context) {
        if self.quick && self.busy() {
            return;
        }
        if self.list().is_empty() {
            self.toast("请先添加输入文件", true);
            return;
        }
        if let Some(why) = self.start_blocker() {
            self.toast(why, true);
            return;
        }
        let mode = if self.ui.page == Page::Extract {
            Mode::Extract
        } else {
            Mode::Compress
        };
        let opts = self.opt.job(
            mode,
            self.list().clone(),
            self.resolve_out(),
            (mode == Mode::Compress).then(|| self.out_file_name()),
            if mode == Mode::Compress {
                &self.pw.comp_pw
            } else {
                &self.pw.password
            },
        );
        let r = self.prepare_job(opts);
        self.jobs.submit(r);
    }
    /// 对单个归档做完整性校验 + 哈希。预览窗口和任务结果页共用。
    pub(super) fn start_verify(&mut self, src: PathBuf) {
        let opts = self.opt.job(
            Mode::Verify,
            vec![src],
            self.resolve_out(),
            None,
            &self.pw.password,
        );
        self.begin_job(opts, Mode::Verify);
    }

    /// 起一个任务并把界面切到进度页。`start` 与预览窗口的「解压选中项」共用这一条：
    /// 两条路都要弹同一扇任务窗口，界面状态（横幅、结果、冲突闸门）必须一致。
    pub(super) fn begin_job(&mut self, opts: JobOptions, mode: Mode) {
        if self.busy() {
            return;
        }
        debug_assert_eq!(opts.mode, mode);
        let record = self.prepare_job(opts);
        self.jobs.start_now(record);
    }

    fn prepare_job(&mut self, opts: JobOptions) -> PendingJob {
        let mut record = if opts.mode == Mode::Extract && opts.entries.is_none() {
            let route = self.desk.route(opts.inputs.len() > 1);
            let policy = self.desk.conflict;
            self.desk.conflict = self.desk.saved_conflict();
            PendingJob::new(opts, route, policy)
        } else {
            PendingJob::new(opts, Route::Smart, None)
        };
        record.open_after = self.opt.open_after;
        record.save_note = self.pw.save_pw.then(|| self.pw.save_note.clone());
        record
    }

    pub(super) fn poll(&mut self, ctx: &mioui::Context) {
        self.task_owner.store(
            self.task_hwnd.or(self.sys.hwnd).unwrap_or_default(),
            std::sync::atomic::Ordering::Relaxed,
        );
        while let Some(n) = self.jobs.next_notice() {
            match n {
                Notice::State(state) => {
                    self.task.run = state.run;
                    self.work.current = state.current;
                    self.work.queue = state.queue;
                    self.work.failed = state.failed;
                }
                Notice::Started(start) => {
                    self.taskwin.setup = false;
                    self.desk.details = true;
                    self.task.run = start.run;
                    self.task.can_pause = start.can_pause;
                    self.task.run_is_extract = start.current.mode == Mode::Extract;
                    self.task.run_is_verify = start.current.mode == Mode::Verify;
                    self.task.src = start.source;
                    self.work.output = start.output;
                    self.task.prog = Some(start.progress);
                    self.task.conflict = None;
                    self.task.conflict_apply = false;
                    self.task.archive = None;
                    self.task.last_ok = false;
                    self.task.last = None;
                    self.task.archive_available = false;
                    self.taskwin.open = true;
                    self.task_error = None;
                    self.taskwin.rows = None;
                    self.taskwin.only_err = false;
                    if !start.elevated && !self.quick && !self.task_root {
                        self.task_hwnd = None;
                        self.taskwin.placed = false;
                    }
                    if start.elevated {
                        self.toast_job(
                            if self.task.run_is_extract {
                                "已获得管理员权限，正在解压"
                            } else {
                                "已获得管理员权限，正在压缩"
                            },
                            false,
                        )
                    }
                }
                Notice::Finished {
                    result,
                    name,
                    complete,
                    archive,
                } => {
                    self.work.current = None;
                    self.task.conflict = None;
                    self.task.archive_available = archive.is_some();
                    self.task.archive = archive;
                    match result {
                        Ok(s) => {
                            self.task.last = Some(s);
                            self.task.last_ok = true;
                            self.task_error = None;
                            if complete {
                                self.toast(format!("已完成 · {name}"), false);
                                self.ask_attention()
                            }
                        }
                        Err((msg, hard)) => {
                            self.desk.details = true;
                            self.taskwin.only_err = hard;
                            self.toast_job(
                                if hard {
                                    format!("失败：{msg}")
                                } else {
                                    "已取消".into()
                                },
                                hard,
                            );
                            self.task_error = Some((msg, hard));
                        }
                    }
                }
                Notice::Conflict(id, req) => {
                    self.task.question = id;
                    self.task.conflict = Some(req);
                    self.task.conflict_apply = false;
                    self.ask_attention()
                }
                Notice::Answered => {
                    self.task.conflict = None;
                    self.task.conflict_apply = false
                }
                Notice::Message(msg, err) => self.toast_job(msg, err),
                Notice::Rejected(msg) => {
                    self.work.current = None;
                    // A local operation may have handed off to elevation before rejection.
                    if self.task.prog.is_some() && !self.task.last_ok && self.task_error.is_none() {
                        self.task_error = Some((msg.clone(), true));
                    }
                    self.toast_job(msg, true)
                }
                Notice::Saved(saved, new) => {
                    self.vault = Vault::load();
                    if self.pw.save_note == saved {
                        self.pw.save_note.clear()
                    }
                    if new {
                        self.toast_job("操作完成 · 密码已存入常用库", false)
                    }
                }
                Notice::Password {
                    wrong,
                    name,
                    password,
                    note,
                } => {
                    self.pw.pw_ask = Some(PwAsk {
                        pw: password,
                        archive: Some(name),
                        note: if self.pw.save_note.is_empty() || self.work.failed.is_some() {
                            note
                        } else {
                            self.pw.save_note.clone()
                        },
                        reveal: false,
                        save: self.pw.save_pw,
                        error: wrong.then(|| "这个密码不对，再试一次".into()),
                        focus: true,
                        pick: false,
                    });
                    self.ui.pw_session += 1;
                    self.ask_attention();
                }
            }
        }
        if self.jobs.running() && self.task.conflict.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }
    pub(super) fn answer_conflict(&mut self, act: ConflictAct) {
        self.jobs
            .answer(self.task.question, act, self.task.conflict_apply)
    }
}
