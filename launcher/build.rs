fn main() {
    slint_build::compile("ui/main.slint").expect("the screens have an error");
    println!("cargo::rerun-if-changed=assets/LuxLauncher.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/LuxLauncher.ico").set_manifest_file("assets/app.manifest");
        resource.set("ProductName", "LuxLauncher").set("FileDescription", "LuxLauncher").set("CompanyName", "zmalux");
        resource.compile().expect("the icon could not be added");
    }
}
