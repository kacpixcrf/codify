#[cfg(windows)]
fn compile_windows_resources() {
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/icons/codify.ico")
        .set("ProductName", "Codify")
        .set("FileDescription", "Codify")
        .set("CompanyName", "kacpixcrf")
        .set("LegalCopyright", "Copyright (c) 2026 kacpixcrf");
    if let Err(error) = resource.compile() {
        panic!("failed to compile Windows resources: {error}");
    }
    println!("cargo:rerun-if-changed=assets/icons/codify.ico");
}

#[cfg(not(windows))]
fn compile_windows_resources() {}

fn main() {
    compile_windows_resources();
}
