//! Product-only OS operations. No window handle or registry access in page code.
mod sysdlg;
use std::path::Path;
pub(crate) use sysdlg::Picked;
pub(crate) enum Selection {
    Icon,
    Files,
    File,
    Folder,
}
pub(crate) trait Dialogs: Send + Sync {
    fn choose(&self, kind: Selection, owner: isize, start: &Path, title: &str) -> Picked;
}
impl Dialogs for Windows {
    fn choose(&self, kind: Selection, owner: isize, start: &Path, title: &str) -> Picked {
        match kind {
            Selection::Icon => Picked::Files(sysdlg::pick_icon(owner, start).into_iter().collect()),
            Selection::Files => Picked::Files(sysdlg::pick_files(owner, start, title)),
            Selection::File => {
                Picked::Files(sysdlg::pick_file(owner, start, title).into_iter().collect())
            }
            Selection::Folder => Picked::Folder(sysdlg::pick_folder(owner, start)),
        }
    }
}
pub(crate) use mio_services::integration::{Integration, IntegrationSnapshot};
struct Windows;
/// Host operations used by window and job controllers.
pub(crate) trait Desktop: Send + Sync {
    fn icon(&self, ext: &str) -> Option<(Vec<u8>, u32, u32)>;
    fn window_id(&self, window: &dyn raw_window_handle::HasWindowHandle) -> Option<isize>;
    fn prepare(&self, hwnd: isize, pal: &crate::theme::Pal) -> bool;
    fn bind_child(
        &self,
        title: &str,
        parent: Option<isize>,
        pal: &crate::theme::Pal,
    ) -> Option<isize>;
    fn set_text(&self, hwnd: isize, text: &str);
    fn set_dark_title(&self, hwnd: isize, pal: &crate::theme::Pal);
    fn available_ram(&self) -> Option<u64>;
    fn total_ram_gb(&self) -> Option<f64>;
    fn os_label(&self) -> String;
    fn is_admin(&self) -> bool;
    fn elevate_process(&self, args: &[String], owner: isize) -> std::result::Result<isize, u32>;
    fn process_exited(&self, handle: isize) -> bool;
    fn close_process(&self, handle: isize);
    fn attention(&self, hwnd: isize);
}
impl Desktop for Windows {
    fn icon(&self, ext: &str) -> Option<(Vec<u8>, u32, u32)> {
        crate::shellicon::icon_rgba(ext)
    }
    fn window_id(&self, window: &dyn raw_window_handle::HasWindowHandle) -> Option<isize> {
        crate::winfx::hwnd_from_raw(window.window_handle().ok()?.as_raw())
    }
    fn prepare(&self, hwnd: isize, pal: &crate::theme::Pal) -> bool {
        crate::winfx::prepare(hwnd, pal)
    }
    fn bind_child(
        &self,
        title: &str,
        parent: Option<isize>,
        pal: &crate::theme::Pal,
    ) -> Option<isize> {
        crate::winfx::bind_child(title, parent, pal)
    }
    fn set_text(&self, hwnd: isize, text: &str) {
        crate::winfx::set_text(hwnd, text)
    }
    fn set_dark_title(&self, hwnd: isize, pal: &crate::theme::Pal) {
        crate::winfx::set_dark_title(hwnd, pal)
    }
    fn available_ram(&self) -> Option<u64> {
        crate::winfx::available_ram()
    }
    fn total_ram_gb(&self) -> Option<f64> {
        crate::winfx::total_ram_gb()
    }
    fn os_label(&self) -> String {
        crate::winfx::os_label()
    }
    fn is_admin(&self) -> bool {
        crate::winfx::is_admin()
    }
    fn elevate_process(&self, args: &[String], owner: isize) -> std::result::Result<isize, u32> {
        crate::winfx::elevate_process(args, owner)
    }
    fn process_exited(&self, handle: isize) -> bool {
        crate::winfx::process_exited(handle)
    }
    fn close_process(&self, handle: isize) {
        crate::winfx::close_process(handle)
    }
    fn attention(&self, hwnd: isize) {
        crate::winfx::attention(hwnd)
    }
}

#[derive(Clone)]
pub(crate) struct Ports {
    pub desktop: std::sync::Arc<dyn Desktop>,
    pub dialogs: std::sync::Arc<dyn Dialogs>,
    pub integration: std::sync::Arc<dyn Integration>,
}
pub(crate) fn extensions() -> mioui::extensions::Extensions {
    let mut capabilities = mio_platform::extensions();
    #[cfg(feature = "shot")]
    if crate::capture::scripted() {
        capabilities.install::<dyn mioui::extensions::InputPolicy>(std::rc::Rc::new(
            crate::capture::Scripted,
        ));
    }
    let windows = std::sync::Arc::new(Windows);
    capabilities.install(std::rc::Rc::new(Ports {
        desktop: windows.clone(),
        dialogs: windows.clone(),
        integration: std::sync::Arc::new(mio_services::integration::Windows),
    }));
    capabilities
}
pub(crate) fn confirm_software() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONWARNING, MB_YESNO,
    };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let question = wide(
        "无法启用指定的硬件加速。是否仅本次使用 WARP 软件渲染？\n可在“性能与引擎”中更改图形设备。",
    );
    (unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            question.as_ptr(),
            wide("MioCompression").as_ptr(),
            MB_ICONWARNING | MB_YESNO,
        )
    }) == IDYES
}
