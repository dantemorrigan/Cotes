use crate::model::*;
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct Remote {
    pub file: String,
    pub changed: i64,
    pub deleted: bool,
}
pub trait Drive {
    fn list(&self) -> Result<BTreeMap<String, Remote>>;
    fn read(&self, r: &Remote) -> Result<Note>;
    fn write(&self, key: &str, t: i64, n: Option<&Note>, existing: Option<&Remote>) -> Result<()>;
}

// Match Android SyncMerge. A missing file alone never means deletion.
pub fn reconcile(book: &mut Book, drive: &impl Drive) -> Result<()> {
    let files = drive.list()?;
    let keys: BTreeSet<_> = book
        .notes
        .keys()
        .chain(book.deleted.keys())
        .chain(files.keys())
        .cloned()
        .collect();
    for k in keys {
        let mine = book.notes.get(&k);
        if mine.is_some_and(Note::blank) {
            continue;
        }
        let local = book.time(&k).unwrap_or(0);
        let remote = files.get(&k);
        let cloud = remote.map_or(0, |r| r.changed);
        let base = book.base.get(&k).copied().unwrap_or(0);
        if local != cloud {
            let conflict = mine.is_some()
                && remote.is_some_and(|r| !r.deleted)
                && local > base
                && cloud > base;
            let mut incoming = None;
            if let Some(r) = remote.filter(|r| !r.deleted && (conflict || cloud > local)) {
                let n = drive.read(r)?;
                ensure!(
                    n.id == k && n.changed == cloud && !n.blank(),
                    "Данные в Drive изменились. Повторите синхронизацию."
                );
                incoming = Some(n);
            }
            if let (Some(a), Some(b)) = (mine, incoming.as_ref()) {
                if conflict && !a.same(b) {
                    let mut copy = if local > cloud { b } else { a }.clone();
                    copy.id = id();
                    copy.title = format!("{} (конфликт)", copy.label());
                    copy.changed = now();
                    // Persist the losing version before overwriting anything in Drive.
                    drive.write(&copy.id, copy.changed, Some(&copy), None)?;
                    book.base.insert(copy.id.clone(), copy.changed);
                    book.add(copy);
                }
            }
            if local > cloud {
                drive.write(&k, local, book.notes.get(&k), remote)?;
            } else if let Some(n) = incoming {
                book.add(n)
            } else if local > 0 {
                book.notes.remove(&k);
                book.deleted.insert(k.clone(), cloud);
            } else {
                continue;
            }
        }
        book.base.insert(k, local.max(cloud));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Fake(RefCell<Book>);
    impl Drive for Fake {
        fn list(&self) -> Result<BTreeMap<String, Remote>> {
            let b = self.0.borrow();
            Ok(b.notes
                .keys()
                .chain(b.deleted.keys())
                .map(|k| {
                    (
                        k.clone(),
                        Remote {
                            file: k.clone(),
                            changed: b.time(k).unwrap(),
                            deleted: b.deleted.contains_key(k),
                        },
                    )
                })
                .collect())
        }
        fn read(&self, r: &Remote) -> Result<Note> {
            Ok(self.0.borrow().notes[&r.file].clone())
        }
        fn write(&self, k: &str, t: i64, n: Option<&Note>, _: Option<&Remote>) -> Result<()> {
            let mut b = self.0.borrow_mut();
            if let Some(n) = n {
                b.add(n.clone())
            } else {
                b.notes.remove(k);
                b.deleted.insert(k.into(), t);
            }
            Ok(())
        }
    }
    #[test]
    fn empty_pc_pulls_android_notes_without_writes() {
        struct Android(Note);
        impl Drive for Android {
            fn list(&self) -> Result<BTreeMap<String, Remote>> {
                Ok(BTreeMap::from([
                    (
                        self.0.id.clone(),
                        Remote {
                            file: "live".into(),
                            changed: self.0.changed,
                            deleted: false,
                        },
                    ),
                    (
                        "removed".into(),
                        Remote {
                            file: "gone".into(),
                            changed: 42,
                            deleted: true,
                        },
                    ),
                ]))
            }
            fn read(&self, r: &Remote) -> Result<Note> {
                assert_eq!(r.file, "live");
                Ok(self.0.clone())
            }
            fn write(&self, _: &str, _: i64, _: Option<&Note>, _: Option<&Remote>) -> Result<()> {
                panic!("Unexpected upload on first download")
            }
        }
        let mut note = Note::new();
        note.content = "Телефон".into();
        note.pinned = true;
        let drive = Android(note.clone());
        let mut pc = Book::default();
        let mut end = pc.clone();
        reconcile(&mut end, &drive).unwrap();
        pc.apply(&Book::default(), end);
        reconcile(&mut pc, &drive).unwrap();
        assert_eq!(pc.notes.len(), 1);
        assert_eq!(pc.notes[&note.id], note);
    }
    #[test]
    fn two_devices() {
        let d = Fake::default();
        let mut pc = Book::default();
        let mut phone = Book::default();
        let mut n = Note::new();
        let k = n.id.clone();
        n.content = "текст".into();
        pc.add(n.clone());
        reconcile(&mut pc, &d).unwrap();
        reconcile(&mut phone, &d).unwrap();
        assert_eq!(phone.notes, pc.notes);
        n.pinned = true;
        n.touch(false);
        phone.add(n.clone());
        reconcile(&mut phone, &d).unwrap();
        reconcile(&mut pc, &d).unwrap();
        assert!(pc.notes[&k].pinned);
        pc.delete(&k);
        reconcile(&mut pc, &d).unwrap();
        reconcile(&mut phone, &d).unwrap();
        assert!(phone.notes.is_empty());
        n.changed = phone.deleted[&k] + 1;
        phone.add(n);
        reconcile(&mut phone, &d).unwrap();
        reconcile(&mut pc, &d).unwrap();
        assert_eq!(phone.notes, pc.notes);
    }
    #[test]
    fn concurrent_edits() {
        let d = Fake::default();
        let mut pc = Book::default();
        let mut n = Note::new();
        n.content = "A".into();
        pc.add(n.clone());
        reconcile(&mut pc, &d).unwrap();
        n.content = "B".into();
        n.touch(true);
        d.0.borrow_mut().add(n.clone());
        let start = pc.clone();
        n.content = "C".into();
        n.touch(true);
        pc.add(n);
        let mut end = start.clone();
        reconcile(&mut end, &d).unwrap();
        pc.apply(&start, end);
        reconcile(&mut pc, &d).unwrap();
        reconcile(&mut pc, &d).unwrap();
        assert_eq!(pc.notes.len(), 2);
        assert_eq!(pc.notes, d.0.borrow().notes);
        for s in ["B", "C"] {
            assert!(pc.notes.values().any(|n| n.content == s))
        }
    }
}
