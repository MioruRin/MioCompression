//! The frame capability is deliberately opaque. Views get no App reference,
//! Deref implementation, task handle, filesystem service or worker mailbox.
//! Commands run synchronously through the same controller used by shortcuts.
use super::*;
use super::{
    budget::{Advice, Reduction},
    compression::Limits,
    destination::OutputTarget,
    inputs::{DropIntent, InputEdit},
};
use crate::vault::{Entry, EntryId};

pub(super) struct VaultRow<'a> {
    pub id: EntryId,
    pub note: &'a str,
    pub uses: u32,
    pub revealed: Option<&'a str>,
}
impl<'a> VaultRow<'a> {
    fn from_entry(entry: &'a Entry, revealed: bool) -> Self {
        Self {
            id: entry.id,
            note: &entry.note,
            uses: entry.uses,
            revealed: revealed.then_some(entry.password.as_str()),
        }
    }
}
use mioui::Context;

pub(super) struct Screen<'a>(&'a mut App);
impl<'a> Screen<'a> {
    pub(super) fn bind(host: &'a mut App) -> Self {
        Self(host)
    }
}
impl Screen<'_> {
    pub(super) fn begin_theme_change(&mut self, ctx: &mioui::Context) {
        self.0.begin_theme_change(ctx)
    }
    pub(super) fn current_progress(&self) -> Option<ProgressView> {
        if self.authorizing() {
            return None;
        }
        self.progress()
    }
    pub(super) fn submitted(&self) -> bool {
        self.0.jobs.phase() == tasks::Phase::Submitted
    }
    pub(super) fn authorizing(&self) -> bool {
        self.0.jobs.phase() == tasks::Phase::Authorizing
    }
    pub(super) fn busy(&self) -> bool {
        self.0.busy()
    }
    pub(super) fn can_pause(&self) -> bool {
        self.0.can_pause()
    }
    pub(super) fn can_show_task_folder(&self) -> bool {
        self.0.can_show_task_folder()
    }
    pub(super) fn can_verify_result(&self) -> bool {
        self.0.can_verify_result()
    }
    pub(super) fn choose_entry_destination(&mut self, name: String) {
        self.0.choose_entry_destination(name)
    }
    pub(super) fn choose_icons(&mut self, family: crate::icons::Family) {
        self.0.choose_icons(family)
    }
    pub(super) fn choose_profile(&mut self, f: Format, chosen: Option<usize>) {
        self.0.choose_profile(f, chosen)
    }
    pub(super) fn confirm_format(&mut self, accept: bool) {
        self.0.confirm_format(accept)
    }
    pub(super) fn copy_feedback(
        &mut self,
        ctx: &mioui::Context,
        key: &str,
        label: &str,
        job: bool,
    ) {
        self.0.copy_feedback(ctx, key, label, job)
    }
    pub(super) fn delete_entry(&mut self, yes: bool) {
        self.0.delete_entry(yes)
    }
    pub(super) fn dismiss_task_prompt(&mut self) {
        self.0.dismiss_task_prompt()
    }
    pub(super) fn dispatch(&mut self, ctx: &Context, cmd: Command) {
        self.0.dispatch(ctx, cmd)
    }
    pub(super) fn edit(&self) -> &InputEdit {
        self.0.edit()
    }
    pub(super) fn encryption(&self) -> Option<bool> {
        self.0.encryption()
    }
    pub(super) fn enqueueing(&self) -> bool {
        self.0.enqueueing()
    }
    pub(super) fn archive_source(&self) -> PathBuf {
        self.0.work.source.clone()
    }
    pub(super) fn vault_storage(&self) -> (PathBuf, String, String) {
        crate::vault::storage_info(self.0.vault.entries.len())
    }
    pub(super) fn expire_assoc_cache(&mut self) {
        self.0.expire_assoc_cache()
    }
    pub(super) fn fade_to(&mut self, dark: bool, ctx: &mioui::Context) {
        self.0.fade_to(dark, ctx)
    }
    pub(super) fn failure_details(&self, msg: &str) -> String {
        self.0.failure_details(msg)
    }
    pub(super) fn file_intent(&mut self, intent: FileIntent) {
        self.0.file_intent(intent)
    }
    pub(super) fn edit_entry(&mut self, id: Option<EntryId>) {
        self.0.edit_entry(id)
    }
    pub(super) fn fill_entry(&mut self, entry: EntryId, navigate: bool) {
        self.0.fill_entry(entry, navigate)
    }
    pub(super) fn finish_password(
        &mut self,
        ctx: &mioui::Context,
        ask: PwAsk,
        go: bool,
        close: bool,
    ) {
        self.0.finish_password(ctx, ask, go, close)
    }
    pub(super) fn first_input_is_folder(&self) -> bool {
        self.0.first_input_is_folder()
    }
    pub(super) fn input_is_folder(&self, p: &std::path::Path) -> bool {
        self.0.input_is_folder(p)
    }
    pub(super) fn input_label(&self, p: &std::path::Path) -> (String, String) {
        self.0.input_label(p)
    }
    pub(super) fn input_total_label(&self) -> String {
        self.0.input_total_label()
    }
    pub(super) fn limits(&self) -> Limits {
        self.0.limits()
    }
    pub(super) fn list(&self) -> &Vec<PathBuf> {
        self.0.list()
    }
    pub(super) fn memory_advice(&self) -> Advice {
        self.0.memory_advice()
    }
    pub(super) fn needs_container(&self) -> bool {
        self.0.needs_container()
    }
    pub(super) fn out_file_name(&self) -> String {
        self.0.out_file_name()
    }
    pub(super) fn output_target(&self) -> OutputTarget {
        self.0.output_target()
    }
    pub(super) fn page_key(&self) -> u8 {
        self.0.page_key()
    }
    pub(super) fn pal(&self) -> Pal {
        self.0.pal()
    }
    pub(super) fn password_save_changed(&mut self) {
        self.0.password_save_changed()
    }
    pub(super) fn pick(&mut self, what: PendingPick) {
        self.0.pick(what)
    }
    pub(super) fn pick_password(&mut self, pw: EntryId) {
        self.0.pick_password(pw)
    }
    pub(super) fn profile_hint(&self) -> (Option<usize>, bool) {
        self.0.profile_hint()
    }
    pub(super) fn recovery_hint(&self, msg: &str) -> &'static str {
        self.0.recovery_hint(msg)
    }
    pub(super) fn reduce_memory(&mut self, lower: Reduction) {
        self.0.reduce_memory(lower)
    }
    pub(super) fn resolve_drop(&mut self, intent: DropIntent) {
        self.0.resolve_drop(intent)
    }
    pub(super) fn resolve_out(&self) -> PathBuf {
        self.0.resolve_out()
    }
    pub(super) fn running(&self) -> bool {
        self.0.running()
    }
    pub(super) fn save_entry(&mut self, ed: PwEdit, save: bool, close: bool) {
        self.0.save_entry(ed, save, close)
    }
    pub(super) fn scoped_pal(&self, scope: &str) -> Pal {
        self.0.scoped_pal(scope)
    }
    pub(super) fn set_algo(&mut self, a: Algo) {
        self.0.set_algo(a)
    }
    pub(super) fn set_encryption(&mut self, en: bool) {
        self.0.set_encryption(en)
    }
    pub(super) fn shell_fill(&self, pal: &Pal) -> mioui::Color32 {
        self.0.shell_fill(pal)
    }
    pub(super) fn size_of(&self, p: &std::path::Path) -> Option<u64> {
        self.0.size_of(p)
    }
    pub(super) fn start_blocker(&self) -> Option<&'static str> {
        self.0.start_blocker()
    }
    pub(super) fn task_intent(&mut self, ctx: &mioui::Context, intent: TaskIntent) {
        self.0.task_intent(ctx, intent)
    }
    pub(super) fn toast(&mut self, msg: impl Into<String>, err: bool) {
        self.0.toast(msg, err)
    }
    pub(super) fn unlock_preview(&mut self) {
        self.0.unlock_preview()
    }

    pub(super) fn general_toggles(&mut self) -> (&mut bool, &mut bool, &mut bool) {
        (
            &mut self.0.opt.open_after,
            &mut self.0.ui.prefs.apply_backup,
            &mut self.0.pw.save_pw,
        )
    }
    pub(super) fn quick(&self) -> bool {
        self.0.quick
    }
    pub(super) fn volume(&mut self) -> (&mut String, &mut u32) {
        (&mut self.0.vol_text, &mut self.0.opt.vol_mb)
    }
    pub(super) fn opt(&self) -> &Opt {
        &self.0.opt
    }
    pub(super) fn opt_mut(&mut self) -> &mut Opt {
        &mut self.0.opt
    }
    pub(super) fn ui(&self) -> &Ui {
        &self.0.ui
    }
    pub(super) fn ui_mut(&mut self) -> &mut Ui {
        &mut self.0.ui
    }
    pub(super) fn taskwin(&self) -> &TaskWin {
        &self.0.taskwin
    }
    pub(super) fn taskwin_mut(&mut self) -> &mut TaskWin {
        &mut self.0.taskwin
    }
    pub(super) fn pw(&self) -> &Pw {
        &self.0.pw
    }
    pub(super) fn pw_mut(&mut self) -> &mut Pw {
        &mut self.0.pw
    }
    pub(super) fn desk(&self) -> &workspace::Desk {
        &self.0.desk
    }
    pub(super) fn desk_mut(&mut self) -> &mut workspace::Desk {
        &mut self.0.desk
    }
    pub(super) fn vault_count(&self) -> usize {
        self.0.vault.entries.len()
    }
    pub(super) fn vault_capacity(&self) -> usize {
        crate::vault::MAX_ENTRIES
    }
    pub(super) fn vault_rows(&self) -> impl Iterator<Item = VaultRow<'_>> {
        self.0
            .vault
            .entries
            .iter()
            .map(|entry| VaultRow::from_entry(entry, self.0.pw.vault_reveal == Some(entry.id)))
    }
    pub(super) fn picker_count(&self) -> usize {
        if self.0.ui.demo_vault_empty {
            0
        } else {
            self.vault_count()
        }
    }
    pub(super) fn picker_row(&self, index: usize, reveal: bool) -> Option<VaultRow<'_>> {
        if index >= self.picker_count() {
            return None;
        }
        self.0
            .vault
            .entries
            .get(index)
            .map(|entry| VaultRow::from_entry(entry, reveal))
    }
    pub(super) fn choose_for_prompt(&self, ask: &mut PwAsk, id: EntryId) {
        if let Ok(entry) = self.0.vault.resolve(id) {
            ask.pw.clone_from(&entry.password);
            ask.pick = false;
            ask.focus = true;
        }
    }
    pub(super) fn matching_archive(&self, src: &std::path::Path) -> Option<VaultRow<'_>> {
        self.0
            .vault
            .matching_archive(src)
            .map(|entry| VaultRow::from_entry(entry, false))
    }
    pub(super) fn take_vault_error(&mut self) -> Option<String> {
        self.0.vault.error.take()
    }
    pub(super) fn update_state(&self) -> &crate::update::State {
        &self.0.pending.update
    }
    pub(super) fn pick_pending(&self) -> bool {
        self.0.pending.pickq.is_some()
    }
    pub(super) fn association(&self) -> &Option<integrate::AssociationSnapshot> {
        &self.0.integration.assoc_cache
    }
    pub(super) fn menu(&self) -> (bool, bool) {
        self.0.integration.menu
    }
    pub(super) fn integrating(&self) -> bool {
        self.0.integration.busy()
    }
    pub(super) fn integration_intent(&mut self, ctx: &Context, changes: integrate::Changes) {
        integrate::apply(self.0, ctx, changes)
    }
    pub(super) fn logo(&self) -> &mioui::TextureHandle {
        &self.0.sys.logo
    }
    pub(super) fn hardware(&self) -> &HwInfo {
        &self.0.sys.hw
    }
    pub(super) fn ram(&self) -> Option<f64> {
        self.0.sys.ram_gb
    }
    pub(super) fn os_label(&self) -> &str {
        &self.0.sys.os_label
    }
    pub(super) fn graphics_settings(
        &mut self,
    ) -> (
        &mut Prefs,
        Option<&mioui::render::DeviceInfo>,
        &[mioui::render::Adapter],
    ) {
        (
            &mut self.0.ui.prefs,
            self.0.sys.graphics.as_deref(),
            self.0.sys.adapters.as_deref().unwrap_or_default(),
        )
    }
    pub(super) fn hover_archive_actions(&self, ctx: &Context) -> bool {
        ctx.input(|i| {
            self.0
                .offers_archive_actions(i.raw.hovered_files.iter().map(|file| file.path.as_deref()))
        })
    }
    pub(super) fn input_is_archive(&self, path: &std::path::Path, name: &str) -> bool {
        self.0.input_is_archive(path, name)
    }
    pub(super) fn compress_count(&self) -> usize {
        self.0.files.comp_inputs.len()
    }
    pub(super) fn extract_count(&self) -> usize {
        self.0.files.ext_inputs.len()
    }
    pub(super) fn preview(&self) -> &Option<(PathBuf, preview::Preview)> {
        &self.0.files.preview
    }
    pub(super) fn preview_draft(
        &mut self,
    ) -> (
        &Option<(PathBuf, preview::Preview)>,
        bool,
        &mut workspace::Desk,
        &mut workspace::DirectoryIndex,
    ) {
        (
            &self.0.files.preview,
            self.0.files.preview_rx.is_some(),
            &mut self.0.desk,
            &mut self.0.work.directory_cache,
        )
    }
    pub(super) fn pending_format(&self) -> Option<Format> {
        self.0.work.pending
    }
    pub(super) fn dropped(&self) -> &[PathBuf] {
        &self.0.work.dropped
    }
    pub(super) fn tool_busy(&self) -> bool {
        self.0.tools.busy()
    }
    pub(super) fn mask_tool_password(&mut self) {
        self.0.tools.mask_password()
    }
    pub(super) fn tools(&mut self) -> tools::ToolScreen<'_> {
        self.0.tools.screen()
    }
    pub(super) fn task_attached(&self) -> bool {
        self.0.task_hwnd.is_some()
    }
    pub(super) fn detach_task(&mut self) {
        self.0.task_hwnd = None
    }
    pub(super) fn task_error(&self) -> &Option<(String, bool)> {
        &self.0.task_error
    }
    pub(super) fn task_chrome(&mut self, ctx: &Context) {
        window_host::task_chrome(self.0, ctx)
    }
    pub(super) fn task_title(&self, ctx: &Context, text: &str) {
        window_host::set_native_title(self.0, ctx, text)
    }
    pub(super) fn destination(&self) -> String {
        destination::destination(self.0)
    }
    pub(super) fn show_archive(&mut self, path: PathBuf) {
        previewwin::open(self.0, path)
    }
    pub(super) fn show_entry(&mut self, path: PathBuf, name: String) {
        previewwin::open_entry(self.0, path, name)
    }
    pub(super) fn queue_len(&self) -> usize {
        self.0.work.queue.waiting.len()
    }
    pub(super) fn queue_held(&self) -> bool {
        self.0.work.queue.hold
    }
    pub(super) fn current(&self) -> Option<queue::Order<'_>> {
        self.0.work.current.as_ref().map(queue::Ticket::order)
    }
    pub(super) fn orders(&self) -> impl Iterator<Item = queue::Order<'_>> {
        self.0.work.queue.waiting.iter().map(queue::Ticket::order)
    }
    pub(super) fn queue_intent(&mut self, intent: queue::QueueIntent) {
        self.0.jobs.queue(intent)
    }
    pub(super) fn failures(&self) -> Option<Failures<'_>> {
        self.0.work.failed.as_ref().map(Failures)
    }
    pub(super) fn task_output(&self) -> Option<&PathBuf> {
        self.0.work.output.as_ref()
    }
    pub(super) fn task_source(&self) -> Option<&PathBuf> {
        self.0.task.src.as_ref()
    }
    pub(super) fn task_summary(&self) -> Option<&Summary> {
        self.0.task.last.as_ref()
    }
    pub(super) fn last_ok(&self) -> bool {
        self.0.task.last_ok
    }
    pub(super) fn archive_available(&self) -> bool {
        self.0.task.archive_available
    }
    pub(super) fn extracting(&self) -> bool {
        self.0.task.run_is_extract
    }
    pub(super) fn verifying(&self) -> bool {
        self.0.task.run_is_verify
    }
    pub(super) fn conflict(&self) -> &Option<engine::ConflictReq> {
        &self.0.task.conflict
    }
    pub(super) fn conflict_apply(&self) -> bool {
        self.0.task.conflict_apply
    }
    pub(super) fn set_conflict_apply(&mut self, v: bool) {
        self.0.task.conflict_apply = v
    }
    pub(super) fn progress(&self) -> Option<ProgressView> {
        self.0.task.prog.clone()
    }
}
pub(super) struct Failures<'a>(&'a queue::Failures);
impl Failures<'_> {
    pub(super) fn len(&self) -> usize {
        self.0.items.len()
    }
    pub(super) fn rows(
        &self,
    ) -> impl Iterator<Item = (usize, &std::path::Path, bool, &engine::Fail)> {
        self.0.items.iter().map(|(i, reason)| {
            (
                *i,
                self.0.inputs[*i].as_path(),
                queue::Failures::password_requirement(reason).is_some(),
                reason,
            )
        })
    }
}
pub(super) use mio_services::tasks::{JobKey, ProgressView};
#[test]
fn vault_projection_is_masked_and_expired_ids_do_not_target_new_rows() {
    let mut vault = crate::vault::Vault::default();
    let make = || Entry {
        id: EntryId::fresh(),
        password: "sample".into(),
        note: "test".into(),
        uses: 1,
        last_used: 0,
    };
    vault.entries.push(make());
    let row = VaultRow::from_entry(&vault.entries[0], false);
    let id = row.id;
    assert_eq!(row.revealed, None);
    assert_eq!(
        VaultRow::from_entry(vault.resolve(id).unwrap(), true).revealed,
        Some("sample")
    );
    vault.entries[0] = make();
    assert!(vault.resolve(id).is_err());
    assert!(vault.remove(id).is_err());
    assert_eq!(vault.entries.len(), 1);
}
