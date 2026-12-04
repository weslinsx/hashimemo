use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use time::{
    format_description::well_known::{Rfc2822, Rfc3339},
    OffsetDateTime,
};

use crate::store::split_frontmatter;

use super::{
    index::{SyncEntry, SyncIndex},
    models::{
        BaselineEntry, ConflictAction, DavEntry, LocalNote, RemoteError, RemoteNote, RemoteStore,
        RenameAction, SyncPlan, Tombstone,
    },
    planner::{self, ERROR_MISSING_ID, ERROR_UNAUTHORIZED},
};

pub struct SyncResult {
    pub plan: SyncPlan,
    pub errors: Vec<String>,
    pub stopped: bool,
    pub unauthorized: bool,
}

pub struct SyncEngine<'a, R: RemoteStore> {
    index: &'a mut SyncIndex,
    notes_dir: PathBuf,
    remote: &'a mut R,
}

impl<'a, R: RemoteStore> SyncEngine<'a, R> {
    pub fn new(index: &'a mut SyncIndex, notes_dir: PathBuf, remote: &'a mut R) -> Self {
        Self {
            index,
            notes_dir,
            remote,
        }
    }

    pub fn sync(&mut self) -> SyncResult {
        self.sync_at(OffsetDateTime::now_utc())
    }

    pub fn sync_at(&mut self, cycle: OffsetDateTime) -> SyncResult {
        let _ = fs::create_dir_all(&self.notes_dir);
        let mut errors: Vec<String> = Vec::new();
        let remote_all = match self.remote.propfind("", 1) {
            Ok(entries) => entries,
            Err(RemoteError::Unauthorized) => return unauthorized_result(errors),
            Err(error) => {
                errors.push(format!("propfind:{error:?}"));
                return SyncResult {
                    plan: SyncPlan::default(),
                    errors,
                    stopped: true,
                    unauthorized: false,
                };
            }
        };

        let by_remote_name: HashMap<String, (String, SyncEntry)> = self
            .index
            .entries_with_id()
            .map(|(id, entry)| (entry.remote_name.clone(), (id.clone(), entry.clone())))
            .collect();

        let mut remote_notes: Vec<RemoteNote> = Vec::new();
        let mut remote_bytes: HashMap<String, Vec<u8>> = HashMap::new();
        let mut md_files: Vec<DavEntry> = remote_all
            .iter()
            .filter(|entry| !entry.is_directory && entry.href.ends_with(".md"))
            .cloned()
            .collect();
        if md_files.len() > MAX_NOTES {
            errors.push("remote_truncated".to_string());
            md_files.truncate(MAX_NOTES);
        }
        let media_files: Vec<DavEntry> = remote_all
            .into_iter()
            .filter(|entry| {
                !entry.is_directory
                    && entry.href.starts_with("media/")
                    && !entry.href.ends_with(".md")
            })
            .collect();

        for file in md_files {
            let name = file.href.clone();
            let known_pair = by_remote_name
                .get(&name)
                .filter(|(_, entry)| entry.deleted_at.is_none());
            let known = known_pair.map(|(_, entry)| entry);
            let size_changed = known
                .map(|entry| entry.remote_size != file.size.unwrap_or(u64::MAX))
                .unwrap_or(true);
            let mtime_changed = known
                .map(|entry| entry.remote_mtime != file.last_modified.clone().unwrap_or_default())
                .unwrap_or(true);
            let recent = is_recent(file.last_modified.as_deref(), cycle);

            if let Some((id, entry)) = known_pair {
                if !size_changed && !mtime_changed && !recent {
                    remote_notes.push(remote_note_from_entry(&name, id, entry));
                    continue;
                }
            }

            let head = match self.remote.head(&name) {
                Ok(entry) => entry,
                Err(RemoteError::Unauthorized) => return unauthorized_result(errors),
                Err(error) => {
                    errors.push(format!("head:{name}:{error:?}"));
                    None
                }
            };

            if let Some((id, entry)) = known_pair {
                if recent
                    && !size_changed
                    && !mtime_changed
                    && head
                        .as_ref()
                        .and_then(|entry| entry.etag.as_deref())
                        .map(|etag| Some(etag) == entry.remote_etag.as_deref())
                        .unwrap_or(false)
                {
                    remote_notes.push(remote_note_from_entry(&name, id, entry));
                    continue;
                }
            }

            let bytes = match self.remote.get(&name) {
                Ok(bytes) => bytes,
                Err(RemoteError::Unauthorized) => return unauthorized_result(errors),
                Err(RemoteError::Status(code)) => {
                    errors.push(format!("get:{name}:{code}"));
                    continue;
                }
                Err(error) => {
                    errors.push(format!("get:{name}:{error:?}"));
                    continue;
                }
            };
            let Some(id) = note_id(&String::from_utf8_lossy(&bytes)) else {
                errors.push(format!("missing_id:{name}"));
                continue;
            };
            remote_bytes.insert(name.clone(), bytes.clone());
            remote_notes.push(RemoteNote {
                name: name.clone(),
                id: Some(id),
                hash: sha256(&bytes),
                etag: head.and_then(|entry| entry.etag),
                size: file.size.unwrap_or(bytes.len() as u64),
                last_modified: file.last_modified.unwrap_or_default(),
            });
        }

        for file in media_files {
            remote_notes.push(RemoteNote {
                name: file.href,
                id: None,
                hash: String::new(),
                etag: file.etag,
                size: file.size.unwrap_or(0),
                last_modified: file.last_modified.unwrap_or_default(),
            });
        }

        let local = self.scan_local(&mut errors);
        let baseline: Vec<BaselineEntry> = self.index.baseline();
        let tombstones: Vec<Tombstone> = self.index.tombstones();
        let mut plan = planner::plan(
            &local,
            &remote_notes,
            &baseline,
            &tombstones,
            200,
            self.index.device_id(),
            &stamp(cycle),
        );
        merge_unique(&mut errors, &plan.errors);
        if plan.stop {
            return SyncResult {
                plan,
                errors,
                stopped: true,
                unauthorized: false,
            };
        }

        let remote_by_name: HashMap<String, RemoteNote> = remote_notes
            .iter()
            .filter(|note| note.id.is_some())
            .map(|note| (note.name.clone(), note.clone()))
            .collect();
        let mut rename_map: HashMap<String, String> = HashMap::new();

        if let Err(RemoteError::Unauthorized) = self.apply_renames(&plan.renames, &mut rename_map) {
            return unauthorized_result(errors);
        }
        if let Err(RemoteError::Unauthorized) = self.apply_conflicts(
            &plan,
            &remote_by_name,
            &mut remote_bytes,
            &rename_map,
            &mut errors,
        ) {
            return unauthorized_result(errors);
        }
        if let Err(RemoteError::Unauthorized) =
            self.apply_downloads(&plan, &remote_by_name, &mut remote_bytes, &mut errors)
        {
            return unauthorized_result(errors);
        }
        if let Err(RemoteError::Unauthorized) =
            self.apply_uploads(&plan, &rename_map, &remote_by_name, &mut errors)
        {
            return unauthorized_result(errors);
        }
        if let Err(RemoteError::Unauthorized) =
            self.apply_deletes(&plan, &remote_by_name, &mut errors)
        {
            return unauthorized_result(errors);
        }

        self.index.set_last_full_sync(
            cycle
                .format(&Rfc3339)
                .unwrap_or_else(|_| String::new()),
        );
        if let Err(error) = self.index.save() {
            errors.push(format!("index_save:{error}"));
        }
        plan.errors = errors.clone();
        SyncResult {
            plan,
            errors,
            stopped: false,
            unauthorized: false,
        }
    }

    fn scan_local(&self, errors: &mut Vec<String>) -> Vec<LocalNote> {
        let Ok(entries) = fs::read_dir(&self.notes_dir) else {
            return Vec::new();
        };
        let mut notes = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let is_md = path
                .extension()
                .and_then(|value| value.to_str())
                .map(|value| value.eq_ignore_ascii_case("md"))
                .unwrap_or(false);
            if !is_md || !path.is_file() {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            let Some(id) = note_id(&String::from_utf8_lossy(&bytes)) else {
                errors.push(format!("missing_id:{name}"));
                continue;
            };
            notes.push(LocalNote {
                path: name.to_string(),
                id: Some(id),
                hash: sha256(&bytes),
            });
        }
        notes
    }

    fn apply_renames(
        &mut self,
        renames: &[RenameAction],
        moved: &mut HashMap<String, String>,
    ) -> Result<(), RemoteError> {
        for action in renames {
            let from = self.notes_dir.join(&action.from);
            let to = self.notes_dir.join(&action.to);
            if from.exists() && from != to {
                if !to.exists() {
                    if fs::rename(&from, &to).is_ok() {
                        moved.insert(action.from.clone(), action.to.clone());
                    }
                } else if fs::read(&to).ok() == fs::read(&from).ok() {
                    let _ = fs::remove_file(&from);
                }
            }
            if let Some(entry) = self.index.entry(&action.id).cloned() {
                self.index.upsert(
                    action.id.clone(),
                    SyncEntry {
                        path: action.to.clone(),
                        remote_name: action.to.clone(),
                        ..entry
                    },
                );
            }
        }
        Ok(())
    }

    fn apply_conflicts(
        &mut self,
        plan: &SyncPlan,
        remote_by_name: &HashMap<String, RemoteNote>,
        remote_bytes: &mut HashMap<String, Vec<u8>>,
        rename_map: &HashMap<String, String>,
        errors: &mut Vec<String>,
    ) -> Result<(), RemoteError> {
        for conflict in &plan.conflicts {
            let bytes = match remote_bytes.remove(&conflict.original_name) {
                Some(bytes) => bytes,
                None => match self.remote.get(&conflict.original_name) {
                    Ok(bytes) => bytes,
                    Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                    Err(error) => {
                        errors.push(format!("conflict:{}:{error:?}", conflict.id));
                        continue;
                    }
                },
            };
            let remote_raw = String::from_utf8_lossy(&bytes).to_string();
            let remote_id = note_id(&remote_raw).unwrap_or_else(|| conflict.id.clone());
            let remote_note = remote_by_name.get(&conflict.original_name);
            if self
                .write_atomic(&conflict.original_name, &bytes)
                .is_err()
            {
                errors.push(format!("conflict_write:{}", conflict.id));
                continue;
            }
            self.index.upsert(
                remote_id,
                SyncEntry {
                    path: conflict.original_name.clone(),
                    sha256: sha256(&bytes),
                    remote_etag: remote_note.and_then(|note| note.etag.clone()),
                    remote_size: bytes.len() as u64,
                    remote_mtime: remote_note
                        .map(|note| note.last_modified.clone())
                        .unwrap_or_default(),
                    remote_name: conflict.original_name.clone(),
                    last_sync_hash: sha256(&bytes),
                    deleted_at: None,
                },
            );

            let local_path = rename_map
                .iter()
                .find(|(_, value)| **value == conflict.original_name)
                .map(|(key, _)| key.clone())
                .unwrap_or_else(|| conflict.original_name.clone());
            let local_raw = fs::read_to_string(self.notes_dir.join(&local_path))
                .unwrap_or_else(|_| remote_raw.clone());
            let new_id = uuid::Uuid::now_v7().to_string();
            let conflict_raw = copy_as_conflict(&local_raw, &new_id).unwrap_or(local_raw);
            let conflict_bytes = conflict_raw.into_bytes();
            let exists = match self.remote.stat(&conflict.conflict_name) {
                Ok(entry) => entry.is_some(),
                Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                Err(error) => {
                    errors.push(format!("conflict_stat:{}:{error:?}", conflict.id));
                    continue;
                }
            };
            if exists {
                errors.push(format!("conflict_exists:{}", conflict.conflict_name));
                continue;
            }
            if self
                .write_atomic(&conflict.conflict_name, &conflict_bytes)
                .is_err()
            {
                errors.push(format!("conflict_write:{}", conflict.id));
                continue;
            }
            let put_etag = match self.remote.put(&conflict.conflict_name, &conflict_bytes) {
                Ok(etag) => etag,
                Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                Err(error) => {
                    errors.push(format!("conflict_put:{}:{error:?}", conflict.id));
                    continue;
                }
            };
            let after = self.remote.stat(&conflict.conflict_name).ok().flatten();
            let hash = sha256(&conflict_bytes);
            self.index.upsert(
                new_id,
                SyncEntry {
                    path: conflict.conflict_name.clone(),
                    sha256: hash.clone(),
                    remote_etag: after.as_ref().and_then(|entry| entry.etag.clone()).or(put_etag),
                    remote_size: after
                        .as_ref()
                        .and_then(|entry| entry.size)
                        .unwrap_or(conflict_bytes.len() as u64),
                    remote_mtime: after
                        .as_ref()
                        .and_then(|entry| entry.last_modified.clone())
                        .unwrap_or_default(),
                    remote_name: conflict.conflict_name.clone(),
                    last_sync_hash: hash,
                    deleted_at: None,
                },
            );
        }
        Ok(())
    }

    fn apply_downloads(
        &mut self,
        plan: &SyncPlan,
        remote_by_name: &HashMap<String, RemoteNote>,
        remote_bytes: &mut HashMap<String, Vec<u8>>,
        errors: &mut Vec<String>,
    ) -> Result<(), RemoteError> {
        for name in &plan.downloads {
            let bytes = match remote_bytes.remove(name) {
                Some(bytes) => bytes,
                None => match self.remote.get(name) {
                    Ok(bytes) => bytes,
                    Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                    Err(error) => {
                        errors.push(format!("download:{name}:{error:?}"));
                        continue;
                    }
                },
            };
            let Some(id) = note_id(&String::from_utf8_lossy(&bytes)) else {
                errors.push(format!("{ERROR_MISSING_ID}:{name}"));
                continue;
            };
            if self.write_atomic(name, &bytes).is_err() {
                errors.push(format!("download_write:{name}"));
                continue;
            }
            let remote_note = remote_by_name.get(name);
            let hash = sha256(&bytes);
            self.index.upsert(
                id,
                SyncEntry {
                    path: name.clone(),
                    sha256: hash.clone(),
                    remote_etag: remote_note.and_then(|note| note.etag.clone()),
                    remote_size: bytes.len() as u64,
                    remote_mtime: remote_note
                        .map(|note| note.last_modified.clone())
                        .unwrap_or_default(),
                    remote_name: name.clone(),
                    last_sync_hash: hash,
                    deleted_at: None,
                },
            );
        }
        Ok(())
    }

    fn apply_uploads(
        &mut self,
        plan: &SyncPlan,
        rename_map: &HashMap<String, String>,
        remote_by_name: &HashMap<String, RemoteNote>,
        errors: &mut Vec<String>,
    ) -> Result<(), RemoteError> {
        let handled: Vec<String> = plan
            .conflicts
            .iter()
            .map(|conflict| conflict.conflict_name.clone())
            .collect();
        for planned in &plan.uploads {
            if handled.contains(planned) {
                continue;
            }
            let name = rename_map.get(planned).cloned().unwrap_or_else(|| planned.clone());
            let path = self.notes_dir.join(&name);
            let Ok(bytes) = fs::read(&path) else {
                errors.push(format!("upload_missing:{name}"));
                continue;
            };
            let Some(id) = note_id(&String::from_utf8_lossy(&bytes)) else {
                errors.push(format!("{ERROR_MISSING_ID}:{name}"));
                continue;
            };
            let observed = remote_by_name.get(&name);
            let current = match self.remote.stat(&name) {
                Ok(entry) => entry,
                Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                Err(error) => {
                    errors.push(format!("upload_stat:{name}:{error:?}"));
                    continue;
                }
            };
            if !can_write(observed, current.as_ref()) {
                errors.push(format!("etag_changed:{name}"));
                continue;
            }
            let put_etag = match self.remote.put(&name, &bytes) {
                Ok(etag) => etag,
                Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                Err(error) => {
                    errors.push(format!("upload:{name}:{error:?}"));
                    continue;
                }
            };
            let after = self.remote.stat(&name).ok().flatten();
            let hash = sha256(&bytes);
            self.index.upsert(
                id,
                SyncEntry {
                    path: name.clone(),
                    sha256: hash.clone(),
                    remote_etag: after.as_ref().and_then(|entry| entry.etag.clone()).or(put_etag),
                    remote_size: after
                        .as_ref()
                        .and_then(|entry| entry.size)
                        .unwrap_or(bytes.len() as u64),
                    remote_mtime: after
                        .as_ref()
                        .and_then(|entry| entry.last_modified.clone())
                        .unwrap_or_default(),
                    remote_name: name.clone(),
                    last_sync_hash: hash,
                    deleted_at: None,
                },
            );
        }
        Ok(())
    }

    fn apply_deletes(
        &mut self,
        plan: &SyncPlan,
        remote_by_name: &HashMap<String, RemoteNote>,
        errors: &mut Vec<String>,
    ) -> Result<(), RemoteError> {
        for name in &plan.deletes {
            if let Some(remote_note) = remote_by_name.get(name) {
                let current = match self.remote.stat(name) {
                    Ok(entry) => entry,
                    Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                    Err(error) => {
                        errors.push(format!("delete_stat:{name}:{error:?}"));
                        continue;
                    }
                };
                if current.is_none() {
                    if let Some(id) = &remote_note.id {
                        self.index.remove(id);
                    }
                } else if !can_write(Some(remote_note), current.as_ref()) {
                    errors.push(format!("etag_changed:{name}"));
                } else {
                    match self.remote.delete(name) {
                        Ok(()) => {
                            if let Some(id) = &remote_note.id {
                                self.index.remove(id);
                            }
                        }
                        Err(RemoteError::Unauthorized) => return Err(RemoteError::Unauthorized),
                        Err(error) => errors.push(format!("delete:{name}:{error:?}")),
                    }
                }
            } else {
                let path = self.notes_dir.join(name);
                let id = if path.exists() {
                    note_id(&fs::read_to_string(&path).unwrap_or_default())
                } else {
                    self.index
                        .entries()
                        .find(|entry| entry.path == *name)
                        .map(|entry| entry.remote_name.clone())
                };
                let _ = fs::remove_file(&path);
                if let Some(id) = id {
                    self.index.remove(&id);
                }
            }
        }
        Ok(())
    }

    fn write_atomic(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let target = self.notes_dir.join(name);
        let tmp = target.with_file_name(format!(
            ".{}.tmp",
            target
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("note")
        ));
        fs::write(&tmp, bytes).map_err(|error| error.to_string())?;
        fs::rename(&tmp, &target).map_err(|error| error.to_string())
    }
}

fn remote_note_from_entry(name: &str, id: &str, entry: &SyncEntry) -> RemoteNote {
    RemoteNote {
        name: name.to_string(),
        id: Some(id.to_string()),
        hash: entry.last_sync_hash.clone(),
        etag: entry.remote_etag.clone(),
        size: entry.remote_size,
        last_modified: entry.remote_mtime.clone(),
    }
}

fn unauthorized_result(errors: Vec<String>) -> SyncResult {
    let mut errors = errors;
    merge_unique(&mut errors, &[ERROR_UNAUTHORIZED.to_string()]);
    SyncResult {
        plan: SyncPlan {
            errors: vec![ERROR_UNAUTHORIZED.to_string()],
            stop: true,
            ..SyncPlan::default()
        },
        errors,
        stopped: true,
        unauthorized: true,
    }
}

fn merge_unique(target: &mut Vec<String>, values: &[String]) {
    for value in values {
        if !target.contains(value) {
            target.push(value.clone());
        }
    }
}

fn can_write(observed: Option<&RemoteNote>, current: Option<&DavEntry>) -> bool {
    match (observed, current) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some(_), None) => false,
        (Some(observed), Some(current)) => match (&observed.etag, &current.etag) {
            (Some(left), Some(right)) => left == right,
            _ => {
                current.size == Some(observed.size)
                    && current.last_modified.as_deref() == Some(observed.last_modified.as_str())
            }
        },
    }
}

fn is_recent(last_modified: Option<&str>, cycle: OffsetDateTime) -> bool {
    let Some(value) = last_modified else {
        return false;
    };
    let Ok(mtime) = OffsetDateTime::parse(value, &Rfc2822) else {
        return false;
    };
    (mtime - cycle).whole_milliseconds().abs() <= 2_000
}

fn note_id(raw: &str) -> Option<String> {
    let (front, _) = split_frontmatter(raw);
    let map: serde_yaml_ng::Mapping = serde_yaml_ng::from_str(&front).ok()?;
    let id = map.get("id")?.as_str()?.trim();
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn copy_as_conflict(raw: &str, new_id: &str) -> Option<String> {
    let text = raw.replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    let header = &rest[..end];
    let mut lines: Vec<String> = Vec::new();
    let mut title_found = false;
    for line in header.lines() {
        if line.starts_with("id:") {
            lines.push(format!("id: {new_id}"));
        } else if line.starts_with("title:") {
            title_found = true;
            let current = line
                .split_once(':')
                .map(|(_, value)| value.trim().trim_matches('"'))
                .unwrap_or("");
            lines.push(format!("title: \"{current} [conflito]\""));
        } else {
            lines.push(line.to_string());
        }
    }
    if !title_found {
        lines.insert(1, "title: \" [conflito]\"".to_string());
    }
    Some(format!("---\n{}\n---{}", lines.join("\n"), &rest[end + 4..]))
}

fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn stamp(cycle: OffsetDateTime) -> String {
    format!(
        "{:04}{:02}{:02}-{:02}{:02}",
        cycle.year(),
        u8::from(cycle.month()),
        cycle.day(),
        cycle.hour(),
        cycle.minute()
    )
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|item| item == value) {
        list.push(value.to_string());
    }
}

const MAX_NOTES: usize = 500;

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        fs,
        path::PathBuf,
    };

    use time::{format_description::well_known::Rfc2822, OffsetDateTime};

    use super::*;
    use crate::sync::{
        index::{SyncEntry, SyncIndex},
        models::{DavEntry, RemoteError, RemoteStore},
    };

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("hm-sync-{}", uuid::Uuid::now_v7()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct FakeRemote {
        entries: Vec<DavEntry>,
        contents: HashMap<String, Vec<u8>>,
        fail_head: bool,
        head_calls: usize,
        get_calls: usize,
        put_calls: usize,
        delete_calls: usize,
    }

    impl FakeRemote {
        fn new(entries: Vec<DavEntry>, contents: HashMap<String, Vec<u8>>) -> Self {
            Self {
                entries,
                contents,
                fail_head: false,
                head_calls: 0,
                get_calls: 0,
                put_calls: 0,
                delete_calls: 0,
            }
        }
    }

    impl RemoteStore for FakeRemote {
        fn propfind(&mut self, _path: &str, _depth: u32) -> Result<Vec<DavEntry>, RemoteError> {
            Ok(self.entries.clone())
        }

        fn head(&mut self, path: &str) -> Result<Option<DavEntry>, RemoteError> {
            self.head_calls += 1;
            if self.fail_head {
                return Err(RemoteError::Unauthorized);
            }
            Ok(self.entries.iter().find(|entry| entry.href == path).cloned())
        }

        fn get(&mut self, path: &str) -> Result<Vec<u8>, RemoteError> {
            self.get_calls += 1;
            self.contents
                .get(path)
                .cloned()
                .ok_or(RemoteError::Status(404))
        }

        fn put(&mut self, _path: &str, _bytes: &[u8]) -> Result<Option<String>, RemoteError> {
            self.put_calls += 1;
            Ok(Some("e-put".to_string()))
        }

        fn delete(&mut self, _path: &str) -> Result<(), RemoteError> {
            self.delete_calls += 1;
            Ok(())
        }

        fn mkcol(&mut self, _path: &str) -> Result<(), RemoteError> {
            Ok(())
        }
    }

    fn format(cycle: OffsetDateTime) -> String {
        cycle.format(&Rfc2822).unwrap()
    }

    fn note(id: &str, body: &str) -> String {
        format!("---\nid: {id}\ntitle: \"t\"\n---\n{body}")
    }

    struct Fixture {
        dir: TestDir,
        index: SyncIndex,
        remote: FakeRemote,
        cycle: OffsetDateTime,
    }

    fn fixture(
        remote_size_delta: i64,
        remote_mtime: Option<OffsetDateTime>,
        index_mtime: Option<OffsetDateTime>,
        remote_body: &str,
        head_etag: &str,
        fail_head: bool,
    ) -> Fixture {
        let cycle = OffsetDateTime::from_unix_timestamp(1_796_396_000).unwrap();
        let dir = TestDir::new();
        let local_bytes = note("n1", "base").into_bytes();
        fs::write(dir.0.join("n.md"), &local_bytes).unwrap();
        let hash = sha256(&local_bytes);
        let index_mtime = index_mtime.unwrap_or(cycle - time::Duration::minutes(1));
        let remote_mtime = remote_mtime.unwrap_or(cycle - time::Duration::minutes(1));
        let entry = SyncEntry {
            path: "n.md".to_string(),
            sha256: hash.clone(),
            remote_etag: Some("e1".to_string()),
            remote_size: local_bytes.len() as u64,
            remote_mtime: format(index_mtime),
            remote_name: "n.md".to_string(),
            last_sync_hash: hash,
            deleted_at: None,
        };
        let index = SyncIndex::in_memory().with_entries([("n1".to_string(), entry)]);
        let remote_bytes = note("n1", remote_body).into_bytes();
        let mut contents = HashMap::new();
        contents.insert("n.md".to_string(), remote_bytes);
        let dav = DavEntry {
            href: "n.md".to_string(),
            etag: Some(head_etag.to_string()),
            size: Some((local_bytes.len() as i64 + remote_size_delta) as u64),
            is_directory: false,
            last_modified: Some(format(remote_mtime)),
        };
        let mut remote = FakeRemote::new(vec![dav], contents);
        remote.fail_head = fail_head;
        Fixture {
            dir,
            index,
            remote,
            cycle,
        }
    }

    fn run(fixture: &mut Fixture) -> SyncResult {
        let mut engine = SyncEngine::new(&mut fixture.index, fixture.dir.0.clone(), &mut fixture.remote);
        engine.sync_at(fixture.cycle)
    }

    #[test]
    fn unchanged_file_does_no_head() {
        let mut fixture = fixture(0, None, None, "base", "e1", false);
        let result = run(&mut fixture);
        assert_eq!(0, fixture.remote.head_calls);
        assert_eq!(0, fixture.remote.get_calls);
        assert!(result.plan.uploads.is_empty());
        assert!(result.plan.downloads.is_empty());
    }

    #[test]
    fn changed_size_does_one_head_and_get() {
        let mut fixture = fixture(1, None, None, "remoto", "e2", false);
        let result = run(&mut fixture);
        assert_eq!(1, fixture.remote.head_calls);
        assert_eq!(1, fixture.remote.get_calls);
        assert_eq!(vec!["n.md".to_string()], result.plan.downloads);
    }

    #[test]
    fn changed_mtime_does_one_head_and_get() {
        let cycle = OffsetDateTime::from_unix_timestamp(1_796_396_000).unwrap();
        let mut fixture = fixture(
            0,
            Some(cycle - time::Duration::minutes(2)),
            None,
            "remoto",
            "e2",
            false,
        );
        let result = run(&mut fixture);
        assert_eq!(1, fixture.remote.head_calls);
        assert_eq!(1, fixture.remote.get_calls);
        assert_eq!(vec!["n.md".to_string()], result.plan.downloads);
    }

    #[test]
    fn recent_mtime_does_one_head_and_no_get() {
        let cycle = OffsetDateTime::from_unix_timestamp(1_796_396_000).unwrap();
        let recent = cycle - time::Duration::seconds(1);
        let mut fixture = fixture(0, Some(recent), Some(recent), "base", "e1", false);
        let result = run(&mut fixture);
        assert_eq!(1, fixture.remote.head_calls);
        assert_eq!(0, fixture.remote.get_calls);
        assert!(result.plan.downloads.is_empty());
    }

    #[test]
    fn unauthorized_head_stops_cycle() {
        let mut fixture = fixture(1, None, None, "base", "e2", true);
        let result = run(&mut fixture);
        assert_eq!(1, fixture.remote.head_calls);
        assert_eq!(0, fixture.remote.get_calls);
        assert!(result.stopped);
        assert!(result.unauthorized);
        assert!(result.errors.contains(&ERROR_UNAUTHORIZED.to_string()));
    }
}
