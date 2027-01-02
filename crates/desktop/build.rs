//! The example needs the same manifest as Skew: without it Windows takes a program for an old one, and lets no window
//! that fades lie inside of another.
fn main() {
    let file = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../shell/res/skew.manifest");
    println!("cargo:rerun-if-changed={}", file.display());
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        println!("cargo:rustc-link-arg-examples=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-examples=/MANIFESTINPUT:{}", file.display());
    }
}
