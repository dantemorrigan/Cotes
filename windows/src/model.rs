use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
use uuid::Uuid;

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub created: i64,
    pub updated: i64,
    pub pinned: bool,
    pub changed: i64,
}
impl Note {
    pub fn new() -> Self {
        let t = now();
        Self {
            id: id(),
            title: String::new(),
            content: String::new(),
            created: t,
            updated: t,
            changed: t,
            pinned: false,
        }
    }
    pub fn label(&self) -> &str {
        if self.title.trim().is_empty() {
            self.content
                .lines()
                .map(str::trim)
                .find(|s| !s.is_empty())
                .unwrap_or(tr!("Без названия", "Untitled"))
                .trim_start_matches('#')
                .trim()
        } else {
            self.title.trim()
        }
    }
    pub fn blank(&self) -> bool {
        self.title.trim().is_empty() && self.content.trim().is_empty()
    }
    pub fn touch(&mut self, edit: bool) {
        self.changed = now().max(self.changed.saturating_add(1));
        if edit {
            self.updated = self.changed
        }
    }
    pub fn same(&self, other: &Self) -> bool {
        self.title == other.title && self.content == other.content && self.pinned == other.pinned
    }
}

type Times = BTreeMap<String, i64>;
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Book {
    pub notes: BTreeMap<String, Note>,
    pub deleted: Times,
    pub base: Times,
    pub owner: Option<String>,
}
pub fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut f = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    f.persist(path).map_err(|err| err.error)?;
    Ok(())
}
impl Book {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = match fs::read(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            r => r?,
        };
        let book: Self = serde_json::from_slice(&bytes)?;
        ensure!(
            book.notes
                .iter()
                .all(|(k, n)| k == &n.id && !book.deleted.contains_key(k)),
            tr!("Ошибка структуры заметок", "Invalid note library")
        );
        Ok(book)
    }
    pub fn add(&mut self, n: Note) {
        self.deleted.remove(&n.id);
        self.notes.insert(n.id.clone(), n);
    }
    pub fn delete(&mut self, key: &str) -> Option<Note> {
        let n = self.notes.remove(key)?;
        if !n.blank() || self.base.contains_key(key) || n.created != n.changed {
            self.deleted
                .insert(key.into(), now().max(n.changed.saturating_add(1)));
        }
        Some(n)
    }
    pub fn backup(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec_pretty(
            &serde_json::json!({"app":"Cotes","version":1,"exported":chrono::Utc::now().to_rfc3339(),"notes":self.notes.values().filter(|n|!n.blank()).collect::<Vec<_>>()}),
        )?)
    }
    pub fn import(&mut self, data: &[u8]) -> Result<usize> {
        let mut v: serde_json::Value = serde_json::from_slice(data)?;
        if v.is_object() {
            v = v["notes"].take()
        }
        let incoming: Vec<Note> = serde_json::from_value(v)?;
        let before = self.notes.len();
        for mut n in incoming {
            if n.blank() || self.notes.get(&n.id).is_some_and(|old| old.same(&n)) {
                continue;
            }
            if n.id.is_empty() || self.notes.contains_key(&n.id) || self.deleted.contains_key(&n.id)
            {
                if self
                    .notes
                    .values()
                    .any(|old| old.created == n.created && old.updated == n.updated && old.same(&n))
                {
                    continue;
                }
                n.id = id();
                n.touch(false)
            }
            self.add(n);
        }
        Ok(self.notes.len() - before)
    }
    pub fn time(&self, k: &str) -> Option<i64> {
        self.notes
            .get(k)
            .map(|n| n.changed)
            .or_else(|| self.deleted.get(k).copied())
    }
    // Apply only records unchanged since the worker took its snapshot.
    pub fn apply(&mut self, start: &Book, end: Book) {
        for (key, t) in end.base {
            if self.time(&key) != start.time(&key) {
                continue;
            }
            if let Some(n) = end.notes.get(&key) {
                self.add(n.clone())
            } else if let Some(at) = end.deleted.get(&key) {
                self.notes.remove(&key);
                self.deleted.insert(key.clone(), *at);
            }
            self.base.insert(key, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_restore_keeps_both_revisions_once() -> Result<()> {
        let mut b = Book::default();
        let mut note = Note::new();
        note.content = "Версия из копии".into();
        b.add(note.clone());
        let data = b.backup()?;
        note.content = "Изменено локально".into();
        b.add(note.clone());
        assert_eq!(b.import(&data)?, 1);
        assert_eq!(b.import(&data)?, 0);
        assert_eq!(b.notes[&note.id], note);
        Ok(())
    }
    #[test]
    fn android_backup_and_restart() -> Result<()> {
        let data = r##"{"app":"Cotes","version":1,"notes":[{"id":"a1","title":"Май","content":"# План\n- [ ] 🎧","created":10,"updated":20,"pinned":true,"changed":30}]}"##;
        let mut book = Book::default();
        assert_eq!(book.import(data.as_bytes())?, 1);
        assert_eq!(book.import(data.as_bytes())?, 0);
        let backup: serde_json::Value = serde_json::from_slice(&book.backup()?)?;
        let source: serde_json::Value = serde_json::from_str(data)?;
        assert_eq!(backup["notes"], source["notes"]);
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("notes.json");
        atomic(&path, &serde_json::to_vec(&book)?)?;
        assert_eq!(Book::load(&path)?.notes, book.notes);
        book.delete("a1");
        atomic(&path, &serde_json::to_vec(&book)?)?;
        assert_eq!(Book::load(&path)?.deleted, book.deleted);
        fs::write(&path, b"{")?;
        assert!(Book::load(&path).is_err());
        assert_eq!(fs::read(&path)?, b"{");
        Ok(())
    }
}
