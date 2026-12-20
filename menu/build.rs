fn main() {
    // COM loads these entry points dynamically. No client links an import library.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let exports = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("exports.def");
        println!("cargo:rerun-if-changed=exports.def");
        println!("cargo:rustc-link-arg-cdylib=/DEF:{}", exports.display());
        println!("cargo:rustc-link-arg-cdylib=/NOIMPLIB");
    }
}
