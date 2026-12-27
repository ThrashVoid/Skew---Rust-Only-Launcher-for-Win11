//! Gives the program its icon, its manifest and what Explorer says about it, and puts the pictures of the store into it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    store();
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/skew.ico")
        .set_manifest_file("res/skew.manifest")
        .set("ProductName", "Skew")
        .set("FileDescription", "Skew")
        .set("CompanyName", "Skew contributors")
        .set("OriginalFilename", "skew.exe")
        .set("InternalName", "skew")
        .set("LegalCopyright", "Skew contributors, Smooth contributors. GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}

/// A list of `res/store` for `icons.rs`: the name of each picture without its ending, and what is in it.
fn store() {
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("res/store");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let lines: String = files.iter().map(|f| format!("({:?}, include_bytes!({f:?})),\n", f.file_stem().unwrap())).collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("store.rs");
    std::fs::write(out, format!("&[\n{lines}]")).unwrap();
}
