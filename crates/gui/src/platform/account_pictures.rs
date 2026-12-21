//! Each account's own picture, remembered by its media-cache key.
//!
//! The window only hears about a picture for the account it is showing, so
//! without this every other account in the switcher fell back to initials
//! after a restart until it was opened again. The key is account-qualified
//! and the bytes stay in the shared media cache; this file holds only the
//! keys, never the pictures.

use oxidezap_core::AccountId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AccountPictures {
    #[serde(default)]
    pictures: Vec<(AccountId, String)>,
}

impl AccountPictures {
    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        match imp::read() {
            Ok(Some(raw)) => serde_json::from_str(&raw).unwrap_or_else(|error| {
                log::warn!("ignoring unreadable account pictures: {error}");
                Self::default()
            }),
            Ok(None) => Self::default(),
            Err(error) => {
                log::warn!("could not read account pictures: {error}");
                Self::default()
            }
        }
    }

    pub fn key(&self, account: AccountId) -> Option<&str> {
        self.pictures
            .iter()
            .find(|(id, _)| *id == account)
            .map(|(_, key)| key.as_str())
    }

    /// Record (or, with `None`, forget) an account's picture. Answers whether
    /// anything changed, so an unchanged picture costs no write.
    pub fn set(&mut self, account: AccountId, key: Option<&str>) -> bool {
        let before = self.clone();
        self.pictures.retain(|(id, _)| *id != account);
        if let Some(key) = key {
            self.pictures.push((account, key.to_owned()));
            self.pictures.sort_by_key(|(id, _)| id.get());
        }
        *self != before
    }

    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let result = serde_json::to_string(self)
            .map_err(|error| error.to_string())
            .and_then(|raw| imp::write(&raw));
        if let Err(error) = result {
            log::warn!("could not save account pictures: {error}");
        }
    }
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use std::path::PathBuf;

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
        Some(dir.join("oxidezap").join("account-pictures.json"))
    }

    pub(super) fn read() -> Result<Option<String>, String> {
        let Some(path) = path() else { return Ok(None) };
        match std::fs::read_to_string(path) {
            Ok(raw) => Ok(Some(raw)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    pub(super) fn write(raw: &str) -> Result<(), String> {
        let path = path().ok_or("no local configuration directory")?;
        std::fs::create_dir_all(path.parent().expect("configuration has a parent"))
            .map_err(|error| error.to_string())?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temporary, raw).map_err(|error| error.to_string())?;
        std::fs::rename(&temporary, &path).map_err(|error| {
            let _ = std::fs::remove_file(&temporary);
            error.to_string()
        })
    }
}

/// A page reads pictures through its own daemon's cache, which a page does
/// not keep between visits; nothing to remember there.
#[cfg(target_family = "wasm")]
mod imp {
    pub(super) fn read() -> Result<Option<String>, String> {
        Ok(None)
    }

    pub(super) fn write(_: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::AccountPictures;
    use oxidezap_core::AccountId;

    #[test]
    fn a_picture_is_kept_per_account_and_forgotten_on_request() {
        let one = AccountId::new(1).unwrap();
        let two = AccountId::new(2).unwrap();
        let mut pictures = AccountPictures::default();
        assert!(pictures.set(two, Some("k2")));
        assert!(pictures.set(one, Some("k1")));
        assert!(!pictures.set(one, Some("k1")), "unchanged is not a change");
        assert_eq!(pictures.key(one), Some("k1"));
        assert_eq!(pictures.key(two), Some("k2"));
        let raw = serde_json::to_string(&pictures).unwrap();
        assert_eq!(
            serde_json::from_str::<AccountPictures>(&raw).unwrap(),
            pictures
        );
        assert!(pictures.set(two, None));
        assert_eq!(pictures.key(two), None);
    }
}
