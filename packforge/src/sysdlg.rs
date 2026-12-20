//! 系统原生文件对话框。
//!
//! 用的是 Windows 自带的「打开 / 选择文件夹」对话框（IFileOpenDialog），
//! 和资源管理器、记事本里点「打开」看到的是同一个：左侧快捷位置、面包屑、
//! 搜索框、详细信息视图都是系统提供的，不需要自己维护一套文件浏览器。
//!
//! 两个必须做对的地方：
//!
//! 1. **必须挂 owner**。不传的话 `IFileDialog::Show(null)` 出来的对话框不属于任何窗口：
//!    不跟主窗口居中、点一下主窗口就能把它压下去、任务栏还多一个条目。
//! 2. 在工作线程调用阻塞的 Show，让主线程继续处理激活消息和绘制自定义标题栏。

use std::num::NonZeroIsize;
use std::path::{Path, PathBuf};

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};

/// 对话框的结果：一次只会是其中一种。
pub enum Picked {
    Files(Vec<PathBuf>),
    Folder(Option<PathBuf>),
}

/// 把裸 HWND 包成 rfd 需要的窗口句柄接口。
struct Owner(isize);

impl HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        // SAFETY: 句柄来自 eframe 里活着的窗口，借用期不超过这次调用
        unsafe {
            Ok(WindowHandle::borrow_raw(RawWindowHandle::Win32(
                Win32WindowHandle::new(h),
            )))
        }
    }
}

impl HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: Windows 没有额外的 display 句柄
        unsafe {
            Ok(DisplayHandle::borrow_raw(RawDisplayHandle::Windows(
                WindowsDisplayHandle::new(),
            )))
        }
    }
}

fn owned(owner: isize, d: rfd::FileDialog) -> rfd::FileDialog {
    if owner == 0 {
        d
    } else {
        d.set_parent(&Owner(owner))
    }
}

/// 多选文件。取消返回空。`title` 由调用方按场景给（压缩 / 解压各自的措辞）。
pub fn pick_files(owner: isize, start: &Path, title: &str) -> Vec<PathBuf> {
    let mut d = rfd::FileDialog::new()
        .set_title(title)
        // Win11 对话框的「新建文件夹」按钮受这个开关控制，不显式打开可能会隐藏
        .set_can_create_directories(true);
    if start.is_dir() {
        d = d.set_directory(start);
    }
    d = owned(owner, d);
    d.add_filter("所有文件", &["*"])
        .pick_files()
        .unwrap_or_default()
}

pub fn pick_file(owner: isize, start: &Path, title: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if start.is_dir() {
        dialog = dialog.set_directory(start);
    }
    owned(owner, dialog).pick_file()
}

pub fn pick_icon(owner: isize, start: &Path) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("选择程序图标")
        .add_filter("图标和图片", &["ico", "png", "jpg", "jpeg"]);
    if start.is_dir() {
        dialog = dialog.set_directory(start);
    }
    owned(owner, dialog).pick_file()
}

/// 单选文件夹。
pub fn pick_folder(owner: isize, start: &Path) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new()
        .set_title("选择文件夹（右键可新建）")
        .set_can_create_directories(true);
    if start.is_dir() {
        d = d.set_directory(start);
    }
    d = owned(owner, d);
    d.pick_folder()
}

/// 用系统默认程序打开一个文件（预览窗口里双击文件的落点）。
pub fn open_path(path: &Path) {
    // explorer 对文件就是「按关联打开」，对目录是「在资源管理器里打开」，
    // 比 ShellExecuteW 少一层 COM 初始化
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// 在资源管理器里定位到某个目录（任务完成后「打开所在文件夹」）。
pub fn reveal_dir(path: &Path) {
    let target = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| path.to_path_buf())
    };
    let _ = std::process::Command::new("explorer").arg(target).spawn();
}
