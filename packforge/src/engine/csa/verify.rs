use super::*;
/// 校验 CSA 数据流，内存中一次仅保留一块，不生成解压文件。
pub fn verify(path: &Path, prog: &Progress) -> Result<u64> {
    use std::io::Read;
    let (info, entries) = peek(path)?;
    let mut f = File::open(path)?;
    f.seek(SeekFrom::Start(
        HEADER_LEN + entries.len() as u64 * ENTRY_LEN as u64,
    ))?;
    let mut hash = blake3::Hasher::new();
    prog.set_phase("验证 CSA 块 CRC 与完整性…");
    prog.set_total_floor(info.orig_size);
    for (i, e) in entries.iter().enumerate() {
        check(prog)?;
        let mut data = vec![0; e.comp_len as usize];
        f.read_exact(&mut data)?;
        let raw = decompress_block(info.algo, &data, e.raw_len as usize)?;
        if raw.len() != e.raw_len as usize || crc32fast::hash(&raw) != e.crc {
            bail!("CSA 第 {} 块校验失败", i + 1)
        }
        if info.hash.is_some() {
            hash.update(&raw);
        }
        prog.add_done(e.raw_len as u64);
    }
    if info.hash.is_some_and(|h| h != *hash.finalize().as_bytes()) {
        bail!("CSA 全文 BLAKE3 不匹配")
    }
    Ok(info.orig_size)
}

#[test]
fn verify_csa_damage() {
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("src");
    let dst = root.path().join("test.csa");
    std::fs::write(&src, vec![7u8; 144444]).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    for hash in [true, false] {
        compress(
            &pool,
            &src,
            &dst,
            &CsaOptions {
                algo: Algo::Zstd,
                level: 3,
                threads: 1,
                block_size: 65536,
                is_tar: false,
                hash,
            },
            &Progress::new(),
        )
        .unwrap();
        assert_eq!(
            crate::engine::verify::test_and_hash(&dst, None, &Progress::new())
                .unwrap()
                .bytes,
            144444
        );
        let data = std::fs::read(&dst).unwrap();
        for index in [24, 40, data.len() - 1] {
            let mut corrupt = data.clone();
            corrupt[index] ^= 255;
            std::fs::write(&dst, corrupt).unwrap();
            assert!(verify(&dst, &Progress::new()).is_err());
        }
    }
}
