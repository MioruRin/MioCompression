//! 单个条目的内容读取：图片解码、文本解码，其余一律退回「只看元信息」。
//!
//! 只有三类结果，不抛错：读不出来 / 加密 / 类型不支持，全都落到 [`Peek::Meta`]，
//! 界面用系统文件类型图标顶上。预览永远不该把主流程卡住。

use std::io::Read;
use std::path::Path;

use crate::engine::archive::{self, Container};

use super::{ext_of, Item};

/// 图片再大也只读这么多：几十 MB 的原图解出来只会把界面拖住。
const IMG_CAP: u64 = 24 << 20;
/// 文本预览上限；超出的截断显示，而不是整段丢弃。
const TXT_CAP: u64 = 256 << 10;
/// 解码后的最长边。缩到这么大，4K 截图也不会吃满显存。
const MAX_SIDE: u32 = 1600;
/// 视频缩略图的目标边长（系统实际给的一般是 256 / 512）
const VID_SIDE: u32 = 512;
/// 为一个首帧最多愿意解出多大：再大就把整包写盘了，不值当。
const VID_CAP: u64 = 512 << 20;

pub enum Peek {
    Image {
        rgba: Vec<u8>,
        w: u32,
        h: u32,
    },
    Text {
        text: String,
        /// 超过 [`TXT_CAP`]，只显示了开头
        truncated: bool,
    },
    /// 不做内容预览：界面用系统文件类型图标替代
    Meta,
}

fn is_image(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "png" | "gif" | "webp")
}

/// 视频不解码，只问系统要首帧缩略图。
fn is_video(ext: &str) -> bool {
    matches!(
        ext,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts"
    )
}

fn is_text(ext: &str) -> bool {
    matches!(
        ext,
        "txt"
            | "log"
            | "nfo"
            | "md"
            | "markdown"
            | "json"
            | "xml"
            | "csv"
            | "tsv"
            | "ini"
            | "cfg"
            | "conf"
            | "yml"
            | "yaml"
            | "toml"
            | "rs"
            | "js"
            | "ts"
            | "css"
            | "html"
            | "htm"
            | "py"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "java"
            | "go"
            | "sh"
            | "bat"
            | "ps1"
            | "srt"
            | "ass"
            | "lrc"
    )
}

/// 读条目内容。`password` 只对加密归档有意义，为空串或 `None` 时按无密码处理。
pub fn read(path: &Path, item: &Item, password: Option<&str>) -> Peek {
    if item.is_dir {
        return Peek::Meta;
    }
    let ext = ext_of(&item.name);
    let (image, text) = (is_image(&ext), is_text(&ext));
    if !image && !text {
        // 视频走系统缩略图：解出首帧那张图，之后和图片预览是同一条路
        if is_video(&ext) {
            return video_thumb(path, item, password);
        }
        return Peek::Meta;
    }
    let cap = if image { IMG_CAP } else { TXT_CAP };
    // 图片超限直接放弃（解一半的图没有意义）；文本超限只读开头，照样能看
    if image && item.size > cap {
        return Peek::Meta;
    }
    let Some(bytes) = read_entry(path, item, password, cap) else {
        return Peek::Meta;
    };
    if image {
        return decode_image(&bytes).unwrap_or(Peek::Meta);
    }
    decode_text(&bytes, item.size > cap)
}

// ---------------------------------------------------------------------------
// 视频：解到临时目录，问系统要首帧，再删干净
// ---------------------------------------------------------------------------

/// 系统缩略图服务只认磁盘上的真实文件，所以条目必须先落盘；
/// 体积上限挡掉「为了一张首帧解几十 GB」，超限就退回元信息。
fn video_thumb(path: &Path, item: &Item, password: Option<&str>) -> Peek {
    if item.size > VID_CAP {
        return Peek::Meta;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir()
        .join("MioCompression")
        .join("thumb")
        .join(format!("{}-{stamp}", std::process::id()));
    let prog = crate::engine::Progress::new();
    let conflicts = crate::engine::Conflicts::with_policy(crate::engine::ConflictAct::Overwrite);
    let ok = crate::engine::archive::extract_entries(
        path,
        &dir,
        std::slice::from_ref(&item.name),
        password,
        &prog,
        &conflicts,
    )
    .is_ok();
    let peek = if ok {
        entry_file(&dir, &item.name)
            .and_then(|f| crate::shellthumb::thumbnail(&f, VID_SIDE))
            .map_or(Peek::Meta, |(rgba, w, h)| Peek::Image { rgba, w, h })
    } else {
        Peek::Meta
    };
    // 无论成败都清：临时目录里只该留正在用的那一张
    let _ = std::fs::remove_dir_all(&dir);
    peek
}

/// 解压后条目落在哪：优先按归档内路径拼；名字被清洗过时退回目录里的第一个文件。
fn entry_file(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    let mut p = dir.to_path_buf();
    for seg in name
        .split(['/', '\\'])
        .filter(|s| !s.is_empty() && *s != "..")
    {
        p.push(seg);
    }
    if p.is_file() {
        return Some(p);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                return Some(path);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 读原始字节：按容器分派，和列目录用的是同一个 sniff
// ---------------------------------------------------------------------------

fn read_entry(path: &Path, item: &Item, password: Option<&str>, cap: u64) -> Option<Vec<u8>> {
    // 分卷：双击预览时临时合并；guard 活到本次读取结束
    let joined = archive::join_volumes(path, None).ok().flatten();
    let path = joined.as_ref().map(|j| j.path()).unwrap_or(path);
    let det = archive::sniff(path).ok()?;
    match det.container {
        Container::Zip => zip_bytes(path, item.index, password, cap),
        Container::SevenZ => sevenz_bytes(path, &item.name, password, cap),
        Container::Rar => {
            let src = crate::engine::rar::first_volume(path);
            if crate::engine::rar::is_multipart(path) && crate::engine::native::available() {
                native_bytes(&src, &item.name, password, cap)
            } else {
                rar_bytes(&src, item.index, cap)
            }
        }
        Container::Native => {
            // 7z.dll 没有公开「按条目读流」的接口，只能先解到临时目录；
            // 超过 24 MiB 的条目不值得为一次预览整条写盘
            if item.size > (24 << 20) {
                return None;
            }
            native_bytes(path, &item.name, password, cap)
        }
        // .csa / tar 流没有逐条目读取的入口：解压时才会展开
        _ => None,
    }
}

/// ISO / CAB / LZH / CPIO 等原生格式：解选中条目到临时目录，读前 `cap` 字节。
fn native_bytes(path: &Path, name: &str, password: Option<&str>, cap: u64) -> Option<Vec<u8>> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir()
        .join("MioCompression")
        .join("peek")
        .join(format!("{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    let prog = crate::engine::Progress::new();
    let conflicts = crate::engine::Conflicts::with_policy(crate::engine::ConflictAct::Overwrite);
    let ok = crate::engine::native::extract_selected(
        path,
        &dir,
        std::slice::from_ref(&name.to_string()),
        password,
        &prog,
        &conflicts,
    )
    .is_ok();
    let data = if ok {
        entry_file(&dir, name).and_then(|f| {
            let mut buf = Vec::new();
            std::fs::File::open(f)
                .ok()?
                .take(cap)
                .read_to_end(&mut buf)
                .ok()?;
            Some(buf)
        })
    } else {
        None
    };
    let _ = std::fs::remove_dir_all(&dir);
    data
}

fn zip_bytes(path: &Path, index: usize, password: Option<&str>, cap: u64) -> Option<Vec<u8>> {
    let f = std::fs::File::open(path).ok()?;
    let mut ar = zip::ZipArchive::new(f).ok()?;
    let pw = password.unwrap_or("");
    let raw = ar.by_index_raw(index).ok()?;
    if archive::zip_needs_native(raw.compression()) {
        if raw.size() > IMG_CAP {
            return None;
        }
        return native_bytes(path, raw.name(), password, cap);
    }
    drop(raw);
    let e = ar.by_index_decrypt(index, pw.as_bytes()).ok()?;
    let mut buf = Vec::new();
    e.take(cap).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn sevenz_bytes(path: &Path, name: &str, password: Option<&str>, cap: u64) -> Option<Vec<u8>> {
    let pw = password.unwrap_or("");
    let mut rd = sevenz_rust2::ArchiveReader::open(path, sevenz_rust2::Password::from(pw)).ok()?;
    // 7z 内部有时用反斜杠存名字，两种写法都试一次
    let data = rd
        .read_file(name)
        .or_else(|_| rd.read_file(&name.replace('/', "\\")))
        .ok()?;
    (data.len() as u64 <= cap).then_some(data)
}

fn rar_bytes(path: &Path, index: usize, cap: u64) -> Option<Vec<u8>> {
    let mut cursor = unrar::Archive::new(path).open_for_processing().ok()?;
    let mut i = 0usize;
    loop {
        let entry = cursor.read_header().ok()??;
        if i == index {
            // read() 会把整个条目读进内存：先按声明大小挡一下
            if entry.entry().unpacked_size > cap {
                return None;
            }
            let (data, _) = entry.read().ok()?;
            return (data.len() as u64 <= cap).then_some(data);
        }
        cursor = entry.skip().ok()?;
        i += 1;
    }
}

// ---------------------------------------------------------------------------
// 解码
// ---------------------------------------------------------------------------

fn decode_image(bytes: &[u8]) -> Option<Peek> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width().max(img.height()) > MAX_SIDE {
        img.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Peek::Image {
        rgba: rgba.into_raw(),
        w,
        h,
    })
}

fn decode_text(bytes: &[u8], truncated: bool) -> Peek {
    // UTF-16 的 BOM 里天然带 0 字节，先认 BOM 再判二进制
    let utf16 = bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]);
    if !utf16 && bytes.iter().take(8192).any(|b| *b == 0) {
        // 前 8 KB 就有 NUL：当二进制处理，别把乱码塞进预览栏
        return Peek::Meta;
    }
    match decode_any(bytes) {
        Some(text) => Peek::Text { text, truncated },
        None => Peek::Meta,
    }
}

fn decode_any(b: &[u8]) -> Option<String> {
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Some(String::from_utf8_lossy(rest).into_owned());
    }
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        return Some(utf16_to_string(rest, true));
    }
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        return Some(utf16_to_string(rest, false));
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return Some(s.to_string());
    }
    gb18030(b)
}

fn utf16_to_string(b: &[u8], le: bool) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if le {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// GB18030 兜底：国内归档里的 .txt / .nfo 大多是这一档。
fn gb18030(b: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::MultiByteToWideChar;
    const CP_GB18030: u32 = 54936;
    unsafe {
        let n = MultiByteToWideChar(
            CP_GB18030,
            0,
            b.as_ptr(),
            b.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if n <= 0 {
            return None;
        }
        let mut out = vec![0u16; n as usize];
        let k = MultiByteToWideChar(
            CP_GB18030,
            0,
            b.as_ptr(),
            b.len() as i32,
            out.as_mut_ptr(),
            n,
        );
        if k <= 0 {
            return None;
        }
        out.truncate(k as usize);
        Some(String::from_utf16_lossy(&out))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use super::*;

    fn temp_zip(tag: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("mio-pv-{}-{tag}.zip", std::process::id()));
        let f = std::fs::File::create(&path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in files {
            w.start_file(*name, opt).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
        path
    }

    fn item(index: usize, name: &str, size: u64) -> Item {
        Item {
            index,
            name: name.to_string(),
            is_dir: false,
            size,
            mtime: None,
        }
    }

    /// ZIP 里的文本要真的能解出来：UTF-8 原样，GBK 走 GB18030 兜底。
    /// 这是「除图片外预览全都不正常」里最核心的一条。
    #[test]
    fn zip_text_utf8_and_gbk() {
        let utf8 = "第一行\nsecond line\n";
        let gbk: &[u8] = &[0xD6, 0xD0, 0xCE, 0xC4, 0xB2, 0xE2, 0xCA, 0xD4];
        let path = temp_zip("text", &[("a.txt", utf8.as_bytes()), ("b.txt", gbk)]);
        match read(&path, &item(0, "a.txt", utf8.len() as u64), None) {
            Peek::Text { text, .. } => assert!(text.contains("第一行"), "UTF-8 文本没解对：{text}"),
            _ => panic!("UTF-8 文本没有走 Text 分支"),
        }
        match read(&path, &item(1, "b.txt", gbk.len() as u64), None) {
            Peek::Text { text, .. } => assert_eq!(text, "中文测试"),
            _ => panic!("GBK 文本没有走 Text 分支"),
        }
        let _ = std::fs::remove_file(path);
    }

    /// GIF / WebP 走内置解码；动图只取第一帧。
    #[test]
    fn gif_image_preview() {
        let gif: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\
\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        match decode_image(gif) {
            Some(Peek::Image { w, h, .. }) => assert_eq!((w, h), (1, 1)),
            _ => panic!("GIF 没有走内置解码"),
        }
    }

    /// CPIO 用标准 newc 头现场合成，验证原生格式的内容预览（解到临时目录再读）。
    #[test]
    fn cpio_text_preview() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        fn entry(name: &str, data: &[u8], out: &mut Vec<u8>) {
            out.extend_from_slice(b"070701");
            for v in [
                1u32,
                0o100644,
                0,
                0,
                1,
                0,
                data.len() as u32,
                0,
                0,
                0,
                0,
                (name.len() + 1) as u32,
                0,
            ] {
                out.extend_from_slice(format!("{v:08X}").as_bytes());
            }
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
            out.extend_from_slice(data);
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
        }
        let path = std::env::temp_dir().join(format!("mio-pv-{}-cpio.cpio", std::process::id()));
        let body = "cpio 预览\n".as_bytes();
        let mut buf = Vec::new();
        entry("hello.txt", body, &mut buf);
        entry("TRAILER!!!", b"", &mut buf);
        std::fs::write(&path, buf).unwrap();

        match read(&path, &item(0, "hello.txt", body.len() as u64), None) {
            Peek::Text { text, .. } => assert_eq!(text, "cpio 预览\n"),
            _ => panic!("CPIO 文本没有走 Text 分支"),
        }
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn zip_mixed_native_preview() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.zip");
    std::fs::write(&path, include_bytes!("../../tests/data/mixed-lzma.zip")).unwrap();
    assert_eq!(zip_bytes(&path, 1, None, 5).unwrap(), b"other");
}
