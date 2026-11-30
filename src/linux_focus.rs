//! Rastreio da janela ativa via script do KWin, para capturar a última janela
//! estrangeira (a que você usava antes de clicar no HashiMemo).

use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default)]
pub struct WinInfo {
    pub uuid: String,
    pub caption: String,
    pub class: String,
}

static CURRENT: Mutex<Option<WinInfo>> = Mutex::new(None);
static LAST_FOREIGN: Mutex<Option<WinInfo>> = Mutex::new(None);
static READY: OnceLock<bool> = OnceLock::new();

fn is_self(class: &str, caption: &str) -> bool {
    let class = class.to_lowercase();
    let caption = caption.to_lowercase();
    class.contains("hashi") || caption.contains("hashimemo")
}

struct Tracker;

#[zbus::interface(name = "com.weslinsx.hashimemo.Tracker")]
impl Tracker {
    fn show(&self) {
        crate::platform::request_show();
    }

    fn active(&self, uuid: String, caption: String, class: String) {
        let info = WinInfo {
            uuid,
            caption,
            class,
        };
        if !is_self(&info.class, &info.caption)
            && let Ok(mut slot) = LAST_FOREIGN.lock()
        {
            *slot = Some(info.clone());
        }
        if let Ok(mut slot) = CURRENT.lock() {
            *slot = Some(info);
        }
    }
}

pub fn run_script(source: &str, name: &str) {
    let path = std::env::temp_dir().join(format!("{name}.js"));
    if std::fs::write(&path, source).is_err() {
        return;
    }
    let _ = std::process::Command::new("qdbus6")
        .args([
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting.unloadScript",
            name,
        ])
        .output();
    let _ = std::process::Command::new("qdbus6")
        .args([
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting.loadScript",
        ])
        .arg(&path)
        .arg(name)
        .output();
    let _ = std::process::Command::new("qdbus6")
        .args([
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting.start",
        ])
        .output();
}

/// Sobe o serviço D-Bus e instala o script que informa a janela ativa.
pub fn start() {
    if READY.set(true).is_err() {
        return;
    }
    std::thread::spawn(|| {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(async {
            let Ok(builder) = zbus::connection::Builder::session() else {
                return;
            };
            let Ok(builder) = builder.name("com.weslinsx.hashimemo") else {
                return;
            };
            let Ok(builder) = builder.serve_at("/Tracker", Tracker) else {
                return;
            };
            let Ok(connection) = builder.build().await else {
                return;
            };
            install();
            std::future::pending::<()>().await;
            drop(connection);
        });
    });
}

fn install() {
    let source = r#"
function send(w) {
    if (!w) return;
    callDBus("com.weslinsx.hashimemo", "/Tracker", "com.weslinsx.hashimemo.Tracker", "Active",
        String(w.internalId || ""), String(w.caption || ""), String(w.resourceClass || ""));
}
workspace.windowActivated.connect(send);
send(workspace.activeWindow);
"#;
    run_script(source, "hashimemo-tracker");
}

/// Pede à instância que já está rodando para aparecer.
pub fn request_show() -> bool {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };
    runtime.block_on(async {
        let Ok(connection) = zbus::Connection::session().await else {
            return false;
        };
        connection
            .call_method(
                Some("com.weslinsx.hashimemo"),
                "/Tracker",
                Some("com.weslinsx.hashimemo.Tracker"),
                "Show",
                &(),
            )
            .await
            .is_ok()
    })
}

/// Encosta a janela flutuante na direita, na altura da área útil (o KWin
/// posiciona janelas xdg onde quer; só um script do próprio KWin consegue
/// devolvê-la para a borda).
pub fn place_floating(width: i32) {
    std::thread::spawn(move || {
        for delay in [220u64, 650] {
            std::thread::sleep(std::time::Duration::from_millis(delay));
            let script = format!(
                r#"
const a = workspace.clientArea(2, workspace.activeScreen, workspace.currentDesktop);
for (const w of workspace.windowList()) {{
    if (String(w.resourceClass) === "HashiMemo") {{
        w.frameGeometry = {{x: a.x + a.width - {width}, y: a.y, width: {width}, height: a.height}};
    }}
}}
"#
            );
            run_script(&script, "hashimemo-place");
        }
    });
}

pub fn last_foreign() -> Option<WinInfo> {
    LAST_FOREIGN.lock().ok().and_then(|slot| slot.clone())
}

pub fn current_uuid() -> Option<String> {
    CURRENT
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|info| info.uuid.clone()))
}

/// Traz a janela de volta ao foco (usado antes e depois da captura).
pub fn activate(uuid: &str) {
    if uuid.is_empty() {
        return;
    }
    let source = format!(
        "const alvo = {uuid:?};\nfor (const w of workspace.windowList()) {{ if (String(w.internalId) === alvo) {{ workspace.activeWindow = w; }} }}\n",
    );
    run_script(&source, "hashimemo-activate");
}

/// Espera a janela virar a ativa (até o limite em milissegundos).
pub fn wait_active(uuid: &str, millis: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(millis);
    while std::time::Instant::now() < deadline {
        if current_uuid().as_deref() == Some(uuid) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    false
}
