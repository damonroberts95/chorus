//! The unified inbox: every account's recent chats in one list.
//!
//! The window holds one account's session at a time, so the other accounts'
//! chats come from the daemon's control plane, which can see every account's
//! state. Refreshed while the inbox is open and never otherwise — it is a
//! view, not a second copy of each account. Opening a row from another
//! account switches to it and opens the chat once that account's list has
//! loaded.

use gpui::{Context, Task, WeakEntity, Window};
use oxidezap_core::AccountId;

use super::{ChatOpen, WhatsAppApp};

/// Chats asked for per account. The merged list shows the newest of all of
/// them, so a quiet account cannot crowd out a busy one's recent activity.
const PER_ACCOUNT: u32 = 30;
/// How often an open inbox asks again.
const REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub struct InboxRow {
    pub account: AccountId,
    pub chat: oxidezap_ipc::ChatSummary,
}

impl InboxRow {
    pub fn timestamp_ms(&self) -> i64 {
        self.chat
            .last_message
            .as_ref()
            .map_or(0, |m| m.timestamp_ms)
    }
}

pub(super) struct InboxState {
    pub rows: Vec<InboxRow>,
    /// Whether any answer has arrived, so an empty list can say "nothing
    /// yet" rather than "no chats".
    pub loaded: bool,
    _refresh: Task<()>,
}

/// Every account's chats as one list, newest activity first. Ties keep the
/// accounts in order so the list does not shuffle between refreshes.
pub(crate) fn merge(accounts: Vec<oxidezap_ipc::AccountInbox>) -> Vec<InboxRow> {
    let mut rows: Vec<InboxRow> = accounts
        .into_iter()
        .flat_map(|inbox| {
            let account = inbox.account;
            inbox
                .chats
                .into_iter()
                .map(move |chat| InboxRow { account, chat })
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

    pub fn inbox_rows(&self) -> &[InboxRow] {
        self.inbox
            .as_ref()
            .map_or(&[], |inbox| inbox.rows.as_slice())
    }

    pub fn inbox_loaded(&self) -> bool {
        self.inbox.as_ref().is_some_and(|inbox| inbox.loaded)
    }

    /// Show or hide the inbox in place of the chat list.
    pub fn toggle_inbox(&mut self, cx: &mut Context<Self>) {
        if self.inbox.take().is_some() {
            cx.notify();
            return;
        }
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
            let _ = app.update(cx, |app, cx| {
                if let Some(inbox) = app.inbox.as_mut()
                    && (!inbox.loaded || inbox.rows != rows)
                {
                    inbox.rows = rows;
                    inbox.loaded = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Open a chat from the inbox, switching account first when it belongs
    /// to another one. The inbox closes: the conversation is what was asked
    /// for, and the account's own list is the one that can page and search.
    pub fn open_inbox_chat(
        &mut self,
        account: AccountId,
        jid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inbox = None;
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
    fn accounts_are_interleaved_by_recency() {
        let one = AccountId::new(1).unwrap();
        let two = AccountId::new(2).unwrap();
        let rows = merge(vec![
            AccountInbox {
                account: one,
                chats: vec![chat("a@example.invalid", 30), chat("b@example.invalid", 10)],
            },
            AccountInbox {
                account: two,
                chats: vec![chat("c@example.invalid", 20)],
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
    }
}
