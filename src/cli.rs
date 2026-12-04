//! CLI do HashiMemo nativo: lê e escreve as mesmas notas que a janela monitora.
use std::{
    fs,
    io::{self, Write},
};

use crate::{settings::{load_settings, notes_dir}, store::{self, Note}};

const HELP: &str = "\
HashiMemo CLI

  hashimemo new [título] [--title T] [--group G] [--color C] [--body B]
  hashimemo list [--json]
  hashimemo read <id|prefixo|slug> [--json]
  hashimemo search <texto> [--json]
  hashimemo context [--notes N]
  hashimemo edit <id|prefixo|slug> [--title T] [--body B] [--append T] [--group G] [--color C]
  hashimemo rm <id|prefixo|slug>
  hashimemo sync
  hashimemo path
";

#[derive(Default)]
struct Args {
    positionals: Vec<String>,
    title: Option<String>,
    body: Option<String>,
    append: Option<String>,
    group: Option<String>,
    color: Option<String>,
    notes: Option<usize>,
    json: bool,
}

fn parse(args: &[String]) -> Args {
    let mut parsed = Args::default();
    let mut index = 1usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let next = args.get(index + 1).cloned();
        match arg {
            "--json" => {
                parsed.json = true;
                index += 1;
            }
            "--title" | "-t" => {
                parsed.title = next;
                index += 2;
            }
            "--body" | "-b" => {
                parsed.body = next;
                index += 2;
            }
            "--append" | "-a" => {
                parsed.append = next;
                index += 2;
            }
            "--group" | "-g" => {
                parsed.group = next;
                index += 2;
            }
            "--color" | "-c" => {
                parsed.color = next;
                index += 2;
            }
            "--notes" | "-n" => {
                parsed.notes = next.and_then(|value| value.parse().ok());
                index += 2;
            }
            other if other.starts_with("--") => {
                index += 1;
            }
            other if other.starts_with('-') => {
                index += 1;
            }
            other => {
                parsed.positionals.push(other.to_string());
                index += 1;
            }
        }
    }
    parsed
}

fn output() -> Box<dyn Write> {
    Box::new(io::stdout())
}

fn clip(text: &str, max: usize) -> String {
    let clean = text.replace(['\r', '\n'], " ");
    let mut out = String::new();
    for (index, ch) in clean.chars().enumerate() {
        if index >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn find(notes: &[Note], query: &str) -> Option<Note> {
    let wanted = query.to_lowercase();
    notes
        .iter()
        .find(|note| note.id == query)
        .or_else(|| notes.iter().find(|note| note.id.starts_with(&wanted)))
        .or_else(|| {
            notes.iter().find(|note| {
                note.path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(|stem| stem.to_lowercase().contains(&wanted))
                    .unwrap_or(false)
            })
        })
        .or_else(|| {
            notes
                .iter()
                .find(|note| note.title.to_lowercase().contains(&wanted))
        })
        .cloned()
}

fn print_list(out: &mut dyn Write, notes: &[Note]) {
    let _ = writeln!(out, "{:<10}  {:<44}  {:<16}  updated", "id", "título", "grupo");
    for note in notes {
        let _ = writeln!(
            out,
            "{:<10}  {:<44}  {:<16}  {}",
            &note.id[..8.min(note.id.len())],
            clip(&note.title, 44),
            clip(&note.group, 16),
            note.updated.get(..16).unwrap_or(&note.updated)
        );
    }
}

fn json_note(note: &Note, body: bool) -> serde_json::Value {
    let mut value = serde_json::json!({
        "id": note.id,
        "title": note.title,
        "group": note.group,
        "color": note.color,
        "pinned": note.pinned,
        "hidden": note.hidden,
        "remind_at": note.remind_at,
        "created": note.created,
        "updated": note.updated,
        "path": note.path.to_string_lossy(),
    });
    if body {
        value["body"] = serde_json::Value::String(note.body.clone());
    }
    value
}

fn save(note: &mut Note, out: &mut dyn Write) -> Result<(), String> {
    match store::save_note(note) {
        Ok(()) => {
            let _ = writeln!(out, "{}", note.path.to_string_lossy());
            Ok(())
        }
        Err(error) => Err(error),
    }
}

pub fn help() -> io::Result<()> {
    let mut out = output();
    out.write_all(HELP.as_bytes())?;
    out.flush()
}

#[cfg(windows)]
fn attach_console() {
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetStdHandle,
    };
    use windows::Win32::Storage::FileSystem::{
        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, CreateFileW,
    };
    unsafe {
        let existing = GetStdHandle(STD_OUTPUT_HANDLE).unwrap_or_default();
        if !existing.0.is_null() && existing != windows::Win32::Foundation::INVALID_HANDLE_VALUE {
            return;
        }
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        if let Ok(handle) = CreateFileW(
            windows::core::w!("CONOUT$"),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
            let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
        }
    }
}

#[cfg(not(windows))]
fn attach_console() {}

pub fn run() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first()?.as_str();
    if !matches!(
        command,
        "new" | "list" | "ls" | "read" | "show" | "search" | "context" | "edit" | "rm"
            | "delete" | "path" | "sync" | "help" | "--help" | "-h" | "version" | "--version"
    ) {
        return None;
    }
    attach_console();

    let mut out = output();
    let parsed = parse(&args);
    let settings = load_settings();
    let dir = notes_dir(&settings);
    let result: Result<(), String> = (|| match command {
        "help" | "--help" | "-h" => {
            let _ = write!(out, "{HELP}");
            Ok(())
        }
        "version" | "--version" => {
            let _ = writeln!(out, "hashimemo {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "path" => {
            let _ = writeln!(out, "{}", dir.to_string_lossy());
            Ok(())
        }
        "sync" => {
            let url = std::env::var("HASHIMEMO_DUFS_URL")
                .map_err(|_| "defina HASHIMEMO_DUFS_URL".to_string())?;
            let token = std::env::var("HASHIMEMO_DUFS_DESKTOP_TOKEN")
                .map_err(|_| "defina HASHIMEMO_DUFS_DESKTOP_TOKEN".to_string())?;
            let user = std::env::var("HASHIMEMO_DUFS_USER").unwrap_or_else(|_| "desktop".into());
            let index_path = crate::settings::config_file().with_file_name("sync-index.json");
            let mut index = crate::sync::SyncIndex::load_or_create(index_path);
            let mut client = crate::sync::WebDavClient::new(&url, &user, &token);
            let mut engine = crate::sync::SyncEngine::new(&mut index, dir.clone(), &mut client);
            let result = engine.sync();
            let _ = writeln!(
                out,
                "sync: {} upload(s), {} download(s), {} conflito(s), {} delete(s), {} erro(s)",
                result.plan.uploads.len(),
                result.plan.downloads.len(),
                result.plan.conflicts.len(),
                result.plan.deletes.len(),
                result.errors.len()
            );
            if result.unauthorized {
                Err("token inválido (401); ciclo interrompido".into())
            } else if result.stopped {
                Err("ciclo interrompido".into())
            } else if !result.errors.is_empty() {
                Err(result.errors.join("; "))
            } else {
                Ok(())
            }
        }
        "list" | "ls" => {
            let _ = fs::create_dir_all(&dir);
            let notes = store::list_notes(&dir);
            if parsed.json {
                let list: Vec<_> = notes.iter().map(|note| json_note(note, false)).collect();
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&list).unwrap_or_default()
                );
            } else {
                print_list(&mut out, &notes);
            }
            Ok(())
        }
        "new" => {
            let _ = fs::create_dir_all(&dir);
            let group = parsed.group.unwrap_or_default();
            let mut note = store::create_note(&dir, &group)?;
            if let Some(title) = parsed.title.or_else(|| parsed.positionals.first().cloned()) {
                note.title = title;
            }
            if let Some(body) = parsed.body {
                note.body = body;
            }
            if let Some(color) = parsed.color {
                note.color = color;
            }
            save(&mut note, &mut out)
        }
        "read" | "show" => {
            let query = parsed.positionals.first().cloned().unwrap_or_default();
            let notes = store::all_notes(&dir);
            let note = find(&notes, &query).ok_or_else(|| format!("nota não encontrada: {query}"))?;
            if parsed.json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&json_note(&note, true)).unwrap_or_default()
                );
            } else {
                let _ = writeln!(out, "{}", fs::read_to_string(&note.path).unwrap_or(note.body));
            }
            Ok(())
        }
        "search" => {
            let query = parsed.positionals.join(" ").to_lowercase();
            let notes: Vec<Note> = store::all_notes(&dir)
                .into_iter()
                .filter(|note| {
                    query.is_empty()
                        || note.title.to_lowercase().contains(&query)
                        || note.body.to_lowercase().contains(&query)
                        || note.group.to_lowercase().contains(&query)
                })
                .collect();
            if parsed.json {
                let list: Vec<_> = notes.iter().map(|note| json_note(note, false)).collect();
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&list).unwrap_or_default()
                );
            } else {
                print_list(&mut out, &notes);
            }
            Ok(())
        }
        "context" => {
            let limit = parsed.notes.unwrap_or(5);
            let mut notes = store::all_notes(&dir);
            notes.sort_by(|a, b| b.mtime.cmp(&a.mtime));
            for note in notes.into_iter().take(limit) {
                let _ = writeln!(out, "## {}", note.title);
                if !note.group.is_empty() {
                    let _ = writeln!(out, "grupo: {}", note.group);
                }
                let _ = writeln!(out, "{}\n", note.body.trim());
            }
            Ok(())
        }
        "edit" => {
            let query = parsed.positionals.first().cloned().unwrap_or_default();
            let notes = store::all_notes(&dir);
            let mut note = find(&notes, &query).ok_or_else(|| format!("nota não encontrada: {query}"))?;
            if let Some(title) = parsed.title {
                note.title = title;
            }
            if let Some(body) = parsed.body {
                note.body = body;
            }
            if let Some(append) = parsed.append {
                if !note.body.trim_end().is_empty() {
                    note.body.push('\n');
                }
                note.body.push_str(&append);
            }
            if let Some(group) = parsed.group {
                note.group = group;
            }
            if let Some(color) = parsed.color {
                note.color = color;
            }
            save(&mut note, &mut out)
        }
        "rm" | "delete" => {
            let query = parsed.positionals.first().cloned().unwrap_or_default();
            let notes = store::all_notes(&dir);
            let note = find(&notes, &query).ok_or_else(|| format!("nota não encontrada: {query}"))?;
            fs::remove_file(&note.path).map_err(|error| error.to_string())?;
            let _ = writeln!(out, "removida: {}", note.path.to_string_lossy());
            Ok(())
        }
        _ => Ok(()),
    })();

    match result {
        Ok(()) => Some(0),
        Err(error) => {
            let _ = writeln!(out, "erro: {error}");
            let _ = io::stderr().write_all(format!("erro: {error}\n").as_bytes());
            Some(1)
        }
    }
}
