//! Иконка и манифест для Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/vigil.ico").set_manifest_file("assets/vigil.manifest");
        r.set("ProductName", "Vigil").set("FileDescription", "Vigil");
        if let Err(e) = r.compile() {
            println!("cargo:warning=иконка не встроена: {e}");
        }
    }
}
