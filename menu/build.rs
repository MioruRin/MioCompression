fn main() {
    // COM loads these entry points dynamically. No client links an import library.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-cdylib=/NOIMPLIB");
    }
}
