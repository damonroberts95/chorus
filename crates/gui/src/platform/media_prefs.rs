//! Whether photos in the open chat download by themselves.
//!
//! The daemon already fetches a small photo as it arrives live. What it
//! leaves behind is everything older: a photo in loaded history is drawn as
//! "tap to download". This choice makes the window fetch those as they
//! scroll into view. On by default, like a phone on Wi-Fi.
//!
//! A page keeps the manual path: its buffered HTTP adapter cannot enforce
//! the streaming budget an automatic fetch needs (see
//! docs/channel-previews.md), so there is nothing to choose there.

/// Whether there is a choice to offer at all.
pub const fn is_configurable() -> bool {
    cfg!(not(target_family = "wasm"))
}

/// Whether visible photos should download without being tapped.
pub fn auto_download_images() -> bool {
    imp::auto_download_images()
}

/// Remember the choice.
///
/// # Errors
///
/// There is nowhere to keep it, or keeping it failed.
pub fn set_auto_download_images(on: bool) -> Result<(), String> {
    imp::set_auto_download_images(on)
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use portable_atomic::{AtomicU8, Ordering};
    use serde::{Deserialize, Serialize};
    use std::path::PathBuf;

    #[derive(Serialize, Deserialize)]
    struct File {
        #[serde(default = "on")]
        auto_download_images: bool,
    }

    const fn on() -> bool {
        true
    }

    /// 0 unread, 1 off, 2 on: read once, then answered from memory, since
    /// the list asks for every visible row on every frame.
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
        Some(dir.join("oxidezap").join("media.json"))
    }

    pub(super) fn auto_download_images() -> bool {
        match CACHED.load(Ordering::Relaxed) {
            1 => return false,
            2 => return true,
            _ => {}
        }
        let on = if cfg!(test) {
            false
        } else {
            path()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|raw| serde_json::from_str::<File>(&raw).ok())
                .is_none_or(|file| file.auto_download_images)
        };
        CACHED.store(if on { 2 } else { 1 }, Ordering::Relaxed);
        on
    }

    pub(super) fn set_auto_download_images(on: bool) -> Result<(), String> {
        CACHED.store(if on { 2 } else { 1 }, Ordering::Relaxed);
        if cfg!(test) {
            return Ok(());
        }
        let path = path().ok_or_else(|| "no config directory to keep that in".to_string())?;
        std::fs::create_dir_all(path.parent().expect("settings path has a parent"))
            .map_err(|e| e.to_string())?;
        let raw = serde_json::to_string_pretty(&File {
            auto_download_images: on,
        })
        .map_err(|e| e.to_string())?;
        let temp = path.with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&temp, raw).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            e.to_string()
        })
    }
}

#[cfg(target_family = "wasm")]
mod imp {
    pub(super) fn auto_download_images() -> bool {
        false
    }

    pub(super) fn set_auto_download_images(_: bool) -> Result<(), String> {
        Ok(())
    }
}
