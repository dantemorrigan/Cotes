use crate::model::Book;
use std::cmp::Reverse;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    RecentlyEdited,
    LeastRecentlyEdited,
    Newest,
    Oldest,
    Title,
    TitleReverse,
}

impl Sort {
    pub fn apply(self, rows: &mut [String], book: &Book) {
        let note = |key: &String| &book.notes[key];
        match self {
            Self::RecentlyEdited => {
                rows.sort_by_cached_key(|k| Reverse((note(k).updated, note(k).created)))
            }
            Self::LeastRecentlyEdited => {
                rows.sort_by_cached_key(|k| (note(k).updated, note(k).created))
            }
            Self::Newest => rows.sort_by_cached_key(|k| Reverse(note(k).created)),
            Self::Oldest => rows.sort_by_cached_key(|k| note(k).created),
            Self::Title => rows.sort_by_cached_key(|k| title_key(note(k).label())),
            Self::TitleReverse => rows.sort_by_cached_key(|k| Reverse(title_key(note(k).label()))),
        }
    }
}

fn title_key(title: &str) -> String {
    // Unicode places ё after я. Treat it as е for dictionary ordering.
    title.to_lowercase().replace('ё', "е")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sort_display_titles_and_distinguish_creation_from_edits() {
        let mut book = Book::default();
        for (title, created, updated) in [("яблоко", 1, 7), ("Журнал", 3, 4), ("Ёлка", 2, 6)]
        {
            let mut n = crate::model::Note::new();
            n.id = title.to_owned();
            n.content = format!("# {title}");
            n.created = created;
            n.updated = updated;
            book.add(n);
        }
        for (mode, expected) in [
            (Sort::Newest, ["Журнал", "Ёлка", "яблоко"]),
            (Sort::Oldest, ["яблоко", "Ёлка", "Журнал"]),
            (Sort::RecentlyEdited, ["яблоко", "Ёлка", "Журнал"]),
            (Sort::LeastRecentlyEdited, ["Журнал", "Ёлка", "яблоко"]),
            (Sort::Title, ["Ёлка", "Журнал", "яблоко"]),
            (Sort::TitleReverse, ["яблоко", "Журнал", "Ёлка"]),
        ] {
            let mut keys: Vec<_> = book.notes.keys().cloned().collect();
            mode.apply(&mut keys, &book);
            assert_eq!(keys, expected, "{mode:?}");
        }
    }
}
