use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

pub enum Sound {
    Create,
    Pin,
    Delete,
    Restore,
    SyncDone,
    SignedIn,
    SignOut,
    Gear,
    Meow,
    Unpin,
    Reorder,
    Import,
    Export,
}

impl Sound {
    pub fn play(self, muted: bool) {
        if muted {
            return;
        }
        // Short Sound effects, trimmed and mixed offline.
        let wav: &'static [u8] = match self {
            Self::Create => include_bytes!("../assets/sounds/create.wav"),
            Self::Pin => include_bytes!("../assets/sounds/pin.wav"),
            Self::Delete => include_bytes!("../assets/sounds/delete.wav"),
            Self::Restore => include_bytes!("../assets/sounds/restore.wav"),
            Self::SyncDone => include_bytes!("../assets/sounds/sync_done.wav"),
            Self::SignedIn => include_bytes!("../assets/sounds/signed_in.wav"),
            Self::SignOut => include_bytes!("../assets/sounds/sign_out.wav"),
            Self::Gear => include_bytes!("../assets/sounds/gear.wav"),
            Self::Unpin => include_bytes!("../assets/sounds/unpin.wav"),
            Self::Reorder => include_bytes!("../assets/sounds/reorder.wav"),
            Self::Import => include_bytes!("../assets/sounds/import.wav"),
            Self::Export => include_bytes!("../assets/sounds/export.wav"),
            Self::Meow => include_bytes!("../assets/sounds/meow.wav"),
        };
        // With SND_MEMORY the pointer identifies a RIFF buffer, not a path.
        // It stays valid for the full duration of asynchronous playback.
        unsafe {
            PlaySoundW(
                wav.as_ptr().cast(),
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
}
