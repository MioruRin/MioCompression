//! 多线程 ZIP 写入。
//!
//! `zip` crate 的 `ZipWriter` 是单线程流式的，几 GB 的文件只能跑满一个核。
//! 这里自己写 ZIP 结构，把每个文件切成 1 MiB 的块并行 Deflate：
//!
//! * 非末块用 `FlushCompress::Sync` 收尾——输出对齐到字节边界、BFINAL=0，
//!   各块的输出按顺序拼接就是**一条**合法的 raw deflate 流，任何解压器都能读；
//! * 末块用 `FlushCompress::Finish` 打上 BFINAL=1；
//! * 某一块压完不比原始小，就写成 stored 块（deflate 的「原样存储」），
//!   所以压缩后体积不会超过原始体积加每 64 KiB 几个字节的头；
//! * 各块独立压缩，块边界丢失的匹配范围很小，压缩率损失可以忽略。
//!
//! 加密 ZIP 仍走 `zip` crate 的 AES-256 路径（它的加密层是流式的，不能并行拼接）。
//!
//! 结构上严格按 PKWARE APPNOTE：本地头、中央目录、EOCD，超过 4 GiB 自动启用 ZIP64。
//! 生成后可以由 7-Zip / Windows / `unzip` 直接打开。

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use flate2::{Compress, Compression, FlushCompress};
use memmap2::Mmap;
use rayon::prelude::*;

use super::error::{bail_cancel, check};
use super::fsutil::{is_real_dir, shorten};
use super::progress::{Progress, RowState};

/// 每块原始大小。1 MiB 时 8 线程以上才能吃满，又不会让小块文件的开销过大。
pub const CHUNK: usize = 1 << 20;
/// 单个条目超过这个大小就按 ZIP64 写，避免压缩后体积恰好越界。
const ZIP64_FROM: u64 = 0xFFFF_FFFF - (CHUNK as u64) * 2;
const U32MAX: u64 = 0xFFFF_FFFF;

const SIG_LOCAL: u32 = 0x0403_4b50;
const SIG_CENTRAL: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;
const SIG_EOCD64: u32 = 0x0606_4b50;
const SIG_LOC64: u32 = 0x0706_4b50;

const FLAG_UTF8: u16 = 0x0800;
const METHOD_STORE: u16 = 0;
const METHOD_DEFLATE: u16 = 8;

/// 一个要写入的条目
pub enum Item {
    /// 普通文件：归档内名（`/` 分隔）与磁盘路径
    File { name: String, path: PathBuf },
    /// 目录条目（名字不以 `/` 结尾，写入时自动补）
    Dir { name: String },
}

/// 递归列出所有输入，得到归档内条目清单（目录本身也记一条，空目录才不会丢）。
///
/// 用 `symlink_metadata` 判断目录，**不跟随**目录联接 / 符号链接：
/// 否则指向上级目录的联接会无限递归，也会把链接目标的内容重复打包进来。
pub fn collect(inputs: &[PathBuf], prog: &Progress) -> Result<Vec<Item>> {
    let mut out = Vec::new();
    for p in inputs {
        check(prog)?;
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "data".into());
        if is_real_dir(p) {
            walk(p, &name, &mut out, prog)?;
        } else {
            out.push(Item::File {
                name,
                path: p.clone(),
            });
        }
    }
    Ok(out)
}

fn walk(dir: &Path, name: &str, out: &mut Vec<Item>, prog: &Progress) -> Result<()> {
    out.push(Item::Dir {
        name: name.to_string(),
    });
    let mut kids: Vec<(String, PathBuf)> = Vec::new();
    for e in std::fs::read_dir(dir).with_context(|| format!("读取目录失败：{}", dir.display()))?
    {
        let e = e?;
        let p = e.path();
        let n = e.file_name().to_string_lossy().to_string();
        if e.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
            // 链接与目录联接：不跟随也不打包（目标内容已在它自己的位置）
            let id = prog.push_row(format!("{name}/{n}"), 0);
            prog.set_row(id, RowState::Skipped, "符号链接，已跳过");
            continue;
        }
        kids.push((n, p));
    }
    kids.sort_by(|a, b| a.0.cmp(&b.0));
    for (n, p) in kids {
        check(prog)?;
        let child = format!("{name}/{n}");
        if is_real_dir(&p) {
            walk(&p, &child, out, prog)?;
        } else {
            out.push(Item::File {
                name: child,
                path: p,
            });
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Deflate 分块
// ---------------------------------------------------------------------------

/// 把一块数据压成独立的 deflate 片段：`last` 决定是否打 BFINAL。
/// 压完不比原始小就退化为 stored 块。
fn deflate_chunk(data: &[u8], last: bool, level: u32) -> Result<Vec<u8>> {
    let mut c = Compress::new(Compression::new(level), false);
    let mut out: Vec<u8> = Vec::with_capacity(data.len() + 1024);
    let mut pos = 0usize;
    while pos < data.len() {
        let before_in = c.total_in();
        c.compress_vec(&data[pos..], &mut out, FlushCompress::None)?;
        let consumed = (c.total_in() - before_in) as usize;
        if consumed == 0 {
            // 输出缓冲满了（不可压缩数据会膨胀）：腾出空间再来
            out.reserve(64 * 1024);
            continue;
        }
        pos += consumed;
    }
    let flush = if last {
        FlushCompress::Finish
    } else {
        FlushCompress::Sync
    };
    loop {
        let before_out = c.total_out();
        out.reserve(256);
        c.compress_vec(&[], &mut out, flush)?;
        if c.total_out() == before_out {
            break;
        }
    }
    if out.len() >= data.len() && !data.is_empty() {
        return Ok(stored_blocks(data, last));
    }
    Ok(out)
}

/// stored 块：3 位头（BFINAL + BTYPE=00）后补齐到字节，再是 LEN/NLEN 与原始数据。
/// 每个 stored 块最多 65535 字节，所以长数据要拆成多块。调用前必须已按字节对齐。
fn stored_blocks(data: &[u8], last: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5 * (data.len() / 65535 + 1));
    let mut i = 0usize;
    while i < data.len() {
        let end = (i + 65535).min(data.len());
        let len = (end - i) as u16;
        let is_last = last && end == data.len();
        out.push(if is_last { 1 } else { 0 });
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(&data[i..end]);
        i = end;
    }
    out
}

/// 把文件按块并行压缩，压缩结果按原始顺序交给 `emit`（在调用线程上）。
/// `emit` 收到 `(块号, 压缩结果)`。
fn deflate_parallel(
    pool: &rayon::ThreadPool,
    data: &[u8],
    level: u32,
    prog: &Progress,
    mut emit: impl FnMut(usize, &[u8]) -> Result<()>,
) -> Result<()> {
    let n_chunks = data.len().div_ceil(CHUNK);
    let threads = pool.current_num_threads().max(1);
    // 分批流水：限制在途的压缩结果数量，控制峰值内存
    let window = (threads * 4).clamp(8, 64);
    let mut first = 0usize;
    while first < n_chunks {
        check(prog)?;
        let last = (first + window).min(n_chunks);
        let parts: Result<Vec<Vec<u8>>> = pool.install(|| {
            (first..last)
                .into_par_iter()
                .map(|i| {
                    if prog.cancelled() {
                        return Err(bail_cancel());
                    }
                    let s = i * CHUNK;
                    let e = ((i + 1) * CHUNK).min(data.len());
                    deflate_chunk(&data[s..e], e == data.len(), level)
                })
                .collect()
        });
        for (k, part) in parts?.into_iter().enumerate() {
            emit(first + k, &part)?;
        }
        first = last;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// ZIP 结构
// ---------------------------------------------------------------------------

struct Central {
    name: String,
    version: u16,
    method: u16,
    time: u16,
    date: u16,
    crc: u32,
    csize: u64,
    size: u64,
    attr: u32,
    offset: u64,
}

pub struct ZipWrite<W: Write + Seek> {
    w: BufWriter<W>,
    pos: u64,
    central: Vec<Central>,
}

impl<W: Write + Seek> ZipWrite<W> {
    pub fn new(w: W) -> Self {
        Self {
            w: BufWriter::with_capacity(1 << 20, w),
            pos: 0,
            central: Vec::new(),
        }
    }

    fn put(&mut self, b: &[u8]) -> Result<()> {
        self.w.write_all(b)?;
        self.pos += b.len() as u64;
        Ok(())
    }
    fn u16(&mut self, v: u16) -> Result<()> {
        self.put(&v.to_le_bytes())
    }
    fn u32(&mut self, v: u32) -> Result<()> {
        self.put(&v.to_le_bytes())
    }
    fn u64(&mut self, v: u64) -> Result<()> {
        self.put(&v.to_le_bytes())
    }

    fn check_name(&self, name: &str) -> Result<()> {
        if name.len() >= 0xFFFF {
            anyhow::bail!("条目名过长（{} 字节）：{}", name.len(), shorten(name, 60));
        }
        Ok(())
    }

    /// 写本地文件头（CRC / 大小先占位）。返回本地头起点。
    fn local_header(
        &mut self,
        name: &str,
        method: u16,
        version: u16,
        time: u16,
        date: u16,
        zip64: bool,
    ) -> Result<u64> {
        let offset = self.pos;
        self.u32(SIG_LOCAL)?;
        self.u16(version)?; // version needed
        self.u16(FLAG_UTF8)?;
        self.u16(method)?;
        self.u16(time)?;
        self.u16(date)?;
        self.u32(0)?; // crc 占位
                      // zip64 时本地头里放 0xFFFFFFFF，真实值在 extra 里
        let ffff = if zip64 { 0xFFFF_FFFFu32 } else { 0 };
        self.u32(ffff)?; // csize 占位
        self.u32(ffff)?; // size 占位
        self.u16(name.len() as u16)?;
        self.u16(if zip64 { 20 } else { 0 })?; // extra len
        self.put(name.as_bytes())?;
        if zip64 {
            // zip64 extended information：usize + csize（csize 回填）
            self.u16(0x0001)?;
            self.u16(16)?;
            self.u64(0)?; // size 占位
            self.u64(0)?; // csize 占位
        }
        Ok(offset)
    }

    /// 写一个目录条目
    pub fn add_dir(&mut self, name: &str, mtime: Option<SystemTime>) -> Result<()> {
        let name = format!("{name}/");
        self.check_name(&name)?;
        let (time, date) = dos_time(mtime);
        let offset = self.local_header(&name, METHOD_STORE, 20, time, date, false)?;
        self.central.push(Central {
            name,
            version: 20,
            method: METHOD_STORE,
            time,
            date,
            crc: 0,
            csize: 0,
            size: 0,
            attr: (0o40755 << 16) | 0x10,
            offset,
        });
        Ok(())
    }

    /// 写一个空文件条目（不压缩）
    pub fn add_empty(&mut self, name: &str, mtime: Option<SystemTime>) -> Result<()> {
        self.check_name(name)?;
        let (time, date) = dos_time(mtime);
        let offset = self.local_header(name, METHOD_STORE, 20, time, date, false)?;
        self.central.push(Central {
            name: name.to_string(),
            version: 20,
            method: METHOD_STORE,
            time,
            date,
            crc: 0,
            csize: 0,
            size: 0,
            attr: 0o100666 << 16,
            offset,
        });
        Ok(())
    }

    /// 写入一个磁盘文件：mmap 后分块并行 Deflate，回填本地头，登记中央目录。
    pub fn add_file(
        &mut self,
        pool: &rayon::ThreadPool,
        name: &str,
        path: &Path,
        level: i32,
        prog: &Progress,
    ) -> Result<()> {
        check(prog)?;
        self.check_name(name)?;
        let f = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
        let md = f.metadata()?;
        let size = md.len();
        let mtime = md.modified().ok();
        if size == 0 {
            return self.add_empty(name, mtime);
        }
        let zip64 = size >= ZIP64_FROM;
        let version = if zip64 { 45 } else { 20 };
        let (time, date) = dos_time(mtime);

        let method = if level == 0 {
            METHOD_STORE
        } else {
            METHOD_DEFLATE
        };
        let offset = self.local_header(name, method, version, time, date, zip64)?;

        let mm = unsafe { Mmap::map(&f)? };
        let data: &[u8] = &mm;
        let mut hasher = crc32fast::Hasher::new();
        let mut csize = 0u64;
        let mut write_part = |i: usize, part: &[u8]| -> Result<()> {
            self.w.write_all(part)?;
            self.pos += part.len() as u64;
            csize += part.len() as u64;
            // CRC 按原始数据算：本块对应的原始区间是已知的
            let s = i * CHUNK;
            let e = (s + CHUNK).min(data.len());
            hasher.update(&data[s..e]);
            prog.add_done((e - s) as u64);
            Ok(())
        };
        if method == METHOD_STORE {
            for (i, part) in data.chunks(CHUNK).enumerate() {
                check(prog)?;
                write_part(i, part)?;
            }
        } else {
            deflate_parallel(pool, data, level.clamp(1, 9) as u32, prog, write_part)?;
        }
        let crc = hasher.finalize();
        drop(mm);

        self.patch_local(offset, name.len(), zip64, crc, csize, size)?;
        self.central.push(Central {
            name: name.to_string(),
            version,
            method,
            time,
            date,
            crc,
            csize,
            size,
            attr: 0o100666 << 16,
            offset,
        });
        Ok(())
    }

    /// 数据写完后回填本地头里的 CRC 与大小
    fn patch_local(
        &mut self,
        offset: u64,
        name_len: usize,
        zip64: bool,
        crc: u32,
        csize: u64,
        size: u64,
    ) -> Result<()> {
        self.w.flush()?;
        self.w.seek(SeekFrom::Start(offset + 14))?;
        self.w.write_all(&crc.to_le_bytes())?;
        if zip64 {
            self.w.write_all(&0xFFFF_FFFFu32.to_le_bytes())?;
            self.w.write_all(&0xFFFF_FFFFu32.to_le_bytes())?;
            // extra 里的 usize / csize：头(4) 之后是 usize(8)，再是 csize(8)
            let extra = offset + 30 + name_len as u64 + 4;
            self.w.seek(SeekFrom::Start(extra))?;
            self.w.write_all(&size.to_le_bytes())?;
            self.w.write_all(&csize.to_le_bytes())?;
        } else {
            self.w.write_all(&(csize as u32).to_le_bytes())?;
            self.w.write_all(&(size as u32).to_le_bytes())?;
        }
        self.w.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn write_central(&mut self, c: &Central) -> Result<()> {
        let big = c.csize >= U32MAX || c.size >= U32MAX || c.offset >= U32MAX;
        self.u32(SIG_CENTRAL)?;
        self.u16(0x031E)?; // version made by：unix 3.0
        self.u16(if big { 45 } else { c.version })?;
        self.u16(FLAG_UTF8)?;
        self.u16(c.method)?;
        self.u16(c.time)?;
        self.u16(c.date)?;
        self.u32(c.crc)?;
        self.u32(if big { 0xFFFF_FFFF } else { c.csize as u32 })?;
        self.u32(if big { 0xFFFF_FFFF } else { c.size as u32 })?;
        self.u16(c.name.len() as u16)?;
        self.u16(if big { 28 } else { 0 })?; // extra len
        self.u16(0)?; // comment len
        self.u16(0)?; // disk start
        self.u16(0)?; // internal attrs
        self.u32(c.attr)?;
        self.u32(if big { 0xFFFF_FFFF } else { c.offset as u32 })?;
        self.put(c.name.as_bytes())?;
        if big {
            // zip64：size + csize + offset（三者必须一起写）
            self.u16(0x0001)?;
            self.u16(24)?;
            self.u64(c.size)?;
            self.u64(c.csize)?;
            self.u64(c.offset)?;
        }
        Ok(())
    }

    /// 写中央目录与 EOCD，返回归档总字节数。
    pub fn finish(mut self) -> Result<u64> {
        self.w.flush()?;
        let cd_offset = self.pos;
        let central = std::mem::take(&mut self.central);
        for c in &central {
            self.write_central(c)?;
        }
        let cd_size = self.pos - cd_offset;
        let n = central.len() as u64;
        if n > 0xFFFF || cd_size >= U32MAX || cd_offset >= U32MAX {
            let eocd64_offset = self.pos;
            self.u32(SIG_EOCD64)?;
            self.u64(44)?; // 本记录剩余大小
            self.u16(0x032D)?; // version made by
            self.u16(45)?; // version needed
            self.u32(0)?; // 当前磁盘
            self.u32(0)?; // 中央目录所在磁盘
            self.u64(n)?;
            self.u64(n)?;
            self.u64(cd_size)?;
            self.u64(cd_offset)?;
            self.u32(SIG_LOC64)?;
            self.u32(0)?; // 当前磁盘
            self.u64(eocd64_offset)?;
            self.u32(1)?; // 磁盘总数
        }
        self.u32(SIG_EOCD)?;
        self.u16(0)?;
        self.u16(0)?;
        self.u16(n.min(0xFFFF) as u16)?;
        self.u16(n.min(0xFFFF) as u16)?;
        self.u32(cd_size.min(U32MAX) as u32)?;
        self.u32(cd_offset.min(U32MAX) as u32)?;
        self.u16(0)?; // comment len
        self.w.flush()?;
        Ok(self.pos)
    }
}

/// `SystemTime` → DOS 日期时间（1980-2107，2 秒精度）。范围外记为 0。
fn dos_time(t: Option<SystemTime>) -> (u16, u16) {
    let secs = t
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    // 天数 → 民用历（Howard Hinnant 的算法）
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y0 = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y0 + 1 } else { y0 };
    if !(1980..=2107).contains(&y) {
        return (0, 0);
    }
    let time =
        ((rem / 3600) as u16) << 11 | (((rem % 3600) / 60) as u16) << 5 | (((rem % 60) / 2) as u16);
    let date = ((y - 1980) as u16) << 9 | (m as u16) << 5 | d as u16;
    (time, date)
}

/// 创建多线程 ZIP。返回归档字节数。
pub fn write_zip(
    pool: &rayon::ThreadPool,
    inputs: &[PathBuf],
    dst: &Path,
    level: i32,
    prog: &Progress,
) -> Result<u64> {
    prog.set_phase("并行写入 ZIP…");
    let items = collect(inputs, prog)?;
    let mut z =
        ZipWrite::new(File::create(dst).with_context(|| format!("无法创建 {}", dst.display()))?);
    for it in items {
        match it {
            Item::Dir { name } => z.add_dir(&name, None)?,
            Item::File { name, path } => {
                let id = prog.push_row(
                    &name,
                    std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
                );
                prog.touch_row(id);
                let r = z.add_file(pool, &name, &path, level, prog);
                match &r {
                    Ok(()) => prog.set_row(id, RowState::Done, ""),
                    Err(e) => prog.set_row(id, RowState::Failed, &shorten(&format!("{e:#}"), 80)),
                }
                r?;
            }
        }
    }
    prog.clear_current();
    z.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// 分块拼接必须能被标准解压器完整还原：这是并行方案成立的前提
    #[test]
    fn chunked_deflate_roundtrips() {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let mut data = vec![0u8; CHUNK * 3 + 777];
        let mut st = 0x9E37_79B9_7F4A_7C15u64;
        for (i, b) in data.iter_mut().enumerate() {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            // 一半伪随机（不可压缩）、一半重复（高度可压缩），两种 stored / deflate 路径都要走到
            *b = if (i / CHUNK).is_multiple_of(2) {
                (st >> (i % 8 * 8)) as u8
            } else {
                b"abc"[i % 3]
            };
        }
        let mut out = Vec::new();
        deflate_parallel(&pool, &data, 6, &Progress::new(), |_, part| {
            out.extend_from_slice(part);
            Ok(())
        })
        .unwrap();
        let mut back = Vec::new();
        flate2::read::DeflateDecoder::new(&out[..])
            .read_to_end(&mut back)
            .unwrap();
        assert_eq!(back, data);
    }
}
