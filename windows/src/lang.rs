// Both variants are required at each call site. Rust checks both format strings.
macro_rules! tr {
    ($ru:literal, $en:literal $(,)?) => {
        if $crate::lang::english() { $en } else { $ru }
    };
}
macro_rules! tf {
    ($ru:literal, $en:literal $(,$arg:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(,$arg)*) } else { format!($ru $(,$arg)*) }
    };
}

use std::{
    path::Path,
    sync::atomic::{AtomicU8, Ordering},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    System,
    Ru,
    En,
}
static SELECTED: AtomicU8 = AtomicU8::new(0);

impl Language {
    pub fn current() -> Self {
        match SELECTED.load(Ordering::Relaxed) {
            1 => Self::Ru,
            2 => Self::En,
            _ => Self::System,
        }
    }
    fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path).as_deref() {
            Ok("ru") => Self::Ru,
            Ok("en") => Self::En,
            _ => Self::System,
        }
    }
    pub fn save(self, path: &Path) -> anyhow::Result<()> {
        let tag = match self {
            Self::Ru => "ru",
            Self::En => "en",
            Self::System => "system",
        };
        crate::model::atomic(path, tag.as_bytes())?;
        SELECTED.store(self as u8, Ordering::Relaxed);
        Ok(())
    }
}
#[cfg(windows)]
pub fn init() {
    if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
        let lang = Language::load(&Path::new(&dir).join("Cotes/language.txt"));
        SELECTED.store(lang as u8, Ordering::Relaxed);
    }
}
pub fn english() -> bool {
    match Language::current() {
        Language::Ru => false,
        Language::En => true,
        Language::System => {
            #[cfg(windows)]
            {
                static ENGLISH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                *ENGLISH.get_or_init(|| unsafe {
                    windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x03ff != 0x19
                })
            }
            #[cfg(not(windows))]
            {
                false
            }
        }
    }
}

pub fn error(e: &anyhow::Error) -> String {
    let top = e.chain().next().unwrap();
    if let Some(io) = top.downcast_ref::<std::io::Error>() {
        use std::io::ErrorKind::*;
        return match io.kind() {
            PermissionDenied => tr!("Отказано в доступе", "Access denied"),
            NotFound => tr!("Файл или папка не найдены", "File or folder not found"),
            StorageFull => tr!("На диске нет места", "Disk is full"),
            InvalidData => tr!("Некорректный формат файла", "Invalid file format"),
            _ => tr!("Ошибка чтения или записи", "Could not read or write file"),
        }
        .into();
    }
    if top.is::<serde_json::Error>() {
        return tr!("Некорректные данные JSON", "Invalid JSON data").into();
    }
    if top.is::<zip::result::ZipError>() {
        return tr!(
            "Не удалось прочитать или создать ZIP",
            "Could not read or create ZIP archive"
        )
        .into();
    }
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preference_round_trip_and_localized_errors_and_oauth_pages() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("language.txt");
        assert_eq!(Language::load(&path), Language::System);
        for (mode, tag, msg) in [
            (Language::En, "en", "Access denied"),
            (Language::Ru, "ru", "Отказано в доступе"),
        ] {
            mode.save(&path)?;
            assert_eq!(Language::load(&path), mode);
            assert_eq!(
                error(&std::io::Error::from(std::io::ErrorKind::PermissionDenied).into()),
                msg
            );
            use crate::sign_in_page::Outcome::*;
            for outcome in [Success, Cancelled, Error] {
                let mut bytes = Vec::new();
                outcome.respond(&mut bytes)?;
                let html = String::from_utf8(bytes)?;
                assert!(html.contains(&format!("lang=\"{tag}\"")));
                assert!(!html.contains("{{"));
                assert_eq!(html.contains("Закрыть вкладку"), mode == Language::Ru);
                assert_eq!(html.contains("Close tab"), mode == Language::En);
            }
        }
        Language::System.save(&path)?;
        assert_eq!(Language::load(&path), Language::System);
        Ok(())
    }
}
