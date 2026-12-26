//! Capability for a single archive frame. No backend handle escapes.
use super::*;
pub(in crate::app) struct ArchiveScreen<'a>(&'a mut App);
impl<'a> ArchiveScreen<'a> {
    pub(in crate::app) fn bind(host: &'a mut App) -> Self {
        Self(host)
    }
}
impl ArchiveScreen<'_> {
    pub(super) fn logo(&self) -> &mioui::TextureHandle {
        &self.0.sys.logo
    }
    pub(super) fn animations(&self) -> bool {
        self.0.ui.prefs.animations
    }
    pub(super) fn backup(&mut self) -> &mut bool {
        &mut self.0.ui.prefs.apply_backup
    }
    pub(super) fn scoped_pal(&self, scope: &str) -> Pal {
        self.0.scoped_pal(scope)
    }
    pub(super) fn pick(&mut self, what: PendingPick) {
        self.0.pick(what)
    }
    pub(super) fn pick_pending(&self) -> bool {
        self.0.pending.pickq.is_some()
    }
    pub(super) fn picking(&self) -> bool {
        self.0.pending.pick_job.is_some()
    }
    pub(super) fn close_prompt(&self) -> bool {
        self.0.work.close_prompt
    }
    pub(super) fn close_intent(&mut self, intent: CloseIntent, ctx: &mioui::Context) {
        intent.submit(self.0, ctx)
    }
    pub(super) fn close(&mut self) {
        close(self.0)
    }
    pub(super) fn run(&mut self, intent: Action, ctx: &mioui::Context) {
        intent.run(self.0, ctx)
    }
    pub(super) fn enter(&mut self, dir: String) {
        enter_dir(self.0, dir)
    }
    pub(super) fn request(&mut self, offset: usize) {
        request_dir(self.0, offset)
    }
    pub(super) fn retry_read(&mut self) {
        retry_read(self.0)
    }
    pub(super) fn password(&mut self) -> (&mut String, &mut bool) {
        (&mut self.0.pw.password, &mut self.0.pw.show_pw)
    }
    pub(super) fn has_password(&self) -> bool {
        !self.0.pw.password.is_empty()
    }
    pub(super) fn unlock(&mut self) {
        let app = &mut *self.0;
        if app.pw.password.is_empty() {
            return;
        }
        app.pv.data = preview::Preview::List {
            items: Vec::new(),
            files: 0,
            bytes: 0,
            more: false,
        };
        enter_dir(app, app.pv.dir.clone());
    }
    pub(super) fn stage_files(&mut self, paths: Vec<PathBuf>) {
        stage_adds(self.0, paths)
    }
    pub(super) fn staged_mark(&self, name: &str) -> Option<&'static str> {
        staged_mark(self.0, name)
    }
    pub(super) fn pv_open_item(&mut self, name: String, ctx: &mioui::Context) {
        self.0.pv_open_item(name, ctx)
    }
    pub(super) fn drag(&mut self, ctx: &mioui::Context, names: Vec<String>) {
        drag_out(self.0, ctx, names)
    }
    pub(super) fn rename(&mut self, rn: Rename, accept: bool) {
        actions::finish_rename(self.0, rn, accept)
    }
    pub(super) fn thumbnail(&mut self, name: &str) {
        enqueue(self.0, name)
    }
    pub(super) fn search(&mut self, ctx: &mioui::Context) {
        start_search(self.0, ctx)
    }
    pub(super) fn filters(
        &mut self,
        ctx: &mioui::Context,
    ) -> (&mut filters::Filters, &mut filters::Extensions) {
        let app = &mut *self.0;
        if let Some(path) = app.pv.path.clone() {
            app.pv.extensions.update(
                path,
                (!app.pw.password.is_empty()).then(|| app.pw.password.clone()),
                ctx,
            );
        }

        (&mut app.pv.filters, &mut app.pv.extensions)
    }
    pub(super) fn system_texture(
        &mut self,
        ctx: &mioui::Context,
        ext: &str,
    ) -> Option<mioui::TextureHandle> {
        let app = &mut *self.0;
        if !app.pv.sys.contains_key(ext) {
            let (rgba, w, h) = app.sys.desktop.icon(ext)?;
            let img = mioui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            let t = ctx.load_texture(format!("pvsys-{ext}"), img, mioui::TextureOptions::LINEAR);
            app.pv.sys.insert(ext.to_string(), t);
        }
        app.pv.sys.get(ext).cloned()
    }

    pub(super) fn poll_nested(&mut self) {
        let can = self.can_switch();
        tabs::poll_nested(self.0, can)
    }
    pub(super) fn can_switch(&self) -> bool {
        self.0.pv.staged.is_empty() && self.0.pv.applying.is_none()
    }
    pub(super) fn active(&self) -> usize {
        self.0.tabs.active
    }
    pub(super) fn inactive_count(&self) -> usize {
        self.0.tabs.inactive.len()
    }
    pub(super) fn tab(&self, slot: usize) -> (&str, bool, Option<&PathBuf>) {
        let active = self.active();
        let v = if slot == active {
            &self.0.pv
        } else {
            &self.0.tabs.inactive[slot - usize::from(slot > active)]
        };
        (&v.name, v.temp.is_some(), v.path.as_ref())
    }
    pub(super) fn select_tab(&mut self, activate: Option<usize>, remove: Option<usize>) {
        if self.can_switch()
            && activate.is_none_or(|i| i < self.inactive_count())
            && remove.is_none_or(|i| i <= self.inactive_count())
        {
            tabs::select(self.0, activate, remove)
        }
    }
    pub(super) fn chrome(&mut self, ctx: &mioui::Context) {
        crate::app::window_host::archive_chrome(self.0, ctx)
    }
    pub(super) fn poll(&mut self, ctx: &mioui::Context) {
        pump(self.0, ctx)
    }
    #[cfg(feature = "shot")]
    pub(super) fn prepare(&mut self, ctx: &mioui::Context) {
        fixtures::prepare(self.0, ctx)
    }
    pub(super) fn expand_current(&mut self) {
        self.0.pv.expand_current()
    }
    pub(super) fn pending(&self) -> bool {
        let pv = &self.0.pv;
        pv.loading.is_some()
            || pv.open_rx.is_some()
            || pv.dir_rx.is_some()
            || pv.apply_rx.is_some()
            || pv.search_rx.is_some()
    }
    pub(super) fn directory_loading(&self) -> bool {
        self.0.pv.dir_rx.is_some()
    }
    pub(super) fn nested_loading(&self) -> bool {
        self.0.pv.nested_rx.is_some()
    }
    pub(super) fn searching(&self) -> bool {
        self.0.pv.search_rx.is_some()
    }
    pub(super) fn anchor(&self) -> &Option<String> {
        &self.0.pv.anchor
    }
    pub(super) fn applying(&self) -> &Option<String> {
        &self.0.pv.applying
    }
    pub(super) fn data(&self) -> &preview::Preview {
        &self.0.pv.data
    }
    pub(super) fn dir(&self) -> &String {
        &self.0.pv.dir
    }
    pub(super) fn dir_bytes(&self) -> u64 {
        self.0.pv.dir_bytes
    }
    pub(super) fn dir_files(&self) -> usize {
        self.0.pv.dir_files
    }
    pub(super) fn dir_more(&self) -> bool {
        self.0.pv.dir_more
    }
    pub(super) fn dirs_all(&self) -> &Vec<String> {
        &self.0.pv.dirs_all
    }
    pub(super) fn editable(&self) -> bool {
        self.0.pv.editable
    }
    pub(super) fn entry_labels(&self) -> &mioui::DisplayCache {
        &self.0.pv.entry_labels
    }
    pub(super) fn expanded(&self) -> &std::collections::HashSet<String> {
        &self.0.pv.expanded
    }
    pub(super) fn failed(&self) -> bool {
        self.0.pv.failed()
    }
    pub(super) fn filter_state(&self) -> &filters::Filters {
        &self.0.pv.filters
    }
    pub(super) fn geom(&self) -> Option<[f32; 4]> {
        self.0.pv.geom
    }
    pub(super) fn grid(&self) -> bool {
        self.0.pv.grid
    }
    pub(super) fn has_selected_dir(&self) -> bool {
        self.0.pv.has_selected_dir()
    }
    pub(super) fn hits(&self) -> &Option<Vec<preview::Item>> {
        &self.0.pv.hits
    }
    pub(super) fn menu_position(&self) -> Option<Pos2> {
        self.0.pv.menu
    }
    pub(super) fn name(&self) -> &String {
        &self.0.pv.name
    }
    pub(super) fn native_title(&self) -> String {
        self.0.pv.native_title()
    }
    pub(super) fn open(&self) -> bool {
        self.0.pv.open
    }
    pub(super) fn ordered_sel(&self) -> Vec<String> {
        self.0.pv.ordered_sel()
    }
    pub(super) fn panel(&self) -> bool {
        self.0.pv.panel
    }
    pub(super) fn path(&self) -> &Option<PathBuf> {
        &self.0.pv.path
    }
    pub(super) fn peek(&self) -> &Option<Peek> {
        &self.0.pv.peek
    }
    pub(super) fn placed(&self) -> bool {
        self.0.pv.placed
    }
    pub(super) fn query(&self) -> &String {
        &self.0.pv.query
    }
    pub(super) fn renaming(&self) -> bool {
        self.0.pv.rename.is_some()
    }
    pub(super) fn rows(&self) -> &std::sync::Arc<Vec<preview::Item>> {
        &self.0.pv.rows
    }
    pub(super) fn sel(&self) -> &Vec<String> {
        &self.0.pv.sel
    }
    pub(super) fn settled(&self) -> bool {
        self.0.pv.settled()
    }
    pub(super) fn settled_style(&self) -> Option<(Pal, bool)> {
        self.0.pv.settled_style
    }
    pub(super) fn side(&self) -> bool {
        self.0.pv.side
    }
    pub(super) fn staged(&self) -> &[Change] {
        self.0.pv.staged()
    }
    pub(super) fn subdirs(&self) -> &std::sync::Arc<Vec<String>> {
        &self.0.pv.subdirs
    }
    pub(super) fn tex(&self) -> &HashMap<String, mioui::TextureHandle> {
        &self.0.pv.tex
    }
    pub(super) fn visible_items(&self) -> &[preview::Item] {
        self.0.pv.visible_items()
    }

    pub(super) fn sel_mut(&mut self) -> &mut Vec<String> {
        &mut self.0.pv.sel
    }
    pub(super) fn anchor_mut(&mut self) -> &mut Option<String> {
        &mut self.0.pv.anchor
    }
    pub(super) fn filters_mut(&mut self) -> &mut filters::Filters {
        &mut self.0.pv.filters
    }
    pub(super) fn menu_mut(&mut self) -> &mut Option<Pos2> {
        &mut self.0.pv.menu
    }
    pub(super) fn query_mut(&mut self) -> &mut String {
        &mut self.0.pv.query
    }
    pub(super) fn reveal_row_mut(&mut self) -> &mut Option<usize> {
        &mut self.0.pv.reveal_row
    }
    pub(super) fn expanded_mut(&mut self) -> &mut std::collections::HashSet<String> {
        &mut self.0.pv.expanded
    }
    pub(super) fn toast_mut(&mut self) -> &mut crate::widgets::Toast {
        &mut self.0.pv.toast
    }
    pub(super) fn rename_mut(&mut self) -> &mut Option<Rename> {
        &mut self.0.pv.rename
    }
    pub(super) fn side_mut(&mut self) -> &mut bool {
        &mut self.0.pv.side
    }
    pub(super) fn panel_mut(&mut self) -> &mut bool {
        &mut self.0.pv.panel
    }
    pub(super) fn grid_mut(&mut self) -> &mut bool {
        &mut self.0.pv.grid
    }
    pub(super) fn placed_mut(&mut self) -> &mut bool {
        &mut self.0.pv.placed
    }
    pub(super) fn geom_mut(&mut self) -> &mut Option<[f32; 4]> {
        &mut self.0.pv.geom
    }
    pub(super) fn settled_style_mut(&mut self) -> &mut Option<(Pal, bool)> {
        &mut self.0.pv.settled_style
    }
    pub(super) fn focus_requested_mut(&mut self) -> &mut bool {
        &mut self.0.pv.focus_requested
    }
}
