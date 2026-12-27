//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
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
