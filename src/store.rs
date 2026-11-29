//! Índice do armazenamento: Note, frontmatter YAML, parse, render, salvar/criar.
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use serde_yaml_ng::{Mapping, Value};

use crate::theme::colors;

// ---------------------------------------------------------------- notas

#[derive(Clone)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub color: String,
    pub group: String,
    pub order: f64,
    pub pinned: bool,
    pub hidden: bool,
    pub remind_at: String,
    pub protected: bool,
    pub autosave: Option<bool>,
    pub secret_title: String,
    pub secret_body: String,
    pub created: String,
    pub updated: String,
    pub mtime: u64,
    pub path: PathBuf,
    pub extra: Mapping,
}

pub fn now_iso() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

pub fn mtime_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn split_frontmatter(raw: &str) -> (String, String) {
    let rest = raw.strip_prefix("---\n").or_else(|| raw.strip_prefix("---\r\n"));
    let Some(rest) = rest else {
        return (String::new(), raw.to_string());
    };
    let end = rest
        .find("\n---")
        .or_else(|| rest.find("\r\n---"))
        .unwrap_or(rest.len());
    let front = rest[..end].to_string();
    let mut body = rest[end..].to_string();
    body = body
        .strip_prefix("\n---")
        .or_else(|| body.strip_prefix("\r\n---"))
        .unwrap_or(&body)
        .trim_start_matches(['\r', '\n'])
        .to_string();
    (front, body)
}

pub fn text(map: &Mapping, key: &str) -> String {
    map.get(key)
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string()
}

pub fn flag(map: &Mapping, key: &str) -> bool {
    map.get(key).and_then(|value| value.as_bool()).unwrap_or(false)
}

pub fn number(map: &Mapping, key: &str) -> f64 {
    match map.get(key) {
        Some(Value::Number(value)) => value.as_f64().unwrap_or(0.0),
        Some(Value::String(value)) => value.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn parse_note(path: PathBuf) -> Option<Note> {
    let raw = fs::read_to_string(&path).ok()?;
    let raw = raw.trim_start_matches('\u{feff}');
    let mtime = fs::metadata(&path).ok().map(|meta| mtime_ms(&meta)).unwrap_or(0);
    let (front, body) = split_frontmatter(&raw);
    let map: Mapping = serde_yaml_ng::from_str(&front).unwrap_or_default();
    let id = {
        let value = text(&map, "id");
        if value.is_empty() {
            uuid::Uuid::now_v7().to_string()
        } else {
            value
        }
    };
    let color = {
        let value = text(&map, "color");
        if colors().iter().any(|(id, _)| *id == value) {
            value
        } else {
            "mauve".into()
        }
    };
    let mut title = fix_mojibake(&text(&map, "title"));
    let protected = flag(&map, "protected");
    if protected && title.trim().is_empty() {
        title = "Nota protegida".into();
    }
    Some(Note {
        id,
        title,
        body: fix_mojibake(&body),
        color,
        group: fix_mojibake(&text(&map, "group")),
        order: number(&map, "order"),
        pinned: flag(&map, "pinned"),
        hidden: flag(&map, "hidden"),
        remind_at: text(&map, "remind_at"),
        protected,
        secret_title: text(&map, "secret_title"),
        secret_body: text(&map, "secret_body"),
        autosave: map.get("autosave").and_then(|value| value.as_bool()),
        created: text(&map, "created"),
        updated: text(&map, "updated"),
        mtime,
        path,
        extra: map,
    })
}

pub fn all_notes(dir: &Path) -> Vec<Note> {
    list_notes_raw(dir)
}

pub fn list_notes(dir: &Path) -> Vec<Note> {
    list_notes_raw(dir).into_iter().filter(|note| !note.hidden).collect()
}

fn list_notes_raw(dir: &Path) -> Vec<Note> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut notes: Vec<Note> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .filter_map(parse_note)
        .collect();
    notes.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(a.order.total_cmp(&b.order))
            .then(b.mtime.cmp(&a.mtime))
    });
    notes
}


pub fn fix_mojibake(text: &str) -> String {
    if !text.contains('\u{00c3}') && !text.contains('\u{00c2}') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let value = chars[index] as u32;
        let needed = if value < 0x80 {
            0
        } else if (0xC2..0xE0).contains(&value) {
            2
        } else if (0xE0..0xF0).contains(&value) {
            3
        } else if (0xF0..0xF5).contains(&value) {
            4
        } else {
            0
        };
        if needed > 0 && index + needed <= chars.len() {
            let mut bytes = Vec::with_capacity(needed);
            let mut valid = true;
            for offset in 0..needed {
                let ch = chars[index + offset] as u32;
                if ch > 0xFF {
                    valid = false;
                    break;
                }
                if offset > 0 && !(0x80..0xC0).contains(&ch) {
                    valid = false;
                    break;
                }
                bytes.push(ch as u8);
            }
            if valid {
                if let Ok(decoded) = String::from_utf8(bytes) {
                    out.push_str(&decoded);
                    index += needed;
                    continue;
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in title.to_lowercase().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "nota".into()
    } else {
        out.chars().take(60).collect()
    }
}

pub fn render(note: &Note) -> String {
    let mut head = note.extra.clone();
    head.insert(Value::from("id"), Value::from(note.id.clone()));
    head.insert(Value::from("title"), Value::from(note.title.clone()));
    head.insert(Value::from("color"), Value::from(note.color.clone()));
    head.insert(Value::from("group"), Value::from(note.group.clone()));
    head.insert(Value::from("order"), Value::from(note.order));
    head.insert(Value::from("pinned"), Value::from(note.pinned));
    head.insert(Value::from("hidden"), Value::from(note.hidden));
    if !note.secret_title.is_empty() {
        head.insert(
            Value::from("secret_title"),
            Value::from(note.secret_title.clone()),
        );
    }
    if !note.secret_body.is_empty() {
        head.insert(
            Value::from("secret_body"),
            Value::from(note.secret_body.clone()),
        );
    }
    head.insert(Value::from("remind_at"), Value::from(note.remind_at.clone()));
    head.insert(Value::from("protected"), Value::from(note.protected));
    if let Some(autosave) = note.autosave {
        head.insert(Value::from("autosave"), Value::from(autosave));
    }
    head.insert(Value::from("created"), Value::from(note.created.clone()));
    head.insert(Value::from("updated"), Value::from(note.updated.clone()));
    let yaml = serde_yaml_ng::to_string(&head).unwrap_or_default();
    format!("---\n{}---\n\n{}\n", yaml, note.body.trim_end())
}

fn same_content(a: &Note, b: &Note) -> bool {
    a.title == b.title
        && a.body == b.body
        && a.color == b.color
        && a.group == b.group
        && a.hidden == b.hidden
        && a.remind_at == b.remind_at
        && a.protected == b.protected
        && a.autosave == b.autosave
        && a.secret_title == b.secret_title
        && a.secret_body == b.secret_body
}

fn same_layout(a: &Note, b: &Note) -> bool {
    a.order.total_cmp(&b.order) == std::cmp::Ordering::Equal && a.pinned == b.pinned
}

pub fn save_note(note: &mut Note) -> Result<(), String> {
    let new_file = note.path.as_os_str().is_empty();
    if !new_file {
        let meta = fs::metadata(&note.path).map_err(|error| error.to_string())?;
        if mtime_ms(&meta) != note.mtime {
            return Err("conflito: o arquivo mudou por fora".into());
        }
        if let Some(disk) = parse_note(note.path.clone()) {
            if same_content(&disk, note) && same_layout(&disk, note) {
                note.mtime = disk.mtime;
                note.updated = disk.updated;
                return Ok(());
            }
            if same_content(&disk, note) {
                note.updated = disk.updated;
            } else {
                note.updated = now_iso();
            }
        } else {
            note.updated = now_iso();
        }
    } else {
        note.updated = now_iso();
    }
    let date = note.created.get(..10).unwrap_or("nota").to_string();
    let wanted = note
        .path
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!("{date}-{}.md", slug(&note.title)));
    if wanted != note.path && !wanted.exists() {
        let previous = note.path.clone();
        note.path = wanted;
        let _ = fs::remove_file(previous);
    }
    let rendered = render(note);
    let tmp = note.path.with_extension("md.tmp");
    fs::write(&tmp, rendered).map_err(|error| error.to_string())?;
    fs::rename(&tmp, &note.path).map_err(|error| error.to_string())?;
    note.mtime = fs::metadata(&note.path).map(|m| mtime_ms(&m)).unwrap_or(0);
    Ok(())
}

pub fn blank_note(group: &str, order: f64) -> Note {
    let now = now_iso();
    Note {
        id: uuid::Uuid::now_v7().to_string(),
        title: "Nova nota".into(),
        body: String::new(),
        color: "mauve".into(),
        group: group.to_string(),
        order,
        pinned: false,
        hidden: false,
        remind_at: String::new(),
        protected: false,
        secret_title: String::new(),
        secret_body: String::new(),
        autosave: None,
        created: now.clone(),
        updated: now,
        mtime: 0,
        path: PathBuf::new(),
        extra: Mapping::new(),
    }
}

pub fn save_new(dir: &Path, note: &mut Note) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let date = note.created.get(..10).unwrap_or("nota").to_string();
    let mut path = dir.join(format!("{date}-{}.md", slug(&note.title)));
    let mut index = 2;
    while path.exists() {
        path = dir.join(format!("{date}-{}-{index}.md", slug(&note.title)));
        index += 1;
    }
    note.path = path;
    note.mtime = 0;
    note.updated = now_iso();
    let rendered = render(note);
    let tmp = note.path.with_extension("md.tmp");
    fs::write(&tmp, rendered).map_err(|error| error.to_string())?;
    fs::rename(&tmp, &note.path).map_err(|error| error.to_string())?;
    note.mtime = fs::metadata(&note.path).map(|m| mtime_ms(&m)).unwrap_or(0);
    Ok(())
}

pub fn create_note(dir: &Path, group: &str) -> Result<Note, String> {
    let mut note = blank_note(group, 0.0);
    save_new(dir, &mut note)?;
    Ok(note)
}

/// Ordena por fração com folga. Devolve só as notas cujo `order` precisa mudar;
/// no caso normal é apenas a nota movida.
pub fn plan_reorder(notes: &[Note], id: &str, slot: usize) -> Vec<(String, f64)> {
    let Some(from) = notes.iter().position(|note| note.id == id) else {
        return Vec::new();
    };
    let mut rest: Vec<Note> = notes.to_vec();
    let moved = rest.remove(from);
    let pinned_left = rest.iter().filter(|note| note.pinned).count();
    let adjusted = if slot > from { slot - 1 } else { slot };
    let target = if moved.pinned {
        adjusted.min(pinned_left)
    } else {
        adjusted.max(pinned_left).min(rest.len())
    };
    let previous = target.checked_sub(1).and_then(|index| rest.get(index));
    let next = rest.get(target);
    let provisional = match (previous, next) {
        (Some(previous), Some(next)) => {
            let gap = next.order - previous.order;
            if gap > 1e-6 {
                return vec![(id.to_string(), previous.order + gap / 2.0)];
            }
            previous.order
        }
        (Some(previous), None) => return vec![(id.to_string(), previous.order + 10.0)],
        (None, Some(next)) => return vec![(id.to_string(), next.order - 10.0)],
        (None, None) => return vec![(id.to_string(), 10.0)],
    };
    let mut visual: Vec<(String, f64)> = rest
        .iter()
        .map(|note| (note.id.clone(), note.order))
        .collect();
    visual.insert(target, (id.to_string(), provisional));

    let mut lo = target;
    while lo > 0 && visual[lo].1 - visual[lo - 1].1 < 10.0 {
        lo -= 1;
    }
    let mut hi = target;
    while hi + 1 < visual.len() && visual[hi + 1].1 - visual[hi].1 < 10.0 {
        hi += 1;
    }
    let mut anchor = if lo > 0 { visual[lo - 1].1 + 10.0 } else { 10.0 };
    loop {
        let last = anchor + (hi - lo) as f64 * 10.0;
        let outside = visual.get(hi + 1).map(|item| item.1);
        if outside.map(|value| last < value - 10.0).unwrap_or(true) || hi + 1 >= visual.len() {
            break;
        }
        if anchor > 10.0 {
            anchor = (anchor - 10.0).max(10.0);
        } else {
            hi += 1;
        }
    }
    let mut out = Vec::new();
    for (offset, (note_id, old)) in visual[lo..=hi].iter().enumerate() {
        let value = anchor + offset as f64 * 10.0;
        if (value - *old).abs() > 1e-9 || note_id == id {
            out.push((note_id.clone(), value));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(1);

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hashimemo-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn create_does_not_write_autosave() {
        let dir = temp_dir();
        let note = create_note(&dir, "").unwrap();
        let disk = parse_note(note.path.clone()).unwrap();
        assert_eq!(disk.autosave, None);
        assert!(!fs::read_to_string(&note.path).unwrap().contains("autosave:"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn blank_note_creates_no_file() {
        let dir = temp_dir();
        let note = blank_note("grupo", 10.0);
        assert!(note.path.as_os_str().is_empty());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        assert_eq!(note.autosave, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_is_noop_when_nothing_changed() {
        let dir = temp_dir();
        let mut note = create_note(&dir, "").unwrap();
        let before = fs::metadata(&note.path).unwrap();
        let stamp = mtime_ms(&before);
        let updated = note.updated.clone();
        std::thread::sleep(std::time::Duration::from_millis(20));
        save_note(&mut note).unwrap();
        let after = fs::metadata(&note.path).unwrap();
        assert_eq!(mtime_ms(&after), stamp);
        assert_eq!(note.updated, updated);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_writes_only_when_user_content_changes() {
        let dir = temp_dir();
        let mut note = create_note(&dir, "").unwrap();
        let stamp = note.mtime;
        std::thread::sleep(std::time::Duration::from_millis(20));
        note.body = "corpo novo".into();
        save_note(&mut note).unwrap();
        assert!(note.mtime > stamp);
        let disk = parse_note(note.path.clone()).unwrap();
        assert_eq!(disk.body.trim_end(), "corpo novo");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn order_change_keeps_updated_and_only_touches_moved_note() {
        let dir = temp_dir();
        let mut first = create_note(&dir, "").unwrap();
        let mut second = create_note(&dir, "").unwrap();
        first.order = 10.0;
        second.order = 20.0;
        save_note(&mut first).unwrap();
        save_note(&mut second).unwrap();
        let updated = second.updated.clone();
        std::thread::sleep(std::time::Duration::from_millis(20));
        second.order = 15.0;
        save_note(&mut second).unwrap();
        assert_eq!(second.updated, updated);
        let stamp = mtime_ms(&fs::metadata(&first.path).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
        second.order = 25.0;
        save_note(&mut second).unwrap();
        assert_eq!(mtime_ms(&fs::metadata(&first.path).unwrap()), stamp);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_reorder_returns_only_moved_note_in_normal_case() {
        let dir = temp_dir();
        let mut notes = Vec::new();
        for _ in 0..3 {
            notes.push(create_note(&dir, "").unwrap());
        }
        for (index, note) in notes.iter_mut().enumerate() {
            note.order = (index as f64 + 1.0) * 10.0;
            save_note(note).unwrap();
        }
        let plan = plan_reorder(&notes, &notes[0].id, 2);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].0, notes[0].id);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_reorder_renumbers_only_the_tight_interval() {
        let dir = temp_dir();
        let mut notes = Vec::new();
        for _ in 0..5 {
            notes.push(create_note(&dir, "").unwrap());
        }
        for note in notes.iter_mut() {
            note.order = 10.0;
            save_note(note).unwrap();
        }
        let plan = plan_reorder(&notes, &notes[4].id, 2);
        assert!(!plan.is_empty());
        assert!(plan.len() < notes.len());
        let ids: Vec<&str> = plan.iter().map(|(id, _)| id.as_str()).collect();
        assert!(ids.contains(&notes[4].id.as_str()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn autosave_override_survives_global_change() {
        let dir = temp_dir();
        let mut note = create_note(&dir, "").unwrap();
        note.autosave = Some(true);
        note.body = "editado".into();
        save_note(&mut note).unwrap();
        let disk = parse_note(note.path.clone()).unwrap();
        assert_eq!(disk.autosave, Some(true));
        let _ = fs::remove_dir_all(&dir);
    }
}

