fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        let icon = std::path::Path::new("../../build/icon.ico");
        if icon.exists() {
            res.set_icon(icon.to_str().unwrap());
            println!("cargo:rerun-if-changed=../../build/icon.ico");
        }
        res.set("ProductName", "lolPing");
        res.set("FileDescription", "lolPing — Desktop Signal & Spray Wheel");
        // Note: gpui-fast-windows already embeds the PerMonitorV2 Windows MANIFEST (ID 1).
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {e}");
        }
    }
}
