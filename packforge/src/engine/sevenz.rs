//! 7z 解压（sevenz-rust2：支持 LZMA / LZMA2 / BZip2 / Deflate / Brotli / Zstd / PPMD / BCJ，
//! 以及 AES-256 加密归档）。
//!
//! 关键点与 RAR 一致：一律经 `for_each_entries` 流式写盘，绝不把条目读进内存。
//!
//! 固实（solid）归档的坑：回调返回 `false`（= `SkipBlock`）会**整块**跳过，
//! 后面同块的其它文件也跟着消失。所以「同名跳过」不能靠返回 false，
//! 而要照常返回 `Continue`——库会把该条目的数据读完后丢弃，再继续下一个。
//!
//! 列目录阶段就把布局、总字节数、加密状态查清：
//! 加密归档没给密码时**开始解压前**就报错，不会先解出一半才发现。

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use sevenz_rust2::{EntryDecision, Password};

use super::archive::{layout_of, target_for, top_dir};
use super::conflicts::{ConflictAct, ConflictReq, Conflicts};
use super::error::{bail_cancel, Fail};
use super::fsutil::{ensure_parent, exists_any, long_path, safe_rel, shorten};
use super::progress::{Progress, RowState};
use super::Outcome;

type SzResult<T> = std::result::Result<T, sevenz_rust2::Error>;

/// 密码统一去掉首尾空白后再判断，避免用户多敲一个空格导致解密失败
fn pw_of(password: Option<&str>) -> Password {
    match password.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(s) => Password::new(s),
        None => Password::empty(),
    }
}

/// 把 sevenz-rust2 的错误归类：密码问题类型化，权限问题带上下文
fn map_err(e: sevenz_rust2::Error, had_pw: bool) -> anyhow::Error {
    use sevenz_rust2::Error as E;
    match e {
        E::PasswordRequired => anyhow::Error::new(Fail::NeedPassword),
        E::MaybeBadPassword(_) => anyhow::Error::new(if had_pw {
            Fail::WrongPassword
        } else {
            Fail::NeedPassword
        }),
        E::Io(io, ctx) => {
            if io.kind() == std::io::ErrorKind::PermissionDenied {
                anyhow::Error::new(Fail::AccessDenied(ctx.to_string()))
            } else {
                anyhow::Error::new(io).context(if ctx.is_empty() {
                    "读取 7z 失败".to_string()
                } else {
                    format!("读取 7z 失败：{ctx}")
                })
            }
        }
        other => anyhow::Error::new(other),
    }
}

fn cancel_err() -> sevenz_rust2::Error {
    sevenz_rust2::Error::Io(
        std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"),
        "".into(),
    )
}

/// 流式把一个条目写盘。取消时清掉半截文件再返回错误。
fn write_out(r: &mut dyn Read, out: &Path, prog: &Progress) -> std::io::Result<u64> {
    let mut w = BufWriter::with_capacity(1 << 20, File::create(out)?);
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        if prog.cancelled() {
            drop(w);
            let _ = fs::remove_file(out);
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
        }
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        w.write_all(&buf[..k])?;
        n += k as u64;
        prog.add_done(k as u64);
    }
    w.flush()?;
    Ok(n)
}

/// 解压 7z 到 out_dir，返回写入的文件数与字节数。
///
/// `password` 为空表示无密码；带密码的归档若未提供或密码错误，返回类型化的密码错误。
pub fn extract(
    path: &Path,
    out_dir: &Path,
    prog: &Progress,
    password: Option<&str>,
    conflicts: &Conflicts,
    top: &mut PathBuf,
) -> Result<Outcome> {
    let pw = pw_of(password);
    let had_pw = !pw.is_empty();

    // 先列目录：拿到体积（进度条用）、布局、加密状态
    let arc = sevenz_rust2::Archive::open_with_password(path, &pw).map_err(|e| map_err(e, had_pw))?;
    let mut total = 0u64;
    let mut encrypted = false;
    let mut items: Vec<(String, bool)> = Vec::with_capacity(arc.files.len());
    for (i, f) in arc.files.iter().enumerate() {
        // 有些打包工具把分隔符写成反斜杠，统一归一
        items.push((f.name.replace('\\', "/"), f.is_directory()));
        if !f.is_directory() {
            total += f.size();
        }
        if arc.is_file_encrypted(i) {
            encrypted = true;
        }
    }
    if encrypted && !had_pw {
        return Err(anyhow::Error::new(Fail::NeedPassword));
    }
    let layout = layout_of(items);
    let target = target_for(out_dir, &layout, path, conflicts.route);
    *top = top_dir(out_dir, &layout, &target);
    prog.set_total_floor(prog.done() + total);
    prog.set_phase("展开 7z…");

    let mut reader = sevenz_rust2::ArchiveReader::from_archive(arc, File::open(path)?, pw);
    reader.set_thread_count(super::sys::recommended_threads().max(1).min(64) as u32);

    let cancelled = Cell::new(false);
    let last = RefCell::new(PathBuf::new());
    let mut files = 0usize;
    let mut bytes = 0u64;

    let r = reader.for_each_entries_with_decision(|entry, r| -> SzResult<EntryDecision> {
        let name = entry.name.replace('\\', "/");
        // 绝对路径 / 含 `..` 的条目：读完后丢弃，防止写到目标目录之外
        let Some(rel) = safe_rel(Path::new(&name)) else {
            return Ok(EntryDecision::Continue);
        };
        if entry.is_directory() {
            fs::create_dir_all(long_path(target.join(&rel)))?;
            return Ok(EntryDecision::Continue);
        }
        if prog.cancelled() {
            cancelled.set(true);
            return Err(cancel_err());
        }
        let out = long_path(target.join(&rel));
        *last.borrow_mut() = out.clone();
        let size = entry.size();
        let id = prog.push_row(name, size);
        prog.touch_row(id);

        // 同名文件：先问，再决定是否落盘
        if exists_any(&out) {
            match conflicts.ask(
                ConflictReq {
                    path: out.clone(),
                    compress: false,
                },
                prog,
            ) {
                ConflictAct::Skip => {
                    prog.add_done(size);
                    prog.set_row(id, RowState::Skipped, "同名，已跳过");
                    // 必须 Continue：SkipBlock 会把固实块里后面的文件一起丢掉
                    return Ok(EntryDecision::Continue);
                }
                ConflictAct::Cancel => {
                    cancelled.set(true);
                    return Err(cancel_err());
                }
                ConflictAct::Overwrite => {
                    // 同名的是个目录时先清掉，否则创建文件会失败
                    if out.is_dir() {
                        let _ = fs::remove_dir_all(&out);
                    }
                }
            }
        }
        ensure_parent(&out)?;
        prog.set_phase(&format!("展开 {}…", shorten(&rel.to_string_lossy(), 42)));

        match write_out(r, &out, prog) {
            Ok(n) => {
                bytes += n;
                files += 1;
                prog.set_row(id, RowState::Done, "");
                Ok(EntryDecision::Continue)
            }
            Err(e) => {
                if prog.cancelled() {
                    cancelled.set(true);
                }
                prog.set_row(id, RowState::Failed, &shorten(&e.to_string(), 80));
                Err(e.into())
            }
        }
    });

    let res = r.map_err(|e| {
        let err = map_err(e, had_pw);
        let p = last.borrow();
        if p.as_os_str().is_empty() {
            err
        } else {
            err.context(format!("解出失败：{}", p.display()))
        }
    });
    if cancelled.get() {
        // write_out 已在取消时删掉半截文件；读条目前就取消的没有文件要清
        return Err(bail_cancel());
    }
    res?;
    prog.clear_current();
    Ok(Outcome { files, bytes })
}
