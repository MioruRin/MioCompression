//! 引擎自检（`miocompression.exe --selftest`）
//!
//! 不依赖界面，直接验证：分块容器往返一致性、标准归档往返、以及各算法的真实吞吐。
//! 用于确认「并行 + 校验」链路没有静默数据损坏。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::algo::Algo;
use super::{archive, csa, Conflicts, Progress};

fn xorshift(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

/// 生成混合样本：一半类文本（高压缩率），一半伪随机（不可压缩）
fn make_sample(path: &Path, size: usize) -> std::io::Result<()> {
    let words = [
        "compression",
        "parallel",
        "pipeline",
        "hardware",
        "acceleration",
        "throughput",
        "thread",
        "block",
        "checksum",
        "integrity",
        "archive",
        "entropy",
        "buffer",
        "kernel",
        "vector",
        "指令集",
        "并行",
        "分块",
        "校验",
        "压缩",
    ];
    let mut f = std::io::BufWriter::with_capacity(1 << 20, File::create(path)?);
    let mut st = 0x1234_5678_9abc_def0u64;
    let mut written = 0usize;
    let mut line = String::with_capacity(256);
    while written < size {
        if (written / (1 << 20)).is_multiple_of(2) {
            line.clear();
            for _ in 0..20 {
                line.push_str(words[(xorshift(&mut st) % words.len() as u64) as usize]);
                line.push(' ');
            }
            line.push('\n');
            let b = line.as_bytes();
            f.write_all(b)?;
            written += b.len();
        } else {
            let mut buf = [0u8; 512];
            for chunk in buf.chunks_mut(8) {
                chunk.copy_from_slice(&xorshift(&mut st).to_le_bytes());
            }
            f.write_all(&buf)?;
            written += buf.len();
        }
    }
    f.flush()?;
    Ok(())
}

fn file_hash(p: &Path) -> std::io::Result<[u8; 32]> {
    let f = File::open(p)?;
    let mm = unsafe { memmap2::Mmap::map(&f)? };
    Ok(*blake3::hash(&mm).as_bytes())
}

pub fn run() -> bool {
    let threads = super::sys::recommended_threads();
    let dir = std::env::temp_dir().join("miocompression-selftest");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建临时目录失败");
    let src = dir.join("sample.bin");
    let size: usize = 96 * 1024 * 1024;
    print!("生成 {} MiB 混合样本 … ", size / 1024 / 1024);
    let _ = std::io::stdout().flush();
    make_sample(&src, size).expect("生成样本失败");
    let len = std::fs::metadata(&src).unwrap().len();
    let want = file_hash(&src).unwrap();
    println!("完成\n");

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("线程池创建失败");

    println!("=== .csa 分块容器往返（{} 线程，块 4 MiB）===", threads);
    println!(
        "{:<12} {:>10} {:>8} {:>12} {:>12} {:>6}",
        "算法", "输出", "压缩比", "压缩速度", "解压速度", "校验"
    );

    let mut ok_all = true;
    for a in Algo::ALL {
        let dst = dir.join(format!("o_{}.csa", a.ext()));
        let back = dir.join(format!("back_{}.bin", a.ext()));
        let opt = csa::CsaOptions {
            algo: a,
            level: a.default_level(),
            block_size: 4 * 1024 * 1024,
            threads,
            is_tar: false,
            hash: true,
        };
        let prog = Progress::new();
        prog.set_total(len);
        let t0 = Instant::now();
        let n = match csa::compress(&pool, &src, &dst, &opt, &prog) {
            Ok(n) => n,
            Err(e) => {
                println!("{:<12} 压缩失败: {:#}", a.label(), e);
                ok_all = false;
                continue;
            }
        };
        let ct = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let r = csa::decompress(&pool, &dst, &back, &prog);
        let dt = t1.elapsed().as_secs_f64();
        let ok = match r {
            Ok(_) => file_hash(&back).map(|h| h == want).unwrap_or(false),
            Err(e) => {
                println!("{:<12} 解压失败: {:#}", a.label(), e);
                false
            }
        };
        ok_all &= ok;
        println!(
            "{:<12} {:>10} {:>7.2}x {:>10.0} MB/s {:>10.0} MB/s {:>6}",
            a.label(),
            format!("{:.1} MB", n as f64 / 1048576.0),
            len as f64 / n as f64,
            len as f64 / 1048576.0 / ct.max(1e-6),
            len as f64 / 1048576.0 / dt.max(1e-6),
            if ok { "✔" } else { "✖" }
        );
        let _ = std::fs::remove_file(&dst);
        let _ = std::fs::remove_file(&back);
    }

    println!("\n=== 标准归档往返 ===");
    let mt_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("线程池创建失败");
    ok_all &= roundtrip_zip(&dir, &src, want, None);
    ok_all &= roundtrip_zip(&dir, &src, want, Some("s3cret-测试密码"));
    ok_all &= roundtrip_zip_mt(&dir, &src, want, &mt_pool);
    ok_all &= roundtrip_tar_zst(&dir, &src, threads, want);

    println!("\n=== 常用密码库（持久化） ===");
    ok_all &= vault_roundtrip(&dir);

    println!("\n=== 原生引擎（7z.dll） ===");
    ok_all &= native_probe(&dir);

    println!(
        "\n总计: {}",
        if ok_all {
            "全部通过 ✔"
        } else {
            "存在失败项 ✖"
        }
    );
    let _ = std::fs::remove_dir_all(&dir);
    ok_all
}

/// 验证 7z.dll 能加载、能枚举格式、能打开归档列条目。
/// 引擎缺失时判失败：安装版与便携版都应把 7z.dll 放在程序目录。
fn native_probe(dir: &Path) -> bool {
    if !super::native::available() {
        println!(
            "{:<8} ✖ 未找到 7z.dll（安装版与便携版应把它放在程序目录）",
            "状态"
        );
        return false;
    }
    let engine = super::native::engine_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    println!("{:<8} {}", "引擎", engine);
    let hs = super::native::handlers();
    let sample = hs.first().map(|h| h.name.as_str()).unwrap_or("-");
    println!("{:<8} {} 种格式（如 {sample}）", "处理器", hs.len());

    let zip_path = dir.join("native-probe.zip");
    let made = (|| -> std::io::Result<()> {
        let f = File::create(&zip_path)?;
        let mut zw = zip::ZipWriter::new(f);
        zw.start_file("probe.txt", zip::write::SimpleFileOptions::default())?;
        zw.write_all(b"native")?;
        zw.finish()?;
        Ok(())
    })();
    if made.is_err() {
        println!("{:<8} ✖ 生成样本失败", "列条目");
        return false;
    }
    match super::native::list(&zip_path) {
        Ok(items) if items.len() == 1 && items[0].path == "probe.txt" => {
            println!("{:<8} ✔ 打开 zip 并列出 1 条", "列条目");
            true
        }
        Ok(items) => {
            println!("{:<8} ✖ 条目数不符（{}）", "列条目", items.len());
            false
        }
        Err(e) => {
            println!("{:<8} ✖ {e}", "列条目");
            false
        }
    }
}

/// 验证密码库的写入 / 读回 / 去重 / 删除。
/// 通过临时改写 APPDATA 把文件落在测试目录，避免污染真实密码库。
fn vault_roundtrip(dir: &Path) -> bool {
    use crate::vault::Vault;

    let fake = dir.join("appdata");
    let _ = std::fs::create_dir_all(&fake);
    let old = std::env::var("APPDATA").ok();
    std::env::set_var("APPDATA", &fake);

    let pw = "s3cret-测试密码-2026";
    let note = "季度备份";
    let mut v = Vault::load();
    let first = v.remember(pw, note);
    let dup = v.remember(pw, note);
    let second = v.remember("another-one", "临时上传");
    let reloaded = Vault::load();
    let mut kept = reloaded.contains(pw)
        && reloaded
            .entries
            .iter()
            .any(|e| e.password == pw && e.note == note);
    // 删除后应消失
    let mut v2 = reloaded;
    let removed = v2
        .entries
        .iter()
        .find(|e| e.password == pw)
        .map(|e| e.id)
        .ok_or_else(|| "missing test record".to_owned())
        .and_then(|id| v2.remove(id));
    kept &= !Vault::load().contains(pw);
    // 文件确实落在测试目录里
    let on_disk = Vault::path().starts_with(&fake) && Vault::path().exists();

    match old {
        Some(p) => std::env::set_var("APPDATA", p),
        None => std::env::remove_var("APPDATA"),
    }

    let ok = first == Ok(true)
        && dup == Ok(false)
        && second == Ok(true)
        && removed.is_ok()
        && kept
        && on_disk;
    println!("写入/去重/删除/落盘{}", if ok { "  ✔" } else { "  ✖" });
    ok
}

fn roundtrip_zip(dir: &Path, src: &Path, want: [u8; 32], pw: Option<&str>) -> bool {
    let enc = pw.is_some();
    let dst = dir.join(if enc { "t-enc.zip" } else { "t.zip" });
    let out = dir.join(if enc { "unzip-enc" } else { "unzip" });
    let prog = Progress::new();
    let inputs: Vec<PathBuf> = vec![src.to_path_buf()];
    let r = archive::create_zip(&pool_dummy(), &inputs, &dst, 6, &prog, pw).and_then(|_| {
        archive::extract(
            &pool_dummy(),
            &dst,
            &out,
            &prog,
            pw,
            &Conflicts::new(),
            &mut PathBuf::new(),
        )
    });
    let ok = match r {
        Ok(_) => {
            let name = src.file_name().unwrap();
            file_hash(&out.join(name))
                .map(|h| h == want)
                .unwrap_or(false)
        }
        Err(e) => {
            println!("ZIP 往返失败: {e:#}");
            false
        }
    };
    println!(
        "{}  {}",
        if enc { "ZIP-AES256" } else { "ZIP" },
        if ok { "✔" } else { "✖" }
    );
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_file(&dst);
    ok
}

/// 多线程 ZIP：自写结构 + 分块并行 Deflate，解压侧用 `zip` crate 解一遍，
/// 两边实现互不相关，一致才说明写出来的 ZIP 结构是对的。
fn roundtrip_zip_mt(dir: &Path, src: &Path, want: [u8; 32], pool: &rayon::ThreadPool) -> bool {
    let dst = dir.join("t-mt.zip");
    let out = dir.join("unzip-mt");
    let prog = Progress::new();
    let inputs: Vec<PathBuf> = vec![src.to_path_buf()];
    let r = archive::create_zip(pool, &inputs, &dst, 6, &prog, None).and_then(|n| {
        // 大文件必须能并行：96 MiB / 1 MiB 分块 = 96 块，多线程下应当在数秒内完成
        println!(
            "ZIP-MT        {:.1} MB（并行 Deflate）",
            n as f64 / 1048576.0
        );
        archive::extract(
            &pool_dummy(),
            &dst,
            &out,
            &prog,
            None,
            &Conflicts::new(),
            &mut PathBuf::new(),
        )
    });
    let ok = match r {
        Ok(o) if o.files == 1 => {
            let name = src.file_name().unwrap();
            file_hash(&out.join(name))
                .map(|h| h == want)
                .unwrap_or(false)
        }
        Ok(_) => {
            println!("ZIP-MT 解压文件数不对");
            false
        }
        Err(e) => {
            println!("ZIP-MT 往返失败: {e:#}");
            false
        }
    };
    println!("ZIP-MT 还原   {}", if ok { "✔" } else { "✖" });
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_file(&dst);
    ok
}

fn roundtrip_tar_zst(dir: &Path, src: &Path, threads: usize, want: [u8; 32]) -> bool {
    let dst = dir.join("t.tar.zst");
    let out = dir.join("untar");
    let prog = Progress::new();
    let inputs: Vec<PathBuf> = vec![src.to_path_buf()];

    let r = (|| -> anyhow::Result<()> {
        let t = archive::build_tar(&inputs, &prog)?;
        let res = archive::compress_stream_to(Algo::Zstd, 6, threads, t.path(), &dst, &prog);
        drop(t);
        res?;
        archive::extract(
            &pool_dummy(),
            &dst,
            &out,
            &prog,
            None,
            &Conflicts::new(),
            &mut PathBuf::new(),
        )?;
        Ok(())
    })();

    let ok = match r {
        Ok(_) => {
            let name = src.file_name().unwrap();
            file_hash(&out.join(name))
                .map(|h| h == want)
                .unwrap_or(false)
        }
        Err(e) => {
            println!("tar.zst 往返失败: {e:#}");
            false
        }
    };
    println!("tar.zst        {}", if ok { "✔" } else { "✖" });
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_file(&dst);
    ok
}

fn pool_dummy() -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
}

// ---------------------------------------------------------------------------
// 任务编排自检：走 engine::start 的完整路径（与界面完全一致）
// ---------------------------------------------------------------------------

fn write_file(p: &Path, size: usize, seed: u64) {
    let mut st = seed | 1;
    let mut f = std::io::BufWriter::new(File::create(p).unwrap());
    let mut buf = vec![0u8; 8192];
    let mut left = size;
    while left > 0 {
        for c in buf.chunks_mut(8) {
            c.copy_from_slice(&xorshift(&mut st).to_le_bytes());
        }
        let n = left.min(buf.len());
        f.write_all(&buf[..n]).unwrap();
        left -= n;
    }
    f.flush().unwrap();
}

fn tree_hash(root: &Path) -> Vec<(String, [u8; 32])> {
    let mut v = Vec::new();
    collect_hash(root, root, &mut v);
    v.sort();
    v
}

fn collect_hash(root: &Path, p: &Path, out: &mut Vec<(String, [u8; 32])>) {
    for e in std::fs::read_dir(p).unwrap().flatten() {
        let path = e.path();
        if path.is_dir() {
            collect_hash(root, &path, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, file_hash(&path).unwrap()));
        }
    }
}

fn collect_rel(root: &Path, p: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(p).unwrap().flatten() {
        let path = e.path();
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            out.push(format!("{rel}/"));
            collect_rel(root, &path, out);
        } else {
            out.push(rel);
        }
    }
}

pub fn run_job_test() -> bool {
    let mut ok_all = true;
    use super::{Format, JobOptions, Mode};
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    let dir = std::env::temp_dir().join("miocompression-jobtest");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("input");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    write_file(&src.join("a.txt"), 3 * 1024 * 1024, 0xDEAD_BEEF);
    write_file(&src.join("sub/b.bin"), 5 * 1024 * 1024, 0xCAFE_F00D);

    let before = tree_hash(&src);
    println!("输入目录: {} 个文件", before.len());

    for (label, fmt, algo) in [
        ("CSA/Zstd", Format::Csa, Algo::Zstd),
        ("CSA/XZ", Format::Csa, Algo::Xz),
        ("ZIP", Format::Zip, Algo::Deflate),
        ("TAR/Zstd", Format::Tar, Algo::Zstd),
    ] {
        let out = dir.join(format!("out_{}", label.replace('/', "_")));
        let opts = JobOptions {
            mode: Mode::Compress,
            format: fmt,
            algo,
            level: algo.default_level(),
            block_mb: 4,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: 8,
            verify: true,
            inputs: vec![src.clone()],
            out_dir: out.clone(),
            out_name: None,
            password: None,
            entries: None,
        };
        let job = super::start(opts);
        let summary;
        loop {
            match job.rx.recv_timeout(Duration::from_secs(120)) {
                Ok(super::Event::Log(_)) => {}
                Ok(super::Event::Finished(r)) => {
                    ok_all &= r.is_ok();
                    summary = match r {
                        Ok(s) => format!("{} 字节, {:.2}s", s.out_bytes, s.seconds),
                        Err(e) => format!("失败: {e}"),
                    };
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {
                    ok_all = false;
                    summary = "超时".into();
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    ok_all = false;
                    summary = "工作线程异常退出".into();
                    break;
                }
            }
        }

        // 找出归档文件
        let archive = std::fs::read_dir(&out)
            .ok()
            .and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.is_file()));
        let mut ok = false;
        let mut detail = String::new();
        if let Some(arch) = archive {
            let restore = dir.join(format!("restore_{}", label.replace('/', "_")));
            let opts2 = JobOptions {
                mode: Mode::Extract,
                format: fmt,
                algo,
                level: 0,
                block_mb: 4,
                sfx_icon: String::new(),
                sfx_title: String::new(),
                sfx_desktop: false,
                codec: 0,
                volume_mb: 0,
                head_encrypt: false,
                solid: true,
                dict_mb: 16,
                threads: 8,
                verify: true,
                inputs: vec![arch.clone()],
                out_dir: restore.clone(),
                out_name: None,
                password: None,
                entries: None,
            };
            let job2 = super::start(opts2);
            let mut ex_err = String::new();
            loop {
                match job2.rx.recv_timeout(Duration::from_secs(120)) {
                    Ok(super::Event::Finished(r)) => {
                        if let Err(e) = r {
                            ex_err = format!("解压失败: {e}");
                        }
                        break;
                    }
                    Ok(_) => {}
                    Err(_) => {
                        ex_err = "解压超时/断连".into();
                        break;
                    }
                }
            }
            // 归档内含顶层目录名 input
            let restored_root = restore.join("input");
            if restored_root.exists() {
                ok = ex_err.is_empty() && tree_hash(&restored_root) == before;
            } else {
                detail = format!("还原目录不存在: {}", restored_root.display());
            }
            if !ok {
                // 输出实际结构，便于定位路径嵌套问题
                let mut got = Vec::new();
                if restore.exists() {
                    collect_rel(&restore, &restore, &mut got);
                }
                detail = format!("{ex_err} {} | 实际: {:?}", detail, got);
            }
            let _ = std::fs::remove_dir_all(&restore);
        } else {
            detail = "未生成归档".into();
        }

        ok_all &= ok;
        println!(
            "{:<12} 压缩: {:<24} 还原: {}  {}",
            label,
            summary,
            if ok {
                "✔ 内容一致"
            } else {
                "✖ 内容不一致"
            },
            detail
        );
        let _ = std::fs::remove_dir_all(&out);
    }

    // 单文件流：.zst / .gz 是新增的输出格式，走的是完全独立的一条编码路径
    let single = src.join("a.txt");
    let expect = std::fs::read(&single).unwrap();
    for algo in [
        Algo::Zstd,
        Algo::Deflate,
        Algo::Xz,
        Algo::Lz4,
        Algo::Snappy,
        Algo::Brotli,
        Algo::Bzip2,
    ] {
        let out = dir.join(format!("raw_{}", algo.ext()));
        let opts = JobOptions {
            mode: Mode::Compress,
            format: Format::Raw,
            algo,
            level: algo.default_level(),
            block_mb: 4,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
            volume_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: 8,
            verify: false,
            inputs: vec![single.clone()],
            out_dir: out.clone(),
            out_name: None,
            password: None,
            entries: None,
        };
        let job = super::start(opts);
        let result;
        loop {
            match job.rx.recv_timeout(Duration::from_secs(120)) {
                Ok(super::Event::Finished(r)) => {
                    ok_all &= r.is_ok();
                    result = match r {
                        Ok(sum) => format!("{} 字节", sum.out_bytes),
                        Err(e) => format!("失败: {e}"),
                    };
                    break;
                }
                Ok(_) => {}
                Err(_) => {
                    ok_all = false;
                    result = "超时/断连".into();
                    break;
                }
            }
        }
        let archive = std::fs::read_dir(&out)
            .ok()
            .and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.is_file()));
        let mut ok = false;
        if let Some(arch) = archive {
            let restore = dir.join(format!("raw_back_{}", algo.ext()));
            let _ = std::fs::create_dir_all(&restore);
            let opts2 = JobOptions {
                mode: Mode::Extract,
                format: Format::Raw,
                algo,
                level: 0,
                block_mb: 4,
                sfx_icon: String::new(),
                sfx_title: String::new(),
                sfx_desktop: false,
                codec: 0,
                volume_mb: 0,
                head_encrypt: false,
                solid: true,
                dict_mb: 16,
                threads: 8,
                verify: false,
                inputs: vec![arch],
                out_dir: restore.clone(),
                out_name: None,
                password: None,
                entries: None,
            };
            let job2 = super::start(opts2);
            let finished = loop {
                match job2.rx.recv_timeout(Duration::from_secs(120)) {
                    Ok(super::Event::Log(_)) => continue,
                    Ok(super::Event::Finished(r)) => break r.is_ok(),
                    Err(_) => break false,
                }
            };
            ok = finished
                && std::fs::read_dir(&restore)
                    .ok()
                    .and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.is_file()))
                    .and_then(|p| std::fs::read(p).ok())
                    .map(|b| b == expect)
                    .unwrap_or(false);
            let _ = std::fs::remove_dir_all(&restore);
        }
        ok_all &= ok;
        println!(
            "{:<12} 压缩: {:<24} 还原: {}",
            format!("单流/{}", algo.label()),
            result,
            if ok {
                "✔ 内容一致"
            } else {
                "✖ 内容不一致"
            }
        );
        let _ = std::fs::remove_dir_all(&out);
    }
    let _ = std::fs::remove_dir_all(&dir);
    ok_all
}
