fn main() {
    // Luôn chạy lại build.rs để cập nhật version theo thời gian thực khi build
    println!("cargo:rerun-if-changed=build_timestamp_always_refresh");

    let now = chrono::Local::now();
    let version = now.format("%y.%m%d.%H%M").to_string();
    println!("cargo:rustc-env=APP_VERSION={}", version);

    #[cfg(windows)]
    if std::env::var("SKIP_WINRES").is_ok() {
        println!("cargo:warning=SKIP_WINRES duoc bat: bo qua nhung icon va manifest.");
    } else {
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("assets/app.ico").exists() {
            res.set_icon("assets/app.ico");
        }
        if std::path::Path::new("assets/app.manifest").exists() {
            res.set_manifest_file("assets/app.manifest");
        }

        // Cập nhật version dạng số (FILEVERSION / PRODUCTVERSION) cho tab Details trên Windows
        let yy: u64 = now.format("%y").to_string().parse().unwrap_or(0);
        let mmdd: u64 = now.format("%m%d").to_string().parse().unwrap_or(0);
        let hhmm: u64 = now.format("%H%M").to_string().parse().unwrap_or(0);
        let packed_ver = (yy << 48) | (mmdd << 32) | (hhmm << 16);
        res.set_version_info(winres::VersionInfo::FILEVERSION, packed_ver);
        res.set_version_info(winres::VersionInfo::PRODUCTVERSION, packed_ver);

        res.set("ProductName", "TimeCore Attendance");
        res.set("FileDescription", "TimeCore Attendance");
        res.set("CompanyName", "DanhCP");
        res.set("LegalCopyright", "Lưu hành nội bộ");
        res.set("OriginalFilename", "timecore-attendance.exe");
        res.set("InternalName", "timecore-attendance");
        res.set("ProductVersion", &version);
        res.set("FileVersion", &version);
        match res.compile() {
            Ok(_) => {
                // Khi crate có cả lib.rs và main.rs, linker trên windows-gnu có thể bỏ qua
                // libresource.a nếu không truyền trực tiếp object/resource vào binary.
                // Lưu ý: KHÔNG truyền resource.lib trên MSVC vì winres đã tự link, truyền thêm sẽ gây
                // lỗi duplicate resource (CVTRES CVT1100 / LNK1123).
                let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
                if target_env == "gnu" {
                    if let Ok(out_dir) = std::env::var("OUT_DIR") {
                        let p = std::path::Path::new(&out_dir).join("resource.o");
                        if p.exists() {
                            println!("cargo:rustc-link-arg-bin=timecore-attendance={}", p.display());
                        }
                    }
                }
            }
            Err(e) => {
                println!("cargo:warning=Không thể nhúng Windows resource (icon/manifest): {}", e);
            }
        }
    }
}
