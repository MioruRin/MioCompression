//! Write Windows icon resources to the unpacker before attaching archive data.
use anyhow::{ensure, Context, Result};
use image::{DynamicImage, ImageFormat};
use std::{io::Cursor, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::System::LibraryLoader::{
    BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
};

pub fn load(path: &str) -> Result<DynamicImage> {
    let data = if path.is_empty() {
        include_bytes!("../../res/logo256.png").to_vec()
    } else {
        ensure!(
            std::fs::metadata(path)
                .context("无法找到自定义图标，请重新选择或恢复默认")?
                .len()
                <= 16 * 1024 * 1024,
            "图标不能超过 16 MiB"
        );
        std::fs::read(path)?
    };
    let reader = image::ImageReader::new(Cursor::new(&data)).with_guessed_format()?;
    ensure!(
        matches!(
            reader.format(),
            Some(ImageFormat::Png | ImageFormat::Ico | ImageFormat::Jpeg)
        ),
        "请选择 ICO、PNG 或 JPEG 文件"
    );
    // Some valid ICO files contain RGB or indexed PNGs. The ICO decoder
    // accepts only RGBA PNGs, so decode embedded PNG frames directly.
    let source = if reader.format() == Some(ImageFormat::Ico) {
        png_frame(&data).unwrap_or(&data)
    } else {
        &data
    };
    let (w, h) = image::ImageReader::new(Cursor::new(source))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        w > 0 && h > 0 && w <= 4096 && h <= 4096,
        "图标尺寸必须在 4096 × 4096 以内"
    );
    let img =
        image::load_from_memory(source)?.resize(256, 256, image::imageops::FilterType::Lanczos3);
    let mut square = DynamicImage::new_rgba8(256, 256);
    image::imageops::overlay(
        &mut square,
        &img,
        ((256 - img.width()) / 2).into(),
        ((256 - img.height()) / 2).into(),
    );
    Ok(square)
}

fn png_frame(data: &[u8]) -> Option<&[u8]> {
    let count = u16::from_le_bytes(data.get(4..6)?.try_into().ok()?) as usize;
    let mut biggest = None;
    let mut area = 0;
    for entry in data.get(6..6 + count * 16)?.as_chunks::<16>().0 {
        let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let start = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        let Some(frame) = data.get(start..start.checked_add(len)?) else {
            continue;
        };
        let side = |n: u8| if n == 0 { 256 } else { n as usize };
        let pixels = side(entry[0]) * side(entry[1]);
        if pixels > area && frame.starts_with(b"\x89PNG\r\n\x1a\n") {
            biggest = Some(frame);
            area = pixels;
        }
    }
    biggest
}

pub fn embed(path: &Path, icon: &DynamicImage) -> Result<()> {
    let mut group = vec![0, 0, 1, 0, 7, 0];
    let mut resources = Vec::new();
    for (i, size) in [16u32, 24, 32, 48, 64, 128, 256].into_iter().enumerate() {
        let mut bytes = Cursor::new(Vec::new());
        icon.thumbnail_exact(size, size)
            .write_to(&mut bytes, ImageFormat::Png)?;
        let data = bytes.into_inner();
        group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((data.len() as u32).to_le_bytes());
        group.extend(((i + 1) as u16).to_le_bytes());
        resources.push((3usize, i + 1, data));
    }
    resources.push((14, 1, group));
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // The update handle owns only this job's temporary stub. Keep all buffers
    // alive until the final commit and discard on the first failed resource.
    unsafe {
        let update = BeginUpdateResourceW(wide.as_ptr(), 0);
        if update.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        for (kind, id, data) in &resources {
            if UpdateResourceW(
                update,
                *kind as _,
                *id as _,
                0,
                data.as_ptr().cast(),
                data.len() as u32,
            ) == 0
            {
                let err = std::io::Error::last_os_error();
                EndUpdateResourceW(update, 1);
                return Err(err.into());
            }
        }
        if EndUpdateResourceW(update, 0) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

/// Invalidate just the completed EXE, including when its name was reused.
pub fn refresh(path: &Path) {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_PATHW};
    let Ok(path) = std::path::absolute(path) else {
        return;
    };
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: SHCNF_PATHW takes a nul-terminated absolute UTF-16 path.
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEITEM as i32,
            SHCNF_PATHW,
            name.as_ptr().cast(),
            std::ptr::null(),
        );
    }
}

#[test]
fn loads_supported_icon_formats() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for ext in ["png", "jpg", "ico"] {
        let path = dir.path().join(format!("自定义.{ext}"));
        image::RgbImage::from_pixel(64, 64, image::Rgb([12, 88, 225])).save(&path)?;
        let icon = load(&path.to_string_lossy())?.to_rgba8();
        assert!(icon.get_pixel(128, 128)[2] > 210);
    }
    Ok(())
}
