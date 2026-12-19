//! 任务生命周期：开始、轮询、收尾、取消、同名冲突应答

use super::*;
use engine::conflicts::Route;
use view::desk::Record;

impl App {
    /// 取消当前任务：普通任务置取消标志，提权子进程写 `.cancel` 文件
    pub(super) fn cancel_job(&self) {
        if let Some(j) = &self.task.job {
            j.cancel();
        }
        if let Some(e) = &self.task.elev {
            e.report.cancel();
        }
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
        winfx::attention(self.taskwin.hwnd.or(self.sys.hwnd).unwrap_or(0));
    }

    pub(super) fn start(&mut self, ctx: &egui::Context) {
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
        // 解压页里混进了非归档（拖错文件、快捷方式）就先拦下来：
        // 让它跑起来只会得到一个「无法识别的归档格式」的红窗，
        // 而且还要等引擎读完文件头才知道。
        if mode == Mode::Extract && self.list().len() == 1 {
            for p in self.list() {
                let ok = crate::engine::archive::sniff(p)
                    .map(|d| d.container != crate::engine::archive::Container::Unknown)
                    .unwrap_or(false);
                if !ok {
                    let name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| p.display().to_string());
                    self.toast(format!("「{name}」不是压缩包；要压缩它请切到压缩页"), true);
                    return;
                }
            }
        }
        let opts = JobOptions {
            mode,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            sfx_icon: self.opt.sfx_icon.clone(),
            sfx_title: self.opt.sfx_title.clone(),
            sfx_desktop: self.opt.sfx_desktop,
            codec: self.opt.codec,
            volume_mb: self.opt.vol_mb,
            head_encrypt: self.opt.head_encrypt,
            solid: self.opt.solid,
            dict_mb: self.opt.dict_mb,
            threads: self.opt.threads.max(1),
            verify: self.opt.verify,
            inputs: self.list().clone(),
            out_dir: self.resolve_out(),
            // 界面永远给出完整文件名（自定义或推导）：名字只在这一处算，
            // 卡片上的说明、任务窗口底栏、引擎落盘才一致。解压不用这个名字，
            // 落点由包内结构决定
            out_name: if mode == Mode::Compress {
                Some(self.out_file_name())
            } else {
                None
            },
            // 压缩读压缩页自己的密码框；解压才用解压页那个，两页不串
            password: {
                let src = if mode == Mode::Compress {
                    &self.pw.comp_pw
                } else {
                    &self.pw.password
                };
                if src.is_empty() {
                    None
                } else {
                    Some(src.clone())
                }
            },
            entries: None,
        };
        let mut record = self.prepare_job(opts);
        record.same_dir = self.opt.same_dir;
        if self.desk.queue.waiting.is_empty() && !self.busy() {
            self.desk.queue.hold = false;
        }
        if self.enqueueing() {
            self.desk.queue.waiting.push_back(record);
            self.toast(
                format!("已加入队列，等待中 {} 项", self.desk.queue.waiting.len()),
                false,
            );
            return;
        }
        self.desk.failed = None;
        record.elevated = !winfx::is_admin() && Self::out_needs_admin(&record);
        self.launch_record(ctx, record);
    }

    /// 对单个归档做完整性校验 + 哈希。预览窗口和任务结果页共用。
    pub(super) fn start_verify(&mut self, src: PathBuf) {
        let pw = self.pw.password.clone();
        let opts = JobOptions {
            mode: Mode::Verify,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            sfx_icon: self.opt.sfx_icon.clone(),
            sfx_title: self.opt.sfx_title.clone(),
            sfx_desktop: self.opt.sfx_desktop,
            codec: self.opt.codec,
            volume_mb: self.opt.vol_mb,
            head_encrypt: self.opt.head_encrypt,
            solid: self.opt.solid,
            dict_mb: self.opt.dict_mb,
            threads: self.opt.threads.max(1),
            verify: false,
            inputs: vec![src],
            out_dir: self.resolve_out(),
            out_name: None,
            password: if pw.is_empty() { None } else { Some(pw) },
            entries: None,
        };
        self.begin_job(opts, Mode::Verify);
    }

    /// 起一个任务并把界面切到进度页。`start` 与预览窗口的「解压选中项」共用这一条：
    /// 两条路都要弹同一扇任务窗口，界面状态（横幅、结果、冲突闸门）必须一致。
    pub(super) fn begin_job(&mut self, opts: JobOptions, mode: Mode) {
        if self.busy() {
            return;
        }
        self.desk.failed = None;
        debug_assert_eq!(opts.mode, mode);
        let record = self.prepare_job(opts);
        self.launch_local(record);
    }

    fn prepare_job(&mut self, opts: JobOptions) -> Record {
        let mut record = if opts.mode == Mode::Extract && opts.entries.is_none() {
            let route = self.desk.route(opts.inputs.len() > 1);
            let policy = self.desk.conflict;
            self.desk.conflict = self.desk.saved_conflict();
            Record::new(opts, route, policy)
        } else {
            Record::new(opts, Route::Smart, None)
        };
        record.open_after = self.opt.open_after;
        record.save_note = self.pw.save_pw.then(|| self.pw.save_note.clone());
        record
    }

    pub(super) fn launch_record(&mut self, ctx: &egui::Context, record: Record) {
        if record.elevated {
            self.request_elevation(ctx, record);
        } else {
            self.launch_local(record);
        }
    }

    fn launch_local(&mut self, record: Record) {
        self.taskwin.setup = false;
        let opts = &record.opts;
        let mode = opts.mode;
        let src = opts.inputs.first().cloned();
        let threads = opts.threads;
        let algo = opts.algo;
        self.desk.details = self.quick;
        self.desk.output = opts.out_name.as_ref().map(|n| opts.out_dir.join(n));
        let gate = Conflicts::routed(record.route);
        gate.set_policy(record.policy);
        let job = engine::start_with(opts.clone(), gate);
        self.desk.current = Some(record);
        self.task.run_is_extract = mode == Mode::Extract;
        self.task.run_is_verify = mode == Mode::Verify;
        self.task.src = src;
        self.task.prog = Some(job.prog.clone());
        self.task.gate = Some(job.conflicts.clone());
        self.task.conflict = None;
        self.task.conflict_apply = false;
        self.task.job = Some(job);
        // 新任务开始：上一次的结果只留着显示，不能再当成本次结果去「打开文件夹」
        self.task.last_ok = false;
        self.task.last = None;
        self.task.banner_t0 = Some(Instant::now());
        // 任务一开就弹自己的窗口：主界面可以继续用来加下一批文件
        self.taskwin.open = true;
        self.taskwin.err = None;
        self.taskwin.rows = None;
        // 快捷模式 / 截图模式画在根窗口上：窗口不会重建，句柄一直有效。
        // 置空只会让下一帧重写一遍 DWM 属性，白闪一下。
        if !self.quick && !self.task_root {
            self.taskwin.hwnd = None;
            self.taskwin.placed = false;
        }
        self.taskwin.only_err = false;
        self.task.log.clear();
        self.task.log.push(format!(
            "开始{} · {} 线程 · {}",
            match mode {
                Mode::Compress => "压缩",
                Mode::Extract => "解压",
                Mode::Verify => "校验",
            },
            threads,
            algo.label()
        ));
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(job) = &self.task.job {
            while let Ok(e) = job.rx.try_recv() {
                events.push(e);
            }
        }
        let mut done = false;
        for e in events {
            match e {
                Event::Log(s) => self.task.log.push(s),
                Event::Finished(res) => {
                    done = true;
                    match res {
                        Ok(s) => self.finish_ok(s),
                        Err(fail) => self.finish_fail(fail, false),
                    }
                }
            }
        }
        if done {
            self.task.job = None;
            self.task.gate = None;
            self.task.conflict = None;
            self.task.banner_t0 = None;
        }
        // 任务中途才发现目标目录不可写：收尾后再发起提权
        if self.task.job.is_none() {
            if let Some(record) = self.task.elev_pending.take() {
                self.request_elevation(ctx, record);
            }
        }
        // 后台撞到同名文件：取一条请求出来弹窗；弹窗没答完之前不再取新的
        if self.task.conflict.is_none() {
            if let Some(req) = self.task.gate.as_ref().and_then(|g| g.take()) {
                self.task.conflict = Some(req);
                self.task.conflict_apply = false;
                self.ui.dlg_t0 = Instant::now();
                self.ask_attention();
            }
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        let expired = self
            .ui
            .toast
            .as_ref()
            .map(|(_, t, _)| t.elapsed().as_secs_f32() > 4.0)
            .unwrap_or(false);
        if expired {
            self.ui.toast = None;
        } else if self.ui.toast.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    /// 任务成功：写日志、密码入库、按需打开目录。普通任务与提权子进程共用。
    pub(super) fn finish_ok(&mut self, s: Summary) {
        self.taskwin.err = None;
        if let (Some(batch), Some(current)) = (&mut self.desk.failed, &self.desk.current) {
            batch.resolve(&current.opts.inputs);
            if batch.items.is_empty() {
                self.desk.failed = None;
            }
        }
        self.task.log.push(format!(
            "完成 · 输出 {} · 耗时 {:.2}s · 平均 {}/s",
            widgets::human_bytes(s.out_bytes),
            s.seconds,
            widgets::human_bytes((s.in_bytes as f64 / s.seconds.max(0.001)) as u64)
        ));
        let pw = self
            .desk
            .current
            .as_ref()
            .and_then(|r| r.opts.password.clone())
            .unwrap_or_default();
        let open_after = self.desk.current.as_ref().is_some_and(|r| r.open_after);
        let save_note = self.desk.current.as_ref().and_then(|r| r.save_note.clone());
        let name = self
            .desk
            .current
            .as_ref()
            .map(|r| r.name.clone())
            .unwrap_or_default();
        self.desk
            .finish(format!("已完成   ·   {:.1} 秒", s.seconds));
        self.persist_history();
        self.task.last = Some(s);
        self.task.last_ok = true;
        let mut vault_error = None;
        // 密码只有在解压真正成功后才证明是对的，此时才入库
        if let Some(saved) = save_note.filter(|_| !pw.is_empty() && self.task.run_is_extract) {
            // 备注默认取归档文件名：自动收集时也要保证库里的每一条都能认出来
            let note = if saved.trim().is_empty() {
                self.task
                    .src
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "解压密码".into())
            } else {
                saved.trim().to_string()
            };
            match self.pw.vault.remember(&pw, &note) {
                Ok(true) => {
                    self.task.log.push(format!(
                        "已存入常用密码库（{} 个）",
                        self.pw.vault.entries.len()
                    ));
                    self.toast_job("操作完成 · 密码已存入常用库", false);
                }
                Ok(false) => self
                    .task
                    .log
                    .push("该密码已在常用密码库中，已刷新使用记录".into()),
                Err(e) => {
                    self.task.log.push(e.clone());
                    vault_error = Some(e);
                }
            }
            // 备注是这次归档的用途；下一次换归档要重新写，避免张冠李戴
            if vault_error.is_none() && self.pw.save_note == saved {
                self.pw.save_note.clear();
            }
        }
        // 勾了「完成后打开所在目录」就自动定位过去。
        // 解压进的是新建的那个文件夹，不是输出根目录。
        //
        // **不能在本帧同步 spawn**：收尾和结果页渲染在同一帧里，explorer 恰好在这时
        // 抢走前台激活权，会和我们抢同一份 DWM 表面——用户看到的就是「任务完成瞬间
        // 闪几下」，等 explorer 窗口稳住才恢复。推迟到界面已经静止再拉起来，
        // 抢焦点就只是正常的系统行为，不再和我们的重绘打架。
        if self.desk.failed.is_none() {
            self.toast(format!("已完成 · {name}"), false);
            self.ask_attention();
        }
        if let Some(e) = vault_error {
            self.toast_job(format!("解压完成，密码未保存：{e}"), true);
        }
        if open_after && self.desk.failed.is_none() {
            let target = self.open_target();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(350));
                sysdlg::reveal_dir(&target);
            });
        }
    }

    pub(super) fn prompt_for_archive(&mut self, record: Record, wrong: bool) {
        let source = record.opts.inputs.first();
        let suggested = source.and_then(|path| self.pw.vault.matching_archive(path));
        let attempted = record.opts.password.as_deref().unwrap_or_default();
        let pw = suggested
            .filter(|e| e.password != attempted)
            .map(|e| e.password.clone())
            .unwrap_or_else(|| attempted.to_owned());
        let note = if self.pw.save_note.is_empty() || self.desk.failed.is_some() {
            source
                .map(|path| engine::archive::base_stem(path))
                .unwrap_or_default()
        } else {
            self.pw.save_note.clone()
        };
        self.pw.pw_ask = Some(PwAsk {
            pw,
            retry: Some(record),
            note,
            reveal: false,
            save: self.pw.save_pw,
            error: wrong.then(|| "这个密码不对，再试一次".into()),
            focus: true,
            pick: false,
        });
        self.ui.dlg_t0 = Instant::now();
        self.ask_attention();
    }

    /// 任务失败 / 取消。普通任务与提权子进程共用；
    /// `elevated` 为真表示这次本来就是提权跑的，不能再触发提权（否则会无限重试）。
    pub(super) fn finish_fail(&mut self, fail: engine::Fail, elevated: bool) {
        let msg = if let (engine::Fail::Batch(items), Some(current)) = (&fail, &self.desk.current) {
            let total = current.opts.inputs.len();
            let mut items = items.clone();
            items.retain(|(index, _)| *index < total);
            let count = items.len();
            self.desk.failed = Some(view::desk::FailedBatch {
                record: current.clone(),
                items,
            });
            format!(
                "共 {total} 个归档，成功 {} 个，未解压 {count} 个",
                total.saturating_sub(count)
            )
        } else {
            if let (Some(batch), Some(current)) = (&mut self.desk.failed, &self.desk.current) {
                if !fail.is_cancel() && current.opts.inputs.len() == 1 {
                    for (i, reason) in &mut batch.items {
                        if batch.record.opts.inputs[*i] == current.opts.inputs[0] {
                            *reason = fail.clone();
                        }
                    }
                }
            }
            fail.to_string()
        };
        let cancelled = fail.is_cancel();
        if !self.desk.queue.waiting.is_empty() {
            self.desk.queue.hold = true;
        }
        let retry = self.desk.current.clone();
        self.desk.details = true;
        self.desk.finish(if cancelled {
            "已取消".into()
        } else {
            format!("失败   ·   {msg}")
        });
        self.persist_history();
        // 任务窗口把它顶在列表上方：用户先看到原因，再看清单
        self.taskwin.err = Some(if cancelled {
            ("任务已取消，未完成的文件没有写入。".into(), false)
        } else {
            (msg.clone(), true)
        });
        if cancelled {
            // 主动取消不是错误，别用红色失败提示吓人
            self.task.log.push("已取消".into());
            self.toast_job("已取消", false);
            return;
        }
        self.task.log.push(format!("失败：{msg}"));
        // 按失败原因的类型处理，不再靠错误文本猜：
        // 密码问题是最常见的失败原因——与其让用户回卡片再点一次，
        // 不如就地弹窗补输，确认后直接重跑
        let mut hint: Option<String> = None;
        match &fail {
            engine::Fail::NeedPassword | engine::Fail::WrongPassword
                if self.task.run_is_extract =>
            {
                let empty = matches!(fail, engine::Fail::NeedPassword);
                self.task.log.push(
                    if empty {
                        "提示：该归档已加密，已在弹窗里等你输入密码。"
                    } else {
                        "提示：密码不对，已在弹窗里等你重试。"
                    }
                    .into(),
                );
                if let Some(record) = retry {
                    self.prompt_for_archive(record, !empty);
                }
            }
            engine::Fail::AccessDenied(_) if !elevated && !winfx::is_admin() => {
                // 只有「输出目录写不进去」才值得提权。输出目录本身可写，
                // 说明失败的是读取输入（文件被别的程序独占、或没有读权限）：
                // 这时候弹 UAC 解决不了问题，重跑一次还是同一处失败。
                if let Some(mut record) = retry.filter(|r| {
                    r.opts.entries.is_none()
                        && r.opts.mode != Mode::Verify
                        && Self::out_needs_admin(r)
                }) {
                    record.elevated = true;
                    self.task.elev_pending = Some(record);
                } else {
                    self.task
                        .log
                        .push("输出目录可写，失败发生在读取输入：文件可能正被其他程序占用".into());
                    hint = Some("读取失败：文件可能正被其他程序占用，关掉占用它的程序再试".into());
                }
            }
            _ => {}
        }
        self.toast_job(hint.unwrap_or_else(|| format!("失败：{msg}")), true);
    }

    /// 把用户决定回传给后台线程；选「取消」同时中止整个任务。
    pub(super) fn answer_conflict(&mut self, act: ConflictAct) {
        let all = self.task.conflict_apply;
        if let Some(g) = &self.task.gate {
            g.answer(act, all);
        }
        // 提权子进程的冲突：答案写进 .ans 文件
        if let Some(e) = &self.task.elev {
            e.report.answer(e.ask_id, act, all);
        }
        self.task.conflict = None;
        self.task.conflict_apply = false;
        if act == ConflictAct::Cancel {
            self.cancel_job();
            self.task.log.push("已取消：用户选择不覆盖同名文件".into());
            self.toast_job("已取消任务", false);
        }
    }
}
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::{fs, io::Write, time::Duration};

    fn run(record: &Record) -> Result<Summary, engine::Fail> {
        let gate = Conflicts::routed(record.route);
        gate.set_policy(record.policy);
        let job = engine::start_with(record.opts.clone(), gate);
        loop {
            if let Event::Finished(result) = job.rx.recv_timeout(Duration::from_secs(30)).unwrap() {
                return result;
            }
        }
    }

    fn archive(path: &std::path::Path, pw: &str) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for name in ["selected.txt", "other.txt"] {
            let options = zip::write::SimpleFileOptions::default()
                .with_aes_encryption(zip::AesMode::Aes256, pw);
            zip.start_file(name, options).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    pub(in crate::app) fn extraction(inputs: Vec<PathBuf>, out_dir: PathBuf) -> Record {
        let opts = JobOptions {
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
            threads: 1,
            verify: false,
            inputs,
            out_dir,
            out_name: None,
            password: None,
            entries: None,
        };
        Record::new(opts, Route::Direct, Some(ConflictAct::Skip))
    }

    #[test]
    fn batch_passwords_are_applied_to_individual_archives() {
        let root = std::env::temp_dir().join(format!("mio-passwords-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let inputs: Vec<_> = ["one.zip", "two.zip", "three.zip"]
            .map(|n| root.join(n))
            .into();
        for (src, pw) in inputs.iter().zip(["one", "two", "three"]) {
            archive(src, pw);
        }
        let mut record = extraction(inputs, root.clone()).with_password("one".into());
        record.route = Route::SourceSmart;
        let Err(engine::Fail::Batch(items)) = run(&record) else {
            panic!("expected partial failure")
        };
        assert_eq!(items.len(), 2);
        assert!(items
            .iter()
            .all(|(_, e)| matches!(e, engine::Fail::WrongPassword)));
        let mut batch = view::desk::FailedBatch { record, items };
        for (index, pw) in [(2, "three"), (1, "two")] {
            let retry = batch.retry(Some(index)).unwrap().with_password(pw.into());
            assert_eq!(retry.name, format!("{pw}.zip"));
            run(&retry).unwrap();
            batch.resolve(&retry.opts.inputs);
        }
        assert!(batch.items.is_empty());
        for name in ["one", "two", "three"] {
            assert!(root.join(name).join("selected.txt").is_file());
            assert!(!root.join(format!("{name} (1)")).exists());
            assert!(!root.join(format!("{name} (2)")).exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn history_restores_settings_without_password_or_once_only_overwrite() {
        let mut record =
            extraction(vec!["a.zip".into()], "output".into()).with_password("pw".into());
        record.route = Route::SourceFolders;
        record.policy = Some(ConflictAct::Overwrite);
        let mut desk = view::desk::Desk::default();
        desk.current = Some(record);
        desk.finish("ok".into());
        let mut saved = desk.history.remove(0);
        assert!(saved.opts.password.is_none() && saved.encrypted);
        saved.restore_extraction(&mut desk);
        assert_eq!(desk.route(true), Route::SourceFolders);
        assert_eq!(desk.conflict, None);
        saved.policy = Some(ConflictAct::Skip);
        saved.restore_extraction(&mut desk);
        assert_eq!(desk.conflict, Some(ConflictAct::Skip));
        saved.opts.mode = Mode::Compress;
        saved.opts.format = Format::SevenZ;
        saved.opts.algo = Algo::Xz;
        saved.opts.level = 7;
        saved.opts.out_name = Some("backup.7z".into());
        saved.opts.head_encrypt = true;
        saved.opts.volume_mb = 123;
        saved.opts.dict_mb = 64;
        let restored = saved.restore_compression(true);
        assert_eq!(restored.format, Format::SevenZ);
        assert_eq!(restored.algo, Algo::Xz);
        assert_eq!(
            (restored.level, restored.vol_mb, restored.dict_mb),
            (7, 123, 64)
        );
        assert!(restored.head_encrypt && restored.open_after);
        assert_eq!(restored.out_dir, "output");
        assert_eq!(restored.out_name, "backup.7z");
    }

    #[test]
    fn cancelled_batch_stops_before_next_archive() {
        let root = std::env::temp_dir().join(format!("mio-stop-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let src = root.join("a.zip");
        let next = root.join("b.zip");
        archive(&src, "pw");
        archive(&next, "pw");
        let out = root.join("out");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("selected.txt"), b"original").unwrap();
        let mut record = extraction(vec![src, next], out.clone()).with_password("pw".into());
        record.policy = Some(ConflictAct::Cancel);
        assert!(matches!(run(&record), Err(engine::Fail::Cancelled)));
        assert_eq!(fs::read(out.join("selected.txt")).unwrap(), b"original");
        assert!(!out.join("other.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_retries_only_the_broken_archive() {
        let root = std::env::temp_dir().join(format!("mio-batch-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let bad = root.join("broken.zip");
        let good = root.join("good.zip");
        let out = root.join("out");
        fs::write(&bad, b"PK malformed").unwrap();
        archive(&good, "pw");
        let mut record =
            extraction(vec![bad.clone(), good], out.clone()).with_password("pw".into());
        record.route = Route::Folders;
        let Err(engine::Fail::Batch(items)) = run(&record) else {
            panic!("expected partial failure")
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, 0);
        assert!(out.join("good/selected.txt").is_file());
        let batch = view::desk::FailedBatch { record, items };
        archive(&bad, "pw");
        let retry = batch.retry(None).unwrap();
        assert_eq!(retry.opts.inputs, [bad]);
        run(&retry).unwrap();
        assert!(out.join("broken/selected.txt").is_file());
        assert!(!out.join("good (2)").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn password_retry_keeps_selection_and_destination() {
        let root = std::env::temp_dir().join(format!("mio-selection-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let src = root.join("secret.zip");
        let out = root.join("custom");
        archive(&src, " my password ");
        let mut record = extraction(vec![src], out.clone());
        record.opts.entries = Some(vec!["selected.txt".into()]);
        assert!(matches!(run(&record), Err(engine::Fail::NeedPassword)));
        let retry = record.with_password(" my password ".into());
        assert_eq!(retry.route, Route::Direct);
        assert_eq!(retry.policy, Some(ConflictAct::Skip));
        assert_eq!(run(&retry).unwrap().files, 1);
        assert_eq!(fs::read(out.join("selected.txt")).unwrap(), b"selected.txt");
        assert!(!out.join("other.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
