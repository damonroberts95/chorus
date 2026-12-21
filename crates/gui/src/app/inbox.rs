//! The unified inbox: every account's recent chats in one list.
//!
//! The window holds one account's session at a time, so the other accounts'
//! chats come from the daemon's control plane, which can see every account's
//! state. Refreshed while the inbox is open and never otherwise — it is a
//! view, not a second copy of each account. The account list's search field
//! and filter chips apply here too, and mean the same thing. Opening a row
//! from another account switches to it and opens the chat once that
//! account's list has loaded.

use gpui::{App, AppContext as _, Context, Task, WeakEntity, Window};
use oxidezap_core::AccountId;

use super::{ChatFilter, ChatOpen, WhatsAppApp};

/// Chats asked for per account. The merged list shows the newest of all of
/// them, so a quiet account cannot crowd out a busy one's recent activity.
const PER_ACCOUNT: u32 = 50;
/// How often an open inbox asks again.
const REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub struct InboxRow {
    pub account: AccountId,
    pub chat: oxidezap_ipc::ChatSummary,
    /// The chat's picture, by media-cache key, where the daemon knows one.
    pub picture: Option<String>,
    pub archived: bool,
}

impl InboxRow {
    pub fn timestamp_ms(&self) -> i64 {
        self.chat
            .last_message
            .as_ref()
            .map_or(0, |m| m.timestamp_ms)
    }

    pub fn is_group(&self) -> bool {
        self.chat.jid.ends_with("@g.us")
    }

    /// The account list's filter, read off the summary: the same chips mean
    /// the same thing in both lists.
    pub fn passes(&self, filter: ChatFilter) -> bool {
        match filter {
            ChatFilter::All => !self.archived,
            ChatFilter::Unread => !self.archived && self.chat.has_unread(),
            ChatFilter::Groups => !self.archived && self.is_group(),
            ChatFilter::Archived => self.archived,
        }
    }

    /// The row the account list would draw for this chat, so both lists
    /// look and behave alike.
    pub fn chat_row(&self) -> super::chat_row::ChatRow {
        use super::chat_row::{ChatKind, ChatRow, Preview, Unread};
        let chat = &self.chat;
        let kind = if chat.jid.ends_with("@newsletter") {
            ChatKind::Channel
        } else if self.is_group() {
            ChatKind::Group
        } else {
            ChatKind::Direct
        };
        ChatRow {
            jid: chat.jid.clone(),
            name: chat.name.clone(),
            kind,
            disambiguator: None,
            is_group: self.is_group(),
            group_hierarchy: chat.group_hierarchy.clone(),
            hierarchy_label: None,
            tree_depth: 0,
            community_toggle_visible: false,
            community_expanded: false,
            hierarchy_context: false,
            avatar_key: self.picture.clone(),
            timestamp: chat
                .last_message
                .as_ref()
                .and_then(|m| chrono::DateTime::from_timestamp_millis(m.timestamp_ms)),
            unread: if chat.unread > 0 {
                Unread::Count(chat.unread)
            } else if chat.manually_unread {
                Unread::Marked
            } else {
                Unread::None
            },
            preview: match &chat.last_message {
                None => Preview::Empty,
                Some(message) => Preview::Message {
                    prefix: (message.from_me && self.is_group())
                        .then(|| crate::tr!(You).to_string()),
                    glyph: None,
                    // One unstyled line, as the account list draws it: the
                    // raw text keeps its newlines and format markers.
                    text: super::chat_row::preview_line(&message.text),
                    status: None,
                },
            },
            pinned: chat.pinned_at_ms.is_some(),
            muted_until: chat
                .muted_until_ms
                .and_then(chrono::DateTime::from_timestamp_millis),
            account: Some(self.account),
        }
    }

    /// The account list's search: a lowercase query in the name or address.
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.chat.name.to_lowercase().contains(query)
            || self.chat.jid.to_lowercase().contains(query)
    }
}

pub(super) struct InboxState {
    pub rows: Vec<InboxRow>,
    /// Whether any answer has arrived, so an empty list can say "nothing
    /// yet" rather than "no chats".
    pub loaded: bool,
    _refresh: Task<()>,
}

/// Decode the rows' pictures from the shared media cache, off the main
/// thread; every account's are there under their own key. Only the ones not
/// already in memory are read.
async fn load_pictures(rows: &[InboxRow], cx: &mut gpui::AsyncApp) {
    let keys: Vec<String> = rows
        .iter()
        .filter_map(|row| row.picture.clone())
        .filter(|key| crate::session::get_avatar_image(key).is_none())
        .collect();
    if keys.is_empty() {
        return;
    }
    cx.background_spawn(async move {
        if let Some(cache) = crate::session::Session::retained_media_cache() {
            for key in &keys {
                let _ = cache.image_source(key);
            }
        }
    })
    .await;
}

/// Every account's chats as one list, newest activity first. Ties keep the
/// accounts in order so the list does not shuffle between refreshes.
pub(crate) fn merge(accounts: Vec<oxidezap_ipc::AccountInbox>) -> Vec<InboxRow> {
    let mut rows: Vec<InboxRow> = accounts
        .into_iter()
        .flat_map(|inbox| {
            let account = inbox.account;
            let mut pictures = inbox.pictures;
            let archived: std::collections::HashSet<String> = inbox.archived.into_iter().collect();
            inbox.chats.into_iter().map(move |chat| InboxRow {
                account,
                picture: pictures.remove(&chat.jid),
                archived: archived.contains(&chat.jid),
                chat,
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        b.timestamp_ms()
            .cmp(&a.timestamp_ms())
            .then(a.account.get().cmp(&b.account.get()))
            .then_with(|| a.chat.jid.cmp(&b.chat.jid))
    });
    rows
}

impl WhatsAppApp {
    pub fn inbox_open(&self) -> bool {
        self.inbox.is_some()
    }

    /// The row the conversation pane is showing, for the inbox to mark.
    pub fn inbox_selection(&self) -> Option<(AccountId, String)> {
        self.selected_chat
            .clone()
            .map(|jid| (self.account_selection.active, jid))
    }

    pub fn inbox_loaded(&self) -> bool {
        self.inbox.as_ref().is_some_and(|inbox| inbox.loaded)
    }

    /// The rows the inbox shows: the account list's filter and search
    /// applied to every account's chats.
    pub fn inbox_rows(&self, cx: &App) -> Vec<InboxRow> {
        let Some(inbox) = self.inbox.as_ref() else {
            return Vec::new();
        };
        let query = self.search.read(cx).list_query().trim().to_lowercase();
        inbox
            .rows
            .iter()
            .filter(|row| row.passes(self.chat_filter) && row.matches(&query))
            .cloned()
            .collect()
    }

    /// Unread chats across every account, for the Unread chip's count.
    pub fn inbox_unread(&self) -> usize {
        self.inbox.as_ref().map_or(0, |inbox| {
            inbox
                .rows
                .iter()
                .filter(|row| row.passes(ChatFilter::Unread))
                .count()
        })
    }

    /// Show or hide the inbox in place of the chat list.
    pub fn toggle_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inbox.take().is_some() {
            cx.notify();
            return;
        }
        // The same search field as the account list, so a query typed in one
        // carries to the other.
        self.ensure_chat_search_input(window, cx);
        let refresh = cx.spawn(async move |app: WeakEntity<Self>, cx| {
            loop {
                if app.update(cx, |app, cx| app.refresh_inbox(cx)).is_err() {
                    return;
                }
                crate::platform::sleep(REFRESH).await;
            }
        });
        self.inbox = Some(InboxState {
            rows: Vec::new(),
            loaded: false,
            _refresh: refresh,
        });
        cx.notify();
    }

    fn refresh_inbox(&mut self, cx: &mut Context<Self>) {
        let Some(control) = self.control() else {
            return;
        };
        let answer = control.inbox(PER_ACCOUNT);
        cx.spawn(async move |app: WeakEntity<Self>, cx| {
            let Ok(Ok(accounts)) = answer.await else {
                return;
            };
            let rows = merge(accounts);
            load_pictures(&rows, cx).await;
            let _ = app.update(cx, |app, cx| {
                if let Some(inbox) = app.inbox.as_mut() {
                    inbox.rows = rows;
                    inbox.loaded = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Put the inbox's pictures back after something emptied the decoded
    /// picture cache — an account switch does, for the account list's sake —
    /// rather than leaving initials until the next refresh.
    pub(super) fn reload_inbox_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(inbox) = self.inbox.as_ref() else {
            return;
        };
        let rows = inbox.rows.clone();
        cx.spawn(async move |app: WeakEntity<Self>, cx| {
            load_pictures(&rows, cx).await;
            let _ = app.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Open a chat from the inbox, switching account first when it belongs
    /// to another one. The inbox stays: it is the list the person chose, and
    /// the account switch underneath is an implementation detail of opening
    /// the conversation.
    pub fn open_inbox_chat(
        &mut self,
        account: AccountId,
        jid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if account == self.account_selection.active {
            self.inbox_target = None;
            self.select_chat(jid, ChatOpen::ToCompose, window, cx);
            return;
        }
        self.inbox_target = Some((account, jid));
        self.request_account_switch(account, window, cx);
    }

    /// Open the chat an inbox click asked for, once its account is showing
    /// and its list has the chat. Called wherever a history load lands.
    pub(super) fn retry_inbox_target(&mut self, cx: &mut Context<Self>) {
        let Some((account, jid)) = self.inbox_target.clone() else {
            return;
        };
        if account != self.account_selection.active || self.chat_named(&jid).is_none() {
            return;
        }
        self.inbox_target = None;
        let Some(window) = self.modal_window else {
            return;
        };
        let entity = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                let _ = entity.update(cx, |app, cx| {
                    app.select_chat(jid, ChatOpen::ToCompose, window, cx);
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::merge;
    use crate::app::ChatFilter;
    use oxidezap_core::AccountId;
    use oxidezap_ipc::{AccountInbox, ChatSummary, MessagePreview};

    fn chat(jid: &str, at: i64) -> ChatSummary {
        ChatSummary {
            jid: jid.into(),
            name: jid.into(),
            unread: 0,
            manually_unread: false,
            last_message: Some(MessagePreview {
                id: None,
                text: "hi".into(),
                from_me: false,
                timestamp_ms: at,
            }),
            pinned_at_ms: None,
            group_hierarchy: None,
            muted_until_ms: None,
        }
    }

    #[test]
    fn accounts_are_interleaved_by_recency_and_keep_their_extras() {
        let one = AccountId::new(1).unwrap();
        let two = AccountId::new(2).unwrap();
        let rows = merge(vec![
            AccountInbox {
                account: one,
                chats: vec![chat("a@example.invalid", 30), chat("b@example.invalid", 10)],
                pictures: [("a@example.invalid".to_owned(), "a-key".to_owned())].into(),
                archived: vec!["b@example.invalid".to_owned()],
            },
            AccountInbox {
                account: two,
                chats: vec![chat("c@example.invalid", 20)],
                pictures: Default::default(),
                archived: Vec::new(),
            },
        ]);
        let order: Vec<_> = rows
            .iter()
            .map(|row| (row.account.get(), row.chat.jid.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                (1, "a@example.invalid"),
                (2, "c@example.invalid"),
                (1, "b@example.invalid")
            ]
        );
        assert_eq!(rows[0].picture.as_deref(), Some("a-key"));
        assert!(rows[2].archived);
        assert!(!rows[2].passes(ChatFilter::All));
        assert!(rows[2].passes(ChatFilter::Archived));
        assert!(rows[0].matches("a@example"));
        assert!(!rows[0].matches("zzz"));
    }
}
