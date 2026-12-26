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
    fn read_batch(&self, files: &[&Remote]) -> Vec<Result<Note>> {
        files.iter().map(|r| self.read(r)).collect()
    }
    fn write(&self, key: &str, t: i64, n: Option<&Note>, existing: Option<&Remote>) -> Result<()>;
}

#[cfg(test)]
fn reconcile(book: &mut Book, drive: &impl Drive) -> Result<()> {
    run_sync(book, drive, |_, _, _| {})
}

// Send newly downloaded notes to the UI while the remaining files are in flight.
// Changes to existing notes are applied against the original snapshot at the end.
pub fn run_sync(
    book: &mut Book,
    drive: &impl Drive,
    mut progress: impl FnMut(usize, usize, Vec<Note>),
) -> Result<()> {
    use anyhow::Context;
    let files = drive.list().context(tr!(
        "Получение списка файлов Google Drive",
        "Listing files in Google Drive"
    ))?;
    let keys: BTreeSet<_> = book
        .notes
        .keys()
        .chain(book.deleted.keys())
        .chain(files.keys())
        .cloned()
        .collect();
    let mut new = Vec::new();
    let mut other = Vec::new();
    for k in keys {
        match (book.time(&k), files.get(&k)) {
            (None, Some(r)) if !r.deleted => new.push((k, r)),
            (None, _) => {}
            (Some(local), Some(r)) if local == r.changed => {
                book.base.insert(k, local);
            }
            _ => other.push(k),
        }
    }
    new.sort_by_key(|(_, r)| std::cmp::Reverse(r.changed));
    let total = new.len() + other.len();
    let mut done = 0;
    let mut errors = Vec::new();
    progress(0, total, vec![]);
    for batch in new.chunks(4) {
        let refs: Vec<_> = batch.iter().map(|(_, r)| *r).collect();
        let mut received = Vec::new();
        for ((k, r), result) in batch.iter().zip(drive.read_batch(&refs)) {
            match result {
                Ok(mut note)
                    if (note.id.is_empty() || note.id == *k)
                        && note.changed == r.changed
                        && !note.blank() =>
                {
                    note.id = k.clone();
                    book.base.insert(k.clone(), r.changed);
                    book.add(note.clone());
                    received.push(note);
                    done += 1;
                }
                Ok(_) => errors.push(anyhow::anyhow!(tr!(
                    "Версия или содержимое заметки не совпадают",
                    "Note version or content mismatch"
                ))),
                Err(e) => errors.push(e.context(tr!("Скачивание заметки", "Downloading note"))),
            }
        }
        progress(done, total, received);
    }
    // Each key is independent once the file listing is complete.
    for key in other {
        let remote = files.get(&key);
        match merge_one(book, drive, key, remote) {
            Ok(()) => done += 1,
            Err(e) => errors.push(e.context(tr!("Обмен изменениями", "Syncing changes"))),
        }
        progress(done, total, vec![]);
    }
    if let Some(first) = errors.into_iter().next() {
        return Err(first.context(tf!(
            "Обработано {done} из {total}",
            "Processed {done} of {total}"
        )));
    }
    Ok(())
}

// Match Android SyncMerge. A missing file alone never means deletion.
fn merge_one(
    book: &mut Book,
    drive: &impl Drive,
    k: String,
    remote: Option<&Remote>,
) -> Result<()> {
    let mine = book.notes.get(&k);
    if mine.is_some_and(Note::blank) {
        return Ok(());
    }
    let local = book.time(&k).unwrap_or(0);

    let cloud = remote.map_or(0, |r| r.changed);
    let base = book.base.get(&k).copied().unwrap_or(0);
    if local != cloud {
        let conflict =
            mine.is_some() && remote.is_some_and(|r| !r.deleted) && local > base && cloud > base;
        let mut incoming = None;
        if let Some(r) = remote.filter(|r| !r.deleted && (conflict || cloud > local)) {
            let mut n = drive.read(r)?;
            if n.id.is_empty() {
                n.id = k.clone();
            }
            ensure!(
                n.id == k && n.changed == cloud && !n.blank(),
                tr!(
                    "Данные в Drive изменились. Повторите синхронизацию.",
                    "Data changed in Drive. Sync again."
                )
            );
            incoming = Some(n);
        }
        if let (Some(a), Some(b)) = (mine, incoming.as_ref()) {
            if conflict && !a.same(b) {
                let mut copy = if local > cloud { b } else { a }.clone();
                copy.id = id();
                copy.title = tf!("{} (конфликт)", "{} (conflict)", copy.label());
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
            return Ok(());
        }
    }
    book.base.insert(k, local.max(cloud));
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
    fn failed_download_keeps_other_changes_and_retries_only_missing_note() {
        let drive = Fake::default();
        let mut pc = Book::default();
        let mut local = Note::new();
        local.content = "На ПК".into();
        pc.add(local.clone());
        let mut broken = Note::new();
        broken.changed += 10000;
        drive.0.borrow_mut().add(broken.clone());
        for i in 0..5 {
            let mut note = Note::new();
            note.content = format!("На телефоне {i}");
            drive.0.borrow_mut().add(note);
        }
        let mut events = Vec::new();
        let result = run_sync(&mut pc, &drive, |done, total, notes| {
            events.push((done, total, notes.len()));
        });
        assert!(result.is_err());
        assert_eq!(events, [(0, 7, 0), (3, 7, 3), (5, 7, 2), (6, 7, 0)]);
        assert_eq!(pc.notes.len(), 6);
        assert_eq!(drive.0.borrow().notes[&local.id], local);
        broken.content = "Восстановлена".into();
        drive.0.borrow_mut().add(broken);
        run_sync(&mut pc, &drive, |_, total, _| assert_eq!(total, 1)).unwrap();
        assert_eq!(pc.notes, drive.0.borrow().notes);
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
