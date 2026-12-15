//! 任务生命周期：开始、轮询、收尾、取消、同名冲突应答

use super::*;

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
        if self.busy() {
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
        if mode == Mode::Extract {
            for p in self.list() {
                let ok = crate::engine::archive::sniff(p)
                    .map(|d| d.container != crate::engine::archive::Container::Unknown)
                    .unwrap_or(false);
                if !ok {
                    let name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| p.display().to_string());
                    self.toast(
                        format!("「{name}」不是压缩包；要压缩它请切到压缩页"),
                        true,
                    );
                    return;
                }
            }
        }
        // 写不进目标目录（Program Files / 公共桌面 / 系统盘根等）时先走 UAC，
        // 用同一批输入提权重启，而不是让任务在后台报一串失败。
        // 压缩和解压都要走这条：提权作业里带着 mode 和压缩参数（见 `JobSpec`）。
        if !winfx::is_admin() && self.out_needs_admin() {
            self.request_elevation(ctx);
            return;
        }
        let opts = JobOptions {
            mode,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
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
                let src = if mode == Mode::Compress { &self.pw.comp_pw } else { &self.pw.password };
                if src.trim().is_empty() {
                    None
                } else {
                    Some(src.clone())
                }
            },
            entries: None,
        };
        self.begin_job(opts, mode);
    }

    /// 对单个归档做完整性校验 + 哈希。预览窗口和任务结果页共用。
    pub(super) fn start_verify(&mut self, src: PathBuf) {
        // 7z.dll 打不开 CSA；解压过程本身会逐块验哈希，这里不假装能测
        if let Ok(d) = crate::engine::archive::sniff(&src) {
            if d.container == crate::engine::archive::Container::Csa {
                self.toast("CSA 容器暂不支持独立校验；解压时会逐块验证", true);
                return;
            }
        }
        let pw = self.pw.password.clone();
        let opts = JobOptions {
            mode: Mode::Verify,
            format: self.opt.format,
            algo: self.opt.algo,
            level: self.opt.level,
            block_mb: self.opt.block_mb,
            volume_mb: self.opt.vol_mb,
            head_encrypt: self.opt.head_encrypt,
            solid: self.opt.solid,
            dict_mb: self.opt.dict_mb,
            threads: self.opt.threads.max(1),
            verify: false,
            inputs: vec![src],
            out_dir: self.resolve_out(),
            out_name: None,
            password: if pw.trim().is_empty() {
                None
            } else {
                Some(pw)
            },
            entries: None,
        };
        self.begin_job(opts, Mode::Verify);
    }

    /// 起一个任务并把界面切到进度页。`start` 与预览窗口的「解压选中项」共用这一条：
    /// 两条路都要弹同一扇任务窗口，界面状态（横幅、结果、冲突闸门）必须一致。
    pub(super) fn begin_job(&mut self, opts: JobOptions, mode: Mode) {
        // 快捷模式：准备页收起，切到进度页
        self.taskwin.setup = false;
        let src = opts.inputs.first().cloned();
        self.desk.details=self.quick;
        self.desk.output=opts.out_name.as_ref().map(|n|opts.out_dir.join(n));
        self.desk.current=Some(view::desk::Record{
            inputs:opts.inputs.clone(),dest:opts.out_dir.clone(),mode,partial:opts.entries.is_some(),result:String::new(),
            name:opts.out_name.clone().unwrap_or_else(||if opts.inputs.len()>1{format!("{} 个归档",opts.inputs.len())}else{src.as_ref().and_then(|p|p.file_name()).unwrap_or_default().to_string_lossy().into_owned()})
        });
        let job = if mode==Mode::Extract && opts.entries.is_none(){
            let gate=Conflicts::routed(self.desk.route(opts.inputs.len() > 1));
            gate.set_policy(self.desk.conflict);
            self.desk.conflict = self.desk.saved_conflict();
            engine::start_with(opts,gate)
        }else{engine::start(opts)};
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
        self.task.last=None;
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
            self.opt.threads,
            self.opt.algo.label()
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
        if self.task.elev_pending && self.task.job.is_none() {
            self.task.elev_pending = false;
            self.request_elevation(ctx);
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
        let expired = self.ui.toast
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
        self.task.log.push(format!(
            "完成 · 输出 {} · 耗时 {:.2}s · 平均 {}/s",
            widgets::human_bytes(s.out_bytes),
            s.seconds,
            widgets::human_bytes((s.in_bytes as f64 / s.seconds.max(0.001)) as u64)
        ));
        self.desk.finish(format!("已完成   ·   {:.1} 秒",s.seconds));
        self.task.last = Some(s);
        self.task.last_ok = true;
        // 密码只有在解压真正成功后才证明是对的，此时才入库
        let pw = self.pw.password.trim().to_string();
        if self.pw.save_pw && !pw.is_empty() && self.task.run_is_extract {
            // 备注默认取归档文件名：自动收集时也要保证库里的每一条都能认出来
            let note = if self.pw.save_note.trim().is_empty() {
                self.list()
                    .first()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "解压密码".into())
            } else {
                self.pw.save_note.trim().to_string()
            };
            if self.pw.vault.remember(&pw, &note) {
                self.task.log.push(format!(
                    "已存入常用密码库（{} 个）",
                    self.pw.vault.entries.len()
                ));
                self.toast_job("操作完成 · 密码已存入常用库", false);
            } else {
                self.task.log.push("该密码已在常用密码库中，已刷新使用记录".into());
            }
            // 备注是这次归档的用途；下一次换归档要重新写，避免张冠李戴
            self.pw.save_note.clear();
        }
        // 勾了「完成后打开所在目录」就自动定位过去。
        // 解压进的是新建的那个文件夹，不是输出根目录。
        //
        // **不能在本帧同步 spawn**：收尾和结果页渲染在同一帧里，explorer 恰好在这时
        // 抢走前台激活权，会和我们抢同一份 DWM 表面——用户看到的就是「任务完成瞬间
        // 闪几下」，等 explorer 窗口稳住才恢复。推迟到界面已经静止再拉起来，
        // 抢焦点就只是正常的系统行为，不再和我们的重绘打架。
        if self.opt.open_after {
            let target = self.open_target();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(350));
                sysdlg::reveal_dir(&target);
            });
        }
    }

    /// 任务失败 / 取消。普通任务与提权子进程共用；
    /// `elevated` 为真表示这次本来就是提权跑的，不能再触发提权（否则会无限重试）。
    pub(super) fn finish_fail(&mut self, fail: engine::Fail, elevated: bool) {
        let msg = fail.to_string();
        let cancelled = fail.is_cancel();
        self.desk.details=true;
        self.desk.finish(if cancelled{"已取消".into()}else{format!("失败   ·   {msg}")});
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
            engine::Fail::NeedPassword | engine::Fail::WrongPassword if self.task.run_is_extract => {
                let empty = matches!(fail, engine::Fail::NeedPassword);
                self.task.log.push(
                    if empty {
                        "提示：该归档已加密，已在弹窗里等你输入密码。"
                    } else {
                        "提示：密码不对，已在弹窗里等你重试。"
                    }
                    .into(),
                );
                self.ui.page = Page::Extract;
                self.pw.pw_ask = Some(PwAsk {
                    pw: self.pw.password.clone(),
                    note: self.pw.save_note.clone(),
                    reveal: false,
                    save: self.pw.save_pw,
                    error: if empty {
                        None
                    } else {
                        Some("这个密码不对，再试一次".into())
                    },
                    focus: true,
                    pick: false,
                });
                self.ui.dlg_t0 = Instant::now();
                self.ask_attention();
            }
            engine::Fail::AccessDenied(_) if !elevated && !winfx::is_admin() => {
                // 只有「输出目录写不进去」才值得提权。输出目录本身可写，
                // 说明失败的是读取输入（文件被别的程序独占、或没有读权限）：
                // 这时候弹 UAC 解决不了问题，重跑一次还是同一处失败。
                if self.out_needs_admin() {
                    self.task.elev_pending = true;
                } else {
                    self.task
                        .log
                        .push("输出目录可写，失败发生在读取输入：文件可能正被其他程序占用".into());
                    hint = Some(
                        "读取失败：文件可能正被其他程序占用，关掉占用它的程序再试".into(),
                    );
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
