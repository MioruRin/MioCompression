//! 归档内容预览：打开压缩包时先让用户看清里面有什么，再决定解压到哪。
//!
//! 分三层：
//! - [`load`]：读目录（ZIP 中央目录 / RAR、7z 头部），只读不写盘；
//! - [`peek::read`]：读**单个条目**的内容（图片 / 文本），给预览窗口用；
//! - 界面层（`app::previewwin`）只消费这两样，不直接碰归档格式。
//!
//! 格式判定走 `engine::archive::sniff`（魔数优先），和真正解压时是同一套判断：
//! 改错扩展名的归档不会出现「预览能列、解压打不开」的错位。

pub(crate) const UNKNOWN_FORMAT: &str = "无法识别的归档格式";

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::engine::archive::{self, Container};

pub mod list;
pub mod peek;

pub use peek::Peek;

/// 解压页「归档内容」摘要最多记住多少条。预览窗口已经改成按目录分页，
/// 这里只服务那张只显示前 400 行的小卡片，内存保持有界。
pub const CAP: usize = 5000;

/// 预览窗口每页取多少个文件。滚动到接近底部时再取下一页，
/// 内存里永远只有「当前目录已看过的页」，不会随归档变大而线性增长。
pub const PAGE: usize = 1000;

/// 归档内的一个条目。
#[derive(Clone)]
pub struct Item {
    /// 条目在归档里的序号。读内容 / 解出单个条目时按它定位，
    /// 不用名字去猜——同名条目（少见但合法）靠名字会拿错。
    pub index: usize,
    /// 归档内完整路径，统一用 `/` 分隔
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// 修改时间（Unix 秒，UTC）。归档没记录这一项时为 `None`
    pub mtime: Option<i64>,
}

pub enum Preview {
    List {
        items: Vec<Item>,
        /// 文件总数（含超出 [`CAP`] 的部分）
        files: usize,
        /// 解压后总字节数
        bytes: u64,
        /// 条目数超过 [`CAP`]，界面要提示「只列出前 N 项」
        more: bool,
    },
    /// 没有逐文件目录的容器（.csa / tar 流）：给一段格式说明
    Info {
        lines: Vec<(String, String)>,
        note: String,
    },
    /// 7z 头加密：没有密码连目录都读不出来。`wrong` 表示试过密码但不对
    Locked {
        wrong: bool,
    },
    Failed(String),
}

impl Preview {
    /// 把一条流式消息并进列表摘要；返回 true 表示结束。
    /// 解压页那张「归档内容」小卡用它，边扫边显示，不阻塞界面。
    pub fn absorb(&mut self, msg: LoadMsg) -> bool {
        match msg {
            LoadMsg::Items {
                items,
                files,
                bytes,
            } => {
                match self {
                    Preview::List {
                        items: all,
                        files: f,
                        bytes: b,
                        ..
                    } => {
                        all.extend(items);
                        *f = files;
                        *b = bytes;
                    }
                    _ => {
                        *self = Preview::List {
                            items,
                            files,
                            bytes,
                            more: false,
                        };
                    }
                }
                false
            }
            LoadMsg::Info { lines, note } => {
                *self = Preview::Info { lines, note };
                true
            }
            LoadMsg::Locked { wrong } => {
                *self = Preview::Locked { wrong };
                true
            }
            LoadMsg::Failed(e) => {
                *self = Preview::Failed(e);
                true
            }
            LoadMsg::Done {
                files,
                bytes,
                truncated,
            } => {
                if let Preview::List {
                    files: f,
                    bytes: b,
                    more,
                    ..
                } = self
                {
                    *f = files;
                    *b = bytes;
                    *more = truncated;
                }
                true
            }
        }
    }
}

/// 目录读取的流式消息。
///
/// 几万条的归档不再一次性读完后才给界面：每 [`list::BATCH`] 条发一批，
/// 用户打开就能开始看，滚动和选择也不用等全量目录。
pub enum LoadMsg {
    Items {
        items: Vec<Item>,
        /// 到目前为止的文件总数 / 解压后总字节（含还没发来的部分）
        files: usize,
        bytes: u64,
    },
    /// 没有逐文件目录的容器（.csa / tar 流）：一段格式说明，读完即止
    Info {
        lines: Vec<(String, String)>,
        note: String,
    },
    /// 7z 头加密：需要密码才能读目录；`wrong` 表示试过的密码不对
    Locked {
        wrong: bool,
    },
    Failed(String),
    /// 列目录结束；`truncated` 表示条目数超过 [`CAP`]，只给出了前 CAP 条
    Done {
        files: usize,
        bytes: u64,
        truncated: bool,
    },
}

/// 读一个归档的目录信息。失败不抛错——预览失败不该影响解压。
pub fn load(path: &Path) -> Preview {
    load_pw(path, None)
}

/// 带密码读目录；`None` 与 [`load`] 等价。
pub fn load_pw(path: &Path, password: Option<&str>) -> Preview {
    let (tx, rx) = std::sync::mpsc::channel();
    load_stream(path.to_path_buf(), password.map(str::to_string), tx);
    let mut items = Vec::new();
    let (mut files, mut bytes, mut more) = (0usize, 0u64, false);
    while let Ok(msg) = rx.try_recv() {
        match msg {
            LoadMsg::Items {
                items: mut batch,
                files: f,
                bytes: b,
            } => {
                items.append(&mut batch);
                files = f;
                bytes = b;
            }
            LoadMsg::Done {
                files: f,
                bytes: b,
                truncated,
            } => {
                files = f;
                bytes = b;
                more = truncated;
            }
            LoadMsg::Info { lines, note } => return Preview::Info { lines, note },
            LoadMsg::Locked { wrong } => return Preview::Locked { wrong },
            LoadMsg::Failed(e) => return Preview::Failed(e),
        }
    }
    Preview::List {
        items,
        files,
        bytes,
        more,
    }
}

/// 流式读目录：在后台线程里跑，分批把 [`LoadMsg`] 发回去。
///
/// `password` 用于 7z 头加密：列目录本身不需要密码，但头被加密时
/// 必须先解密才能读到文件表。接收端被丢弃（窗口关了）时发送失败，
/// 读取线程会自行停下。
pub fn load_stream(path: PathBuf, password: Option<String>, tx: Sender<LoadMsg>) {
    if path.is_dir() {
        let _ = tx.send(LoadMsg::Failed("这是一个文件夹，不是归档".into()));
        return;
    }
    // `.001` 分卷先合并到临时文件；guard 要活到流式读取结束
    let joined = match archive::join_volumes(&path, None) {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("打不开：{e}")));
            return;
        }
    };
    let path = joined.as_ref().map(|j| j.path()).unwrap_or(path.as_path());
    let det = match archive::sniff(path) {
        Ok(d) => d,
        Err(e) => {
            let _ = tx.send(LoadMsg::Failed(format!("打不开：{e}")));
            return;
        }
    };
    match det.container {
        Container::Csa => list::csa_stream(path, &tx),
        Container::Zip => list::zip_stream(path, &tx),
        Container::Rar => {
            let src = crate::engine::rar::first_volume(path);
            if crate::engine::rar::is_multipart(path) && crate::engine::native::available() {
                list::native_stream_pw(&src, password.as_deref(), &tx);
            } else {
                list::rar_stream(&src, &tx);
            }
        }
        Container::SevenZ => list::sevenz_stream(path, password.as_deref(), &tx),
        Container::Native => list::native_stream(path, &tx),
        Container::Stream => list::stream_msg(path, det.algo, det.is_tar, &tx),
        Container::Unknown => {
            let _ = tx.send(LoadMsg::Failed(UNKNOWN_FORMAT.into()));
        }
    }
}

/// Return false for non-ZIP formats so the caller can use the normal reader.
pub fn visit_zip_if_supported(
    path: &Path,
    query: Option<&str>,
    visit: impl FnMut(Item) -> bool,
) -> bool {
    let Ok(joined) = archive::join_volumes(path, None) else {
        return false;
    };
    let path = joined.as_ref().map(|j| j.path()).unwrap_or(path);
    if !matches!(archive::sniff(path), Ok(d) if matches!(d.container, Container::Zip)) {
        return false;
    }
    list::visit_zip(path, query, visit).is_ok()
}

/// 按目录分页读取的一条结果。
pub enum DirMsg {
    Page {
        /// 这份结果属于哪个目录；界面切目录后旧结果直接丢弃
        dir: String,
        /// 本页从第几个文件开始（0 = 目录的第一页）
        offset: usize,
        /// 本页文件（不含子目录）
        items: Vec<Item>,
        /// 当前目录的直接子目录（每次整份给，界面直接替换）
        subdirs: Vec<String>,
        /// 归档里发现的所有目录；只在第一页给，用来喂左侧目录栏
        all_dirs: Vec<String>,
        /// 当前目录的文件总数 / 字节数（整目录，不只是本页）
        files: usize,
        bytes: u64,
        /// 后面还有页
        more: bool,
    },
    Info {
        lines: Vec<(String, String)>,
        note: String,
    },
    /// 7z 头加密：需要密码才能读目录；`wrong` 表示试过的密码不对
    Locked {
        wrong: bool,
    },
    Failed(String),
}

/// 读某个目录的一页。后台线程里跑，界面只消费结果。
///
/// 每次都会从头扫一遍归档（ZIP 中央目录 / RAR、7z 头部），但只把
/// 当前目录的 `[offset, offset + PAGE)` 个文件带回来——用一次 O(n) 扫描
/// 换恒定内存，可靠性比在内存里维护几十万条状态高得多。
pub fn load_dir(
    path: PathBuf,
    dir: String,
    offset: usize,
    password: Option<String>,
    tx: Sender<DirMsg>,
) {
    if path.is_dir() {
        let _ = tx.send(DirMsg::Failed("这是一个文件夹，不是归档".into()));
        return;
    }
    let joined = match archive::join_volumes(&path, None) {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(DirMsg::Failed(format!("打不开：{e}")));
            return;
        }
    };
    let path = joined.as_ref().map(|j| j.path()).unwrap_or(path.as_path());
    let det = match archive::sniff(path) {
        Ok(d) => d,
        Err(e) => {
            let _ = tx.send(DirMsg::Failed(format!("打不开：{e}")));
            return;
        }
    };
    match det.container {
        Container::Zip => list::zip_dir(path, &dir, offset, &tx),
        Container::Rar => {
            let src = crate::engine::rar::first_volume(path);
            if crate::engine::rar::is_multipart(path) && crate::engine::native::available() {
                list::native_dir_pw(&src, &dir, offset, password.as_deref(), &tx);
            } else {
                list::rar_dir(&src, &dir, offset, &tx);
            }
        }
        Container::SevenZ => list::sevenz_dir(path, &dir, offset, password.as_deref(), &tx),
        Container::Native => list::native_dir(path, &dir, offset, &tx),
        // 没有逐文件目录的容器：直接给说明，不走分页
        Container::Csa | Container::Stream | Container::Unknown => {
            let msg = match load(path) {
                Preview::Info { lines, note } => DirMsg::Info { lines, note },
                Preview::Locked { wrong } => DirMsg::Locked { wrong },
                Preview::Failed(e) => DirMsg::Failed(e),
                Preview::List { files, bytes, .. } => DirMsg::Page {
                    dir,
                    offset: 0,
                    items: Vec::new(),
                    subdirs: Vec::new(),
                    all_dirs: Vec::new(),
                    files,
                    bytes,
                    more: false,
                },
            };
            let _ = tx.send(msg);
        }
    }
}

// ---------------------------------------------------------------------------
// 路径小工具：归档内路径一律按 `/` 处理，和驱动器盘符无关
// ---------------------------------------------------------------------------

/// 末段名字。
pub fn base_of(name: &str) -> &str {
    match name.rfind('/') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

/// 小写扩展名（不含点）。
pub fn ext_of(name: &str) -> String {
    base_of(name)
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// 「类型」列的文字：按扩展名归类，认不出的退回「XXX 文件」。
pub fn type_label(name: &str, is_dir: bool) -> String {
    if is_dir {
        return "文件夹".into();
    }
    let ext = ext_of(name);
    if ext.is_empty() {
        return "文件".into();
    }
    let up = ext.to_ascii_uppercase();
    let known = match ext.as_str() {
        "jpg" | "jpeg" => "JPEG 图片",
        "png" => "PNG 图片",
        "gif" => "GIF 图片",
        "bmp" => "位图",
        "webp" => "WebP 图片",
        "txt" | "log" | "nfo" => "文本文档",
        "md" | "markdown" => "Markdown 文档",
        "json" => "JSON 文件",
        "xml" => "XML 文件",
        "csv" => "CSV 表格",
        "pdf" => "PDF 文档",
        "zip" => "ZIP 压缩包",
        "rar" => "RAR 压缩包",
        "7z" => "7z 压缩包",
        "iso" | "img" => "光盘映像",
        "cab" => "CAB 压缩包",
        "lzh" | "lha" => "LZH 压缩包",
        "cpio" => "CPIO 归档",
        "deb" | "udeb" => "Debian 安装包",
        "rpm" => "RPM 安装包",
        "wim" | "swm" | "esd" => "WIM 映像",
        "mp4" | "mkv" | "avi" | "mov" => "视频",
        "mp3" | "flac" | "wav" | "m4a" => "音频",
        _ => "",
    };
    if known.is_empty() {
        format!("{up} 文件")
    } else {
        known.to_string()
    }
}

/// 缩略图 / 预览栏的图标类别（不支持内容预览的类型靠它显示通用图标）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Image,
    Text,
    Video,
    Audio,
    Archive,
    File,
}

pub fn kind_of(name: &str, is_dir: bool) -> Kind {
    if is_dir {
        return Kind::Folder;
    }
    match ext_of(name).as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "ico" | "tif" | "tiff" => Kind::Image,
        "txt" | "log" | "nfo" | "md" | "markdown" | "json" | "xml" | "csv" | "ini" | "cfg"
        | "yml" | "yaml" | "toml" | "rs" | "js" | "ts" | "css" | "html" | "htm" | "py" | "c"
        | "h" | "cpp" | "hpp" | "java" | "go" | "sh" | "bat" | "ps1" => Kind::Text,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" => Kind::Video,
        "mp3" | "flac" | "wav" | "m4a" | "ogg" | "aac" => Kind::Audio,
        "zip" | "rar" | "7z" | "csa" | "tar" | "gz" | "xz" | "bz2" | "zst" | "lz4" | "iso"
        | "img" | "cab" | "lzh" | "lha" | "cpio" | "deb" | "udeb" | "rpm" | "wim" | "swm"
        | "esd" => Kind::Archive,
        _ => Kind::File,
    }
}

// ---------------------------------------------------------------------------
// 时间：归档里三种时间格式，统一折成 Unix 秒
// ---------------------------------------------------------------------------

use std::sync::OnceLock;

/// 本地时区相对 UTC 的偏移（秒，东八区 = +28800）。
///
/// ZIP 的 DOS 时间、RAR 的时间都存的是**本地挂钟**，7z 存的是真 UTC；
/// 折成同一个基准后再按本地时间显示，三家的「修改时间」才都是用户看到的钟点。
pub fn local_offset() -> i64 {
    static OFF: OnceLock<i64> = OnceLock::new();
    *OFF.get_or_init(|| unsafe {
        use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
        // Bias 是「本地时间 + Bias = UTC」，取反才是我要的方向
        let bias = GetTimeZoneInformation(&mut tz);
        if bias == u32::MAX {
            0
        } else {
            // 只算标准时段的 Bias：夏令时那套需要看 SYSTEMTIME，国内用不到
            -(tz.Bias as i64) * 60
        }
    })
}

/// 年月日 → 距 1970-01-01 的天数（Howard Hinnant 的 days_from_civil）。
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 本地挂钟 → Unix 秒。ZIP / RAR 的时间用这个。
pub fn from_wall(y: i64, m: i64, d: i64, hh: i64, mm: i64, ss: i64) -> i64 {
    days_from_civil(y, m, d) * 86400 + hh * 3600 + mm * 60 + ss - local_offset()
}

/// Windows FILETIME（7z 的 NT 时间，100ns 一格）→ Unix 秒。
pub fn from_filetime(t: u64) -> i64 {
    (t / 10_000_000) as i64 - 11_644_473_600
}

/// DOS 日期 + 时间（RAR 的 `file_time`，两段各 16 位）→ Unix 秒。
pub fn from_dos(date: u16, time: u16) -> i64 {
    let y = 1980 + (date >> 9) as i64;
    let m = ((date >> 5) & 0x0F) as i64;
    let d = (date & 0x1F) as i64;
    let hh = (time >> 11) as i64;
    let mm = ((time >> 5) & 0x3F) as i64;
    let ss = ((time & 0x1F) * 2) as i64;
    from_wall(y, m.max(1), d.max(1), hh, mm, ss)
}

/// 显示用：`2026-11-28 21:04`。没有时间时给空串，由界面决定显示什么。
pub fn fmt_time(ts: Option<i64>) -> String {
    let Some(ts) = ts else {
        return String::new();
    };
    let t = ts + local_offset();
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60
    )
}

#[cfg(test)]
mod time_tests {
    use super::{civil_from_days, days_from_civil};

    #[test]
    fn civil_roundtrip() {
        for z in [0, 20_000, 21_000, -1_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }
}

#[cfg(test)]
mod locked_tests {
    use super::*;

    /// 头加密 7z：无密码锁住，正确密码能读目录，错误密码明确标记。
    #[test]
    fn header_encrypted_archive_locks_until_password() {
        if !crate::engine::native::available() {
            eprintln!("跳过：没找到 7z.dll");
            return;
        }
        let root = std::env::temp_dir().join(format!("mio-pv-hp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("secret.txt");
        std::fs::write(&src, b"hello").unwrap();
        let arc = root.join("hp.7z");
        crate::engine::native::create_7z(
            &[src],
            &arc,
            crate::engine::native::SevenZOptions {
                level: 0,
                threads: 2,
                password: Some("hp-pw"),
                header_encrypt: true,
                solid: true,
                dict_mb: 16,
            },
            &crate::engine::Progress::new(),
        )
        .unwrap();

        match load(&arc) {
            Preview::Locked { wrong } => assert!(!wrong),
            _ => panic!("无密码时应当锁住"),
        }

        let (tx, rx) = std::sync::mpsc::channel();
        load_dir(arc.clone(), String::new(), 0, Some("hp-pw".into()), tx);
        match rx.recv().unwrap() {
            DirMsg::Page { items, files, .. } => {
                assert!(files >= 1);
                assert!(items.iter().any(|i| i.name.ends_with("secret.txt")));
            }
            _ => panic!("正确密码应当返回目录页"),
        }

        let (tx, rx) = std::sync::mpsc::channel();
        load_dir(arc.clone(), String::new(), 0, Some("bad".into()), tx);
        match rx.recv().unwrap() {
            DirMsg::Locked { wrong } => assert!(wrong),
            _ => panic!("错误密码应当回到锁定状态"),
        }

        let (tx, rx) = std::sync::mpsc::channel();
        load_stream(arc.clone(), None, tx);
        match rx.recv().unwrap() {
            LoadMsg::Locked { wrong } => assert!(!wrong),
            _ => panic!("无密码流式列表应当锁住"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}
