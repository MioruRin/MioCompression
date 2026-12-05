//! 算法注册表与编解码实现。
//!
//! 设计要点：
//! * 每个算法都提供「块级」接口，供 `.csa` 容器分块并行调用；
//! * 同时提供「流式」接口，用于生成/读取标准格式（.zst/.xz/.gz/.tar.*）。
//!
//! 块级接口是一切并行化能力的来源：即使某个编码器本身是单线程的
//! （如 liblzma / libbz2），把输入切成独立的块就能让它们在多个核上并行执行。

use anyhow::{anyhow, Result};
use std::io::{Read, Write};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Algo {
    Store,
    Lz4,
    Snappy,
    Zstd,
    Brotli,
    Deflate,
    Bzip2,
    Xz,
}

impl Algo {
    pub const ALL: [Algo; 8] = [
        Algo::Lz4,
        Algo::Snappy,
        Algo::Zstd,
        Algo::Brotli,
        Algo::Deflate,
        Algo::Bzip2,
        Algo::Xz,
        Algo::Store,
    ];

    pub fn id(self) -> u8 {
        match self {
            Algo::Store => 0,
            Algo::Lz4 => 1,
            Algo::Snappy => 2,
            Algo::Zstd => 3,
            Algo::Brotli => 4,
            Algo::Deflate => 5,
            Algo::Bzip2 => 6,
            Algo::Xz => 7,
        }
    }

    pub fn from_id(id: u8) -> Option<Algo> {
        Some(match id {
            0 => Algo::Store,
            1 => Algo::Lz4,
            2 => Algo::Snappy,
            3 => Algo::Zstd,
            4 => Algo::Brotli,
            5 => Algo::Deflate,
            6 => Algo::Bzip2,
            7 => Algo::Xz,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Algo::Store => "Store",
            Algo::Lz4 => "LZ4",
            Algo::Snappy => "Snappy",
            Algo::Zstd => "Zstd",
            Algo::Brotli => "Brotli",
            Algo::Deflate => "Deflate",
            Algo::Bzip2 => "Bzip2",
            Algo::Xz => "XZ / LZMA2",
        }
    }

    pub fn cname(self) -> &'static str {
        match self {
            Algo::Store => "仅存储",
            Algo::Lz4 => "极速压缩",
            Algo::Snappy => "谷歌极速",
            Algo::Zstd => "通用最佳",
            Algo::Brotli => "文本最优",
            Algo::Deflate => "经典兼容",
            Algo::Bzip2 => "块排序",
            Algo::Xz => "极限压缩",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Algo::Store => "raw",
            Algo::Lz4 => "lz4",
            Algo::Snappy => "sz",
            Algo::Zstd => "zst",
            Algo::Brotli => "br",
            Algo::Deflate => "gz",
            Algo::Bzip2 => "bz2",
            Algo::Xz => "xz",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Algo::Store => "不压缩，仅打包。用于已压缩数据（视频/图片）避免无谓开销。",
            Algo::Lz4 => "业界最快，解压可达数 GB/s。适合临时传输、内存转储。",
            Algo::Snappy => "Google 出品，速度接近 LZ4，格式稳定，适合大数据管道。",
            Algo::Zstd => "压缩率与速度的最佳平衡点，支持长程匹配与多线程原生编码。",
            Algo::Brotli => "Web 标准，文本压缩率通常优于 gzip 15~25%，解压快。",
            Algo::Deflate => "gzip 内核，兼容性最广，几乎所有系统都能解。",
            Algo::Bzip2 => "BWT 块排序，压缩率优于 gzip，解压较慢，适合归档。",
            Algo::Xz => "LZMA2 极限压缩，体积最小，编码最慢，适合长期归档。",
        }
    }

    /// 速度评级 1~5（用于 UI 迷你柱状图）
    pub fn speed(self) -> u8 {
        match self {
            Algo::Store => 5,
            Algo::Lz4 => 5,
            Algo::Snappy => 5,
            Algo::Zstd => 4,
            Algo::Brotli => 2,
            Algo::Deflate => 3,
            Algo::Bzip2 => 2,
            Algo::Xz => 1,
        }
    }

    /// 压缩率评级 1~5
    pub fn ratio(self) -> u8 {
        match self {
            Algo::Store => 1,
            Algo::Lz4 => 2,
            Algo::Snappy => 2,
            Algo::Zstd => 4,
            Algo::Brotli => 4,
            Algo::Deflate => 3,
            Algo::Bzip2 => 4,
            Algo::Xz => 5,
        }
    }

    pub fn level_range(self) -> (i32, i32) {
        match self {
            Algo::Store => (0, 0),
            Algo::Lz4 => (0, 0),
            Algo::Snappy => (0, 0),
            Algo::Zstd => (1, 22),
            Algo::Brotli => (0, 11),
            Algo::Deflate => (0, 9),
            Algo::Bzip2 => (1, 9),
            Algo::Xz => (0, 9),
        }
    }

    pub fn default_level(self) -> i32 {
        match self {
            Algo::Store | Algo::Lz4 | Algo::Snappy => 0,
            Algo::Zstd => 3,
            Algo::Brotli => 9,
            Algo::Deflate => 6,
            Algo::Bzip2 => 9,
            Algo::Xz => 6,
        }
    }

    pub fn has_level(self) -> bool {
        let (a, b) = self.level_range();
        a != b
    }

    /// 编码器本身是否内置多线程（目前仅 Zstd）
    pub fn native_mt(self) -> bool {
        matches!(self, Algo::Zstd)
    }

    /// 后端实现（crate / C 库名，界面上就这一列放得下）
    pub fn backend(self) -> &'static str {
        match self {
            Algo::Store => "—",
            Algo::Lz4 => "lz4_flex",
            Algo::Snappy => "snap",
            Algo::Zstd => "libzstd",
            Algo::Brotli => "brotli",
            Algo::Deflate => "miniz_oxide",
            Algo::Bzip2 => "libbz2",
            Algo::Xz => "liblzma",
        }
    }

    /// 标准流式格式的扩展名。
    ///
    /// Deflate 走 gzip 容器（`.gz`）而不是裸 deflate：裸流没有魔数，
    /// 解压时无法靠头部识别，改个后缀就彻底认不出来了。
    pub fn stream_ext(self) -> &'static str {
        match self {
            Algo::Store => "",
            Algo::Lz4 => "lz4",
            Algo::Snappy => "sz",
            Algo::Zstd => "zst",
            Algo::Brotli => "br",
            Algo::Deflate => "gz",
            Algo::Bzip2 => "bz2",
            Algo::Xz => "xz",
        }
    }
}

// ---------------------------------------------------------------------------
// 块级编解码（用于 .csa 容器并行处理）
// ---------------------------------------------------------------------------

pub fn compress_block(algo: Algo, level: i32, data: &[u8]) -> Result<Vec<u8>> {
    Ok(match algo {
        Algo::Store => data.to_vec(),
        Algo::Lz4 => lz4_flex::block::compress(data),
        Algo::Snappy => snap::raw::Encoder::new().compress_vec(data)?,
        Algo::Zstd => zstd::bulk::compress(data, level)?,
        Algo::Brotli => {
            let mut out = Vec::new();
            let params = brotli::enc::BrotliEncoderParams {
                quality: level.clamp(0, 11) as i32,
                lgwin: 24,
                size_hint: data.len(),
                ..Default::default()
            };
            brotli::BrotliCompress(&mut std::io::Cursor::new(data), &mut out, &params)?;
            out
        }
        Algo::Deflate => {
            let mut e = flate2::write::DeflateEncoder::new(
                Vec::with_capacity(data.len() / 2 + 64),
                flate2::Compression::new(level.clamp(0, 9) as u32),
            );
            e.write_all(data)?;
            e.finish()?
        }
        Algo::Bzip2 => {
            let mut e = bzip2::write::BzEncoder::new(
                Vec::with_capacity(data.len() / 2 + 64),
                bzip2::Compression::new(level.clamp(1, 9) as u32),
            );
            e.write_all(data)?;
            e.finish()?
        }
        Algo::Xz => {
            let mut e = xz2::write::XzEncoder::new(
                Vec::with_capacity(data.len() / 2 + 64),
                level.clamp(0, 9) as u32,
            );
            e.write_all(data)?;
            e.finish()?
        }
    })
}

pub fn decompress_block(algo: Algo, data: &[u8], raw_len: usize) -> Result<Vec<u8>> {
    Ok(match algo {
        Algo::Store => data.to_vec(),
        Algo::Lz4 => {
            let mut out = vec![0u8; raw_len];
            let n = lz4_flex::block::decompress_into(data, &mut out)?;
            out.truncate(n);
            out
        }
        Algo::Snappy => snap::raw::Decoder::new().decompress_vec(data)?,
        Algo::Zstd => zstd::bulk::decompress(data, raw_len)?,
        Algo::Brotli => {
            let mut out = Vec::with_capacity(raw_len);
            brotli::BrotliDecompress(&mut std::io::Cursor::new(data), &mut out)?;
            out
        }
        Algo::Deflate => {
            let mut out = Vec::with_capacity(raw_len);
            let mut d = flate2::read::DeflateDecoder::new(std::io::Cursor::new(data));
            d.read_to_end(&mut out)?;
            out
        }
        Algo::Bzip2 => {
            let mut out = Vec::with_capacity(raw_len);
            let mut d = bzip2::read::BzDecoder::new(std::io::Cursor::new(data));
            d.read_to_end(&mut out)?;
            out
        }
        Algo::Xz => {
            let mut out = Vec::with_capacity(raw_len);
            let mut d = xz2::read::XzDecoder::new(std::io::Cursor::new(data));
            d.read_to_end(&mut out)?;
            out
        }
    })
}

// ---------------------------------------------------------------------------
// 流式接口（用于标准格式 .zst/.xz/.gz/.tar.* 与解压）
// ---------------------------------------------------------------------------

/// 构造一个写端编码器。`threads` 仅对支持原生多线程的算法生效。
pub fn wrap_encoder<W: Write + 'static>(
    algo: Algo,
    level: i32,
    threads: usize,
    w: W,
) -> Result<Box<dyn Write>> {
    Ok(match algo {
        Algo::Store => Box::new(w),
        Algo::Lz4 => Box::new(lz4_flex::frame::FrameEncoder::new(w)),
        Algo::Snappy => Box::new(snap::write::FrameEncoder::new(w)),
        Algo::Zstd => {
            // 注意：zstd 的 write::Encoder 在 drop 时不会写出帧尾，
            // 必须用 auto_finish() 包装，否则输出会被截断成非法帧。
            let mut enc = zstd::stream::write::Encoder::new(w, level)?;
            if threads > 1 {
                enc.multithread(threads as u32)?;
            }
            Box::new(enc.auto_finish())
        }
        Algo::Brotli => Box::new(brotli::CompressorWriter::new(
            w,
            64 * 1024,
            level.clamp(0, 11) as u32,
            24,
        )),
        Algo::Deflate => Box::new(flate2::write::GzEncoder::new(
            w,
            flate2::Compression::new(level.clamp(0, 9) as u32),
        )),
        Algo::Bzip2 => Box::new(bzip2::write::BzEncoder::new(
            w,
            bzip2::Compression::new(level.clamp(1, 9) as u32),
        )),
        Algo::Xz => Box::new(xz2::write::XzEncoder::new(w, level.clamp(0, 9) as u32)),
    })
}

/// 构造一个读端解码器。
pub fn wrap_decoder<R: Read + 'static>(algo: Algo, r: R) -> Result<Box<dyn Read>> {
    Ok(match algo {
        Algo::Store => Box::new(r),
        Algo::Lz4 => Box::new(lz4_flex::frame::FrameDecoder::new(r)),
        Algo::Snappy => Box::new(snap::read::FrameDecoder::new(r)),
        Algo::Zstd => Box::new(zstd::stream::read::Decoder::new(r)?),
        Algo::Brotli => Box::new(brotli::Decompressor::new(r, 64 * 1024)),
        Algo::Deflate => Box::new(flate2::read::MultiGzDecoder::new(r)),
        Algo::Bzip2 => Box::new(bzip2::read::BzDecoder::new(r)),
        Algo::Xz => Box::new(xz2::read::XzDecoder::new_multi_decoder(r)),
    })
}

/// 流式压缩：从 r 读到 w 写完（自动 flush/finish）
#[allow(dead_code)] // 流式 API：留给未来的管道式压缩入口
pub fn compress_stream<R: Read>(
    algo: Algo,
    level: i32,
    threads: usize,
    mut r: R,
    w: impl Write + 'static,
) -> Result<u64> {
    let mut enc = wrap_encoder(algo, level, threads, w)?;
    let n = std::io::copy(&mut r, &mut enc)?;
    enc.flush()?;
    drop(enc);
    Ok(n)
}

#[allow(dead_code)] // 名称解析：命令行/配置导入时使用，当前 UI 用枚举直选
pub fn algo_from_name(s: &str) -> Option<Algo> {
    match s.to_ascii_lowercase().as_str() {
        "store" | "none" => Some(Algo::Store),
        "lz4" => Some(Algo::Lz4),
        "snappy" | "sz" => Some(Algo::Snappy),
        "zstd" | "zst" => Some(Algo::Zstd),
        "brotli" | "br" => Some(Algo::Brotli),
        "deflate" | "gz" | "gzip" => Some(Algo::Deflate),
        "bzip2" | "bz2" => Some(Algo::Bzip2),
        "xz" | "lzma" | "lzma2" => Some(Algo::Xz),
        _ => None,
    }
}

pub fn require_level(algo: Algo, level: i32) -> Result<i32> {
    let (lo, hi) = algo.level_range();
    if algo.has_level() && !(lo..=hi).contains(&level) {
        return Err(anyhow!(
            "{} 的压缩等级必须在 {}..={} 之间",
            algo.label(),
            lo,
            hi
        ));
    }
    Ok(level.clamp(lo, hi))
}
