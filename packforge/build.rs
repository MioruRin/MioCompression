//! 给 exe 嵌一个图标和版本信息。
//!
//! 为什么需要这一步：窗口图标是运行时用 `IconData` 设的，只影响任务栏和标题栏；
//! 资源管理器里显示的是 **PE 资源段** 里的图标——没有就只能看到一张白纸。而
//! Windows 的图标/版本资源必须由资源编译器（rc.exe）产出，Rust 自身写不了。
//!
//! 所以这里在构建时找系统里的 rc.exe 编一份 .res，再交给链接器合进 exe。
//! 找不到 rc.exe 时只警告、不让构建失败：图标是锦上添花，不该阻断开发。

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    for input in [
        ".cargo/config.toml",
        "shared",
        "platform/src",
        "platform/Cargo.toml",
        "sfx/src",
        "file-ports/src",
        "file-ports/Cargo.toml",
        "sfx/service/Cargo.toml",
        "vendor/mioui",
        "sfx/Cargo.toml",
        "sfx/Cargo.lock",
    ] {
        println!("cargo:rerun-if-changed={input}");
    }
    let status = Command::new(std::env::var_os("CARGO").unwrap())
        .args(["build", "--locked", "--release", "--target-dir", "target"])
        // Always resolve the stub's flags from packforge/.cargo in the child.
        // Invocations from the repository root otherwise override them with an
        // empty encoded list and replace the shared release stub on disk.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CLIPPY_ARGS")
        .current_dir("sfx")
        .status()
        .expect("构建自解压模块");
    assert!(status.success(), "无法构建自解压模块");
    println!("cargo:rerun-if-changed=res/miocompression.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=没找到 rc.exe（Windows SDK），本次构建跳过 exe 图标资源");
        return;
    };

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    // 不用 canonicalize：它返回 `\\?\C:\...` 形式，rc.exe 认不出这种前缀，
    // 只会安静地失败并把错误写进 stdout。
    let root = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let icon = root.join("res").join("miocompression.ico");
    if !icon.is_file() {
        println!("cargo:warning=res/miocompression.ico 不存在，跳过 exe 图标资源");
        return;
    }

    // rc 的字符串里反斜杠是转义符：`\2` 会被吃成控制字符，路径直接找不到文件。
    // 必须把每个分隔符写成 `\\`。
    let icon_lit = icon.display().to_string().replace('\\', "\\\\");

    let version = env!("CARGO_PKG_VERSION");
    let numeric = version.replace('.', ",");
    let script = format!(
        "#pragma code_page(65001)\n\
         1 ICON \"{}\"\n\
         \n\
         1 VERSIONINFO\n\
         FILEVERSION {numeric},0\n\
         PRODUCTVERSION {numeric},0\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
         \x20 BLOCK \"StringFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   BLOCK \"080404b0\"\n\
         \x20   BEGIN\n\
         \x20     VALUE \"FileDescription\", \"MioCompression 压缩工坊\"\n\
         \x20     VALUE \"ProductName\", \"MioCompression\"\n\
         \x20     VALUE \"FileVersion\", \"{version}.0\"\n\
         \x20     VALUE \"ProductVersion\", \"{version}.0\"\n\
         \x20     VALUE \"OriginalFilename\", \"MioCompression.exe\"\n\
         \x20   END\n\
         \x20 END\n\
         \x20 BLOCK \"VarFileInfo\"\n\
         \x20 BEGIN\n\
         \x20   VALUE \"Translation\", 0x804, 1200\n\
         \x20 END\n\
         END\n",
        icon_lit
    );

    let rcfile = out.join("app.rc");
    let res = out.join("app.res");
    if std::fs::write(&rcfile, script).is_err() {
        println!("cargo:warning=写入 app.rc 失败，跳过 exe 图标资源");
        return;
    }

    // /nologo 少一行版权输出；/fo 指定输出文件（路径含空格，用参数数组传不会拆开）
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&rcfile)
        .status();

    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", res.display()),
        Ok(s) => println!("cargo:warning=rc.exe 返回 {s}，exe 将没有图标"),
        Err(e) => println!("cargo:warning=调用 rc.exe 失败（{e}），exe 将没有图标"),
    }
}

/// 在 Windows SDK 里找 rc.exe：优先版本号最大的那份，避免拿到很老的 SDK。
fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PACKFORGE_RC") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for e in std::fs::read_dir(kits).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let mut parts = name.split('.');
        let nums: Vec<u32> = parts.by_ref().filter_map(|x| x.parse().ok()).collect();
        if nums.len() < 2 {
            continue;
        }
        let cand = e.path().join("x64").join("rc.exe");
        if cand.is_file() {
            let better = best.as_ref().map(|(v, _)| nums > *v).unwrap_or(true);
            if better {
                best = Some((nums, cand));
            }
        }
    }
    best.map(|(_, p)| p)
}
