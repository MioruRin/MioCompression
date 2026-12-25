//! 与界面无关的选择、范围操作及撤销记录。
use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    path::PathBuf,
};

/// 两个页面分别保存选择和最近的移除操作，只修改清单，不操作磁盘。
#[derive(Default)]
pub(in crate::app) struct InputEdit {
    pub selected: BTreeSet<usize>,
    anchor: Option<usize>,
    removed: VecDeque<Vec<(usize, PathBuf)>>,
}

impl InputEdit {
    pub fn select(&mut self, index: usize, toggle: bool, extend: bool) {
        if extend {
            if let Some(start) = self.anchor {
                if !toggle {
                    self.selected.clear();
                }
                self.selected.extend(start.min(index)..=start.max(index));
                return;
            }
        }
        self.anchor = Some(index);
        if !toggle {
            self.selected.clear();
        }
        if !self.selected.insert(index) {
            self.selected.remove(&index);
        }
    }

    pub fn select_all(&mut self, len: usize) {
        self.selected = (0..len).collect();
        self.anchor = len.checked_sub(1);
    }

    pub fn deselect(&mut self) {
        self.anchor = None;
        self.selected.clear();
    }

    pub fn undo_count(&self) -> usize {
        self.removed.back().map_or(0, Vec::len)
    }

    pub(super) fn remove(&mut self, list: &mut Vec<PathBuf>, action: Remove) {
        let mut removed = Vec::new();
        let mut kept = Vec::new();
        for (i, path) in list.drain(..).enumerate() {
            let take = match action {
                Remove::All => true,
                Remove::One(index) => i == index,
                Remove::Selected => self.selected.contains(&i),
            };
            if take {
                removed.push((i, path));
            } else {
                kept.push(path);
            }
        }
        *list = kept;
        self.deselect();
        if !removed.is_empty() {
            if self.removed.len() == 10 {
                self.removed.pop_front();
            }
            self.removed.push_back(removed);
        }
    }

    pub(super) fn undo(&mut self, list: &mut Vec<PathBuf>) -> Vec<PathBuf> {
        let Some(removed) = self.removed.pop_back() else {
            return Vec::new();
        };
        // 插回原位，保留后来追加的文件。同一路径已经重新添加时只出现一次。
        let mut restored = Vec::with_capacity(list.len() + removed.len());
        let mut pending = Vec::with_capacity(removed.len());
        let paths: HashSet<_> = removed.iter().map(|(_, p)| p).collect();
        list.retain(|p| !paths.contains(p));
        let mut current = list.drain(..);
        for (i, path) in removed {
            restored.extend(current.by_ref().take(i.saturating_sub(restored.len())));
            pending.push(path.clone());
            restored.push(path);
        }
        restored.extend(current);
        *list = restored;
        self.deselect();
        pending
    }
}

#[derive(Clone, Copy)]
pub(in crate::app) enum Remove {
    All,
    One(usize),
    Selected,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn items(seq: &str) -> Vec<PathBuf> {
        seq.chars().map(|c| PathBuf::from(c.to_string())).collect()
    }

    #[test]
    fn range_selection_and_toggle_work_in_both_directions() {
        let mut edit = InputEdit::default();
        edit.select(3, false, false);
        edit.select(1, false, true);
        assert_eq!(edit.selected, BTreeSet::from([1, 2, 3]));
        edit.select(2, true, false);
        assert_eq!(edit.selected, BTreeSet::from([1, 3]));
        edit.select(4, true, true);
        assert_eq!(edit.selected, BTreeSet::from([1, 2, 3, 4]));
        edit.deselect();
        edit.select(0, false, true);
        assert_eq!(edit.selected, BTreeSet::from([0]));
    }

    #[test]
    fn undo_restores_order_and_keeps_new_items_without_duplicates() {
        let mut edit = InputEdit::default();
        let mut files = items("abcde");
        edit.select(0, false, false);
        edit.select(2, true, false);
        edit.remove(&mut files, Remove::Selected);
        assert_eq!(files, items("bde"));
        assert_eq!(edit.undo_count(), 2);
        assert!(edit.selected.is_empty());
        edit.remove(&mut files, Remove::All);
        assert!(files.is_empty());
        files.extend(items("cf"));
        edit.undo(&mut files);
        assert_eq!(files, items("bdecf"));
        edit.undo(&mut files);
        assert_eq!(files, items("abcdef"));
        assert_eq!(edit.undo_count(), 0);
    }

    #[test]
    fn removing_one_and_clearing_are_independent_across_pages() {
        let mut a = InputEdit::default();
        let mut b = InputEdit::default();
        let mut files = items("abc");
        let mut archives = files.clone();
        a.remove(&mut files, Remove::One(1));
        b.select_all(3);
        b.remove(&mut archives, Remove::Selected);
        a.undo(&mut files);
        assert_eq!(files, items("abc"));
        assert!(archives.is_empty());
        assert_eq!(b.undo_count(), 3);
    }
}
