fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = tauri_winres::WindowsResource::new();
        let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("icon.ico");
        res.set_icon(icon.to_string_lossy().as_ref());
        res.set("FileDescription", "HashiMemo");
        res.set("ProductName", "HashiMemo");
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        res.set("FileVersion", &version);
        res.set("ProductVersion", &version);
        res.compile().expect("winres");
    }
}
