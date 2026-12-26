//! The encrypted session belongs to the Windows user, not the installation.
use crate::model::{Book, atomic};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};

pub fn sign_out(path: &Path) -> Result<()> {
    // A deliberate logout takes precedence over old portable copies.
    atomic(path, &[])
}

pub fn restore<T>(
    path: &Path,
    library: &Path,
    book: &Book,
    decode: impl Fn(&[u8]) -> Result<(String, T)>,
) -> Result<Option<T>> {
    let previous = library.join("account.dat");

    let source = if path.try_exists()? {
        path
    } else if previous.try_exists()? {
        &previous
    } else {
        return Ok(None);
    };
    let data = fs::read(source).context(tr!(
        "Не удалось прочитать сеанс Google",
        "Could not read the Google session"
    ))?;
    if data.is_empty() && source == path {
        return Ok(None);
    }
    let (email, profile) = decode(&data)?;
    ensure!(
        matches_owner(book, &email),
        tr!(
            "Сеанс Google не соответствует коллекции. Войдите в нужный аккаунт.",
            "This Google session does not match your library. Sign in with the linked account."
        )
    );
    if source != path {
        atomic(path, &data).context(tr!(
            "Не удалось перенести сеанс Google",
            "Could not migrate the Google session"
        ))?;
        // Only remove the migrated session from the active library; leave backups alone.
        let _ = fs::remove_file(source);
    }
    Ok(Some(profile))
}

fn matches_owner(book: &Book, email: &str) -> bool {
    match &book.owner {
        Some(owner) => owner == email,
        None => book.notes.is_empty() && book.deleted.is_empty() && book.base.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_is_independent_of_install_and_library() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("google-session.dat");
        let library = tempfile::tempdir()?;

        let mut book = Book::default();
        book.owner = Some("test@example.org".into());
        let decode = |_: &[u8]| Ok(("test@example.org".to_owned(), 42));
        fs::write(library.path().join("account.dat"), b"opaque")?;
        assert_eq!(restore(&path, library.path(), &book, decode)?, Some(42));
        library.close()?;
        let fresh = tempfile::tempdir()?;
        let load = |book: &Book| restore(&path, fresh.path(), book, decode);
        assert_eq!(load(&Book::default())?, Some(42));
        let mut other = Book::default();
        other.add(crate::model::Note::new());
        assert!(load(&other).is_err());
        other.owner = Some("other@example.org".into());
        assert!(load(&other).is_err());
        sign_out(&path)?;
        fs::write(fresh.path().join("account.dat"), b"stale")?;
        assert_eq!(load(&book)?, None);
        Ok(())
    }
}
