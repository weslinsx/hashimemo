fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=src");
    // carimbo do build: mostra na tela de ajustes qual binário está rodando
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stamp = format_stamp(agora);
    println!("cargo:rustc-env=BUILD_STAMP={stamp}");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let mut res = winresource::WindowsResource::new();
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

/// UTC no formato AAAA-MM-DD HH:MM, sem dependência externa.
fn format_stamp(secs: u64) -> String {
    let dias = secs / 86_400;
    let resto = secs % 86_400;
    let (hora, minuto) = (resto / 3600, (resto % 3600) / 60);
    let (mut ano, mut dias_restantes) = (1970i64, dias as i64);
    loop {
        let bissexto = (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0;
        let tamanho = if bissexto { 366 } else { 365 };
        if dias_restantes < tamanho {
            break;
        }
        dias_restantes -= tamanho;
        ano += 1;
    }
    let bissexto = (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0;
    let meses = [31, if bissexto { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut mes = 0;
    while dias_restantes >= meses[mes] {
        dias_restantes -= meses[mes];
        mes += 1;
    }
    format!("{ano:04}-{:02}-{:02} {hora:02}:{minuto:02}", mes + 1, dias_restantes + 1)
}
