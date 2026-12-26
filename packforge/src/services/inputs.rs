//! File selection and size calculation shared by full and quick tasks.
use crate::engine;
use std::path::PathBuf;
pub struct VolumeInfo {
    pub label: String,
    pub kind: String,
    pub bytes: u64,
}

pub struct InputSize {
    pub path: PathBuf,
    pub size: u64,
    pub volume: Option<VolumeInfo>,
}

pub fn metadata(path: &std::path::Path) -> Option<std::fs::Metadata> {
    std::fs::metadata(path).ok()
}
pub fn accept(p: PathBuf, extract: bool) -> Result<PathBuf, &'static str> {
    if !extract {
        return Ok(p);
    }
    if !p.is_file() {
        return Err(if p.is_dir() {
            "已跳过文件夹。请在压缩页添加文件夹，或选择要解压的归档。"
        } else {
            "已跳过无法访问的文件"
        });
    }
    let p = engine::archive::volume_set(&p).map(|v| v.main).unwrap_or(p);
    if matches!(engine::archive::sniff(&p),Ok(d) if d.container==engine::archive::Container::Unknown)
    {
        return Err("已跳过无法识别的文件，请选择压缩包");
    }
    Ok(p)
}
pub fn measure(
    paths: Vec<PathBuf>,
    extract: bool,
    tx: std::sync::mpsc::Sender<InputSize>,
    wake: crate::Wake,
) {
    std::thread::spawn(move || {
        for path in paths {
            let size = crate::engine::fsutil::tree_size(&path);
            let volume = if extract {
                engine::archive::volume_set(&path).map(|v| VolumeInfo {
                    label: v.label(),
                    kind: v.kind(),
                    bytes: v
                        .parts
                        .iter()
                        .filter_map(|p| std::fs::metadata(p).ok())
                        .map(|m| m.len())
                        .sum(),
                })
            } else {
                None
            };
            if tx.send(InputSize { path, size, volume }).is_err() {
                break;
            }
            wake();
        }
    });
}

use crate::engine::Mode;
pub fn startup(args: Vec<String>) -> (Option<Mode>, Vec<PathBuf>) {
    let mut page: Option<Mode> = None;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let take = |k: usize| args.get(k + 1).map(PathBuf::from);
        match args[i].as_str() {
            // 显式解压：仍要按内容验一遍。右键菜单 / 打开方式给的可能是快捷方式、
            // 普通文件甚至文件夹——它们不是归档，进解压页只会得到
            // 「无法识别的归档格式」。用户点的是「打开」，但真要做的其实是压缩它。
            "--open" => {
                if let Some(p) = take(i) {
                    let archive = !p.is_dir()
                        && crate::engine::archive::sniff(&p)
                            .map(|d| d.container != crate::engine::archive::Container::Unknown)
                            .unwrap_or(false);
                    page = Some(if archive {
                        Mode::Extract
                    } else {
                        Mode::Compress
                    });
                    paths.push(p);
                    i += 2;
                    continue;
                }
            }
            "--compress" => {
                if let Some(p) = take(i) {
                    page = Some(Mode::Compress);
                    paths.push(p);
                    i += 2;
                    continue;
                }
            }
            // 直接拖到 exe 上的裸路径：先嗅文件头，确实是归档才进解压页，
            // 其余一律当输入去压缩。
            //
            // 之前是「裸路径默认解压」，拖一个 .lnk / 普通文件进来就成了
            // 「无法识别的归档格式」——用户想压缩，程序却去展开它。
            // 也不能只看扩展名：.tar.gz 和无扩展名的归档都会漏。
            a if !a.starts_with('-') => {
                let p = PathBuf::from(a);
                let archive = !p.is_dir()
                    && crate::engine::archive::sniff(&p)
                        .map(|d| d.container != crate::engine::archive::Container::Unknown)
                        .unwrap_or(false);
                page.get_or_insert(if archive {
                    Mode::Extract
                } else {
                    Mode::Compress
                });
                paths.push(p);
            }
            _ => {}
        }
        i += 1;
    }
    (page, paths)
}
