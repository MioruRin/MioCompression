//! RAR 解压（RAR4 / RAR5）。
//!
//! RAR 是专有格式，没有合法的开源压缩实现，因此本工具只做**解压**。
//! 解码器来自官方 UnRAR 源码的 Rust 绑定，支持 RAR4、RAR5、固实压缩、加密条目。
//!
//! 已知限制：**不支持分卷**。`unrar` 0.5.8 在需要切换下一卷时无法续读
//! （其自身测试 `list_missing_volume` 即断言了该行为），因此本模块在
//! 列目录阶段就检测跨卷标记并提前报错，避免只解出前几卷的内容。
//!
//! 关键点：一律用 `extract_to` 流式写盘，绝不把条目读进内存——
//! 用户的游戏包里单个文件动辄数 GB，`read()` 会直接 OOM。

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Component, Path, PathBuf};

use unrar::Archive;

use super::archive::{layout_of, target_for, top_dir};
use super::{ConflictAct, ConflictReq, Conflicts, Progress, RowState};

/// 解压 RAR 到 out_dir，返回写入的文件数。
///
/// `password` 为空表示无密码；带密码的归档若未提供或密码错误，会返回可读的错误。
pub fn extract(
    path: &Path,
    out_dir: &Path,
    prog: &Progress,
    password: Option<&str>,
    conflicts: &Conflicts,
    out_dest: &mut PathBuf,
) -> Result<usize> {
    let src = first_volume(path);
    if src != path {
        prog.set_phase("分卷：自动从首卷开始…");
    }

    // 密码统一去掉首尾空白后再判断，避免用户多敲一个空格导致解密失败
    let pw: Option<String> = password
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // 先列目录：拿到总体积（进度条用）并判定内部结构（决定是否套子目录）
    let (layout, total, n_entries, more_volumes) = probe(&src, pw.as_ref())?;
    if more_volumes {
        bail!(
            "这是分卷 RAR（还有后续分卷），当前版本只支持单卷 RAR4 / RAR5。\n\
             解码库（unrar 0.5.8）在需要切换下一卷时无法继续读取，属已知限制。\n\
             可先用 WinRAR / Bandizip / 7-Zip 把分卷解出，再用本工具处理其中的归档。"
        );
    }
    let target = target_for(out_dir, &layout, path);
    *out_dest = top_dir(out_dir, &layout, &target);

    prog.set_total(total);
    prog.set_phase("展开 RAR…");

    let mut open = opener(&src, pw.as_ref())
        .open_for_processing()
        .map_err(hint)
        .with_context(|| format!("打不开 RAR（可能缺少分卷）：{}", src.display()))?;

    let mut files = 0usize;
    let mut step = 0usize;
    while let Some(head) = open.read_header().context("读取 RAR 条目失败")? {
        if prog.cancelled() {
            bail!("已取消");
        }
        let entry = head.entry();
        let name = entry.filename.clone();
        let size = entry.unpacked_size;
        let is_dir = entry.is_directory();
        let encrypted = entry.is_encrypted();

        if encrypted && pw.is_none() {
            bail!(
                "该 RAR 已加密，需要密码。请在「解压」页填写密码后重试（首个加密条目：{}）",
                name.to_string_lossy()
            );
        }

        let rel = match safe_rel(&name) {
            Some(r) => r,
            // 绝对路径 / 含 `..` 的条目：拒绝，防止写到目标目录之外
            None => {
                open = head.skip()?;
                continue;
            }
        };
        let dest = long_path(target.join(&rel));

        if is_dir {
            fs::create_dir_all(&dest)
                .with_context(|| format!("创建目录失败：{}", dest.display()))?;
            open = head.skip()?;
        } else {
            let row = prog.push_row(rel.to_string_lossy().to_string(), size);
            prog.touch_row(row);
            // 同名文件：先问，再决定是否落盘（跳过时只消费条目，不写文件）
            if fs::symlink_metadata(&dest).is_ok() {
                match conflicts.ask(
                    ConflictReq {
                        path: dest.clone(),
                        compress: false,
                    },
                    prog,
                ) {
                    ConflictAct::Skip => {
                        prog.add_done(size);
                        prog.set_row(row, RowState::Skipped, "同名，已跳过");
                        open = head.skip()?;
                        continue;
                    }
                    ConflictAct::Cancel => bail!("已取消"),
                    ConflictAct::Overwrite => {}
                }
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("创建目录失败：{}", parent.display()))?;
            }
            prog.set_phase(&format!("展开 {}", shorten(&rel.to_string_lossy(), 42)));
            open = match head.extract_to(&dest) {
                Ok(o) => o,
                Err(e) => {
                    // 失败时清掉半截文件，避免留下损坏产物
                    let _ = fs::remove_file(&dest);
                    prog.set_row(row, RowState::Failed, &format!("{e}"));
                    let suffix = if pw.is_some() {
                        "（密码错误，或该条目用了不支持的加密方式）"
                    } else {
                        ""
                    };
                    return Err(anyhow::anyhow!(e))
                        .with_context(|| format!("解出失败：{}{}", name.to_string_lossy(), suffix));
                }
            };
            files += 1;
            prog.add_done(size);
            prog.set_row(row, RowState::Done, "");
            step += 1;
            let _ = step;
        }
    }
    prog.clear_current();

    // 少量归档含「恢复记录」等特殊块，实际文件数可能少于列目录结果，此处不校验
    let _ = n_entries;
    Ok(files)
}

/// 列出归档内容摘要（诊断用，不写任何文件）。
/// 对应用户视角的「为什么这个包解不开」——能立刻看出是否加密、有多少条目、体积多大。
pub fn list(path: &Path, pw: Option<&str>) -> Result<()> {
    let src = first_volume(path);
    let pw: Option<String> = pw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    println!("归档 {}", path.display());
    if src != path {
        println!("  分卷首卷 {}", src.display());
    }
    let mut total = 0u64;
    let mut files = 0usize;
    let mut dirs = 0usize;
    let mut enc = 0usize;
    let mut shown = 0usize;
    let listing = opener(&src, pw.as_ref())
        .open_for_listing()
        .map_err(hint)
        .context("无法读取归档目录")?;
    for item in listing {
        let e = item.map_err(hint).context("目录读取中断")?;
        if e.is_directory() {
            dirs += 1;
        } else {
            files += 1;
            total += e.unpacked_size;
        }
        if e.is_encrypted() {
            enc += 1;
        }
        if shown < 40 {
            println!(
                "  {}{}  {}",
                if e.is_directory() { "[D] " } else { "" },
                e.filename.to_string_lossy(),
                if e.is_directory() {
                    String::new()
                } else {
                    format!("{:.2} MiB", e.unpacked_size as f64 / 1048576.0)
                }
            );
            shown += 1;
        }
    }
    println!(
        "  … 共 {} 个文件 / {} 个目录，原始体积 {:.2} MiB，加密条目 {}",
        files,
        dirs,
        total as f64 / 1048576.0,
        enc
    );
    Ok(())
}

/// 列目录：返回（内部结构，解压后总字节数，条目数，是否还有后续分卷）
fn probe(p: &Path, pw: Option<&String>) -> Result<(super::archive::Layout, u64, usize, bool)> {
    let listing = opener(p, pw)
        .open_for_listing()
        .map_err(hint)
        .with_context(|| format!("RAR 目录读取失败：{}", p.display()))?;

    let mut total = 0u64;
    let mut items: Vec<(String, bool)> = Vec::new();
    let mut count = 0usize;
    let mut more_volumes = false;
    for item in listing {
        let e = item.map_err(hint).context("RAR 目录读取中断")?;
        count += 1;
        // 标记「本卷结束后还有下一卷」——解码库到此必然失败，需提前告知用户
        if e.is_split_after() {
            more_volumes = true;
        }
        // 布局判定只需前若干条，但总体积要全量累加
        if items.len() < 4096 {
            items.push((e.filename.to_string_lossy().to_string(), e.is_directory()));
        }
        if !e.is_directory() {
            total += e.unpacked_size;
        }
    }
    Ok((layout_of(items), total, count, more_volumes))
}

/// 有无密码时构造对应的读取器
fn opener<'a>(p: &'a Path, pw: Option<&'a String>) -> Archive<'a> {
    match pw {
        Some(s) => Archive::with_password(p, s),
        None => Archive::new(p),
    }
}

/// 把 UnRAR 的英文错误翻成能指导操作的中文提示
fn hint(e: unrar::error::UnrarError) -> anyhow::Error {
    let msg = format!("{e}");
    let low = msg.to_ascii_lowercase();
    let extra = if low.contains("password") {
        "  → 该归档已加密，请填写密码后重试"
    } else if low.contains("next volume") || low.contains("volume") {
        // 分卷齐全也会走到这里：unrar 0.5.8 无法跨卷续读
        "  → 这是分卷 RAR：当前版本仅支持单卷 RAR4/RAR5。请先用 WinRAR / Bandizip / 7-Zip 合并解出"
    } else if low.contains("unexpected end") || low.contains("missing") {
        "  → 分卷不完整，请确认同一目录下所有分卷（part01、part02…）都在"
    } else if low.contains("checksum") || low.contains("corrupt") || low.contains("crc") {
        "  → 归档已损坏（校验不通过）"
    } else {
        ""
    };
    anyhow::anyhow!("{msg}{extra}")
}

/// 多分卷时自动切到第一卷（用户在资源管理器里往往随手点中 part06）。
/// 分卷缺失则保留原路径，让解码器报出明确错误。
fn first_volume(p: &Path) -> PathBuf {
    let a = Archive::new(p);
    if !a.is_multipart() {
        return p.to_path_buf();
    }
    match a.first_part_option() {
        Some(fp) if fp != p && fp.exists() => fp,
        _ => p.to_path_buf(),
    }
}

/// 把归档内路径转成安全的相对路径：
/// 丢弃 `.`，拒绝绝对路径与 `..`，并对 Windows 非法字符做替换。
fn safe_rel(name: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in name.components() {
        match c {
            Component::Normal(s) => {
                let fixed = sanitize(&s.to_string_lossy());
                if !fixed.is_empty() {
                    out.push(fixed);
                }
            }
            Component::CurDir => {}
            // Prefix(盘符) / RootDir(绝对路径) / ParentDir(`..`) 全部拒绝
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 清理 Windows 文件名非法字符（日文游戏包里常混入 `:` `?` `*`）。
fn sanitize(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        o.push(match ch {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        });
    }
    let t = o.trim_end_matches(['.', ' ']).to_string();
    // 保留名（CON/PRN/AUX/NUL/COM1…）在 Windows 上无法创建
    let stem = t.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem[3..].chars().all(|c| c.is_ascii_digit()));
    if reserved {
        format!("_{t}")
    } else {
        t
    }
}

/// 超过 240 字符时加 `\\?\` 前缀，绕开 Win32 MAX_PATH 限制。
/// 游戏归档里常见 `assets/…/…/…` 深嵌套，不加会直接失败。
fn long_path(p: PathBuf) -> PathBuf {
    if p.as_os_str().len() < 240 {
        return p;
    }
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()
            .map(|c| c.join(&p))
            .unwrap_or(p)
    };
    let s = abs.to_string_lossy().to_string();
    if s.starts_with(r"\\?\") {
        return PathBuf::from(s);
    }
    PathBuf::from(format!(r"\\?\{s}"))
}

fn shorten(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}
