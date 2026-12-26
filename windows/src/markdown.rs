use crate::model::{Book, Note};
use anyhow::{Result, ensure};
use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

impl Note {
    pub fn markdown(&self) -> String {
        if self.title.trim().is_empty() {
            self.content.clone()
        } else {
            format!("# {}\n\n{}", self.title.trim(), self.content)
        }
    }
}

impl Book {
    pub fn markdown_zip(&self) -> Result<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let mut used = HashSet::new();
        let mut notes: Vec<_> = self.notes.values().filter(|n| !n.blank()).collect();
        ensure!(
            !notes.is_empty(),
            tr!("Нет заметок для экспорта", "No notes to export")
        );
        notes.sort_by_key(|n| std::cmp::Reverse(n.updated));
        for n in notes {
            let clean = n
                .label()
                .chars()
                .take(60)
                .map(|c| {
                    if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                        '_'
                    } else {
                        c
                    }
                })
                .collect::<String>();
            let base = clean.trim_matches([' ', '.']);
            let base = if base.is_empty() { "Note" } else { base };
            // Windows reserves device names even before another extension.
            let stem = base
                .split('.')
                .next()
                .unwrap()
                .trim_end()
                .to_ascii_uppercase();
            let reserved = matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix).is_some_and(|n| {
                    matches!(
                        n,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
            });
            let base = if reserved {
                format!("_{base}")
            } else {
                base.to_owned()
            };
            let mut name = format!("{base}.md");
            let mut counter = 2;
            while !used.insert(name.to_lowercase()) {
                name = format!("{base} ({counter}).md");
                counter += 1;
            }
            zip.start_file(name, SimpleFileOptions::default())?;
            zip.write_all(n.markdown().as_bytes())?;
        }
        Ok(zip.finish()?.into_inner())
    }

    // Read into memory only. Never extract archive paths to the filesystem.
    pub fn import_files(&mut self, paths: &[std::path::PathBuf]) -> Result<usize> {
        let mut staged = self.clone();
        let mut remaining = 200 * 1024 * 1024;
        for path in paths {
            let file = std::fs::File::open(path)?;
            match extension(path).as_str() {
                "json" => {
                    ensure!(
                        file.metadata()?.len() <= remaining,
                        tr!("Лимит импорта — 200 МБ", "Import limit is 200 MB")
                    );
                    let mut data = Vec::new();
                    let size = file.take(remaining + 1).read_to_end(&mut data)? as u64;
                    ensure!(
                        size <= remaining,
                        tr!("Лимит импорта — 200 МБ", "Import limit is 200 MB")
                    );
                    remaining -= size;
                    staged.import(&data)?;
                }
                "zip" => {
                    let mut zip = ZipArchive::new(file)?;
                    ensure!(
                        zip.len() <= 20_000,
                        tr!(
                            "Слишком много файлов в архиве",
                            "Too many files in this archive"
                        )
                    );
                    let mut found = false;
                    for i in 0..zip.len() {
                        let entry = zip.by_index(i)?;
                        let Some(path) = entry.enclosed_name() else {
                            continue;
                        };
                        if entry.is_dir()
                            || !matches!(extension(&path).as_str(), "md" | "txt" | "markdown")
                        {
                            continue;
                        }
                        staged.import_text(&path, entry, &mut remaining)?;
                        found = true;
                    }
                    ensure!(
                        found,
                        tr!(
                            "В архиве нет файлов Markdown или TXT",
                            "No Markdown or text files in this archive"
                        )
                    );
                }
                _ => staged.import_text(path, file, &mut remaining)?,
            }
        }
        let added = staged.notes.len() - self.notes.len();
        *self = staged;
        Ok(added)
    }

    fn import_text(&mut self, path: &Path, reader: impl Read, remaining: &mut u64) -> Result<()> {
        let mut data = String::new();
        let limit = (*remaining).min(20 * 1024 * 1024);
        let size = reader.take(limit + 1).read_to_string(&mut data)? as u64;
        ensure!(
            size <= limit,
            tr!(
                "Превышен лимит импорта текста (20 МБ на файл, 200 МБ суммарно)",
                "Text import limit exceeded (20 MB per file, 200 MB total)"
            )
        );
        *remaining -= size;
        let text = data.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let text = text.trim_matches('\n');
        if text.trim().is_empty() {
            return Ok(());
        }
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
        let (title, body) = if let Some(title) = first.strip_prefix("# ") {
            (title.trim(), rest.trim_start_matches('\n'))
        } else if !stem.is_empty() && first.trim() == stem.as_ref() {
            (first.trim(), rest.trim_start_matches('\n'))
        } else {
            (stem.as_ref(), text)
        };
        if !self
            .notes
            .values()
            .any(|n| n.title.trim() == title && n.content.trim() == body.trim())
        {
            let mut n = Note::new();
            n.title = title.to_owned();
            n.content = body.to_owned();
            self.add(n);
        }
        Ok(())
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_names_and_transactional_import() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let good = dir.path().join("План.txt");
        let bad = dir.path().join("bad.json");
        std::fs::write(&good, "План на день")?;
        std::fs::write(&bad, b"{")?;
        let mut b = Book::default();
        assert!(b.import_files(&[good.clone(), bad]).is_err());
        assert!(b.notes.is_empty());
        b.import_files(&[good])?;
        let note = b.notes.values_mut().next().unwrap();
        assert_eq!(note.content, "План на день");
        note.title = "con.test".into();
        let mut archive = ZipArchive::new(Cursor::new(b.markdown_zip()?))?;
        assert_eq!(archive.by_index(0)?.name()?, "_con.test.md");
        Ok(())
    }
    #[test]
    fn zip_duplicate_names_and_repeated_import() -> Result<()> {
        let mut book = Book::default();
        for content in ["один", "два"] {
            let mut n = Note::new();
            n.title = "Планы/май".into();
            n.content = content.into();
            book.add(n);
        }
        let dir = tempfile::tempdir()?;
        let paths = [dir.path().join("notes.zip")];
        std::fs::write(&paths[0], book.markdown_zip()?)?;
        let mut other = Book::default();
        assert_eq!(other.import_files(&paths)?, 2);
        assert_eq!(other.import_files(&paths)?, 0);
        assert!(other.notes.values().all(|n| n.title == "Планы/май"));
        Ok(())
    }
}
