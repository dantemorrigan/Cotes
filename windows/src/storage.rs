use crate::model::{Book, atomic};
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

fn lock(dir: &Path) -> Result<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))?;
    fs2::FileExt::try_lock_exclusive(&file).context(tr!(
        "Закройте другую копию Cotes и повторите запуск",
        "Close the other copy of Cotes and try again"
    ))?;
    Ok(file)
}

// A small per-user locator keeps the same library even when the next EXE
// starts on a different volume. Never switch to an empty library on I/O errors.
fn directory(profile: &Path, drive: &Path, prefer_drive: bool) -> Result<PathBuf> {
    let locator = profile.join("library.id");
    if locator.try_exists()? {
        let key = uuid::Uuid::parse_str(&fs::read_to_string(&locator)?).context(tr!(
            "Повреждён адрес хранилища Cotes",
            "The Cotes library location is damaged"
        ))?;
        let path = drive.join(key.to_string());
        ensure!(
            path.is_dir(),
            tf!(
                "Хранилище {} недоступно. Проверьте подключение диска.",
                "Library {} is unavailable. Check that the drive is connected.",
                path.display()
            )
        );
        return Ok(path);
    }
    if !prefer_drive || profile.join("notes.json").try_exists()? {
        return Ok(profile.to_owned());
    }
    let key = uuid::Uuid::new_v4().to_string();
    let path = drive.join(&key);
    fs::create_dir_all(drive)?;
    private_directory(&path)?;
    atomic(&locator, key.as_bytes())?;
    Ok(path)
}

#[cfg(windows)]
fn private_directory(path: &Path) -> Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    use windows_sys::{
        Win32::{
            Foundation::LocalFree,
            Security::{Authorization::*, SECURITY_ATTRIBUTES},
            Storage::FileSystem::CreateDirectoryW,
        },
        core::w,
    };
    let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // Do not inherit broad read permissions from the root of a shared drive.
    let mut descriptor = null_mut();
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)"),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        let attrs = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = CreateDirectoryW(name.as_ptr(), &attrs);
        let err = std::io::Error::last_os_error();
        LocalFree(descriptor);
        if result == 0 {
            return Err(err.into());
        }
    }
    Ok(())
}

#[cfg(all(test, not(windows)))]
fn private_directory(path: &Path) -> Result<()> {
    Ok(fs::create_dir(path)?)
}

// notes.json is the commit point. A failed copy leaves the original intact
// and can be retried. A later launch must never resurrect an old snapshot.
fn migrate(old: &Path, dir: &Path) -> Result<bool> {
    let dest = dir.join("notes.json");
    let source = old.join("notes.json");
    if dest.try_exists()? || !source.try_exists()? {
        return Ok(false);
    }
    let _lock = lock(old)?;
    let book = Book::load(&source).with_context(|| {
        tf!(
            "Не удалось прочитать {}",
            "Could not read {}",
            source.display()
        )
    })?;
    for name in [
        "appearance.json",
        "layout.json",
        "account.dat",
        "google-client.json",
    ] {
        let file = old.join(name);
        let target = dir.join(name);
        if file.try_exists()? && !target.try_exists()? {
            atomic(&target, &fs::read(file)?)?;
        }
    }
    atomic(&dest, &serde_json::to_vec(&book)?)?;
    Ok(true)
}

#[cfg(windows)]
pub fn open(exe: &Path) -> Result<(File, PathBuf, PathBuf, bool)> {
    use windows_sys::{Win32::Storage::FileSystem::GetDriveTypeW, core::w};
    let profile = PathBuf::from(
        std::env::var_os("LOCALAPPDATA")
            .context(tr!("Нет LOCALAPPDATA", "LOCALAPPDATA is unavailable"))?,
    )
    .join("Cotes");
    fs::create_dir_all(&profile)?;
    let guard = lock(&profile)?;
    const DRIVE_FIXED: u32 = 3;
    let on_e = exe.starts_with(r"E:\") && unsafe { GetDriveTypeW(w!("E:\\")) } == DRIVE_FIXED;
    let dir = directory(&profile, Path::new(r"E:\Cotes.UserData"), on_e)?;
    let copied = migrate(&exe.with_file_name("CotesData"), &dir).context(tr!(
        "Не удалось перенести данные из CotesData. Исходные файлы сохранены",
        "Could not migrate CotesData. The original files are intact."
    ))?;
    Ok((guard, dir, profile.join("google-session.dat"), copied))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Note;

    #[test]
    fn reinstall_offline_preserves_sync_state_and_ignores_stale_copy() -> Result<()> {
        let root = tempfile::tempdir()?;
        let profile = root.path().join("profile");
        fs::create_dir(&profile)?;
        let disk = root.path().join("libraries");
        let install = tempfile::tempdir_in(root.path())?;
        let old = install.path().join("CotesData");
        fs::create_dir(&old)?;
        let mut book = Book::default();
        let mut n = Note::new();
        n.content = "С телефона".into();
        n.pinned = true;
        let key = n.id.clone();
        book.owner = Some("test@example.org".into());
        book.base.insert(key.clone(), n.changed);
        book.deleted.insert("gone".into(), 42);
        book.add(n);
        fs::write(old.join("notes.json"), serde_json::to_vec(&book)?)?;
        fs::write(old.join("layout.json"), b"{}")?;
        fs::write(old.join("account.dat"), b"test-session")?;
        let dir = directory(&profile, &disk, true)?;
        assert!(migrate(&old, &dir)?);
        assert!(old.join("notes.json").is_file());
        let file = dir.join("notes.json");
        let mut saved = Book::load(&file)?;
        saved.notes.get_mut(&key).unwrap().content.push_str(" и ПК");
        atomic(&file, &serde_json::to_vec(&saved)?)?;
        assert!(!migrate(&old, &dir)?);
        install.close()?;
        let reopened = directory(&profile, &disk, false)?;
        assert_eq!(reopened, dir);
        assert_eq!(fs::read(reopened.join("account.dat"))?, b"test-session");
        assert!(reopened.join("layout.json").is_file());
        let data = Book::load(&reopened.join("notes.json"))?;
        assert_eq!(data.notes[&key].content, "С телефона и ПК");
        assert!(data.notes[&key].pinned);
        assert_eq!(
            (data.base, data.owner, data.deleted),
            (book.base, book.owner, book.deleted)
        );
        assert!(directory(&profile, &root.path().join("missing"), false).is_err());
        Ok(())
    }
}
