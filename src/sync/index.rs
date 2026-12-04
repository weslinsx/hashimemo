use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::models::{BaselineEntry, Tombstone};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncEntry {
    pub path: String,
    pub sha256: String,
    #[serde(default)]
    pub remote_etag: Option<String>,
    #[serde(default)]
    pub remote_size: u64,
    #[serde(default)]
    pub remote_mtime: String,
    pub remote_name: String,
    pub last_sync_hash: String,
    #[serde(default)]
    pub deleted_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SyncIndexData {
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub entries: BTreeMap<String, SyncEntry>,
    #[serde(default)]
    pub last_full_sync: Option<String>,
}

pub struct SyncIndex {
    data: SyncIndexData,
    path: Option<PathBuf>,
}

impl SyncIndex {
    pub fn in_memory() -> Self {
        Self {
            data: SyncIndexData {
                device_id: Uuid::now_v7().to_string(),
                entries: BTreeMap::new(),
                last_full_sync: None,
            },
            path: None,
        }
    }

    pub fn load_or_create(path: PathBuf) -> Self {
        let mut data = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<SyncIndexData>(&raw).ok())
            .unwrap_or_default();
        if data.device_id.trim().is_empty() {
            data.device_id = Uuid::now_v7().to_string();
        }
        Self {
            data,
            path: Some(path),
        }
    }

    pub fn with_entries(mut self, entries: impl IntoIterator<Item = (String, SyncEntry)>) -> Self {
        self.data.entries = entries.into_iter().collect();
        self
    }

    pub fn device_id(&self) -> &str {
        &self.data.device_id
    }

    pub fn entry(&self, id: &str) -> Option<&SyncEntry> {
        self.data.entries.get(id)
    }

    pub fn entries(&self) -> impl Iterator<Item = &SyncEntry> {
        self.data.entries.values()
    }

    pub fn entries_with_id(&self) -> impl Iterator<Item = (&String, &SyncEntry)> {
        self.data.entries.iter()
    }

    pub fn live_entries(&self) -> impl Iterator<Item = &SyncEntry> {
        self.data
            .entries
            .values()
            .filter(|entry| entry.deleted_at.is_none())
    }

    pub fn baseline(&self) -> Vec<BaselineEntry> {
        self.data
            .entries
            .iter()
            .filter(|(_, entry)| entry.deleted_at.is_none())
            .map(|(id, entry)| BaselineEntry {
                id: id.clone(),
                hash: entry.last_sync_hash.clone(),
                etag: entry.remote_etag.clone(),
                remote_name: Some(entry.remote_name.clone()),
            })
            .collect()
    }

    pub fn tombstones(&self) -> Vec<Tombstone> {
        self.data
            .entries
            .iter()
            .filter(|(_, entry)| entry.deleted_at.is_some())
            .map(|(id, entry)| Tombstone {
                id: id.clone(),
                hash: entry.last_sync_hash.clone(),
            })
            .collect()
    }

    pub fn upsert(&mut self, id: String, entry: SyncEntry) {
        self.data.entries.insert(id, entry);
    }

    pub fn remove(&mut self, id: &str) {
        self.data.entries.remove(id);
    }

    pub fn last_full_sync(&self) -> Option<&str> {
        self.data.last_full_sync.as_deref()
    }

    pub fn set_last_full_sync(&mut self, value: String) {
        self.data.last_full_sync = Some(value);
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let raw = serde_json::to_string_pretty(&self.data).map_err(|error| error.to_string())?;
        fs::write(path, raw).map_err(|error| error.to_string())
    }
}


