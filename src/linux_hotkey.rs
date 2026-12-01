//! Atalho global no Linux via portal `GlobalShortcuts` (KDE implementa).

use ashpd::desktop::CreateSessionOptions;
use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
use futures_util::{StreamExt, TryStreamExt};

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
    // tudo na mesma conexão: o portal entrega o sinal Activated direto para
    // a conexão da sessão, então escutar em outra conexão nunca recebe nada
    let connection = match zbus::Connection::session().await {
        Ok(connection) => connection,
        Err(err) => {
            eprintln!("HashiMemo: barramento indisponível: {err}");
            return;
        }
    };
    if let Ok(app_id) = "com.weslinsx.hashimemo".parse()
        && let Err(err) =
            ashpd::register_host_app_with_connection(connection.clone(), app_id).await
    {
        eprintln!("HashiMemo: registro no portal falhou: {err}");
    }
    let shortcuts = match GlobalShortcuts::with_connection(connection.clone()).await {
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

    let mut stream = zbus::MessageStream::from(&connection);
    loop {
        let Ok(Some(message)) = stream.try_next().await else {
            break;
        };
        if message.header().member().map(|name| name.as_str()) != Some("Activated") {
            continue;
        }
        let parsed = message.body().deserialize::<(
            zbus::zvariant::OwnedObjectPath,
            String,
            u64,
            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        )>();
        let shortcut_id = match parsed {
            Ok((_, id, _, _)) => id,
            Err(err) => {
                if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
                    eprintln!("HashiMemo: sinal do portal ilegível: {err}");
                }
                continue;
            }
        };
        if std::env::var("HASHIMEMO_DEBUG_INPUT").is_ok() {
            eprintln!("HashiMemo: portal ativou {shortcut_id:?}");
        }
        if shortcut_id == ACTION {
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
