//! RAR 解压（RAR4 / RAR5）。
//!
//! RAR 是专有格式，没有合法的开源压缩实现，因此本工具只做**解压**。
//! 解码器来自官方 UnRAR 源码的 Rust 绑定，支持 RAR4、RAR5、固实压缩、加密条目。
//!
//! 分卷走 7z.dll：`unrar` 0.5.8 的高层在需要切换下一卷时直接返回失败
//! （其自身测试 `list_missing_volume` 即断言了该行为），所以列目录阶段
//! 一旦发现跨卷标记，就转交 `native::extract_all`，由官方 RAR 解码器
//! 通过 `IArchiveOpenVolumeCallback` 跨卷续读。单卷仍走本模块，
//! 保留原有的冲突询问与逐行状态。
//!
//! 关键点：一律用 `extract_to` 流式写盘，绝不把条目读进内存——
//! 用户的游戏包里单个文件动辄数 GB，`read()` 会直接 OOM。

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

use unrar::Archive;

use super::archive::{layout_of, target_for, top_dir, Layout};
use super::conflicts::{ConflictAct, ConflictReq, Conflicts};
use super::error::{bail_cancel, check, Fail};
use super::fsutil::{ensure_parent, exists_any, long_path, safe_rel, shorten};
use super::progress::{Progress, RowState};
use super::Outcome;

/// 解压 RAR 到 out_dir，返回写入的文件数与字节数。
///
/// `password` 为空表示无密码；带密码的归档若未提供或密码错误，会返回类型化的密码错误。
pub fn extract(
    path: &Path,
    out_dir: &Path,
    prog: &Progress,
    password: Option<&str>,
    conflicts: &Conflicts,
    out_dest: &mut PathBuf,
) -> Result<Outcome> {
    let src = first_volume(path);
    if src != path {
        prog.set_phase("分卷：自动从首卷开始…");
    }

    // 密码统一去掉首尾空白后再判断，避免用户多敲一个空格导致解密失败
    let pw: Option<String> = password
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // 先列目录：拿到总体积（进度条用）并判定内部结构（决定是否套子目录）
    let (layout, total, more_volumes) = probe(&src, pw.as_ref())?;
    if more_volumes {
        if super::native::available() {
            return super::native::extract_all(
                &src,
                out_dir,
                pw.as_deref(),
                prog,
                conflicts,
                out_dest,
            );
        }
        return Err(anyhow::anyhow!(
            "这是分卷 RAR，跨卷解压需要原生引擎 7z.dll。\n\
             请使用完整的安装版或便携包（里面带 7z.dll），不要只拿走一个 exe。"
        ));
    }
    let target = target_for(out_dir, &layout, path);
    *out_dest = top_dir(out_dir, &layout, &target);

    // 只抬不降：多包连解时进度条才不会在第二个包开始时倒退
    prog.set_total_floor(prog.done() + total);
    prog.set_phase("展开 RAR…");

    let mut open = opener(&src, pw.as_ref())
        .open_for_processing()
        .map_err(|e| hint(e, pw.is_some()))
        .with_context(|| format!("打不开 RAR（可能缺少分卷）：{}", src.display()))?;

    let mut files = 0usize;
    let mut bytes = 0u64;
    while let Some(head) = open.read_header().context("读取 RAR 条目失败")? {
        check(prog)?;
        let entry = head.entry();
        let name = entry.filename.clone();
        let size = entry.unpacked_size;
        let is_dir = entry.is_directory();
        let encrypted = entry.is_encrypted();

        if encrypted && pw.is_none() {
            return Err(anyhow::Error::new(Fail::NeedPassword));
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
            if exists_any(&dest) {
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
                    ConflictAct::Cancel => return Err(bail_cancel()),
                    ConflictAct::Overwrite => {}
                }
            }
            ensure_parent(&dest)?;
            prog.set_phase(&format!("展开 {}", shorten(&rel.to_string_lossy(), 42)));
            open = match head.extract_to(&dest) {
                Ok(o) => o,
                Err(e) => {
                    // 失败时清掉半截文件，避免留下损坏产物
                    let _ = fs::remove_file(&dest);
                    prog.set_row(row, RowState::Failed, &format!("{e}"));
                    // 密码错误时类型化，界面才能就地弹密码框
                    return Err(hint(e, pw.is_some()))
                        .with_context(|| format!("解出失败：{}", name.to_string_lossy()));
                }
            };
            files += 1;
            bytes += size;
            prog.add_done(size);
            prog.set_row(row, RowState::Done, "");
        }
    }
    prog.clear_current();

    // 少量归档含「恢复记录」等特殊块，实际文件数可能少于列目录结果，此处不校验
    Ok(Outcome { files, bytes })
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
        .map_err(|e| hint(e, pw.is_some()))
        .context("无法读取归档目录")?;
    for item in listing {
        let e = item.map_err(|e| hint(e, pw.is_some())).context("目录读取中断")?;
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

/// 列目录：返回（内部结构，解压后总字节数，是否还有后续分卷）
fn probe(p: &Path, pw: Option<&String>) -> Result<(Layout, u64, bool)> {
    let listing = opener(p, pw)
        .open_for_listing()
        .map_err(|e| hint(e, pw.is_some()))
        .with_context(|| format!("RAR 目录读取失败：{}", p.display()))?;

    let mut total = 0u64;
    let mut items: Vec<(String, bool)> = Vec::new();
    let mut more_volumes = false;
    for item in listing {
        let e = item.map_err(|e| hint(e, pw.is_some())).context("RAR 目录读取中断")?;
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
    Ok((layout_of(items), total, more_volumes))
}

/// 有无密码时构造对应的读取器
fn opener<'a>(p: &'a Path, pw: Option<&'a String>) -> Archive<'a> {
    match pw {
        Some(s) => Archive::with_password(p, s),
        None => Archive::new(p),
    }
}

/// 把 UnRAR 的英文错误翻成能指导操作的中文提示；密码问题按有无密码类型化。
fn hint(e: unrar::error::UnrarError, had_pw: bool) -> anyhow::Error {
    let msg = format!("{e}");
    let low = msg.to_ascii_lowercase();
    if low.contains("password") {
        return anyhow::Error::new(if had_pw {
            Fail::WrongPassword
        } else {
            Fail::NeedPassword
        });
    }
    let extra = if low.contains("next volume") || low.contains("volume") {
        "  → 分卷读取失败：请确认所有分卷在同一目录，或先用 7-Zip 合并后再处理"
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
