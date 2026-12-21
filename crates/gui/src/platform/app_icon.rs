//! Show the chosen application icon.
//!
//! macOS changes the Dock icon while the application runs. X11 takes a window
//! icon only when a window opens, so there the choice is read by
//! `window_identity` instead; Wayland, Windows and the web keep the installed
//! icon.

use crate::theme::app_icon::AppIcon;
use std::sync::Mutex;

/// The icon last applied, so reinstalling the theme — which happens on every
/// font step and preset change — does not redraw the Dock each time.
static CURRENT: Mutex<Option<AppIcon>> = Mutex::new(None);

pub fn apply(icon: AppIcon) {
    let mut current = CURRENT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if *current == Some(icon) {
        return;
    }
    // The first install leaves the default alone: the bundle already shows
    // it, and an unbundled binary has nothing better to put back.
    if current.is_some() || icon != AppIcon::default() {
        imp::apply(icon);
    }
    *current = Some(icon);
}

/// The icon in force, for a window about to open.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn current() -> AppIcon {
    CURRENT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
mod imp {
    use super::AppIcon;
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    pub(super) fn apply(icon: AppIcon) {
        let Some(main_thread) = MainThreadMarker::new() else {
            log::warn!("the application icon was changed away from the main thread");
            return;
        };
        let app = NSApplication::sharedApplication(main_thread);
        let Some(png) = icon.png() else {
            // Nil puts back the bundle's own icon.
            unsafe { app.setApplicationIconImage(None) };
            return;
        };
        let data = NSData::with_bytes(png);
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            log::warn!("the {} application icon did not decode", icon.id());
            return;
        };
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub(super) fn apply(_: super::AppIcon) {}
}
