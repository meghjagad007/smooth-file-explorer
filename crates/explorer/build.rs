//! Gives the program its icon, its manifest and what Windows says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/files.ico")
        .set_manifest_file("res/files.manifest")
        .set("ProductName", "Smooth Explorer")
        .set("FileDescription", "Smooth Explorer")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "smooth-files.exe")
        .set("InternalName", "smooth-files")
        .set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
