//! 归档内容预览：打开压缩包时先让用户看清里面有什么，再决定解压到哪。
//!
//! 只读目录/头部信息，绝不写盘：
//! - `.zip`：读中央目录（快，不需要解压）；
//! - `.rar`：读头部（unrar 的 listing 模式）；
//! - `.csa`：读容器索引（算法、块数、原始体积）；
//! - `.tar.*` / 单文件流：需要完整解压才能列条目，只给格式说明。

use std::path::Path;

use crate::widgets;

pub struct Item {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

pub enum Preview {
    List {
        items: Vec<Item>,
        files: usize,
        bytes: u64,
    },
    Info {
        lines: Vec<(String, String)>,
        note: String,
    },
    Failed(String),
}

/// 读一个归档的目录信息。失败不抛错——预览失败不该影响解压。
pub fn load(path: &Path) -> Preview {
    if path.is_dir() {
        return Preview::Failed("这是一个文件夹，不是归档".into());
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "zip" => zip_list(path),
        "rar" => rar_list(path),
        "7z" => sevenz_list(path),
        "csa" => csa_info(path),
        _ => Preview::Info {
            lines: vec![(
                "格式".into(),
                format!("{} 单层压缩流", ext.to_uppercase()),
            )],
            note: "这类格式没有独立的文件目录：解压后得到单个文件。".into(),
        },
    }
}

fn zip_list(path: &Path) -> Preview {
    const CAP: usize = 400;
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => return Preview::Failed(format!("打不开：{e}")),
    };
    let mut ar = match zip::ZipArchive::new(f) {
        Ok(a) => a,
        Err(e) => return Preview::Failed(format!("不是有效的 ZIP：{e}")),
    };
    let mut items = Vec::new();
    let (mut files, mut bytes) = (0usize, 0u64);
    for i in 0..ar.len() {
        let Ok(e) = ar.by_index_raw(i) else { continue };
        let is_dir = e.is_dir();
        if !is_dir {
            files += 1;
            bytes += e.size();
        }
        if items.len() < CAP {
            items.push(Item {
                name: e.name().to_string(),
                is_dir,
                size: e.size(),
            });
        }
    }
    Preview::List {
        items,
        files,
        bytes,
    }
}

fn rar_list(path: &Path) -> Preview {
    const CAP: usize = 400;
    let listing = match unrar::Archive::new(path).open_for_listing() {
        Ok(l) => l,
        Err(e) => return Preview::Failed(format!("不是有效的 RAR：{e}")),
    };
    let mut items = Vec::new();
    let (mut files, mut bytes) = (0usize, 0u64);
    for e in listing.flatten() {
        let is_dir = e.is_directory();
        if !is_dir {
            files += 1;
            bytes += e.unpacked_size;
        }
        if items.len() < CAP {
            items.push(Item {
                name: e.filename.to_string_lossy().to_string(),
                is_dir,
                size: e.unpacked_size,
            });
        }
    }
    Preview::List {
        items,
        files,
        bytes,
    }
}

fn sevenz_list(path: &Path) -> Preview {
    const CAP: usize = 400;
    // 头部被加密的 7z 连目录都读不了，这里只提示，不去猜密码
    let arc = match sevenz_rust2::Archive::open(path) {
        Ok(a) => a,
        Err(sevenz_rust2::Error::PasswordRequired) => {
            return Preview::Info {
                lines: vec![("格式".into(), "7Z · 已加密".into())],
                note: "这个 7z 的文件目录也被加密了，填写密码后才能预览。".into(),
            };
        }
        Err(e) => return Preview::Failed(format!("不是有效的 7z：{e}")),
    };
    let mut items = Vec::new();
    let (mut files, mut bytes) = (0usize, 0u64);
    for f in &arc.files {
        let is_dir = f.is_directory();
        if !is_dir {
            files += 1;
            bytes += f.size();
        }
        if items.len() < CAP {
            items.push(Item {
                name: f.name.replace('\\', "/"),
                is_dir,
                size: f.size(),
            });
        }
    }
    Preview::List {
        items,
        files,
        bytes,
    }
}

fn csa_info(path: &Path) -> Preview {    match crate::engine::csa::peek(path) {
        Ok((info, _blocks)) => {
            let mb = info.block_size as f64 / 1048576.0;
            Preview::Info {
                lines: vec![
                    ("算法".into(), info.algo.label().to_string()),
                    (
                        "结构".into(),
                        if info.is_tar() {
                            "tar 归档 + 分块压缩".to_string()
                        } else {
                            "单文件 + 分块压缩".to_string()
                        },
                    ),
                    (
                        "分块".into(),
                        format!("{} 块 · 每块 {:.0} MB", info.block_count, mb.max(1.0)),
                    ),
                    ("原始体积".into(), widgets::human_bytes(info.orig_size)),
                    (
                        "完整性校验".into(),
                        if info.hash.is_some() {
                            "BLAKE3 已启用".to_string()
                        } else {
                            "无".to_string()
                        },
                    ),
                ],
                note: "分块容器没有逐文件目录，条目会在解压时展开。".to_string(),
            }
        }
        Err(e) => Preview::Failed(format!("读不出容器信息：{e}")),
    }
}
