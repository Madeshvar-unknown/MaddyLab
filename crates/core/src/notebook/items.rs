//! What a notebook keeps beside its sources, each as one file in a folder
//! of its kind: notes, conversations and study sets.

use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Notebook, not_found, unix_secs, valid_id};
use crate::{Error, Result};

/// A file in one of the notebook's folders, by id, with its last change.
pub struct Item {
    pub id: String,
    /// Unix seconds.
    pub updated: u64,
}

/// Conversation the command line writes to, and the one conversation of
/// notebooks made before they could hold several.
pub const FIRST_CHAT: &str = "log";

/// Name of the append-only change log under `.maddylab/`.
pub const CHANGES_FILE: &str = "changes.jsonl";

/// One kind of thing a notebook holds, as `sync` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Source,
    Chat,
    Note,
    Studio,
}

/// A write to a notebook, kept so a client can fetch what changed since it
/// last looked instead of the whole notebook.
#[derive(Debug, Clone)]
pub struct Change {
    /// Unix seconds, strictly later than the previous change's.
    pub ts: u64,
    pub kind: ChangeKind,
    pub id: String,
    /// The item was removed, so `id` no longer exists.
    pub deleted: bool,
}

/// One line of `changes.jsonl`.
#[derive(Serialize, Deserialize)]
struct ChangeRecord {
    ts: u64,
    kind: ChangeKind,
    id: String,
    #[serde(default)]
    deleted: bool,
}

/// Splits a note file into its title (the first line's `# ` heading) and body.
fn split_note(raw: &str) -> (String, String) {
    match raw.strip_prefix("# ") {
        Some(rest) => {
            let (title, body) = rest.split_once('\n').unwrap_or((rest, ""));
            (
                title.trim().to_string(),
                body.trim_start_matches(['\n', '\r']).to_string(),
            )
        }
        None => (String::new(), raw.to_string()),
    }
}

impl Notebook {
    /// The file of an item in one of the notebook's folders.
    pub fn item_path(&self, folder: &str, id: &str, ext: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err(not_found(format!("Nothing in {folder} is called “{id}”.")));
        }
        Ok(self.dir.join(folder).join(format!("{id}.{ext}")))
    }

    /// Items in a folder with the given extension, most recently changed first.
    pub fn items(&self, folder: &str, ext: &str) -> Result<Vec<Item>> {
        let entries = match std::fs::read_dir(self.dir.join(folder)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut items = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|id| valid_id(id))
            else {
                continue;
            };
            if path.extension().and_then(|e| e.to_str()) != Some(ext) {
                continue;
            }
            let updated = entry
                .metadata()
                .and_then(|m| m.modified())
                .map_or(0, unix_secs);
            items.push(Item {
                id: id.to_string(),
                updated,
            });
        }
        items.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| b.id.cmp(&a.id)));
        Ok(items)
    }

    /// An unused id for a new item: the time in milliseconds, so ids sort by age.
    pub fn new_item_id(&self, folder: &str, ext: &str) -> String {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        (ms..)
            .map(|n| n.to_string())
            .find(|id| !self.dir.join(folder).join(format!("{id}.{ext}")).exists())
            .expect("an unused id exists")
    }

    pub fn delete_item(&self, folder: &str, id: &str, ext: &str) -> Result<()> {
        std::fs::remove_file(self.item_path(folder, id, ext)?).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                not_found(format!("Nothing in {folder} is called “{id}”."))
            }
            _ => e.into(),
        })?;
        let kind = match folder {
            "chats" => Some(ChangeKind::Chat),
            "notes" => Some(ChangeKind::Note),
            "studio" => Some(ChangeKind::Studio),
            _ => None,
        };
        if let Some(kind) = kind {
            self.record_change(kind, id, true)?;
        }
        Ok(())
    }

    pub fn append_chat(&self, chat: &str, record: &impl Serialize) -> Result<()> {
        let line = serde_json::to_string(record).map_err(|e| Error::Invalid(e.to_string()))?;
        let path = self.item_path("chats", chat, "jsonl")?;
        std::fs::create_dir_all(self.dir.join("chats"))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(file, "{line}")?;
        self.record_change(ChangeKind::Chat, chat, false)
    }

    /// A note's title and Markdown body.
    pub fn read_note(&self, id: &str) -> Result<(String, String)> {
        let raw =
            std::fs::read_to_string(self.item_path("notes", id, "md")?).map_err(|e| {
                match e.kind() {
                    std::io::ErrorKind::NotFound => {
                        not_found(format!("No note “{id}” in this notebook."))
                    }
                    _ => e.into(),
                }
            })?;
        Ok(split_note(&raw))
    }

    pub fn write_note(&self, id: &str, title: &str, body: &str) -> Result<()> {
        let path = self.item_path("notes", id, "md")?;
        std::fs::create_dir_all(self.dir.join("notes"))?;
        let title = title.trim().replace(['\n', '\r'], " ");
        let title = if title.is_empty() {
            "Untitled note"
        } else {
            &title
        };
        let tmp = path.with_extension("md.tmp");
        std::fs::write(&tmp, format!("# {title}\n\n{}\n", body.trim_end()))?;
        std::fs::rename(tmp, path)?;
        self.record_change(ChangeKind::Note, id, false)
    }

    fn changes_path(&self) -> PathBuf {
        self.dir.join(".maddylab").join(CHANGES_FILE)
    }

    /// Records one change for `sync`. The timestamp is strictly later than the
    /// last record's, so a client that echoes the watermark never misses a
    /// second change made in the same second.
    pub fn record_change(&self, kind: ChangeKind, id: &str, deleted: bool) -> Result<()> {
        let ts = unix_secs(SystemTime::now()).max(self.last_change_ts()?.saturating_add(1));
        let record = ChangeRecord {
            ts,
            kind,
            id: id.to_string(),
            deleted,
        };
        let line = serde_json::to_string(&record).map_err(|e| Error::Invalid(e.to_string()))?;
        std::fs::create_dir_all(self.dir.join(".maddylab"))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.changes_path())?;
        writeln!(file, "{line}")?;
        Ok(())
    }

    /// One past the newest record: the watermark a client sends with its next
    /// `sync`. Strictly later than every change recorded so far.
    pub fn change_watermark(&self) -> Result<u64> {
        Ok(self.last_change_ts()?.saturating_add(1))
    }

    /// The timestamp of the newest record, read from the file's tail rather
    /// than all of it: the log only grows.
    fn last_change_ts(&self) -> Result<u64> {
        let mut file = match std::fs::File::open(self.changes_path()) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e.into()),
        };
        // A record is a short line; the last few are enough after a partial read.
        const TAIL: u64 = 8 * 1024;
        file.seek(SeekFrom::Start(file.metadata()?.len().saturating_sub(TAIL)))?;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw)?;
        Ok(String::from_utf8_lossy(&raw)
            .lines()
            .rev()
            .find_map(|line| serde_json::from_str::<ChangeRecord>(line).ok())
            .map_or(0, |record| record.ts))
    }

    /// Changes recorded at or after `since`, oldest first. Records carry
    /// strictly increasing timestamps, so `>=` never repeats a change for a
    /// client whose watermark is `change_watermark()`.
    pub fn changes_since(&self, since: u64, limit: usize) -> Result<Vec<Change>> {
        let raw = match std::fs::read_to_string(self.changes_path()) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        Ok(raw
            .lines()
            .filter_map(|line| serde_json::from_str::<ChangeRecord>(line).ok())
            .filter(|record| record.ts >= since && valid_id(&record.id))
            .take(limit)
            .map(|record| Change {
                ts: record.ts,
                kind: record.kind,
                id: record.id,
                deleted: record.deleted,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_keep_title_and_body_and_ids_stay_in_their_folder() {
        let dir = std::env::temp_dir().join(format!("maddylab-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let nb = Notebook::open_or_create(&dir, "History").unwrap();
        let id = nb.new_item_id("notes", "md");
        let body = "The war ended in 1648 [[A0|signed in 1648]].\n\n# Not a title";
        nb.write_note(&id, "Causes\nof the war", body).unwrap();
        assert_eq!(
            nb.read_note(&id).unwrap(),
            ("Causes of the war".to_string(), format!("{body}\n"))
        );
        let listed: Vec<String> = nb
            .items("notes", "md")
            .unwrap()
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(listed, std::slice::from_ref(&id));
        assert!(nb.item_path("notes", "../notebook", "md").is_err());
        assert!(nb.read_note("missing").is_err());
        nb.delete_item("notes", &id, "md").unwrap();
        assert!(nb.items("notes", "md").unwrap().is_empty());
    }

    #[test]
    fn changes_are_ordered_and_a_delete_appears_once() {
        let dir = std::env::temp_dir().join(format!("maddylab-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut nb = Notebook::open_or_create(&dir, "Changes").unwrap();
        nb.add_text("One", "first").unwrap();
        nb.add_text("Two", "second").unwrap();

        let all = nb.changes_since(0, 10).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all[0].ts < all[1].ts);
        assert_eq!(all[0].kind, ChangeKind::Source);
        assert!(!all[0].deleted);
        // The watermark is inclusive: asking exactly at a change still sees it,
        // so a clock that lands on the same second cannot drop it.
        assert_eq!(nb.changes_since(all[1].ts, 10).unwrap().len(), 1);

        let water = nb.change_watermark().unwrap();
        assert!(water > all[1].ts);
        assert!(nb.changes_since(water, 10).unwrap().is_empty());

        let id = nb.sources[0].id.clone();
        nb.remove_source(&id).unwrap();
        let deleted = nb.changes_since(water, 10).unwrap();
        assert_eq!(deleted.len(), 1);
        assert!(deleted[0].deleted);
        assert_eq!(deleted[0].id, id);
        assert_eq!(deleted[0].kind, ChangeKind::Source);

        let after = nb.change_watermark().unwrap();
        assert!(nb.changes_since(after, 10).unwrap().is_empty());
    }
}
