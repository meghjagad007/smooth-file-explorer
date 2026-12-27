//! Gives the program its icon, its manifest and what Windows says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/files.ico")
        .set_manifest_file("res/files.manifest")
        .set("ProductName", "Isles")
        .set("FileDescription", "Isles")
        .set("CompanyName", "Isles")
        .set("OriginalFilename", "isles.exe")
        .set("InternalName", "isles")
        .set("LegalCopyright", "Smooth contributors and meghjagad007, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
