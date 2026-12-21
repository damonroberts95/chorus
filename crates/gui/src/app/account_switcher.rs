//! Which of the daemon's accounts this window shows.
//!
//! The daemon runs every account at once; a window shows one. Switching moves
//! only the window's account connection (see
//! [`WhatsAppApp::switch_account`]), so the account left behind keeps
//! receiving. Adding asks the daemon for a new, unpaired account and switches
//! to it, which lands on the pairing screen exactly as a first install does.
//! Removing is permanent and is always confirmed; so is a switch that would
//! end a call.

use gpui::prelude::*;
use gpui::{App, Context, Entity, FocusHandle, IntoElement, SharedString, WeakEntity, div};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants as _};
use oxidezap_core::AccountId;

use super::*;
use gpui_component::FocusTrapElement as _;

/// A question the window is waiting on before it acts on an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AccountConfirmation {
    /// Switch to this account, which ends the call in progress.
    Switch(AccountId),
    /// Remove this account and everything it holds, for good.
    Remove(AccountId),
}

/// One account as the switcher draws it.
#[derive(Clone)]
pub struct AccountChip {
    pub id: AccountId,
    /// What fits in the chip: initials, or the account's number.
    pub short: SharedString,
    /// The full name, for the tooltip and the screen reader.
    pub title: SharedString,
    pub active: bool,
    /// The account's own profile picture, once one has been seen.
    pub picture: Option<gpui::ImageSource>,
    /// Drives the avatar's colour when there is no picture.
    pub identity: SharedString,
}

/// Initials for a name, or `None` when it has no letters to take them from.
fn initials(name: &str) -> Option<String> {
    let letters: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    (!letters.is_empty()).then_some(letters)
}

/// The user part of a JID: the phone number for a phone account.
fn jid_user(jid: &str) -> &str {
    let user = jid.split('@').next().unwrap_or(jid);
    user.split([':', '.']).next().unwrap_or(user)
}

/// A JID without its device: `user:12@server` is `user@server`. An
/// account's own identity names this device; its picture belongs to the
/// person.
fn bare_jid(jid: &str) -> String {
    match jid.split_once('@') {
        Some((user, server)) => format!("{}@{server}", jid_user(user)),
        None => jid.to_owned(),
    }
}

/// What to call an account: its push name, else its number.
pub(super) fn label_for(identity: &oxidezap_ipc::AccountIdentity) -> Option<String> {
    identity
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| identity.jid.as_deref().map(|jid| jid_user(jid).to_owned()))
}

impl WhatsAppApp {
    /// The name this window knows an account by.
    ///
    /// The control plane lists ids only, so a name is learned from the
    /// account connection while that account is shown, and remembered for
    /// the rest of this window's life. One never shown is its number.
    pub fn account_label(&self, account: AccountId) -> String {
        self.account_names
            .get(&account)
            .cloned()
            .unwrap_or_else(|| crate::tr!(account_number, account.get()))
    }

    /// Remember the shown account's name for the switcher.
    pub(super) fn learn_account_name(&mut self, identity: Option<&oxidezap_ipc::AccountIdentity>) {
        let Some(identity) = identity else {
            return;
        };
        if let Some(name) = label_for(identity) {
            self.account_names
                .insert(self.account_selection.active, name);
        }
    }

    /// Ask for the shown account's own picture, the way a chat row asks for
    /// a contact's.
    ///
    /// Only while WhatsApp is connected: the daemon answers a picture asked
    /// for before then with a refusal that is not retried for minutes.
    pub(super) fn demand_own_picture(&mut self) {
        if !matches!(self.app_state, AppState::Connected) {
            return;
        }
        let Some(jid) = self.account_jid.as_deref().map(bare_jid) else {
            return;
        };
        log::debug!(
            "asking for account {}'s own picture",
            self.account_selection.active.get()
        );
        self.avatar_manager
            .demand_chat(&crate::session::avatar::ChatDemand {
                jid,
                picture_id: None,
                cache_key: None,
            });
        if let Some(client) = &self.client {
            self.avatar_manager.flush_demands(client);
        }
    }

    /// The daemon has a picture for someone; if it is this account, keep
    /// it for the switcher and have it decoded.
    pub(super) fn own_picture_ready(&mut self, jid: &str, key: &str, cx: &mut Context<Self>) {
        let jid = bare_jid(jid);
        let jid = jid.as_str();
        let own = [self.account_jid.as_deref(), self.account_lid.as_deref()]
            .into_iter()
            .flatten()
            .any(|own| bare_jid(own) == jid);
        if !own {
            return;
        }
        log::debug!(
            "account {}'s own picture is {}",
            self.account_selection.active.get(),
            if key.is_empty() { "cleared" } else { "ready" }
        );
        let active = self.account_selection.active;
        if self
            .remembered_pictures
            .set(active, (!key.is_empty()).then_some(key))
        {
            self.remembered_pictures.save();
        }
        if key.is_empty() {
            // Cleared on the phone.
            self.own_picture_key = None;
            self.account_pictures.remove(&active);
            cx.notify();
            return;
        }
        self.own_picture_key = Some(key.to_owned());
        if !self.capture_own_picture() {
            self.avatar_manager
                .demand_chat(&crate::session::avatar::ChatDemand {
                    jid: jid.to_owned(),
                    picture_id: None,
                    cache_key: Some(key.to_owned()),
                });
            if let Some(client) = &self.client {
                self.avatar_manager.flush_demands(client);
            }
        }
        cx.notify();
    }

    /// Hold on to the shown account's picture once it is decoded. True
    /// when it was.
    pub(super) fn capture_own_picture(&mut self) -> bool {
        let Some(picture) = self
            .own_picture_key
            .as_deref()
            .and_then(crate::session::get_avatar_image)
        else {
            return false;
        };
        self.account_pictures
            .insert(self.account_selection.active, picture);
        true
    }

    /// Draw every other account's remembered picture, read from the shared
    /// media cache. The account being shown answers for itself.
    pub(super) fn hydrate_account_pictures(&mut self) {
        let Some(cache) = crate::session::Session::retained_media_cache() else {
            return;
        };
        for overview in &self.accounts {
            if self.account_pictures.contains_key(&overview.id) {
                continue;
            }
            if let Some(picture) = self
                .remembered_pictures
                .key(overview.id)
                .and_then(|key| cache.image_source(key))
            {
                self.account_pictures.insert(overview.id, picture);
            }
        }
    }

    /// Every account, in the daemon's order, as the switcher draws it.
    pub fn account_chips(&self) -> Vec<AccountChip> {
        self.accounts
            .iter()
            .map(|overview| {
                let title = self.account_label(overview.id);
                let short = self
                    .account_names
                    .get(&overview.id)
                    .and_then(|name| initials(name))
                    .unwrap_or_else(|| overview.id.get().to_string());
                AccountChip {
                    id: overview.id,
                    short: short.into(),
                    title: title.into(),
                    active: overview.id == self.account_selection.active,
                    picture: self.account_pictures.get(&overview.id).cloned(),
                    identity: format!("account-{}", overview.id.get()).into(),
                }
            })
            .collect()
    }

    /// Switch, asking first if the switch would end a call.
    pub fn request_account_switch(
        &mut self,
        account: AccountId,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if account == self.account_selection.active || self.account_confirmation.is_some() {
            return;
        }
        if self.switch_would_end_call(cx) {
            self.account_confirmation = Some(AccountConfirmation::Switch(account));
            cx.notify();
            return;
        }
        self.switch_account(account, window, cx);
    }

    /// The account at this place in the switcher, counted from zero: what
    /// the numbered shortcuts reach.
    pub fn switch_to_account_at(
        &mut self,
        index: usize,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(account) = self.accounts.get(index).map(|overview| overview.id) {
            self.request_account_switch(account, window, cx);
        }
    }

    /// Ask the daemon for a new account and show it, which is its pairing
    /// screen.
    pub fn add_account(&mut self, cx: &mut Context<Self>) {
        let Some(control) = self.control() else {
            self.notify_user(
                crate::tr!(AccountsNeedTheDaemon),
                notices::Tone::Problem,
                cx,
            );
            return;
        };
        let created = control.create_account();
        let window = self.account_window;
        cx.spawn(async move |app: WeakEntity<Self>, cx| {
            let created = created.await;
            let Some(window) = window else {
                return;
            };
            let _ = window.update(cx, |_, window, cx| {
                let _ = app.update(cx, |app, cx| match created {
                    Ok(Ok(account)) => {
                        // The daemon names it in a snapshot as well, in
                        // whatever order; the switch should not wait for that.
                        if !app.accounts.iter().any(|known| known.id == account) {
                            app.accounts.push(oxidezap_ipc::AccountOverview {
                                id: account,
                                status: oxidezap_ipc::AccountStatus::Starting,
                                identity: None,
                            });
                        }
                        app.request_account_switch(account, window, cx);
                    }
                    Ok(Err(reason)) => {
                        log::warn!("the daemon would not add an account: {reason}");
                        app.notify_user(crate::tr!(CouldNotAddAccount), notices::Tone::Problem, cx);
                    }
                    Err(_) => {}
                });
            });
        })
        .detach();
    }

    /// Ask before removing an account. The last one is not removable here:
    /// "Clear data and pair again" is what starts that one over.
    pub fn request_account_removal(&mut self, account: AccountId, cx: &mut Context<Self>) {
        if self.accounts.len() < 2 || self.account_confirmation.is_some() {
            return;
        }
        self.account_confirmation = Some(AccountConfirmation::Remove(account));
        cx.notify();
    }

    pub(super) fn cancel_account_action(&mut self, cx: &mut Context<Self>) -> bool {
        if self.account_confirmation.take().is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(super) fn confirm_account_action(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(confirmation) = self.account_confirmation.take() else {
            return;
        };
        cx.notify();
        match confirmation {
            AccountConfirmation::Switch(account) => self.switch_account(account, window, cx),
            AccountConfirmation::Remove(account) => self.remove_account(account, window, cx),
        }
    }

    /// Remove an account the person has confirmed.
    ///
    /// The shown one is left first, so the window is never attached to an
    /// account the daemon is purging.
    fn remove_account(
        &mut self,
        account: AccountId,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if account == self.account_selection.active {
            let Some(next) = self
                .accounts
                .iter()
                .map(|overview| overview.id)
                .find(|id| *id != account)
            else {
                return;
            };
            self.switch_account(next, window, cx);
        }
        let Some(control) = self.control() else {
            self.notify_user(
                crate::tr!(AccountsNeedTheDaemon),
                notices::Tone::Problem,
                cx,
            );
            return;
        };
        let removed = control.remove_account(account);
        self.account_names.remove(&account);
        cx.spawn(async move |app: WeakEntity<Self>, cx| {
            if removed.await.is_err() {
                let _ = app.update(cx, |app, cx| {
                    app.notify_user(
                        crate::tr!(CouldNotRemoveAccount),
                        notices::Tone::Problem,
                        cx,
                    );
                });
            }
        })
        .detach();
    }
}

pub(super) fn render_account_confirmation(
    confirmation: AccountConfirmation,
    label: String,
    app: Entity<WhatsAppApp>,
    focus: &FocusHandle,
    cx: &App,
) -> impl IntoElement + use<> {
    let metrics = cx.product().metrics;
    let (question, action) = match confirmation {
        AccountConfirmation::Switch(_) => (
            crate::tr!(SwitchingAccountsEndsYourCall),
            crate::tr!(EndCallAndSwitch),
        ),
        AccountConfirmation::Remove(_) => {
            (crate::tr!(RemoveAccountGuidance), crate::tr!(RemoveAccount))
        }
    };
    let cancel = app.clone();
    div()
        .id("account-confirm-modal")
        .debug_selector(|| "account-confirm-modal".into())
        .track_focus(focus)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(metrics.space_xxl())
        .bg(crate::components::parts::scrim(cx).opacity(0.92))
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .w_full()
                .max_w(metrics.bubble_max_width())
                .p(metrics.space_xxl())
                .rounded(metrics.radius_lg())
                .bg(cx.theme().background)
                .flex()
                .flex_col()
                .gap(metrics.space_lg())
                .child(
                    div()
                        .id("account-confirm-name")
                        .debug_selector(|| "account-confirm-name".into())
                        .child(label),
                )
                .child(question)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(metrics.space_md())
                        .child(
                            Button::new("account-confirm-cancel")
                                .label(crate::tr!(Cancel))
                                .on_click(move |_, _, cx| {
                                    cancel.update(cx, |app, cx| {
                                        app.cancel_account_action(cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("account-confirm-accept")
                                .label(action)
                                .danger()
                                .on_click(move |_, window, cx| {
                                    app.update(cx, |app, cx| {
                                        app.confirm_account_action(window, cx)
                                    });
                                }),
                        ),
                ),
        )
        .focus_trap("account-confirm-trap", focus)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_come_from_the_first_two_words() {
        assert_eq!(initials("ada lovelace byron").as_deref(), Some("AL"));
        assert_eq!(initials("  Ada ").as_deref(), Some("A"));
        assert_eq!(initials("🙂 🙂"), None);
        assert_eq!(initials(""), None);
    }

    #[test]
    fn a_jid_is_shown_by_its_user_part() {
        assert_eq!(jid_user("15550001111@s.whatsapp.net"), "15550001111");
        assert_eq!(jid_user("15550001111:12@s.whatsapp.net"), "15550001111");
        assert_eq!(jid_user("plain"), "plain");
    }

    #[test]
    fn a_device_jid_names_its_person() {
        assert_eq!(
            bare_jid("15550001111:12@s.whatsapp.net"),
            "15550001111@s.whatsapp.net"
        );
        assert_eq!(bare_jid("123456:3@lid"), "123456@lid");
        assert_eq!(bare_jid("plain"), "plain");
    }
}
