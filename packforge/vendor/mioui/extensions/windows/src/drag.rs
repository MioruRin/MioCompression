//! Native copy-only OLE drag. All COM ownership stays on the initiating thread.
use super::{hwnd, Native, Windows};
use mioui::extensions::{DragResult, FileDrag};
use std::path::PathBuf;
use windows::{
    core::{implement, Result, HRESULT, HSTRING},
    Win32::{
        Foundation::{
            BOOL, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK,
        },
        System::{
            Com::{CoTaskMemFree, IDataObject},
            Ole::*,
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, SHCreateShellItemArrayFromIDLists,
            SHParseDisplayName,
        },
    },
};

// The source window may itself be an OLE drop target. In-process targets
// need not produce DragEnterTarget notifications. Resolve the actual hit
// window at button release, without polling while the pointer moves.
fn release_window() -> Option<isize> {
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, WindowFromPoint, GA_ROOT},
    };
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        let hit = WindowFromPoint(pt);
        if hit.is_null() {
            return None;
        }
        let root = GetAncestor(hit, GA_ROOT);
        Some(if root.is_null() { hit } else { root } as isize)
    }
}

#[implement(IDropSource)]
struct Source(isize);
fn drag_status(
    owner: isize,
    escape: bool,
    held: bool,
    hit: impl FnOnce() -> Option<isize>,
) -> HRESULT {
    if escape {
        DRAGDROP_S_CANCEL
    } else if held {
        S_OK
    } else if hit() == Some(owner) {
        DRAGDROP_S_CANCEL
    } else {
        DRAGDROP_S_DROP
    }
}
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        drag_status(
            self.0,
            escape.as_bool(),
            keys.contains(MK_LBUTTON),
            release_window,
        )
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

struct Ole;
impl Ole {
    fn enter() -> Result<Self> {
        unsafe {
            OleInitialize(None)?;
        }
        Ok(Self)
    }
}
impl Drop for Ole {
    fn drop(&mut self) {
        unsafe { OleUninitialize() }
    }
}
struct Item(*mut ITEMIDLIST);
impl Drop for Item {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

fn data_object(paths: &[PathBuf]) -> Result<IDataObject> {
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        if !path.is_absolute() || !path.exists() {
            return Err(windows::core::Error::from(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let path: PathBuf = path.components().collect();
        let mut item = Item(std::ptr::null_mut());
        unsafe {
            SHParseDisplayName(&HSTRING::from(path.as_path()), None, &mut item.0, 0, None)?;
        }
        items.push(item);
    }
    let ids: Vec<_> = items.iter().map(|item| item.0.cast_const()).collect();
    unsafe { SHCreateShellItemArrayFromIDLists(&ids)?.BindToHandler(None, &BHID_DataObject) }
}

impl FileDrag<Native> for Windows {
    fn copy(&self, w: &Native, paths: &[PathBuf]) -> DragResult {
        self.copy(&(hwnd(w) as isize), paths)
    }
}
impl FileDrag<isize> for Windows {
    fn copy(&self, owner: &isize, paths: &[PathBuf]) -> DragResult {
        if *owner == 0 || paths.is_empty() {
            return DragResult::Rejected;
        }
        let Ok(_ole) = Ole::enter() else {
            return DragResult::Rejected;
        };
        let Ok(data) = data_object(paths) else {
            return DragResult::Rejected;
        };
        let src: IDropSource = Source(*owner).into();
        // Keep cancellation distinct from a failed delivery.
        let mut effect = DROPEFFECT_NONE;
        let result = unsafe { DoDragDrop(&data, &src, DROPEFFECT_COPY, &mut effect) };
        match result {
            DRAGDROP_S_DROP if effect.contains(DROPEFFECT_COPY) => DragResult::Copied,
            DRAGDROP_S_CANCEL | DRAGDROP_S_DROP => DragResult::Cancelled,
            _ => DragResult::Rejected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_drag_source_tracks_mouse_and_escape() {
        let s: IDropSource = Source(0).into();
        unsafe {
            assert_eq!(s.QueryContinueDrag(false, MK_LBUTTON), S_OK);
            assert_eq!(s.QueryContinueDrag(true, MK_LBUTTON), DRAGDROP_S_CANCEL);
            assert_eq!(
                s.QueryContinueDrag(false, MODIFIERKEYS_FLAGS(0)),
                DRAGDROP_S_DROP
            );
            assert_eq!(
                s.GiveFeedback(DROPEFFECT_COPY),
                DRAGDROP_S_USEDEFAULTCURSORS
            );
        }
        assert_eq!(Windows.copy(&0isize, &[]), DragResult::Rejected);
    }
    #[test]
    fn source_release_cancels_but_crossing_to_a_peer_still_copies() {
        assert_eq!(
            drag_status(1, false, true, || panic!("unexpected query")),
            S_OK
        );
        assert_eq!(
            drag_status(1, true, false, || panic!("unexpected query")),
            DRAGDROP_S_CANCEL
        );
        assert_eq!(drag_status(1, false, false, || Some(1)), DRAGDROP_S_CANCEL);
        assert_eq!(drag_status(1, false, false, || Some(2)), DRAGDROP_S_DROP);
        assert_eq!(drag_status(1, false, false, || None), DRAGDROP_S_DROP);
    }
    #[test]
    fn shell_folder_accepts_unicode_files_from_distinct_directories() -> Result<()> {
        use std::fs;
        use windows::Win32::{
            Foundation::POINTL,
            UI::Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName},
        };
        let _ole = Ole::enter().unwrap();
        let root = std::env::temp_dir().join(format!(
            "mioui-shell-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Scratch(root);
        let dir = scratch.0.join("copy");
        fs::create_dir(&dir).unwrap();
        fs::create_dir(scratch.0.join("sub")).unwrap();
        let files = [scratch.0.join("测试.txt"), scratch.0.join("sub/other.txt")];
        for (i, f) in files.iter().enumerate() {
            fs::write(f, [i as u8]).unwrap();
        }
        let data = data_object(&files).unwrap();
        let mut effect = DROPEFFECT_COPY;
        unsafe {
            let folder: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(dir.as_path()), None).unwrap();
            let target: IDropTarget = folder.BindToHandler(None, &BHID_SFUIObject).unwrap();
            target
                .DragEnter(&data, MK_LBUTTON, POINTL::default(), &mut effect)
                .unwrap();
            assert!(effect.contains(DROPEFFECT_COPY));
            target
                .Drop(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect)
                .unwrap();
        }
        for (i, f) in files.iter().enumerate() {
            let dest = dir.join(f.file_name().unwrap());
            assert_eq!(fs::read(dest).unwrap(), [i as u8]);
            assert!(f.is_file());
        }
        Ok(())
    }
}
