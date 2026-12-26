//! 完整性校验：先用 7z.dll 的测试模式整包验 CRC，再对磁盘上的归档文件
//! 计算 SHA-256 与 BLAKE3。测试不落盘，哈希只读一遍。

use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::engine::error::bail_cancel;
use crate::engine::fsutil::long_path;
use crate::engine::native::test_archive;
use crate::engine::progress::Progress;

pub struct Report {
    pub files: usize,
    pub bytes: u64,
    pub sha256: String,
    pub blake3: String,
}

/// 校验一个归档并返回哈希。分卷归档按用户选中的那一卷计算文件哈希。
pub fn test_and_hash(src: &Path, password: Option<&str>, prog: &Progress) -> Result<Report> {
    let out = if super::archive::sniff(src)?.container == super::archive::Container::Csa {
        super::Outcome {
            files: 1,
            bytes: super::csa::verify(src, prog)?,
        }
    } else {
        test_archive(src, password, prog)?
    };
    let (sha256, blake3) = hash_file(src, prog)?;
    Ok(Report {
        files: out.files,
        bytes: out.bytes,
        sha256,
        blake3,
    })
}

pub fn hash_file(src: &Path, prog: &Progress) -> Result<(String, String)> {
    let path = long_path(src.to_path_buf());
    let mut f = File::open(&path).with_context(|| format!("打开文件失败：{}", src.display()))?;
    let len = f
        .metadata()
        .with_context(|| format!("读取文件大小失败：{}", src.display()))?
        .len();
    prog.set_total_floor(prog.done() + len);
    prog.set_phase("计算 SHA-256 / BLAKE3…");

    let mut sha = Sha256::new();
    let mut b3 = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).context("读取归档失败")?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        b3.update(&buf[..n]);
        prog.add_done(n as u64);
        if prog.cancelled() {
            return Err(bail_cancel());
        }
    }
    let sha256 = hex(sha.finalize().as_slice());
    let blake3 = b3.finalize().to_hex().to_string();
    if sha256.is_empty() || blake3.is_empty() {
        bail!("计算哈希失败");
    }
    Ok((sha256, blake3))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 0xf) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn hashes_match_known_vectors() {
        let p = std::env::temp_dir().join(format!("mio-hash-{}.txt", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let prog = Progress::new();
        let (sha, b3) = hash_file(&p, &prog).unwrap();
        assert_eq!(
            sha,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            b3,
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
        );
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn verifies_zip_and_returns_hashes() {
        if !crate::engine::native::available() {
            return;
        }
        let dir = std::env::temp_dir().join("mio-verify-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(format!("v-{}.zip", std::process::id()));
        {
            let f = std::fs::File::create(&p).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("a.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"hello").unwrap();
            zw.finish().unwrap();
        }
        let prog = Progress::new();
        let r = test_and_hash(&p, None, &prog).unwrap();
        assert_eq!(r.files, 1);
        assert_eq!(r.bytes, 5);
        assert_eq!(r.sha256.len(), 64);
        assert_eq!(r.blake3.len(), 64);

        // 走一遍任务编排，确认 Verify 模式把哈希带进 Summary
        use crate::engine::algo::Algo;
        use crate::engine::job::{Event, Format, JobOptions, Mode};
        let opts = JobOptions {
            mode: Mode::Verify,
            format: Format::Zip,
            algo: Algo::Deflate,
            level: 6,
            block_mb: 8,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: 2,
            verify: false,
            inputs: vec![p.clone()],
            out_dir: dir.clone(),
            out_name: None,
            password: None,
            entries: None,
        };
        let job = crate::engine::start(opts);
        let summary = loop {
            match job.rx.recv_timeout(std::time::Duration::from_secs(30)) {
                Ok(Event::Finished(r)) => break r.unwrap(),
                Ok(Event::Log(_)) => {}
                Err(e) => panic!("校验任务没有按时结束: {e}"),
            }
        };
        let hashes = summary.hashes.expect("校验任务应带哈希");
        assert_eq!(hashes.len(), 2);
        assert_eq!(hashes[0].0, "SHA-256");
        assert_eq!(hashes[1].0, "BLAKE3");
        assert_eq!(summary.files, 1);
        assert_eq!((summary.in_bytes, summary.out_bytes), (r.bytes, r.bytes));
        let _ = std::fs::remove_file(p);
    }
}
