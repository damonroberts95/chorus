//! Which picture stands for the application: the Dock icon on macOS, the
//! window icon on X11.
//!
//! A preference like density, kept in the same theme document, because it is
//! how the user wants the application to look. Applying it is the platform's
//! business and lives in `platform::app_icon`.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppIcon {
    /// The icon the application ships with.
    #[default]
    Original,
    /// The same logo in green, for people who look for a messaging app by
    /// its colour.
    Green,
}

impl AppIcon {
    pub const ALL: [Self; 2] = [Self::Original, Self::Green];

    pub fn id(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Green => "green",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => crate::tr!(AppIconOriginal),
            Self::Green => crate::tr!(AppIconGreen),
        }
    }

    /// The picture's PNG bytes. `None` is the one the platform already shows:
    /// on macOS the bundle's own, so choosing it puts the Dock back rather
    /// than drawing a copy of it.
    #[cfg_attr(
        target_family = "wasm",
        expect(dead_code, reason = "a page keeps the icon it was installed with")
    )]
    pub fn png(self) -> Option<&'static [u8]> {
        match self {
            Self::Original => None,
            Self::Green => Some(include_bytes!(
                "../../../../packaging/icons/oxidezap-green.png"
            )),
        }
    }
}

impl FromStr for AppIcon {
    type Err = UnknownAppIconError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|icon| icon.id() == s)
            .ok_or_else(|| UnknownAppIconError(s.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAppIconError(pub String);

impl fmt::Display for UnknownAppIconError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown app_icon \"{}\"; expected \"original\" or \"green\"",
            self.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::AppIcon;

    #[test]
    fn ids_round_trip_and_only_the_alternative_carries_a_picture() {
        for icon in AppIcon::ALL {
            assert_eq!(icon.id().parse::<AppIcon>().unwrap(), icon);
        }
        assert!("purple".parse::<AppIcon>().is_err());
        assert!(AppIcon::Original.png().is_none());
        let green = AppIcon::Green.png().expect("the green icon is embedded");
        assert_eq!(&green[1..4], b"PNG");
    }
}
