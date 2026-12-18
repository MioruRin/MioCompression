//! `.csa` —— MioCompression 自研分块容器格式。
//!
//! 动机：现实中只有 Zstd 提供原生多线程编码，XZ/Bzip2/Brotli 都是单线程实现，
//! 单文件压缩时无论机器有多少核都只能跑满一个线程。本容器把输入切成固定大小的
//! 独立块（默认 4 MiB），每块独立编码，于是**任何算法**都可以线性扩展到大核数。
//!
//! 布局（小端）：
//! ```text
//! 0    magic "PFARC\0\0\1"  (8)
//! 8    algo u8 | flags u8 | level i8 | pad u8
//! 12   block_size u32
//! 16   orig_size  u64
//! 24   block_count u32 | pad u32
//! 32   block index: [comp_len u32, raw_len u32, crc32 u32] * block_count
//! ..   block payloads（按索引顺序连续存放）
//! end  [可选] 32 字节 BLAKE3（整文件校验）
//! ```
//!
//! flags: bit0 = 载荷是 tar 流（多文件归档）；bit1 = 末尾带 BLAKE3 校验。

use anyhow::{bail, Context, Result};
use memmap2::Mmap;
use rayon::prelude::*;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use super::algo::{compress_block, decompress_block, Algo};
use super::error::{bail_cancel, check};
use super::progress::Progress;

mod verify;
pub use verify::verify;

pub const MAGIC: &[u8; 8] = b"PFARC\0\0\x01";
const HEADER_LEN: u64 = 32;
const ENTRY_LEN: usize = 12;

pub const FLAG_TAR: u8 = 1 << 0;
pub const FLAG_HASH: u8 = 1 << 1;

/// 按偏移写入：解码出的块乱序到达，各写各的区间，互不等待。
fn write_at(f: &File, buf: &[u8], off: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut written = 0usize;
    while written < buf.len() {
        let n = f.seek_write(&buf[written..], off + written as u64)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "写入 0 字节",
            ));
        }
        written += n;
    }
    Ok(())
}

pub struct CsaOptions {
    pub algo: Algo,
    pub level: i32,
    pub block_size: usize,
    pub threads: usize,
    pub is_tar: bool,
    pub hash: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockEntry {
    pub comp_len: u32,
    pub raw_len: u32,
    pub crc: u32,
}

#[derive(Debug, Clone)]
pub struct CsaInfo {
    pub algo: Algo,
    #[allow(dead_code)] // 容器元数据：详情面板可展示，当前只关心校验与大小
    pub level: i8,
    pub flags: u8,
    #[allow(dead_code)]
    pub block_size: u32,
    pub orig_size: u64,
    pub block_count: u32,
    pub hash: Option<[u8; 32]>,
}

impl CsaInfo {
    pub fn is_tar(&self) -> bool {
        self.flags & FLAG_TAR != 0
    }
}

fn put_u32(b: &mut [u8], v: u32) {
    b.copy_from_slice(&v.to_le_bytes());
}

/// 压缩单文件为 .csa。返回输出字节数。
pub fn compress(
    pool: &rayon::ThreadPool,
    src: &Path,
    dst: &Path,
    opt: &CsaOptions,
    prog: &Progress,
) -> Result<u64> {
    let f = File::open(src).with_context(|| format!("无法打开 {}", src.display()))?;
    let len = f.metadata()?.len();

    // 整文件 BLAKE3（AVX-512 加速、rayon 并行分片）——先算，避免与写盘争 IO
    let file_hash: Option<[u8; 32]> = if opt.hash && len > 0 {
        let mm = unsafe { Mmap::map(&f)? };
        prog.set_phase("计算 BLAKE3 校验…");
        Some(blake3_of(&mm))
    } else {
        None
    };

    let bs = opt.block_size.max(64 * 1024);
    let n_blocks = len.div_ceil(bs as u64) as usize;

    let out = File::create(dst).with_context(|| format!("无法创建 {}", dst.display()))?;
    let mut w = BufWriter::with_capacity(4 << 20, out);

    // ---- 头部 ----
    let mut hdr = [0u8; HEADER_LEN as usize];
    hdr[0..8].copy_from_slice(MAGIC);
    hdr[8] = opt.algo.id();
    hdr[9] =
        (if opt.is_tar { FLAG_TAR } else { 0 }) | (if file_hash.is_some() { FLAG_HASH } else { 0 });
    hdr[10] = (opt.level as i8) as u8;
    put_u32(&mut hdr[12..16], bs as u32);
    hdr[16..24].copy_from_slice(&len.to_le_bytes());
    put_u32(&mut hdr[24..28], n_blocks as u32);
    w.write_all(&hdr)?;
    // 索引占位，最后回填
    w.write_all(&vec![0u8; n_blocks * ENTRY_LEN])?;

    if len == 0 {
        w.flush()?;
        let mut f = w.into_inner()?;
        f.flush()?;
        return Ok(HEADER_LEN);
    }

    let mm = unsafe { Mmap::map(&f)? };
    let mut index: Vec<u8> = Vec::with_capacity(n_blocks * ENTRY_LEN);

    // 分批流水：每批 threads*2 块，控制峰值内存（块大小 × 批大小）
    let batch = (opt.threads * 2).max(8);
    let mut start = 0usize;
    prog.set_phase(&format!("并行编码 {} 块 · {} 线程", n_blocks, opt.threads));

    while start < n_blocks {
        check(prog)?;
        let end = (start + batch).min(n_blocks);
        let results: Vec<Result<(Vec<u8>, u32, u32)>> = pool.install(|| {
            (start..end)
                .into_par_iter()
                .map(|i| {
                    // 取消检查进到并行闭包里：批内后面的块不用等一批全压完才停
                    if prog.cancelled() {
                        return Err(bail_cancel());
                    }
                    let s = i * bs;
                    let e = ((i + 1) * bs).min(len as usize);
                    let raw = &mm[s..e];
                    let crc = crc32fast::hash(raw);
                    let comp = compress_block(opt.algo, opt.level, raw)?;
                    Ok((comp, raw.len() as u32, crc))
                })
                .collect()
        });

        for r in results {
            let (comp, raw_len, crc) = r?;
            if comp.len() > u32::MAX as usize {
                bail!("块压缩结果超出 4 GiB，请减小分块大小");
            }
            let mut ent = [0u8; ENTRY_LEN];
            put_u32(&mut ent[0..4], comp.len() as u32);
            put_u32(&mut ent[4..8], raw_len);
            put_u32(&mut ent[8..12], crc);
            index.extend_from_slice(&ent);
            w.write_all(&comp)?;
            prog.add_done(raw_len as u64);
        }
        start = end;
    }

    if let Some(h) = file_hash {
        w.write_all(&h)?;
    }

    // 回填索引
    w.flush()?;
    let mut f = w.into_inner()?;
    f.seek(SeekFrom::Start(HEADER_LEN))?;
    f.write_all(&index)?;
    f.flush()?;
    let total = f.metadata()?.len();
    drop(mm);
    Ok(total)
}

/// 读取头部与索引（不加载载荷）
pub fn peek(path: &Path) -> Result<(CsaInfo, Vec<BlockEntry>)> {
    let mut f = File::open(path)?;
    let mut hdr = [0u8; HEADER_LEN as usize];
    use std::io::Read;
    f.read_exact(&mut hdr)?;
    if &hdr[0..8] != MAGIC {
        bail!("不是 .csa 文件");
    }
    let algo = Algo::from_id(hdr[8]).context("未知算法 ID")?;
    let flags = hdr[9];
    let level = hdr[10] as i8;
    let bs = u32::from_le_bytes(hdr[12..16].try_into().unwrap());
    let orig = u64::from_le_bytes(hdr[16..24].try_into().unwrap());
    let n = u32::from_le_bytes(hdr[24..28].try_into().unwrap());

    if !(65536..=268435456).contains(&bs)
        || orig.div_ceil(bs as u64) != n as u64
        || flags & !(FLAG_HASH | FLAG_TAR) != 0
        || HEADER_LEN + u64::from(n) * ENTRY_LEN as u64 > f.metadata()?.len()
    {
        bail!("CSA 块大小或索引异常");
    }
    let mut idx = vec![0u8; n as usize * ENTRY_LEN];
    if !idx.is_empty() {
        f.read_exact(&mut idx)?;
    }
    let mut entries = Vec::with_capacity(n as usize);
    for c in idx.as_chunks::<ENTRY_LEN>().0 {
        entries.push(BlockEntry {
            comp_len: u32::from_le_bytes(c[0..4].try_into().unwrap()),
            raw_len: u32::from_le_bytes(c[4..8].try_into().unwrap()),
            crc: u32::from_le_bytes(c[8..12].try_into().unwrap()),
        });
    }

    let file_len = f.metadata()?.len();
    let mut expected = HEADER_LEN + u64::from(n) * ENTRY_LEN as u64;
    for (i, e) in entries.iter().enumerate() {
        if e.raw_len as u64 != (orig - i as u64 * bs as u64).min(bs as u64)
            || e.comp_len == 0
            || e.comp_len > bs * 2
        {
            bail!("CSA 块长度异常");
        }
        expected += e.comp_len as u64;
    }
    if expected + if flags & FLAG_HASH != 0 { 32 } else { 0 } != file_len {
        bail!("CSA 文件长度与索引不符");
    }
    let hash = if flags & FLAG_HASH != 0 && file_len >= 32 {
        let mut h = [0u8; 32];
        f.seek(SeekFrom::Start(file_len - 32))?;
        f.read_exact(&mut h)?;
        Some(h)
    } else {
        None
    };

    Ok((
        CsaInfo {
            algo,
            level,
            flags,
            block_size: bs,
            orig_size: orig,
            block_count: n,
            hash,
        },
        entries,
    ))
}

/// 解压 .csa 到指定文件。返回原始字节数。
pub fn decompress(
    pool: &rayon::ThreadPool,
    src: &Path,
    dst: &Path,
    prog: &Progress,
) -> Result<(u64, bool)> {
    let (info, entries) = peek(src)?;
    if let Some(parent) = dst.parent() {
        super::space::ensure(parent, info.orig_size, "CSA 展开目录")?;
    }

    let f = File::open(src)?;
    let mm = unsafe { Mmap::map(&f)? };

    let out = File::create(dst)?;
    out.set_len(info.orig_size)?;

    let mut off = HEADER_LEN + (info.block_count as u64) * ENTRY_LEN as u64;
    let offsets: Vec<u64> = entries
        .iter()
        .map(|e| {
            let o = off;
            off += e.comp_len as u64;
            o
        })
        .collect();

    // 批大小跟着本任务的线程池走，而不是读全局变量：全局值在两个任务并行时会串
    let threads = pool.current_num_threads().max(1);
    let batch = (threads * 2).max(8);
    prog.set_phase(&format!("并行解码 {} 块 · {} 线程", entries.len(), threads));

    let mut raw_off: u64 = 0;
    let mut start = 0usize;
    while start < entries.len() {
        check(prog)?;
        let end = (start + batch).min(entries.len());
        let results: Vec<Result<(u64, Vec<u8>)>> = pool.install(|| {
            (start..end)
                .into_par_iter()
                .map(|i| {
                    if prog.cancelled() {
                        return Err(bail_cancel());
                    }
                    let e = entries[i];
                    let o = offsets[i] as usize;
                    let cend = o + e.comp_len as usize;
                    if cend > mm.len() {
                        bail!("数据块越界（文件可能被截断）");
                    }
                    let data = decompress_block(info.algo, &mm[o..cend], e.raw_len as usize)?;
                    if data.len() != e.raw_len as usize {
                        bail!(
                            "块 {} 解压长度不符：期望 {} 实得 {}",
                            i,
                            e.raw_len,
                            data.len()
                        );
                    }
                    let crc = crc32fast::hash(&data);
                    if crc != e.crc {
                        bail!("块 {} CRC32 校验失败（数据损坏）", i);
                    }
                    Ok((i as u64, data))
                })
                .collect()
        });

        for r in results {
            let (i, data) = r?;
            write_at(&out, &data, raw_off)?;
            raw_off += data.len() as u64;
            // 进度以「消耗的压缩字节」计，与任务的输入总字节数口径一致
            prog.add_done(entries[i as usize].comp_len as u64);
        }
        start = end;
    }

    out.set_len(info.orig_size)?;

    // 整文件校验
    if let Some(want) = info.hash {
        prog.set_phase("校验 BLAKE3…");
        let o2 = File::open(dst)?;
        let mm2 = unsafe { Mmap::map(&o2)? };
        let got = blake3_of(&mm2);
        if got != want {
            bail!("BLAKE3 整文件校验失败（数据损坏）");
        }
    }

    drop(mm);
    Ok((info.orig_size, info.is_tar()))
}

/// 并行 BLAKE3：利用 rayon 分片，配合 AVX-512 可达数 GB/s。
fn blake3_of(data: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    // update_rayon 需要 blake3 的 rayon feature；此处按 >=128KiB 才值得并行
    if data.len() >= 1 << 17 {
        hasher.update_rayon(data);
    } else {
        hasher.update(data);
    }
    *hasher.finalize().as_bytes()
}
