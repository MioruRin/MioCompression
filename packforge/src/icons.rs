//! 归档文件图标。设置、资源管理器、命令行导出共用内嵌 ICO。
//! 母版在 res/file-icons/generate.cjs。小尺寸单独绘制，避免缩小格式文字。
use anyhow::Context;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Family {
    #[default]
    Box,
    Zipper,
    Book,
    Parcel,
}
impl Family {
    pub const ALL: [Self; 4] = [Self::Box, Self::Zipper, Self::Book, Self::Parcel];
    pub fn key(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Zipper => "zipper",
            Self::Book => "book",
            Self::Parcel => "parcel",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Mio 归档盒",
            Self::Zipper => "折角拉链",
            Self::Book => "精装书脊",
            Self::Parcel => "封箱纸带",
        }
    }
    pub fn parse(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|s| s.key() == key)
            .unwrap_or_default()
    }
    pub fn rgba(self, ext: &str, size: u32) -> Option<Vec<u8>> {
        let img = image::load_from_memory(self.png(ext, size)?)
            .ok()?
            .into_rgba8();
        (img.dimensions() == (size, size)).then(|| img.into_raw())
    }
    pub fn png(self, ext: &str, size: u32) -> Option<&'static [u8]> {
        let ico = FILES.iter().find(|(name, _)| *name == ext)?.1[self as usize];
        let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
        let (entries, _) = ico.get(6..)?.as_chunks::<16>();
        for frame in entries.iter().take(count) {
            let side = if frame[0] == 0 {
                256
            } else {
                u32::from(frame[0])
            };
            if side != size {
                continue;
            }
            let len = u32::from_le_bytes(frame[8..12].try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(frame[12..16].try_into().ok()?) as usize;
            return ico.get(offset..offset.checked_add(len)?);
        }
        None
    }
}

macro_rules! files {
    ($($ext:literal),+) => { &[$(($ext,[
        include_bytes!(concat!("../res/file-icons/box/",$ext,".ico")).as_slice(),
        include_bytes!(concat!("../res/file-icons/zipper/",$ext,".ico")).as_slice(),
        include_bytes!(concat!("../res/file-icons/book/",$ext,".ico")).as_slice(),
        include_bytes!(concat!("../res/file-icons/parcel/",$ext,".ico")).as_slice(),
    ])),+] };
}
const FILES: &[(&str, [&[u8]; 4])] = files!(
    "csa", "zip", "rar", "7z", "tar", "gz", "xz", "bz2", "zst", "lz4", "br", "sz", "iso", "cab",
    "lzh", "cpio", "deb", "rpm", "wim"
);
const APP: &[u8] = include_bytes!("../res/miocompression.ico");

// 先写完新目录，再更新图标引用。切换后保留旧目录，避免外壳仍在读旧文件。
pub fn write_icons(dir: &Path, family: Family) -> anyhow::Result<()> {
    fn put(file: &Path, bytes: &[u8]) -> anyhow::Result<()> {
        if !fs::read(file).is_ok_and(|old| old == bytes) {
            crate::engine::fsutil::write_atomic(file, bytes)
                .with_context(|| format!("无法更新图标 {}", file.display()))?;
        }
        Ok(())
    }
    put(&dir.join("miocompression.ico"), APP)?;
    let set = dir.join(family.key());
    for (name, icons) in FILES {
        put(&set.join(format!("{name}.ico")), icons[family as usize])?;
    }
    Ok(())
}

/// 双线性采样一个点，返回**未预乘**的 (r,g,b 0..255, a 0..1)
fn bilinear(src: &[u8], sw: u32, sh: u32, sx: f32, sy: f32) -> [f32; 4] {
    let x0 = sx.floor();
    let y0 = sy.floor();
    let fx = sx - x0;
    let fy = sy - y0;
    let x0i = x0.clamp(0.0, (sw - 1) as f32) as u32;
    let x1i = (x0i + 1).min(sw - 1);
    let y0i = y0.clamp(0.0, (sh - 1) as f32) as u32;
    let y1i = (y0i + 1).min(sh - 1);
    let mut out = [0f32; 4];
    for (px, py, w) in [
        (x0i, y0i, (1.0 - fx) * (1.0 - fy)),
        (x1i, y0i, fx * (1.0 - fy)),
        (x0i, y1i, (1.0 - fx) * fy),
        (x1i, y1i, fx * fy),
    ] {
        if w <= 0.0 {
            continue;
        }
        let i = ((py * sw + px) * 4) as usize;
        out[0] += src[i] as f32 * w;
        out[1] += src[i + 1] as f32 * w;
        out[2] += src[i + 2] as f32 * w;
        out[3] += (src[i + 3] as f32 / 255.0) * w;
    }
    out
}

/// 重采样（超采样 + 双线性，按 alpha 预乘加权）。
///
/// 缩小（128→44）时每个目标像素要走满源覆盖区，只取一个双线性点会糊成一片；
/// 放大（128→256）时源覆盖不足一个像素，一个采样点就是标准双线性。两件事
/// 用同一个采样密度公式 `ceil(scale)` 就都照顾到了。
pub fn resample_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let n = ((sw as f32 / dw as f32).ceil() as u32).clamp(1, 8);
    let taps = (n * n) as f32;

    for y in 0..dh {
        for x in 0..dw {
            let mut acc = [0f32; 4];
            for j in 0..n {
                for i in 0..n {
                    let ox = (i as f32 + 0.5) / n as f32;
                    let oy = (j as f32 + 0.5) / n as f32;
                    let sx = (x as f32 + ox) * sw as f32 / dw as f32 - 0.5;
                    let sy = (y as f32 + oy) * sh as f32 / dh as f32 - 0.5;
                    let c = bilinear(src, sw, sh, sx, sy);
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let o = ((y * dw + x) * 4) as usize;
            if acc[3] > 0.0001 {
                // 颜色已经是 0..255 尺度（源就是 u8），只需 clamp，不能再乘 255
                for k in 0..3 {
                    out[o + k] = (acc[k] / acc[3]).clamp(0.0, 255.0).round() as u8;
                }
                out[o + 3] = ((acc[3] / taps).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

/// 角色图在任意尺寸下的裸 RGBA。ICO 与 PNG 都从这里出发。
fn logo_pixels(size: u32) -> Vec<u8> {
    let s = crate::LOGO_SIZE as u32;
    resample_rgba(crate::logo_data(), s, s, size, size)
}

/// 裸 RGBA 版本，给 mioui 的窗口图标用（它要的是像素而不是编码后的 PNG）。
pub fn logo_rgba(size: u32) -> Vec<u8> {
    logo_pixels(size)
}

pub fn run(out: &Path) -> anyhow::Result<()> {
    let family = crate::settings::file_icons();
    let icons = out.join("icons");
    let png = out.join("png");
    fs::create_dir_all(&icons)?;
    fs::create_dir_all(&png)?;
    fs::write(icons.join("miocompression.ico"), APP)?;
    image::save_buffer(
        out.join("logo.png"),
        &logo_pixels(256),
        256,
        256,
        image::ColorType::Rgba8,
    )?;
    let mut preview = image::RgbaImage::from_pixel(720, 576, image::Rgba([248, 249, 251, 255]));
    for (i, (name, versions)) in FILES.iter().enumerate() {
        fs::write(icons.join(format!("{name}.ico")), versions[family as usize])?;
        fs::write(
            png.join(format!("{name}.png")),
            family.png(name, 256).context("缺少导出图标")?,
        )?;
        let icon =
            image::load_from_memory(family.png(name, 128).context("缺少预览图标")?)?.into_rgba8();
        image::imageops::overlay(
            &mut preview,
            &icon,
            8 + 144 * (i % 5) as i64,
            8 + 144 * (i / 5) as i64,
        );
    }
    preview.save(out.join("final_preview.png"))?;
    println!(
        "已导出{}的 {} 种格式图标到 {}",
        family.label(),
        FILES.len(),
        out.display()
    );
    Ok(())
}

#[test]
fn all_families_cover_registered_formats_at_shell_sizes() {
    assert_eq!(FILES.len(), crate::assoc::KINDS.len());
    for kind in crate::assoc::KINDS {
        for family in Family::ALL {
            for side in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
                let data = family.png(kind.ext, side).unwrap();
                let decoded = image::load_from_memory(data).unwrap();
                assert_eq!((decoded.width(), decoded.height()), (side, side));
            }
        }
    }
}
