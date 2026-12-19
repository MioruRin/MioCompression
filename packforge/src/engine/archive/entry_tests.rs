use super::*;

#[test]
fn zip_crc_failure_preserves_existing_file() {
    let dir = TempFile::new("crc");
    fs::create_dir(dir.path()).unwrap();
    let dst = dir.path().join("existing.txt");
    fs::write(&dst, b"original").unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("existing.txt", options).unwrap();
    zip.write_all(b"replacement").unwrap();
    let mut data = zip.finish().unwrap().into_inner();
    let offset = data.windows(11).position(|w| w == b"replacement").unwrap();
    data[offset] ^= 1;
    let zipdir = tempfile::tempdir().unwrap();
    let src = zipdir.path().join("broken.zip");
    fs::write(&src, data).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Overwrite);
    assert!(extract(
        &pool,
        &src,
        dir.path(),
        &Progress::new(),
        None,
        &conflicts,
        &mut PathBuf::new()
    )
    .is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"original");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    fs::remove_file(dst).unwrap();
    fs::remove_dir(dir.path()).unwrap();
}

#[test]
fn interrupted_or_truncated_entry_preserves_destination() {
    let dst = TempFile::new("rollback");
    fs::write(dst.path(), b"original").unwrap();
    let mut buf = [0; 2];
    let cancelled = Progress::new();
    cancelled.cancel();
    let copy = |prog: &Progress, expected, buf: &mut [u8]| {
        write_entry(&mut &b"new"[..], dst.path(), expected, prog, buf)
    };
    assert!(copy(&cancelled, 3, &mut buf).is_err());
    assert_eq!(fs::read(dst.path()).unwrap(), b"original");
    assert!(copy(&Progress::new(), 10, &mut buf).is_err());
    assert_eq!(fs::read(dst.path()).unwrap(), b"original");
    copy(&Progress::new(), 3, &mut buf).unwrap();
    assert_eq!(fs::read(dst.path()).unwrap(), b"new");
}

/// 只解选中的条目时必须保留包内目录：两个 `03.jpg` 不能落到同一处。
#[test]
fn extract_selected_keeps_structure() {
    let root = std::env::temp_dir().join(format!("mio-entry-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("out")).unwrap();
    let zip_path = root.join("t.zip");
    {
        let mut zw = zip::ZipWriter::new(File::create(&zip_path).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("a/03.jpg", b"AAA".as_slice()),
            ("b/03.jpg", b"BBB".as_slice()),
            ("skip.txt", b"CCC".as_slice()),
        ] {
            zw.start_file(name, opt).unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
    }

    let prog = Progress::new();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let names = vec!["a/03.jpg".to_string(), "b/03.jpg".to_string()];
    let out = extract_entries(
        &zip_path,
        &root.join("out"),
        &names,
        None,
        &prog,
        &conflicts,
    )
    .unwrap();

    assert_eq!(out.files, 2);
    assert_eq!(fs::read(root.join("out/a/03.jpg")).unwrap(), b"AAA");
    assert_eq!(fs::read(root.join("out/b/03.jpg")).unwrap(), b"BBB");
    assert!(!root.join("out/skip.txt").exists());
    let _ = fs::remove_dir_all(&root);
}

/// 组合场景：加密 + 固实 + 分卷 + 头加密一次全开，验证解锁、解压和错误密码。
#[test]
fn extracts_encrypted_solid_split_7z_combination() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-combo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let mut x: u32 = 0x51ED_2701;
    let mut data = |n: usize| -> Vec<u8> {
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect()
    };
    let a = root.join("a.bin");
    let b = root.join("b.bin");
    let da = data(700_000);
    let db = data(700_000);
    fs::write(&a, &da).unwrap();
    fs::write(&b, &db).unwrap();

    let single = root.join("combo.7z");
    crate::engine::native::create_7z(
        &[a, b],
        &single,
        crate::engine::native::SevenZOptions {
            level: 5,
            threads: 2,
            password: Some("combo-pw"),
            header_encrypt: true,
            solid: true,
            dict_mb: 16,
        },
        &Progress::new(),
    )
    .unwrap();
    let first = root.join("combo.7z.001");
    split_volumes(&single, &first, 512 * 1024, &Progress::new()).unwrap();
    assert!(root.join("combo.7z.002").is_file(), "没有切出第二卷");

    // 头加密：不带密码连目录都看不到
    match crate::preview::load(&first) {
        crate::preview::Preview::Locked { wrong } => assert!(!wrong, "还没输密码就标成密码错误"),
        _ => panic!("头加密分卷应锁定"),
    }

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let mut top = PathBuf::new();

    // 没有密码：直接拒绝
    assert!(
        extract(
            &pool,
            &first,
            &root.join("no-pw"),
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .is_err(),
        "没有密码却解压成功"
    );

    // 密码错误：同样拒绝，不能产出文件
    assert!(
        extract(
            &pool,
            &first,
            &root.join("bad-pw"),
            &Progress::new(),
            Some("wrong-pw"),
            &conflicts,
            &mut top,
        )
        .is_err(),
        "错误密码却解压成功"
    );

    // 正确密码：从 .001 解出两个文件，内容逐字节一致
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let mut top = PathBuf::new();
    let res = extract(
        &pool,
        &first,
        &out,
        &Progress::new(),
        Some("combo-pw"),
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert_eq!(res.files, 2);
    fn find(dir: &Path, name: &str) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p, name) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == name).unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    assert_eq!(
        fs::read(find(&out, "a.bin").expect("没解出 a.bin")).unwrap(),
        da
    );
    assert_eq!(
        fs::read(find(&out, "b.bin").expect("没解出 b.bin")).unwrap(),
        db
    );
    let _ = fs::remove_dir_all(&root);
}

/// `.7z.001` 分卷：先合并再走普通解压，内容和单文件一致；预览也能列目录。
#[test]
fn extracts_split_7z_from_first_volume() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-vol-extract-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let src = root.join("payload.bin");
    let data = vec![5u8; 200_000];
    fs::write(&src, &data).unwrap();

    let single = root.join("vol.7z");
    crate::engine::native::create_7z(
        &[src],
        &single,
        crate::engine::native::SevenZOptions {
            level: 0,
            threads: 2,
            password: None,
            header_encrypt: false,
            solid: true,
            dict_mb: 16,
        },
        &Progress::new(),
    )
    .unwrap();
    let first = root.join("vol.7z.001");
    split_volumes(&single, &first, 64 * 1024, &Progress::new()).unwrap();
    assert!(root.join("vol.7z.002").is_file(), "没有切出第二卷");

    // 预览：分卷也应能列出条目
    match crate::preview::load(&first) {
        crate::preview::Preview::List { files, .. } => assert!(files >= 1),
        crate::preview::Preview::Failed(e) => panic!("预览分卷失败：{e}"),
        crate::preview::Preview::Locked { .. } => panic!("分卷预览不该要求密码"),
        crate::preview::Preview::Info { .. } => panic!("预览分卷没有目录"),
    }

    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let mut top = PathBuf::new();
    let res = extract(
        &pool,
        &first,
        &out,
        &Progress::new(),
        None,
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert!(res.files >= 1);

    fn find(dir: &Path) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == "payload.bin").unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    let got = find(&out).expect("解压后没找到 payload.bin");
    assert_eq!(fs::read(got).unwrap(), data);
    let _ = fs::remove_dir_all(&root);
}

/// 头加密包：无密码解压失败，带正确密码能完整展开。
#[test]
fn extracts_header_encrypted_7z_with_password() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-hp-extract-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let src = root.join("secret.bin");
    let data = vec![3u8; 100_000];
    fs::write(&src, &data).unwrap();
    let arc = root.join("hp.7z");
    crate::engine::native::create_7z(
        &[src],
        &arc,
        crate::engine::native::SevenZOptions {
            level: 0,
            threads: 2,
            password: Some("hp-pw"),
            header_encrypt: true,
            solid: true,
            dict_mb: 16,
        },
        &Progress::new(),
    )
    .unwrap();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let mut top = PathBuf::new();

    let out_no = root.join("out-no-pw");
    fs::create_dir_all(&out_no).unwrap();
    assert!(
        extract(
            &pool,
            &arc,
            &out_no,
            &Progress::new(),
            None,
            &conflicts,
            &mut top,
        )
        .is_err(),
        "头加密包不带密码不该解开"
    );

    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let res = extract(
        &pool,
        &arc,
        &out,
        &Progress::new(),
        Some("hp-pw"),
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert!(res.files >= 1);
    fn find(dir: &Path) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == "secret.bin").unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    let got = find(&out).expect("解压后没找到 secret.bin");
    assert_eq!(fs::read(got).unwrap(), data);
    let _ = fs::remove_dir_all(&root);
}

/// 魔数：ISO / CAB / LZH 都该落到原生引擎分支。
#[test]
fn sniff_recognizes_native_containers() {
    let root = std::env::temp_dir().join(format!("mio-sniff-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let cab = root.join("a.cab");
    fs::write(&cab, b"MSCF\0\0\0\0").unwrap();
    assert!(matches!(sniff(&cab).unwrap().container, Container::Native));

    // ISO9660 的卷描述符在第 16 个扇区（0x8000），标识在 0x8001
    let iso = root.join("a.iso");
    let mut buf = vec![0u8; 0x8006];
    buf[0x8001..0x8006].copy_from_slice(b"CD001");
    fs::write(&iso, &buf).unwrap();
    assert!(matches!(sniff(&iso).unwrap().container, Container::Native));

    // LHA 头：大小、校验和之后是 5 字节方法名
    let lzh = root.join("a.lzh");
    let mut buf = vec![0u8; 32];
    buf[2..7].copy_from_slice(b"-lh5-");
    fs::write(&lzh, &buf).unwrap();
    assert!(matches!(sniff(&lzh).unwrap().container, Container::Native));

    for (name, magic) in [
        ("a.cpio", b"070701".as_slice()),
        ("a.rpm", [0xED, 0xAB, 0xEE, 0xDB].as_slice()),
        ("a.wim", b"MSWIM\0\0\0".as_slice()),
    ] {
        let p = root.join(name);
        let mut buf = magic.to_vec();
        buf.resize(64, 0);
        fs::write(&p, &buf).unwrap();
        assert!(
            matches!(sniff(&p).unwrap().container, Container::Native),
            "{name} 应识别为原生归档"
        );
    }

    // DEB：ar 全局头 + 第一个成员 debian-binary
    let deb = root.join("a.deb");
    let mut buf = b"!<arch>\n".to_vec();
    buf.resize(8 + 16, b' ');
    buf[8..22].copy_from_slice(b"debian-binary/");
    fs::write(&deb, &buf).unwrap();
    assert!(matches!(sniff(&deb).unwrap().container, Container::Native));

    // 带 `PK\0\0` 跨卷前缀的 ZIP：只认 `PK\3\4` 会漏掉，双击就进了压缩页
    let span = root.join("a.zip");
    let mut buf = b"PK\x30\x30PK\x03\x04".to_vec();
    buf.resize(64, 0);
    fs::write(&span, &buf).unwrap();
    assert!(matches!(sniff(&span).unwrap().container, Container::Native));

    let _ = fs::remove_dir_all(&root);
}

/// 合成最小 DEB（ar + debian-binary + control.tar + data.tar），
/// 跑通识别、目录预览和整包解压，补上真实安装包之外的可重复样本。
#[test]
fn extracts_synthetic_deb_end_to_end() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-deb-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    fn tar_bytes(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut b = tar::Builder::new(&mut out);
            let mut h = tar::Header::new_gnu();
            h.set_path(name).unwrap();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_mtime(0);
            h.set_cksum();
            b.append(&h, data).unwrap();
            b.finish().unwrap();
        }
        out
    }
    fn ar_add(out: &mut Vec<u8>, name: &str, data: &[u8]) {
        let hdr = format!(
            "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            name,
            "0",
            "0",
            "0",
            "100644",
            data.len()
        );
        assert_eq!(hdr.len(), 60, "ar 头必须是 60 字节");
        out.extend_from_slice(hdr.as_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
    }

    let control = tar_bytes(
        "./control",
        b"Package: demo\nVersion: 1.0\nArchitecture: all\n",
    );
    let data_tar = tar_bytes("./usr/share/demo/hello.txt", b"hello deb");
    let mut deb_bytes = b"!<arch>\n".to_vec();
    ar_add(&mut deb_bytes, "debian-binary", b"2.0\n");
    ar_add(&mut deb_bytes, "control.tar", &control);
    ar_add(&mut deb_bytes, "data.tar", &data_tar);
    let deb = root.join("demo.deb");
    fs::write(&deb, &deb_bytes).unwrap();

    match crate::preview::load(&deb) {
        crate::preview::Preview::List { items, .. } => {
            assert!(items.iter().any(|i| i.name.ends_with("control.tar")));
            assert!(items.iter().any(|i| i.name.ends_with("data.tar")));
        }
        _ => panic!("DEB 目录读取失败"),
    }

    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let mut top = PathBuf::new();
    let res = extract(
        &pool,
        &deb,
        &out,
        &Progress::new(),
        None,
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert_eq!(res.files, 2, "DEB 应解出 control.tar 与 data.tar");
    fn find(dir: &Path, name: &str) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p, name) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == name).unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    assert_eq!(
        fs::read(find(&out, "control.tar").unwrap()).unwrap(),
        control
    );
    assert_eq!(fs::read(find(&out, "data.tar").unwrap()).unwrap(), data_tar);
    let _ = fs::remove_dir_all(&root);
}
#[test]
fn volume_join_reuses_cached_merge() {
    let root = std::env::temp_dir().join(format!("mio-vol-cache-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let first = root.join("vol.7z.001");
    fs::write(&first, b"AAA").unwrap();
    fs::write(root.join("vol.7z.002"), b"BBB").unwrap();

    let j1 = join_volumes(&first, None).unwrap().unwrap();
    let p1 = j1.path().to_path_buf();
    assert_eq!(fs::read(&p1).unwrap(), b"AAABBB");
    drop(j1);

    // 第二次命中缓存：路径不变，文件还在
    let j2 = join_volumes(&first, None).unwrap().unwrap();
    assert_eq!(p1, j2.path());
    drop(j2);

    // 改动第二卷：大小变了，必须重拼
    fs::write(root.join("vol.7z.002"), b"CCCC").unwrap();
    let j3 = join_volumes(&first, None).unwrap().unwrap();
    assert_ne!(p1, j3.path());
    assert_eq!(fs::read(j3.path()).unwrap(), b"AAACCCC");
    let _ = fs::remove_dir_all(&root);
}

/// 选中解压：CAB 里只取 a.txt，b.txt 不能跟着出来。
#[test]
fn extracts_selected_cab_entries() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let makecab = Path::new("C:\\Windows\\System32\\makecab.exe");
    if !makecab.is_file() {
        eprintln!("跳过：系统没有 makecab.exe");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-cab-sel-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.txt"), b"AAA").unwrap();
    fs::write(root.join("b.txt"), b"BBB").unwrap();
    fs::write(
        root.join("files.ddf"),
        ".Set CabinetNameTemplate=out.cab\n\
         .Set DiskDirectoryTemplate=.\n\
         .Set CompressionType=MSZIP\n\
         a.txt\nb.txt\n",
    )
    .unwrap();
    let ok = std::process::Command::new(makecab)
        .current_dir(&root)
        .args(["/F", "files.ddf"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = fs::remove_dir_all(&root);
        eprintln!("跳过：makecab 造双文件样本失败");
        return;
    }
    let cab = root.join("out.cab");
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let res = extract_entries(
        &cab,
        &out,
        &["a.txt".to_string()],
        None,
        &Progress::new(),
        &conflicts,
    )
    .unwrap();
    assert_eq!(res.files, 1);
    assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"AAA");
    assert!(!out.join("b.txt").exists(), "没选中的 b.txt 不该被解出");
    let _ = fs::remove_dir_all(&root);
}

/// 整包解压：CAB 用系统自带 makecab 造样本。
#[test]
fn extracts_cab_with_native_engine() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let makecab = Path::new("C:\\Windows\\System32\\makecab.exe");
    if !makecab.is_file() {
        eprintln!("跳过：系统没有 makecab.exe");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-cab-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let body = b"hello from cab\n".repeat(100);
    fs::write(root.join("hello.txt"), &body).unwrap();
    let ok = std::process::Command::new(makecab)
        .current_dir(&root)
        .args(["hello.txt", "out.cab"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = fs::remove_dir_all(&root);
        eprintln!("跳过：makecab 造样本失败");
        return;
    }
    let cab = root.join("out.cab");
    assert!(matches!(sniff(&cab).unwrap().container, Container::Native));
    // 预览列目录和整包解压共用同一张条目表
    let items = crate::engine::native::list(&cab).unwrap();
    assert!(
        items
            .iter()
            .any(|e| e.path.eq_ignore_ascii_case("hello.txt")),
        "CAB 条目里没有 hello.txt：{items:?}"
    );

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let mut top = PathBuf::new();
    let res = extract(
        &pool,
        &cab,
        &out,
        &Progress::new(),
        None,
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert!(res.files >= 1, "CAB 没有解出文件");
    fn find(dir: &Path) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == "hello.txt").unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    let got = find(&out).expect("解压后没找到 hello.txt");
    assert_eq!(fs::read(got).unwrap(), body);
    let _ = fs::remove_dir_all(&root);
}

/// WinZip 分卷命名：`.z01…zip` 与 `.zx01…zipx` 都要认，普通 ZIP 不能误判。
#[test]
fn winzip_split_zip_detects_volume_names() {
    let root = std::env::temp_dir().join(format!("mio-zsplit-name-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let z01 = root.join("pack.z01");
    let z02 = root.join("pack.z02");
    let zip = root.join("pack.zip");
    let plain = root.join("plain.zip");
    for p in [&z01, &z02, &zip, &plain] {
        fs::write(p, b"x").unwrap();
    }
    assert_eq!(winzip_split_zip(&z01), Some(zip.clone()));
    assert_eq!(winzip_split_zip(&zip), Some(zip.clone()));
    // 中间卷也指向最后一卷：用户在资源管理器里随手点中任意一卷都能开
    assert_eq!(winzip_split_zip(&z02), Some(zip));
    // 只有普通 ZIP 时不能当成分卷
    assert_eq!(winzip_split_zip(&plain), None);

    let zx = root.join("pack.zipx");
    let zx01 = root.join("pack.zx01");
    fs::write(&zx, b"x").unwrap();
    fs::write(&zx01, b"x").unwrap();
    assert_eq!(winzip_split_zip(&zx01), Some(zx));

    let _ = fs::remove_dir_all(&root);
}

/// ZIP 分卷往返：先写单文件再切成 WinZip `.z01…zip`，
/// 拼回去必须与单文件逐字节一致，且 7z.dll 从首卷/末卷都能列出并解出。
#[test]
fn creates_and_extracts_winzip_split_zip() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let root = std::env::temp_dir().join(format!("mio-zsplit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let mut x: u32 = 0x51ED_2701;
    let data: Vec<u8> = (0..200_000)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect();
    fs::write(root.join("blob.bin"), &data).unwrap();

    // 用 zip crate 直接造单文件，专门隔离切分与读取两条路径
    let single = root.join("onefile.zip");
    {
        let mut zw = zip::ZipWriter::new(File::create(&single).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        zw.start_file("blob.bin", opt).unwrap();
        zw.write_all(&data).unwrap();
        zw.finish().unwrap();
    }

    let last = root.join("split.zip");
    split_zip_volumes(&single, &last, 64 * 1024, &Progress::new()).unwrap();
    let merged = crate::engine::convert::merge(&last, "", &Progress::new()).unwrap();
    let mut archive = zip::ZipArchive::new(File::open(merged).unwrap()).unwrap();
    let mut decoded = Vec::new();
    archive
        .by_name("blob.bin")
        .unwrap()
        .read_to_end(&mut decoded)
        .unwrap();
    assert_eq!(decoded, data);
    drop(archive);
    let z01 = root.join("split.z01");
    assert!(z01.is_file(), "没有切出首卷 split.z01");
    assert_eq!(
        fs::metadata(&z01).unwrap().len(),
        64 * 1024,
        "除最后一卷外，每卷应恰好等于分卷大小"
    );
    // WinZip 分卷在首卷最前面放 4 字节标记，缺了它 WinZip / WinRAR 不认
    assert_eq!(fs::read(&z01).unwrap()[..4], [0x50, 0x4B, 0x07, 0x08]);

    // 卷名连续，且除末卷外体积一致
    let mut i = 1;
    while root.join(format!("split.z{i:02}")).is_file() {
        assert_eq!(
            fs::metadata(root.join(format!("split.z{i:02}")))
                .unwrap()
                .len(),
            64 * 1024
        );
        i += 1;
    }
    assert!(i > 1, "只切出一卷，测试样本不够大");

    // 界面上整组卷要算一个归档：从任意一卷进来都是同一个主卷、同一个名字、
    // 同一个卷数（解压清单只该剩一行）
    for p in [&z01, &last] {
        let v = volume_set(p).expect("分卷没被认成一组");
        assert_eq!(v.main, last, "{} 没归到主卷", p.display());
        assert_eq!(v.parts.len(), i as usize, "{} 的卷数不对", p.display());
        assert_eq!(v.label(), "split.zip");
        assert_eq!(v.kind(), format!("ZIP · 分卷 {i} 卷"));
    }

    // 首卷与末卷都要能列目录（7z.dll 自己按卷回调索要其余卷）
    for p in [&z01, &last] {
        match crate::preview::load(p) {
            crate::preview::Preview::List { items, .. } => assert!(
                items.iter().any(|e| e.name.ends_with("blob.bin")),
                "{} 的目录里没有 blob.bin",
                p.display()
            ),
            crate::preview::Preview::Failed(e) => panic!("预览分卷 ZIP 失败：{e}"),
            _ => panic!("分卷 ZIP 预览没有目录：{}", p.display()),
        }
    }

    // 从首卷整包解压，内容必须与原文件一致
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let mut top = PathBuf::new();
    let res = extract(
        &pool,
        &z01,
        &out,
        &Progress::new(),
        None,
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert!(res.files >= 1);
    fn find(dir: &Path) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == "blob.bin").unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    let got = find(&out).expect("分卷 ZIP 解压后没找到 blob.bin");
    assert_eq!(fs::read(got).unwrap(), data);
    let _ = fs::remove_dir_all(&root);
}

/// 分卷 RAR：unrar 高层不支持跨卷，必须从任意一卷都能列目录并完整解出。
/// 造样本依赖 WinRAR，未安装时跳过（与 makecab 的 CAB 用例同一口径）。
#[test]
fn extracts_split_rar_from_any_volume() {
    if !crate::engine::native::available() {
        eprintln!("跳过：没找到 7z.dll");
        return;
    }
    let configured = std::env::var_os("MIO_TEST_RAR").map(PathBuf::from);
    let Some(rar) = configured.as_deref().filter(|p| p.is_file()).or_else(|| {
        [
            "C:\\Program Files\\WinRAR\\rar.exe",
            "C:\\Program Files (x86)\\WinRAR\\rar.exe",
        ]
        .iter()
        .map(Path::new)
        .find(|p| p.is_file())
    }) else {
        eprintln!("跳过：没装 WinRAR");
        return;
    };
    let root = std::env::temp_dir().join(format!("mio-rsplit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let mut x: u32 = 0x9E37_79B9;
    let data: Vec<u8> = (0..200_000)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect();
    fs::write(root.join("blob.bin"), &data).unwrap();
    let ok = std::process::Command::new(rar)
        .current_dir(&root)
        .args(["a", "-v64k", "-m0", "-ep", "split.rar", "blob.bin"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok || !root.join("split.part1.rar").is_file() {
        let _ = fs::remove_dir_all(&root);
        eprintln!("跳过：WinRAR 造分卷样本失败");
        return;
    }

    // 中间卷列目录：unrar 一旦触碰跨卷就会失败，这里必须走原生引擎
    let mid = root.join("split.part2.rar");
    assert!(mid.is_file(), "没有切出 split.part2.rar");
    match crate::preview::load(&mid) {
        crate::preview::Preview::List { items, .. } => assert!(
            items.iter().any(|e| e.name.ends_with("blob.bin")),
            "分卷 RAR 目录里没有 blob.bin"
        ),
        crate::preview::Preview::Failed(e) => panic!("预览分卷 RAR 失败：{e}"),
        _ => panic!("分卷 RAR 预览没有目录"),
    }

    // 从中间卷整包解压，内容必须完整
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let conflicts = Conflicts::with_policy(ConflictAct::Skip);
    let mut top = PathBuf::new();
    let res = extract(
        &pool,
        &mid,
        &out,
        &Progress::new(),
        None,
        &conflicts,
        &mut top,
    )
    .unwrap();
    assert!(res.files >= 1);
    fn find(dir: &Path) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = find(&p) {
                    return Some(f);
                }
            } else if p.file_name().map(|n| n == "blob.bin").unwrap_or(false) {
                return Some(p);
            }
        }
        None
    }
    let got = find(&out).expect("分卷 RAR 解压后没找到 blob.bin");
    assert_eq!(fs::read(got).unwrap(), data);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn zip_store_plain_and_aes_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = root.join("source.bin");
    let data = vec![0x65; (1 << 20) + 7];
    fs::write(&src, &data).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    for (level, pw) in [(0, None), (0, Some("test")), (5, None), (5, Some("test"))] {
        let path = root.join("one.zip");
        create_zip(
            &pool,
            std::slice::from_ref(&src),
            &path,
            level,
            &Progress::new(),
            pw,
        )
        .unwrap();
        if pw.is_some() {
            let dest = root.join("wrong-password");
            fs::create_dir_all(&dest).unwrap();
            fs::write(dest.join("source.bin"), b"original").unwrap();
            for bad in [None, Some("incorrect")] {
                assert!(extract(
                    &pool,
                    &path,
                    &dest,
                    &Progress::new(),
                    bad,
                    &Conflicts::with_policy(ConflictAct::Overwrite),
                    &mut PathBuf::new()
                )
                .is_err());
                assert_eq!(fs::read(dest.join("source.bin")).unwrap(), b"original");
            }
        }
        let mut ar = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut e = ar
            .by_index_decrypt(0, pw.unwrap_or_default().as_bytes())
            .unwrap();
        assert_eq!(e.encrypted(), pw.is_some());
        assert_eq!(
            e.compression(),
            if level == 0 {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            }
        );
        let mut decoded = Vec::new();
        e.read_to_end(&mut decoded).unwrap();
        assert_eq!(decoded, data);
        if level == 0 {
            let split = root.join(if pw.is_some() { "aes.zip" } else { "plain.zip" });
            split_zip_volumes(&path, &split, 512 * 1024, &Progress::new()).unwrap();
            let out = root.join(if pw.is_some() { "aes-out" } else { "plain-out" });
            extract(
                &pool,
                &split,
                &out,
                &Progress::new(),
                pw,
                &Conflicts::with_policy(ConflictAct::Overwrite),
                &mut PathBuf::new(),
            )
            .unwrap();
            assert_eq!(fs::read(out.join("source.bin")).unwrap(), data);
        }
    }
}

#[test]
fn zip_mixed_native_extract() {
    // Python zipfile 写入的 Deflate + LZMA，每项内容等于文件名。
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("mixed.zip");
    fs::write(&path, include_bytes!("../../../tests/data/mixed-lzma.zip")).unwrap();
    let mut ar = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
    assert_eq!(
        zip_plan(
            &mut ar,
            &Progress::new(),
            None,
            Some(&["plain.txt".to_owned()].into_iter().collect())
        )
        .unwrap(),
        Some(9)
    );
    assert_eq!(
        zip_plan(&mut ar, &Progress::new(), None, None).unwrap(),
        None
    );
    let conflicts = Conflicts::with_policy(ConflictAct::Overwrite);
    let out = root.path().join("selected");
    extract_entries(
        &path,
        &out,
        &["other.txt".into()],
        None,
        &Progress::new(),
        &conflicts,
    )
    .unwrap();
    assert_eq!(fs::read(out.join("other.txt")).unwrap(), b"other.txt");
    assert!(!out.join("plain.txt").exists());
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let mut top = PathBuf::new();
    extract(
        &pool,
        &path,
        &root.path().join("all"),
        &Progress::new(),
        None,
        &conflicts,
        &mut top,
    )
    .unwrap();
    for name in ["plain.txt", "other.txt"] {
        assert_eq!(fs::read(top.join(name)).unwrap(), name.as_bytes());
    }
}

#[test]
fn advanced_codecs_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let src = root.join("data.txt");
    let data = b"archive data".repeat(2000);
    fs::write(&src, &data).unwrap();
    for zip in [true, false] {
        for codec in 1..=3 {
            for password in [None, Some("test")] {
                let tag = format!("{zip}-{codec}-{}", password.is_some());
                let path = root.join(format!("{tag}.{}", if zip { "zip" } else { "7z" }));
                let inputs = std::slice::from_ref(&src);
                if zip {
                    create_zip_method(&pool, inputs, &path, 5, &Progress::new(), password, codec)
                        .unwrap();
                    let mut ar = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
                    let e = ar.by_index_raw(0).unwrap();
                    assert_eq!(e.encrypted(), password.is_some());
                    assert_eq!(
                        e.compression(),
                        [
                            zip::CompressionMethod::ZSTD,
                            zip::CompressionMethod::BZIP2,
                            zip::CompressionMethod::LZMA
                        ][codec as usize - 1]
                    );
                } else {
                    super::super::native::create_encoded(
                        inputs,
                        &path,
                        super::super::native::SevenZOptions {
                            level: 5,
                            threads: 2,
                            password,
                            header_encrypt: true,
                            solid: true,
                            dict_mb: 16,
                        },
                        &Progress::new(),
                        codec,
                        false,
                    )
                    .unwrap();
                }
                if zip {
                    let tail = root.join(format!("split-{tag}.zip"));
                    split_zip_volumes(&path, &tail, 128, &Progress::new()).unwrap();
                    let dest = root.join(format!("split-{tag}"));
                    extract(
                        &pool,
                        &tail,
                        &dest,
                        &Progress::new(),
                        password,
                        &Conflicts::with_policy(ConflictAct::Overwrite),
                        &mut PathBuf::new(),
                    )
                    .unwrap_or_else(|e| panic!("split {tag}: {e:?}"));
                    assert_eq!(fs::read(dest.join("data.txt")).unwrap(), data);
                }
                let first = root.join(format!("{tag}.7z.001"));
                let path = if zip {
                    path
                } else {
                    split_volumes(&path, &first, 80, &Progress::new()).unwrap();
                    assert_eq!(join_volumes(&first, None).unwrap().unwrap().path(), first);
                    first
                };
                let out = root.join(&tag);
                extract(
                    &pool,
                    &path,
                    &out,
                    &Progress::new(),
                    password,
                    &Conflicts::with_policy(ConflictAct::Overwrite),
                    &mut PathBuf::new(),
                )
                .unwrap_or_else(|e| panic!("{tag}: {e:?}"));
                assert_eq!(fs::read(out.join("data.txt")).unwrap(), data);
            }
        }
    }
}

#[test]
fn numeric_volume_guards() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("input");
    fs::write(&src, [1; 1024]).unwrap();
    let first = dir.path().join("sample.tar.001");
    let second = first.with_extension("002");
    fs::write(&second, "original").unwrap();
    assert!(split_volumes(&src, &first, 256, &Progress::new()).is_err());
    assert_eq!(fs::read(&second).unwrap(), b"original");
    assert!(!first.exists());
    fs::remove_file(second).unwrap();
    let p = Progress::new();
    p.cancel();
    assert!(split_volumes(&src, &first, 256, &p).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    fs::write(&first, "first").unwrap();
    fs::write(first.with_extension("004"), "fourth").unwrap();
    assert!(join_volumes(&first, None).is_err());
}
