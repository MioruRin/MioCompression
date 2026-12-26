//! File kinds used by the application and its shell command provider.
//! Only the product registers types. Detection must still verify actual input.
/// 我们接管（或试图接管）的格式。顺序与图标清单保持一致。
pub struct Kind {
    pub ext: &'static str,
    pub desc: &'static str,
}

pub const KINDS: &[Kind] = &[
    Kind {
        ext: "csa",
        desc: "CSA 归档",
    },
    Kind {
        ext: "zip",
        desc: "ZIP 压缩文件",
    },
    Kind {
        ext: "rar",
        desc: "RAR 压缩文件",
    },
    Kind {
        ext: "7z",
        desc: "7z 压缩文件",
    },
    Kind {
        ext: "tar",
        desc: "TAR 归档",
    },
    Kind {
        ext: "gz",
        desc: "GZip 压缩文件",
    },
    Kind {
        ext: "xz",
        desc: "XZ 压缩文件",
    },
    Kind {
        ext: "bz2",
        desc: "BZip2 压缩文件",
    },
    Kind {
        ext: "zst",
        desc: "Zstandard 压缩文件",
    },
    Kind {
        ext: "lz4",
        desc: "LZ4 压缩文件",
    },
    Kind {
        ext: "br",
        desc: "Brotli 压缩文件",
    },
    Kind {
        ext: "sz",
        desc: "Snappy 压缩文件",
    },
    Kind {
        ext: "iso",
        desc: "光盘映像",
    },
    Kind {
        ext: "cab",
        desc: "CAB 压缩文件",
    },
    Kind {
        ext: "lzh",
        desc: "LZH 压缩文件",
    },
    Kind {
        ext: "cpio",
        desc: "CPIO 归档",
    },
    Kind {
        ext: "deb",
        desc: "Debian 安装包",
    },
    Kind {
        ext: "rpm",
        desc: "RPM 安装包",
    },
    Kind {
        ext: "wim",
        desc: "WIM 映像",
    },
];

/// Extra archive suffixes understood by preview without taking over an association.
pub fn is_archive_extension(ext: &str) -> bool {
    // The shell must not scan a directory to decide whether to show a command.
    // Limit unqualified numeric candidates to the registered .001–.099 / .z01–.z99 sets.
    let volume = matches!(ext.as_bytes(), [b'z' | b'Z' | b'0', a, b]
        if a.is_ascii_digit() && b.is_ascii_digit() && (*a, *b) != (b'0', b'0'));
    volume
        || KINDS.iter().any(|k| k.ext.eq_ignore_ascii_case(ext))
        || ["tgz", "img", "lha", "udeb", "swm", "esd"]
            .iter()
            .any(|alias| alias.eq_ignore_ascii_case(ext))
}

#[test]
fn all_registered_types_have_archive_actions() {
    for kind in KINDS {
        assert!(!kind.desc.is_empty());
        assert!(is_archive_extension(&kind.ext.to_ascii_uppercase()));
    }
    assert!(!is_archive_extension("txt"));
}
