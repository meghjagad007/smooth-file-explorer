//! Gives the program its icon, its manifest and what Windows says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/files.ico")
        .set_manifest_file("res/files.manifest")
        .set("ProductName", "Smooth File Explorer")
        .set("FileDescription", "Smooth File Explorer")
        .set("CompanyName", "Smooth File Explorer")
        .set("OriginalFilename", "smooth-file-explorer.exe")
        .set("InternalName", "smooth-file-explorer")
        .set("LegalCopyright", "Smooth contributors and meghjagad007, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
