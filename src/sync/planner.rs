use std::collections::HashMap;

use super::models::{
    BaselineEntry, ConflictAction, LocalNote, RemoteNote, RenameAction, SyncPlan, Tombstone,
};

pub const ERROR_MISSING_ID: &str = "missing_id";
pub const ERROR_UNAUTHORIZED: &str = "unauthorized";
pub const ERROR_DUPLICATE_ID: &str = "duplicate_id";

pub fn plan(
    local: &[LocalNote],
    remote: &[RemoteNote],
    baseline: &[BaselineEntry],
    tombstones: &[Tombstone],
    auth_status: u16,
    device_id: &str,
    stamp: &str,
) -> SyncPlan {
    if auth_status == 401 {
        return SyncPlan {
            errors: vec![ERROR_UNAUTHORIZED.to_string()],
            stop: true,
            ..SyncPlan::default()
        };
    }

    let mut result = SyncPlan::default();
    let mut uploads: Vec<String> = Vec::new();
    let mut downloads: Vec<String> = Vec::new();
    let mut deletes: Vec<String> = Vec::new();
    let mut resurrect: Vec<String> = Vec::new();
    let mut media_deferred: Vec<String> = Vec::new();

    for note in remote.iter().filter(|note| is_media(note)) {
        push_unique(&mut media_deferred, &note.name);
    }
    let remote_notes: Vec<&RemoteNote> = remote
        .iter()
        .filter(|note| !is_media(note))
        .collect();

    let mut local_by_id: HashMap<String, &LocalNote> = HashMap::new();
    for note in local {
        match &note.id {
            None => push_unique(&mut result.errors, ERROR_MISSING_ID),
            Some(id) => {
                if local_by_id.contains_key(id) {
                    push_unique(&mut result.errors, ERROR_DUPLICATE_ID);
                } else {
                    local_by_id.insert(id.clone(), note);
                }
            }
        }
    }

    let mut remote_by_id: HashMap<String, &RemoteNote> = HashMap::new();
    for note in remote_notes {
        match &note.id {
            None => push_unique(&mut result.errors, ERROR_MISSING_ID),
            Some(id) => {
                if remote_by_id.contains_key(id) {
                    push_unique(&mut result.errors, ERROR_DUPLICATE_ID);
                } else {
                    remote_by_id.insert(id.clone(), note);
                }
            }
        }
    }

    let baseline_by_id: HashMap<&str, &BaselineEntry> =
        baseline.iter().map(|entry| (entry.id.as_str(), entry)).collect();
    let tombstone_by_id: HashMap<&str, &Tombstone> =
        tombstones.iter().map(|tomb| (tomb.id.as_str(), tomb)).collect();
    let mut absorbed: Vec<String> = Vec::new();

    for tomb in tombstones {
        let Some(remote_note) = remote_by_id.get(&tomb.id) else {
            continue;
        };
        let base = baseline_by_id.get(tomb.id.as_str()).copied();
        let safe = base
            .map(|base| {
                same_etag(remote_note.etag.as_deref(), base.etag.as_deref())
                    && remote_note.hash == tomb.hash
            })
            .unwrap_or(false);
        if safe {
            push_unique(&mut deletes, &remote_note.name);
        } else {
            push_unique(&mut downloads, &remote_note.name);
            push_unique(&mut resurrect, &tomb.id);
        }
        absorbed.push(tomb.id.clone());
    }

    let mut ids: Vec<String> = local_by_id
        .keys()
        .cloned()
        .chain(remote_by_id.keys().cloned())
        .chain(baseline_by_id.keys().map(|id| id.to_string()))
        .collect();
    ids.sort();
    ids.dedup();

    for id in ids {
        if absorbed.contains(&id) || tombstone_by_id.contains_key(id.as_str()) {
            continue;
        }
        let l = local_by_id.get(&id).copied();
        let r = remote_by_id.get(&id).copied();
        let b = baseline_by_id.get(id.as_str()).copied();

        match (l, r) {
            (None, None) => {}
            (Some(l), None) => match b {
                None => push_unique(&mut uploads, &l.path),
                Some(base) if l.hash == base.hash => push_unique(&mut deletes, &l.path),
                Some(_) => push_unique(&mut uploads, &l.path),
            },
            (None, Some(r)) => push_unique(&mut downloads, &r.name),
            (Some(l), Some(r)) => {
                if let Some(base) = b {
                    if l.path != r.name {
                        result.renames.push(RenameAction {
                            id: id.clone(),
                            from: l.path.clone(),
                            to: r.name.clone(),
                        });
                    }
                    let base_hash = base.hash.as_str();
                    let local_changed = l.hash != base_hash;
                    let remote_changed = !same_etag(r.etag.as_deref(), base.etag.as_deref());
                    if !local_changed && !remote_changed {
                    } else if local_changed && !remote_changed {
                        push_unique(&mut uploads, &l.path);
                    } else if !local_changed && remote_changed {
                        push_unique(&mut downloads, &r.name);
                    } else if l.hash == r.hash {
                    } else {
                        let conflict_name = conflict_name(&l.path, device_id, stamp);
                        result.conflicts.push(ConflictAction {
                            id: id.clone(),
                            original_name: r.name.clone(),
                            conflict_name: conflict_name.clone(),
                        });
                        push_unique(&mut downloads, &r.name);
                        push_unique(&mut uploads, &conflict_name);
                    }
                } else {
                    if l.hash == r.hash {
                        push_unique(&mut uploads, &l.path);
                    } else {
                        let conflict_name = conflict_name(&l.path, device_id, stamp);
                        result.conflicts.push(ConflictAction {
                            id: id.clone(),
                            original_name: r.name.clone(),
                            conflict_name: conflict_name.clone(),
                        });
                        push_unique(&mut downloads, &r.name);
                        push_unique(&mut uploads, &conflict_name);
                    }
                }
            }
        }
    }

    result.uploads = uploads;
    result.downloads = downloads;
    result.deletes = deletes;
    result.resurrect = resurrect;
    result.media_deferred = media_deferred;
    result
}

pub fn conflict_name(local_path: &str, device_id: &str, stamp: &str) -> String {
    let base = local_path
        .strip_suffix(".md")
        .or_else(|| local_path.strip_suffix(".MD"))
        .unwrap_or(local_path);
    format!("{base}.conflict-{device_id}-{stamp}.md")
}

fn is_media(note: &RemoteNote) -> bool {
    note.name.starts_with("media/") && !note.name.ends_with(".md")
}

fn same_etag(left: Option<&str>, right: Option<&str>) -> bool {
    left == right
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|item| item == value) {
        list.push(value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;

    use super::*;

    const DEVICE: &str = "device-xyz";
    const STAMP: &str = "20261204-1200";

    fn cases() -> Vec<Value> {
        let doc: Value =
            serde_json::from_str(include_str!("../../docs/sync/sync_cases.json")).unwrap();
        doc["cases"].as_array().unwrap().clone()
    }

    fn find(name: &str) -> Value {
        cases()
            .into_iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("fixture case not found: {name}"))
    }

    fn strings(value: &Value, key: &str) -> BTreeSet<String> {
        value[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn normalized(items: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        items
            .into_iter()
            .map(|item| item.replace(DEVICE, "<device>").replace(STAMP, "<stamp>"))
            .collect()
    }

    fn plan_for(case: &Value) -> SyncPlan {
        let local: Vec<LocalNote> = case["local"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| LocalNote {
                        path: item["path"].as_str().unwrap().to_string(),
                        id: item["id"].as_str().map(str::to_string),
                        hash: item["hash"].as_str().unwrap().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let remote: Vec<RemoteNote> = case["remote"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| RemoteNote {
                        name: item["name"].as_str().unwrap().to_string(),
                        id: item["id"].as_str().map(str::to_string),
                        hash: item["hash"].as_str().unwrap().to_string(),
                        etag: item["etag"].as_str().map(str::to_string),
                        size: item["size"].as_u64().unwrap_or(0),
                        last_modified: String::new(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let baseline: Vec<BaselineEntry> = case["baseline"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| BaselineEntry {
                        id: item["id"].as_str().unwrap().to_string(),
                        hash: item["hash"].as_str().unwrap().to_string(),
                        etag: item["etag"].as_str().map(str::to_string),
                        remote_name: None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let tombstones: Vec<Tombstone> = case["tombstones"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| Tombstone {
                        id: item["id"].as_str().unwrap().to_string(),
                        hash: item["hash"].as_str().unwrap().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        plan(
            &local,
            &remote,
            &baseline,
            &tombstones,
            case["auth"].as_u64().unwrap_or(200) as u16,
            DEVICE,
            STAMP,
        )
    }

    fn verify(name: &str) {
        let case = find(name);
        let plan = plan_for(&case);
        let expect = &case["expect"];

        assert_eq!(
            normalized(strings(expect, "uploads")),
            normalized(plan.uploads.iter().cloned()),
            "{name} uploads"
        );
        assert_eq!(
            strings(expect, "downloads"),
            plan.downloads.iter().cloned().collect::<BTreeSet<_>>(),
            "{name} downloads"
        );
        assert_eq!(
            strings(expect, "conflicts"),
            plan.conflicts
                .iter()
                .map(|conflict| conflict.original_name.clone())
                .collect::<BTreeSet<_>>(),
            "{name} conflicts"
        );
        assert_eq!(
            strings(expect, "deletes"),
            plan.deletes.iter().cloned().collect::<BTreeSet<_>>(),
            "{name} deletes"
        );
        assert_eq!(
            strings(expect, "renames"),
            plan.renames
                .iter()
                .map(|rename| rename.id.clone())
                .collect::<BTreeSet<_>>(),
            "{name} renames"
        );
        assert_eq!(
            strings(expect, "media_deferred"),
            plan.media_deferred.iter().cloned().collect::<BTreeSet<_>>(),
            "{name} media_deferred"
        );
        assert_eq!(
            strings(expect, "errors"),
            plan.errors.iter().cloned().collect::<BTreeSet<_>>(),
            "{name} errors"
        );
        assert_eq!(
            expect["stop"].as_bool().unwrap_or(false),
            plan.stop,
            "{name} stop"
        );
        assert_eq!(
            expect["resurrect"].as_bool().unwrap_or(false),
            !plan.resurrect.is_empty(),
            "{name} resurrect"
        );
    }

    #[test]
    fn fixture_has_thirteen_cases() {
        assert_eq!(13, cases().len());
    }

    #[test]
    fn upload_new_note() {
        verify("upload_new_note");
    }
    #[test]
    fn download_new_note() {
        verify("download_new_note");
    }
    #[test]
    fn local_edit_upload() {
        verify("local_edit_upload");
    }
    #[test]
    fn remote_edit_download() {
        verify("remote_edit_download");
    }
    #[test]
    fn both_edit_same_content() {
        verify("both_edit_same_content");
    }
    #[test]
    fn conflict_both_edit_different() {
        verify("conflict_both_edit_different");
    }
    #[test]
    fn rename_by_same_id() {
        verify("rename_by_same_id");
    }
    #[test]
    fn delete_local_safe() {
        verify("delete_local_safe");
    }
    #[test]
    fn delete_local_unsafe_remote_changed() {
        verify("delete_local_unsafe_remote_changed");
    }
    #[test]
    fn remote_deleted_local_unchanged() {
        verify("remote_deleted_local_unchanged");
    }
    #[test]
    fn note_without_id_ignored() {
        verify("note_without_id_ignored");
    }
    #[test]
    fn media_not_downloaded_by_default() {
        verify("media_not_downloaded_by_default");
    }
    #[test]
    fn token_invalid_stops_cycle() {
        verify("token_invalid_stops_cycle");
    }
}
