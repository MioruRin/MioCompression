//! Typed application operations. Validate state again when executing an intent.
use super::{workspace::Delete, App, Page, PwAsk, PwEdit};
use crate::vault::EntryId;
pub(super) use mio_services::files::FileIntent;
use std::path::PathBuf;
pub(super) enum TaskIntent {
    Pause(bool),
    VerifyPath(PathBuf),
    ExtractHere(PathBuf),
    Repack(PathBuf),
    Answer(super::ConflictAct),
    ConfirmExit,
    CheckUpdate,
    Cancel,
    Retry(Option<usize>),
    EditRetry,
    Verify,
    OpenArchive,
}
impl App {
    pub(super) fn file_intent(&mut self, intent: FileIntent) {
        if let Err(msg) = mio_services::files::perform(
            intent,
            &*self.sys.services.files,
            &self.pending.update,
            || self.resolve_out(),
            || self.can_show_task_folder().then(|| self.open_target()),
        ) {
            self.toast(msg, true)
        }
    }
    pub(super) fn dismiss_task_prompt(&mut self) {
        self.pw.pw_ask = None;
        if self.jobs.phase() == super::tasks::Phase::AwaitingPassword {
            self.jobs.password(self.task.run, None);
        }
    }
    pub(super) fn can_show_task_folder(&self) -> bool {
        self.task.last_ok && self.task.last.is_some() && !self.task.run_is_verify
    }
    pub(super) fn task_archive(&self) -> Option<PathBuf> {
        self.task.archive.clone().filter(|_| self.task.last_ok)
    }
    pub(super) fn can_verify_result(&self) -> bool {
        self.task.last_ok && self.task.run_is_extract && self.task.src.is_some()
    }
    pub(super) fn can_pause(&self) -> bool {
        self.task.can_pause && self.jobs.running() && self.task.conflict.is_none()
    }
    pub(super) fn task_intent(&mut self, ctx: &mioui::Context, intent: TaskIntent) {
        match intent {
            TaskIntent::Pause(value) if self.can_pause() => self.jobs.pause(self.task.run, value),
            TaskIntent::Cancel if self.jobs.running() => self.cancel_job(),
            TaskIntent::EditRetry if self.quick && !self.busy() && self.task_error.is_some() => {
                self.taskwin.setup = true;
                self.task_error = None;
            }
            TaskIntent::Retry(index) if !self.busy() => self.jobs.retry(self.task.run, index),
            TaskIntent::VerifyPath(path) if !self.busy() => self.start_verify(path),
            TaskIntent::ExtractHere(path) => self.extract_archive_here(path),
            TaskIntent::Repack(path) => self.compress_now(ctx, vec![path]),
            TaskIntent::CheckUpdate => self.start_update(ctx),
            TaskIntent::ConfirmExit if self.ui.confirm_close => {
                self.ui.confirm_close = false;
                self.task.quit_confirmed = true;
            }
            TaskIntent::Answer(act) if self.task.conflict.is_some() => self.answer_conflict(act),
            TaskIntent::Verify if self.can_verify_result() && !self.busy() => {
                if let Some(src) = self.task.src.clone() {
                    self.start_verify(src);
                }
            }
            TaskIntent::OpenArchive => {
                if let Some(path) = self.task_archive() {
                    super::previewwin::open(self, path);
                }
            }
            _ => {}
        }
    }
    pub(super) fn finish_password(
        &mut self,
        _ctx: &mioui::Context,
        mut ask: PwAsk,
        go: bool,
        close: bool,
    ) {
        if go {
            let pw = ask.pw.clone();
            if pw.is_empty() {
                ask.error = Some("请输入密码".into());
                ask.focus = true;
            } else if ask.save && ask.note.trim().is_empty() {
                ask.error = Some("请填写备注".into());
            } else {
                // 密码先落到卡片上，重跑才会带上；入库等解压成功后再做，
                // 免得把打不开的错误密码也存进库
                self.pw.password = pw;
                self.pw.save_pw = ask.save;
                if ask.save {
                    self.pw.save_note = ask.note.trim().to_string();
                }
                self.pw.pw_ask = None;
                self.jobs.password(
                    self.task.run,
                    Some((
                        self.pw.password.clone(),
                        ask.save.then(|| self.pw.save_note.clone()),
                    )),
                );
                return;
            }
        }
        if close {
            self.dismiss_task_prompt();
            return;
        }
        self.pw.pw_ask = Some(ask);
    }
    pub(super) fn save_entry(&mut self, mut ed: PwEdit, save: bool, mut close: bool) {
        if save {
            match self.vault.save_entry(ed.original, &ed.pw, &ed.note) {
                Ok(()) => {
                    self.pw.vault_reveal = None;
                    self.toast("密码已保存", false);
                    close = true;
                }
                Err(e) => ed.error = Some(e),
            }
        }
        self.pw.pw_edit = if close { None } else { Some(ed) };
    }
    pub(super) fn delete_entry(&mut self, yes: bool) {
        let Some(request) = &self.desk.vault_delete else {
            return;
        };
        if yes {
            let outcome = match request {
                Delete::One(id, _) => self.vault.remove(*id),
                Delete::All => self.vault.clear(),
            };
            match outcome {
                Ok(()) => {
                    self.pw.vault_reveal = None;
                    if self.vault.entries.is_empty() {
                        self.desk.vault_query.clear();
                    }
                    self.toast("已更新密码库", false);
                }
                Err(error) => self.toast(error, true),
            }
        }
        self.desk.vault_delete = None;
    }
    pub(super) fn edit_entry(&mut self, id: Option<EntryId>) {
        let entry = match id.map(|id| self.vault.resolve(id)).transpose() {
            Ok(entry) => entry,
            Err(err) => return self.toast(err, true),
        };
        self.pw.vault_reveal = None;
        self.pw.pw_edit = Some(PwEdit {
            original: id,
            pw: entry.map(|e| e.password.clone()).unwrap_or_default(),
            note: entry.map(|e| e.note.clone()).unwrap_or_default(),
            reveal: false,
            error: None,
        });
    }
    pub(super) fn fill_entry(&mut self, id: EntryId, navigate: bool) {
        let entry = match self.vault.use_entry(id) {
            Ok(e) => e,
            Err(err) => return self.toast(err, true),
        };
        self.pw.password = entry.password;
        self.pw.save_note = entry.note;
        if navigate {
            self.pw.show_pw = false;
            self.ui.page = Page::Extract;
            self.toast("已填入解压密码", false);
        }
    }
    pub(super) fn pick_password(&mut self, id: EntryId) {
        let pw = match self.vault.use_entry(id) {
            Ok(e) => e.password,
            Err(err) => return self.toast(err, true),
        };
        self.pw.picker = false;
        self.pw.password = pw;
        self.toast("已填入密码", false);
    }
}

impl App {
    pub(super) fn failure_details(&self, msg: &str) -> String {
        let mut detail = msg.to_owned();
        if let Some(batch) = &self.work.failed {
            for (index, cause) in &batch.items {
                detail.push_str(&format!("\n{}：{cause}", batch.inputs[*index].display()));
            }
        } else if let Some(path) = &self.task.src {
            detail.push_str(&format!("\n来源：{}", path.display()));
        }
        detail
    }
    pub(super) fn recovery_hint(&self, msg: &str) -> &'static str {
        use crate::engine::Mode;
        let mode = if self.task.run_is_extract {
            Mode::Extract
        } else if self.task.run_is_verify {
            Mode::Verify
        } else {
            Mode::Compress
        };
        mio_services::tasks::recovery_hint(self.work.failed.is_some(), mode, msg)
    }
}
