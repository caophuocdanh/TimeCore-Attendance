fn main() {
    // Luôn chạy lại build.rs để cập nhật version theo thời gian thực khi build
    println!("cargo:rerun-if-changed=build_timestamp_always_refresh");

    let now = chrono::Local::now();
    let version = now.format("%y.%m%d.%H%M").to_string();
    println!("cargo:rustc-env=APP_VERSION={}", version);

    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("assets/app.ico").exists() {
            res.set_icon("assets/app.ico");
        }
        if std::path::Path::new("assets/app.manifest").exists() {
            res.set_manifest_file("assets/app.manifest");
        }
        res.set("ProductName", "Phần mềm Chấm công Đơn giản");
        res.set("FileDescription", "Phần mềm Chấm công Đơn giản");
        res.set("ProductVersion", &version);
        res.set("FileVersion", &version);
        if let Err(e) = res.compile() {
            println!("cargo:warning=Không thể nhúng Windows resource (icon/manifest): {}", e);
        }
    }
}
