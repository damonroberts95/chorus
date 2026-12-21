//! Whether this window may show the account online while it is in front.
//!
//! WhatsApp sends a contact's online state and last seen only to a client
//! that is online itself, so this one choice decides both: on, and the
//! account is online while a window is focused and the conversation header
//! can say "online" or "last seen"; off, and the account stays invisible and
//! the header says nothing. On by default, as the official web client is.

/// Whether a focused window shows the account online.
pub fn show_online() -> bool {
    imp::show_online()
}

/// Remember the choice.
///
/// # Errors
///
/// There is nowhere to keep it, or keeping it failed.
pub fn set_show_online(on: bool) -> Result<(), String> {
    imp::set_show_online(on)
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use portable_atomic::{AtomicU8, Ordering};
    use serde::{Deserialize, Serialize};
    use std::path::PathBuf;

    #[derive(Serialize, Deserialize)]
    struct File {
        #[serde(default = "on")]
        show_online: bool,
    }

    const fn on() -> bool {
        true
    }

    /// 0 unread, 1 off, 2 on: read once, then answered from memory, since
    /// the window asks every couple of seconds.
    static CACHED: AtomicU8 = AtomicU8::new(0);

    fn path() -> Option<PathBuf> {
        let dir = if cfg!(windows) {
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
                })?
        };
        Some(dir.join("oxidezap").join("presence.json"))
    }

    pub(super) fn show_online() -> bool {
        match CACHED.load(Ordering::Relaxed) {
            1 => return false,
            2 => return true,
            _ => {}
        }
        // Tests never appear online: a fixture has no account to show.
        let on = !cfg!(test)
            && path()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|raw| serde_json::from_str::<File>(&raw).ok())
                .is_none_or(|file| file.show_online);
        CACHED.store(if on { 2 } else { 1 }, Ordering::Relaxed);
        on
    }

    pub(super) fn set_show_online(on: bool) -> Result<(), String> {
        CACHED.store(if on { 2 } else { 1 }, Ordering::Relaxed);
        if cfg!(test) {
            return Ok(());
        }
        let path = path().ok_or_else(|| "no config directory to keep that in".to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw =
            serde_json::to_string_pretty(&File { show_online: on }).map_err(|e| e.to_string())?;
        let temp = path.with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&temp, raw).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            e.to_string()
        })
    }
}

/// A page answers as a desktop does but keeps the choice for the session
/// only: it has no file, and the default is what most people keep.
#[cfg(target_family = "wasm")]
mod imp {
    use portable_atomic::{AtomicBool, Ordering};

    static SHOW: AtomicBool = AtomicBool::new(true);

    pub(super) fn show_online() -> bool {
        SHOW.load(Ordering::Relaxed)
    }

    pub(super) fn set_show_online(on: bool) -> Result<(), String> {
        SHOW.store(on, Ordering::Relaxed);
        Ok(())
    }
}
