//! 系统缩略图：视频这类「我们不解码」的内容，交给 Windows 缩略图服务取首帧。
//!
//! 走 `IShellItemImageFactory::GetImage`——和资源管理器里看到的那张缩略图是同一个
//! 来源（系统缩略图缓存 + 用户已安装的解码器），程序自己不带视频解码器。
//!
//! `windows-sys` 只导出了 `SHCreateItemFromParsingName` 与 `SIIGBF_*`，没有这个
//! 接口的类型，所以这里按 COM 的 vtable 布局手写：IUnknown 三个方法 + `GetImage`，
//! 顺序与 `shobjidl_core.h` 一致。失败一律返回 `None`，界面退回文件类型图标。

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{
    SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
};

/// `IID_IShellItemImageFactory`
const IID: GUID = GUID::from_u128(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);

#[repr(C)]
struct Vtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_image: unsafe extern "system" fn(*mut c_void, SIZE, i32, *mut isize) -> i32,
}

/// 取某个**真实文件**的系统缩略图（RGBA，未预乘）。
///
/// 只在后台线程里调用：`CoInitializeEx` 会在本线程建一间单线程套间；
/// 线程已经有别的套间时（`RPC_E_CHANGED_MODE`）照样能调，只是不配对 `CoUninitialize`。
pub fn thumbnail(path: &Path, size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let owned = hr >= 0;
        let out = get(&wide, size);
        if owned {
            CoUninitialize();
        }
        out
    }
}

unsafe fn get(wide: &[u16], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let mut obj: *mut c_void = std::ptr::null_mut();
    let hr = SHCreateItemFromParsingName(wide.as_ptr(), std::ptr::null_mut(), &IID, &mut obj);
    if hr < 0 || obj.is_null() {
        return None;
    }
    let vtbl = *(obj as *const *const Vtbl);
    let (get_image, release) = ((*vtbl).get_image, (*vtbl).release);
    let mut hbm: isize = 0;
    // THUMBNAILONLY：没有缩略图处理器就失败，界面回退成类型图标，
    // 而不是把「大图标」当成缩略图塞进预览区。
    let hr = get_image(
        obj,
        SIZE {
            cx: size as i32,
            cy: size as i32,
        },
        SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
        &mut hbm,
    );
    release(obj);
    if hr < 0 || hbm == 0 {
        return None;
    }
    crate::shellicon::hbitmap_rgba(hbm)
}

#[cfg(test)]
mod tests {
    use super::thumbnail;

    /// 拿一个真实存在的图片文件验证这条 COM 链路（视频走的是同一个接口）。
    #[test]
    fn reads_system_thumbnail() {
        let p = std::env::temp_dir().join(format!("mio-thumb-{}.png", std::process::id()));
        let img = image::RgbaImage::from_pixel(96, 64, image::Rgba([180, 40, 40, 255]));
        assert!(img.save(&p).is_ok(), "写测试图片失败");
        let got = thumbnail(&p, 256);
        let _ = std::fs::remove_file(&p);
        let (px, w, h) = got.expect("系统缩略图取不到：COM 接口没走通");
        assert!(w >= 32 && h >= 32);
        assert_eq!(px.len(), (w * h * 4) as usize);
    }
}
