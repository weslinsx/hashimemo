//! Atalho global no Linux via portal `GlobalShortcuts` (KDE implementa).

use ashpd::desktop::CreateSessionOptions;
use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
use futures_util::{StreamExt, TryStreamExt};

#[zbus::proxy(
    interface = "org.freedesktop.portal.GlobalShortcuts",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait PortalShortcuts {
    #[zbus(signal)]
    fn activated(
        session: zbus::zvariant::ObjectPath<'_>,
        shortcut_id: String,
        timestamp: u64,
        options: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
    );
}

const ACTION: &str = "toggle";
const FRIENDLY: &str = "Mostrar/ocultar HashiMemo";

pub fn start(spec: String) {
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(async move {
            portal(&spec).await;
        });
    });
}

async fn portal(spec: &str) {
    if let Ok(app_id) = "com.weslinsx.hashimemo".parse()
        && let Err(err) = ashpd::register_host_app(app_id).await
    {
        eprintln!("HashiMemo: registro no portal falhou: {err}");
    }
    let shortcuts = match GlobalShortcuts::new().await {
        Ok(shortcuts) => shortcuts,
        Err(err) => {
            eprintln!("HashiMemo: portal GlobalShortcuts indisponível: {err}");
            return;
        }
    };
    let session = match shortcuts.create_session(CreateSessionOptions::default()).await {
        Ok(session) => session,
        Err(err) => {
            eprintln!("HashiMemo: sessão do portal falhou: {err}");
            return;
        }
    };
    let trigger = to_trigger(spec);
    let shortcut = NewShortcut::new(ACTION, FRIENDLY).preferred_trigger(trigger.as_deref());
    let request = match shortcuts
        .bind_shortcuts(&session, &[shortcut], None, BindShortcutsOptions::default())
        .await
    {
        Ok(request) => request,
        Err(err) => {
            eprintln!("HashiMemo: bind do atalho falhou: {err}");
            return;
        }
    };
    if let Err(err) = request.response() {
        eprintln!("HashiMemo: portal recusou o atalho: {err}");
        return;
    }
    eprintln!("HashiMemo: atalho global registrado via portal");

    let listener = match zbus::Connection::session().await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("HashiMemo: barramento indisponível: {err}");
            return;
        }
    };
    let proxy = match PortalShortcutsProxy::new(&listener).await {
        Ok(proxy) => proxy,
        Err(err) => {
            eprintln!("HashiMemo: assinatura do portal falhou: {err}");
            return;
        }
    };
    let mut activated = match proxy.receive_activated().await {
        Ok(activated) => activated,
        Err(err) => {
            eprintln!("HashiMemo: escuta do portal falhou: {err}");
            return;
        }
    };
    while let Some(signal) = activated.next().await {
        let Ok(args) = signal.args() else {
            continue;
        };
        if args.shortcut_id == ACTION {
            crate::platform::request_toggle();
        }
    }
}

/// "Ctrl+Alt+N" -> "CTRL+ALT+n", o formato que o portal espera.
fn to_trigger(spec: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in spec.split('+').map(str::trim).filter(|part| !part.is_empty()) {
        let upper = part.to_uppercase();
        parts.push(match upper.as_str() {
            "CTRL" | "CONTROL" => "CTRL".to_string(),
            "ALT" => "ALT".to_string(),
            "SHIFT" => "SHIFT".to_string(),
            "WIN" | "SUPER" | "META" => "LOGO".to_string(),
            _ => part.to_lowercase(),
        });
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("+"))
    }
}
