//! Product configuration, command defaults and validation. No UI dependencies.
use super::{App, ConflictAct, Format, PathBuf};
use crate::{engine::conflicts::Route, vault::EntryId};
pub(super) enum Delete {
    One(EntryId, String),
    All,
}

#[derive(Default)]
pub(crate) struct Work {
    pub(super) source: PathBuf,
    pub(super) directory_cache: DirectoryIndex,
    pub single: Option<(PathBuf, String)>,
    pub dropped: Vec<PathBuf>,
    pub queue: mio_services::tasks::Waiting,
    pub current: Option<Ticket>,
    pub failed: Option<Failures>,
    pub output: Option<PathBuf>,
    pub close_prompt: bool,
    pub quit: bool,
    pub after_apply: bool,
    pub(super) pending: Option<Format>,
}
#[derive(Default)]
pub(crate) struct Desk {
    pub encrypt: bool,
    pub extraction: Route,
    pub(super) per_source: bool,
    pub conflict: Option<ConflictAct>,
    pub(super) remember_overwrite: bool,
    pub details: bool,
    pub(in crate::app) vault_query: String,
    pub(in crate::app) vault_delete: Option<Delete>,
    pub(super) query: String,
    pub(super) folder: String,
}
pub(crate) struct DirectoryCache {
    pub(super) folder: String,
    pub(super) query: String,
    pub(super) nodes: Vec<((bool, String), u64)>,
}

use crate::app::queue::{Failures, Ticket};
impl Desk {
    pub fn from_prefs(p: &crate::prefs::Prefs) -> Self {
        Self {
            extraction: p.route.with_source(false),
            per_source: p.route.per_source(),
            conflict: p.conflict,
            remember_overwrite: p.conflict == Some(ConflictAct::Overwrite),
            encrypt: p.encrypt && matches!(p.format.as_str(), "zip" | "7z"),
            ..Self::default()
        }
    }

    pub(in crate::app) fn modal_open(&self, work: &Work) -> bool {
        work.pending.is_some()
            || !work.dropped.is_empty()
            || self.vault_delete.is_some()
            || work.close_prompt
    }

    pub fn route(&self, batch: bool) -> Route {
        self.extraction.with_source(batch && self.per_source)
    }

    pub fn saved_conflict(&self) -> Option<ConflictAct> {
        self.conflict
            .filter(|act| *act != ConflictAct::Overwrite || self.remember_overwrite)
    }
}
#[test]
fn batch_location_is_independent_of_folder_choice() {
    let mut desk = Desk::from_prefs(&crate::prefs::Prefs {
        route: Route::Sources,
        ..Default::default()
    });
    assert_eq!(desk.route(false), Route::Direct);
    assert_eq!(desk.route(true), Route::Sources);
    desk.extraction = Route::Folders;
    assert_eq!(desk.route(false), Route::Folders);
    assert_eq!(desk.route(true), Route::SourceFolders);
}

#[test]
fn overwrite_requires_explicit_opt_in() {
    let mut desk = Desk {
        conflict: Some(ConflictAct::Overwrite),
        ..Desk::default()
    };
    assert_eq!(desk.saved_conflict(), None);
    desk.remember_overwrite = true;
    let prefs = crate::prefs::Prefs {
        conflict: desk.saved_conflict(),
        route: Route::Direct,
        encrypt: true,
        ..Default::default()
    };
    let restored = Desk::from_prefs(&prefs);
    assert_eq!(restored.saved_conflict(), Some(ConflictAct::Overwrite));
    assert_eq!(restored.route(false), Route::Direct);
    assert!(restored.encrypt);
    desk.conflict = Some(ConflictAct::Skip);
    desk.remember_overwrite = false;
    assert_eq!(desk.saved_conflict(), Some(ConflictAct::Skip));
}

pub(super) use mio_services::options::parse_volume;
use mio_services::options::{apply_parameters, parameters, profile};
pub(super) fn preset(app: &mut App, n: usize) {
    let (a, l) = profile(app.opt.format, n);
    if !matches!(app.opt.format, Format::Sfx | Format::Zip | Format::SevenZ) {
        app.set_algo(a);
    }
    app.opt.level = l;
}
pub(super) fn switch_format(app: &mut App, f: Format) {
    // 当前格式随主配置保存，离开时另存一份，切换回来时恢复。
    app.ui
        .prefs
        .last_options
        .insert(app.opt.format.code().into(), parameters(&app.opt));
    app.opt.codec = 0;
    app.opt.vol_mb = 0;
    app.set_format(f);
    if let Some(data) = app.ui.prefs.last_options.get(f.code()).cloned() {
        if apply_parameters(&mut app.opt, app.sys.hw.logical, &data) {
            app.sync_volume();
            return;
        }
    }
    preset(app, 1);
}

pub(super) fn clear_pw(app: &mut App) {
    app.pw.comp_pw.clear();
    app.pw.comp_pw2.clear();
    app.pw.comp_show_pw = false;
    app.opt.head_encrypt = false;
    app.desk.encrypt = false;
}

#[derive(Default)]
pub(super) struct DirectoryIndex(Option<DirectoryCache>);
impl DirectoryIndex {
    pub(super) fn rows(
        &mut self,
        items: &[crate::preview::Item],
        dir: &str,
        q: &str,
    ) -> &[((bool, String), u64)] {
        let cache = &mut self.0;
        if cache
            .as_ref()
            .is_some_and(|v| v.folder != dir || v.query != q)
        {
            *cache = None;
        }
        &cache
            .get_or_insert_with(|| {
                let mut map = std::collections::BTreeMap::new();
                for item in items {
                    let name = item.name.replace('\\', "/");
                    let (s, folder) = if q.is_empty() {
                        let Some(tail) = name.strip_prefix(dir) else {
                            continue;
                        };
                        let s = tail.split('/').next().unwrap_or("");
                        (s, item.is_dir || tail.contains('/'))
                    } else {
                        if !name.to_lowercase().contains(q) {
                            continue;
                        }
                        (name.trim_end_matches('/'), item.is_dir)
                    };
                    if !s.is_empty() {
                        map.insert((!folder, s.to_owned()), item.size);
                    }
                }
                DirectoryCache {
                    folder: dir.to_owned(),
                    query: q.to_owned(),
                    nodes: map.into_iter().collect(),
                }
            })
            .nodes
    }
}
