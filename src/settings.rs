//! Índice das configurações: caminho de notas, settings.json, load/save.
use std::{
    fs,
    path::PathBuf,
    sync::OnceLock,
};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- settings

static BASE_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_base_dir(path: PathBuf) {
    let _ = BASE_DIR.set(path);
}

pub fn notes_dir(settings: &Settings) -> PathBuf {
    if let Some(root) = settings.notes_root.as_ref().filter(|root| !root.is_empty()) {
        return PathBuf::from(root);
    }
    #[cfg(target_os = "android")]
    if let Some(base) = BASE_DIR.get() {
        return base.join("notes");
    }
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("HashiMemo").join("notes")
}

const CONFIG_DIR: &str = "com.wlx.hashimemo";

pub fn config_file() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(base) = BASE_DIR.get() {
        return base.join("settings.json");
    }
    let base = std::env::var("APPDATA")
        .or_else(|_| std::env::var("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".config")
        });
    let atual = base.join(CONFIG_DIR);
    // migra a pasta da versão antiga (id com o nome do autor) para o id novo
    let legado = base.join("com.weslinsx.hashimemo");
    if !atual.exists() && legado.is_dir() {
        if std::fs::rename(&legado, &atual).is_err() {
            // rename falhou (disco diferente, arquivo em uso): copia e valida
            let _ = std::fs::create_dir_all(&atual);
            if let Ok(entries) = std::fs::read_dir(&legado) {
                for entry in entries.flatten() {
                    let origem = entry.path();
                    if origem.is_file() {
                        let _ = std::fs::copy(&origem, atual.join(entry.file_name()));
                    }
                }
            }
        }
    }
    atual.join("settings.json")
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_true")]
    pub autosave: bool,
    #[serde(default = "default_scale")]
    pub font_scale: u16,
    #[serde(default)]
    pub notes_root: Option<String>,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default)]
    pub group_order: Vec<String>,
    #[serde(default)]
    pub pinned_groups: Vec<String>,
    #[serde(default = "default_sort")]
    pub sort: String,
    #[serde(default = "default_true")]
    pub docked: bool,
    #[serde(default = "default_level")]
    pub level: String,
    #[serde(default)]
    pub monitor: usize,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_motion")]
    pub motion: String,
    #[serde(default = "default_true")]
    pub autostart: bool,
    #[serde(default = "default_minimize")]
    pub minimize_mode: String,
    #[serde(default)]
    pub bubble_x: Option<i32>,
    #[serde(default)]
    pub bubble_y: Option<i32>,
    #[serde(default)]
    pub bubble_locked: bool,
    #[serde(default)]
    pub bubble_custom: bool,
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default)]
    pub pin_salt: String,
    #[serde(default)]
    pub pin_check: String,
    #[serde(default)]
    pub pin_fails: u32,
    #[serde(default)]
    pub pin_fail_at: String,
}

pub fn default_hotkey() -> String {
    "Ctrl+Alt+N".into()
}

pub fn default_theme() -> String {
    "mocha".into()
}

pub fn default_motion() -> String {
    "fluid".into()
}

pub fn default_minimize() -> String {
    "bubble".into()
}

pub fn default_sort() -> String {
    "new".into()
}

pub fn default_level() -> String {
    "docked".into()
}

pub fn default_true() -> bool {
    true
}

pub fn default_scale() -> u16 {
    100
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autosave: true,
            font_scale: 100,
            notes_root: None,
            reduce_motion: false,
            group_order: Vec::new(),
            pinned_groups: Vec::new(),
            sort: "new".into(),
            docked: true,
            level: "docked".into(),
            monitor: 0,
            theme: "mocha".into(),
            motion: "fluid".into(),
            autostart: true,
            minimize_mode: "bubble".into(),
            bubble_x: None,
            bubble_y: None,
            bubble_locked: false,
            bubble_custom: false,
            hotkey: default_hotkey(),
            pin_salt: String::new(),
            pin_check: String::new(),
            pin_fails: 0,
            pin_fail_at: String::new(),
        }
    }
}

pub fn load_settings() -> Settings {
    fs::read_to_string(config_file())
        .ok()
        .and_then(|raw| serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &Settings) {
    let path = config_file();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(raw) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(path, raw);
    }
}

