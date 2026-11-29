//! Embeds the application icon and version details into the Windows executable.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("../../assets/icon.ico")
            .set("ProductName", "VoxForge")
            .set("FileDescription", "VoxForge live voice changer")
            .set("LegalCopyright", "MIT License");
        resource.compile().expect("embed Windows resources");
    }
}
