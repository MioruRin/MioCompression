//! 系统文件类型图标：拿资源管理器里同款的小图标，给「不做内容预览」的类型用。
//!
//! 走 `SHGetFileInfoW` + `SHGFI_USEFILEATTRIBUTES`：按扩展名问系统要图标，
//! 不需要文件真实存在，也不用遍历注册表。拿到 HICON 后画进一张 32 位 DIB，
//! 再读回像素——这样和系统 16×16 / 缩放后的观感一致，且自带透明通道。
//!
//! 失败一律返回 `None`，界面退回 Lucide 的通用文件图标；图标不是主流程。

use std::ffi::c_void;
use std::sync::Mutex;

type Hicon = isize;
type Hdc = isize;
type Hbitmap = isize;

#[repr(C)]
struct ShFileInfo {
    h_icon: Hicon,
    i_icon: i32,
    i_display: u32,
    sz_type: [u16; 80],
    sz_name: [u16; 260],
}

/// `ICONINFO`。字段顺序按 Win32 头文件来：`xHotspot` / `yHotspot` 在
/// `hbmMask` / `hbmColor` **之前**。写反了不会报错，只会把 1bpp 掩码当成
/// 彩色位图读出来——那正是预览栏里一排黑方块的来源。
#[repr(C)]
struct IconInfo {
    f_icon: i32,
    x_hotspot: u32,
    y_hotspot: u32,
    hbm_mask: Hbitmap,
    hbm_color: Hbitmap,
}

#[repr(C)]
struct Bitmap {
    bm_type: i32,
    bm_width: i32,
    bm_height: i32,
    bm_width_bytes: i32,
    bm_planes: u16,
    bm_bits_pixel: u16,
    bm_bits: isize,
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels: i32,
    y_pels: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 3],
}

const SHGFI_ICON: u32 = 0x0000_0100;
const SHGFI_LARGEICON: u32 = 0x0000_0000;
const SHGFI_USEFILEATTRIBUTES: u32 = 0x0000_0010;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

#[link(name = "shell32")]
extern "system" {
    fn SHGetFileInfoW(
        path: *const u16,
        attr: u32,
        info: *mut ShFileInfo,
        size: u32,
        flags: u32,
    ) -> usize;
}

#[link(name = "user32")]
extern "system" {
    fn GetIconInfo(icon: Hicon, info: *mut IconInfo) -> i32;
    fn DestroyIcon(icon: Hicon) -> i32;
    fn GetDC(hwnd: isize) -> Hdc;
    fn ReleaseDC(hwnd: isize, dc: Hdc) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetObjectW(obj: isize, n: i32, out: *mut c_void) -> i32;
    fn GetDIBits(
        dc: Hdc,
        bmp: Hbitmap,
        start: u32,
        lines: u32,
        bits: *mut c_void,
        bmi: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn DeleteObject(obj: isize) -> i32;
}

/// 按扩展名取系统图标（RGBA，未预乘）。
///
/// 结果按扩展名缓存：同一类型在一次会话里只问系统一次。
pub fn icon_rgba(ext: &str) -> Option<(Vec<u8>, u32, u32)> {
    type IconData = (Vec<u8>, u32, u32);
    static CACHE: Mutex<Vec<(String, Option<IconData>)>> = Mutex::new(Vec::new());
    let key = ext.to_ascii_lowercase();
    if let Ok(c) = CACHE.lock() {
        if let Some((_, v)) = c.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
    }
    let v = load(&key);
    if let Ok(mut c) = CACHE.lock() {
        c.push((key, v.clone()));
    }
    v
}

fn load(ext: &str) -> Option<(Vec<u8>, u32, u32)> {
    let fake = format!("a.{ext}");
    let wide: Vec<u16> = fake.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info: ShFileInfo = unsafe { std::mem::zeroed() };
    // 大图标（32×32）：预览栏里会放大到 ~96 px，小图标糊成一团
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            FILE_ATTRIBUTE_NORMAL,
            &mut info,
            std::mem::size_of::<ShFileInfo>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    if ok == 0 || info.h_icon == 0 {
        return None;
    }
    let rgba = unsafe { hicon_to_rgba(info.h_icon) };
    unsafe {
        let _ = DestroyIcon(info.h_icon);
    }
    rgba
}

unsafe fn hicon_to_rgba(icon: Hicon) -> Option<(Vec<u8>, u32, u32)> {
    let mut ii: IconInfo = std::mem::zeroed();
    if GetIconInfo(icon, &mut ii) == 0 {
        return None;
    }
    let bmp = if ii.hbm_color != 0 {
        ii.hbm_color
    } else {
        ii.hbm_mask
    };
    if bmp == 0 {
        return None;
    }
    let mut bm: Bitmap = std::mem::zeroed();
    if GetObjectW(
        bmp,
        std::mem::size_of::<Bitmap>() as i32,
        &mut bm as *mut Bitmap as *mut c_void,
    ) == 0
    {
        let _ = DeleteObject(ii.hbm_mask);
        if ii.hbm_color != 0 {
            let _ = DeleteObject(ii.hbm_color);
        }
        return None;
    }
    let (w, h) = (bm.bm_width.max(0), bm.bm_height.max(0));
    if w == 0 || h == 0 || w > 256 || h > 256 {
        let _ = DeleteObject(ii.hbm_mask);
        if ii.hbm_color != 0 {
            let _ = DeleteObject(ii.hbm_color);
        }
        return None;
    }
    let dc = GetDC(0);
    let mut bi: BitmapInfo = std::mem::zeroed();
    bi.header.size = std::mem::size_of::<BitmapInfoHeader>() as u32;
    bi.header.width = w;
    // 负高度 = 自上而下，和 mioui 的行序一致
    bi.header.height = -h;
    bi.header.planes = 1;
    bi.header.bit_count = 32;
    bi.header.compression = BI_RGB;
    let mut bits = vec![0u8; (w * h * 4) as usize];
    let got = GetDIBits(
        dc,
        bmp,
        0,
        h as u32,
        bits.as_mut_ptr() as *mut c_void,
        &mut bi,
        DIB_RGB_COLORS,
    );
    // 老图标没有 alpha 通道，透明信息只在 1bpp 掩码里：位=1 表示透明。
    // 不读掩码就只能整体补不透明，结果是资源管理器里的小图标变成一块黑方块。
    let mask = if ii.hbm_mask != 0 && dc != 0 {
        let stride = (w as usize).div_ceil(32) * 4;
        let mut mb = vec![0u8; stride * h as usize];
        let mut bi2: BitmapInfo = std::mem::zeroed();
        bi2.header.size = std::mem::size_of::<BitmapInfoHeader>() as u32;
        bi2.header.width = w;
        bi2.header.height = -h;
        bi2.header.planes = 1;
        bi2.header.bit_count = 1;
        bi2.header.compression = BI_RGB;
        let got2 = GetDIBits(
            dc,
            ii.hbm_mask,
            0,
            h as u32,
            mb.as_mut_ptr() as *mut c_void,
            &mut bi2,
            DIB_RGB_COLORS,
        );
        (got2 != 0).then_some((mb, stride))
    } else {
        None
    };
    if dc != 0 {
        let _ = ReleaseDC(0, dc);
    }
    let _ = DeleteObject(ii.hbm_mask);
    if ii.hbm_color != 0 {
        let _ = DeleteObject(ii.hbm_color);
    }
    if got == 0 {
        return None;
    }
    // HICON 的像素是 BGRA。掩码（1bpp，位=1 表示透明）**只要存在就必须叠加**：
    // 系统图标常见「alpha 满 255 + 靠掩码抠形」，只看 alpha 会得到一块黑方块；
    // alpha 全 0 的老图标在没有掩码时只能整体补不透明。
    let any_alpha = bits.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    for (i, px) in bits.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        px.swap(0, 2);
        let masked = mask.as_ref().is_some_and(|(mb, stride)| {
            let (x, y) = (i % w as usize, i / w as usize);
            (mb[y * stride + x / 8] >> (7 - (x % 8))) & 1 == 1
        });
        if masked {
            px[3] = 0;
        } else if !any_alpha {
            px[3] = 255;
        }
    }
    Some((bits, w as u32, h as u32))
}

/// 把系统缩略图的 `HBITMAP` 转成未预乘 RGBA（自上而下）。
///
/// 失败返回 `None`；成功与否都负责 `DeleteObject`。
pub fn hbitmap_rgba(bmp: isize) -> Option<(Vec<u8>, u32, u32)> {
    let out = unsafe { hbitmap_inner(bmp) };
    if bmp != 0 {
        unsafe {
            let _ = DeleteObject(bmp);
        }
    }
    out
}

unsafe fn hbitmap_inner(bmp: isize) -> Option<(Vec<u8>, u32, u32)> {
    if bmp == 0 {
        return None;
    }
    let mut bm: Bitmap = std::mem::zeroed();
    if GetObjectW(
        bmp,
        std::mem::size_of::<Bitmap>() as i32,
        &mut bm as *mut Bitmap as *mut c_void,
    ) == 0
    {
        return None;
    }
    let (w, h) = (bm.bm_width.max(0), bm.bm_height.max(0));
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let dc = GetDC(0);
    if dc == 0 {
        return None;
    }
    let mut bi: BitmapInfo = std::mem::zeroed();
    bi.header.size = std::mem::size_of::<BitmapInfoHeader>() as u32;
    bi.header.width = w;
    bi.header.height = -h;
    bi.header.planes = 1;
    bi.header.bit_count = 32;
    bi.header.compression = BI_RGB;
    let mut bits = vec![0u8; (w * h * 4) as usize];
    let got = GetDIBits(
        dc,
        bmp,
        0,
        h as u32,
        bits.as_mut_ptr() as *mut c_void,
        &mut bi,
        DIB_RGB_COLORS,
    );
    let _ = ReleaseDC(0, dc);
    if got == 0 {
        return None;
    }
    let any_alpha = bits.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    for px in bits.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        if !any_alpha {
            px[3] = 255;
            continue;
        }
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            // 预乘 → 直通：c = c * 255 / a
            px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
        }
    }
    Some((bits, w as u32, h as u32))
}

#[cfg(test)]
mod tests {
    use super::icon_rgba;

    /// 系统图标必须带透明像素。只读 alpha 不看掩码时，整张图是不透明的黑块——
    /// 这正是预览栏里那批「黑方块」的成因。
    #[test]
    fn system_icon_keeps_transparency() {
        let Some((rgba, w, h)) = icon_rgba("mp4") else {
            return;
        };
        assert!(w > 0 && h > 0);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let clear = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 0).count();
        assert!(clear > 0, "图标没有任何透明像素：掩码没有参与 alpha");
    }
}
