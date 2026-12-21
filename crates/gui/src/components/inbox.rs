//! The unified inbox list: every account's recent chats, newest first.
//!
//! Each row is the account list's own row component, so both lists look and
//! behave alike; the one addition is the account's avatar in the corner of
//! the chat's, which is the fact this list adds.

use gpui::prelude::*;
use gpui::{App, Entity, IntoElement, ParentElement, Styled, div};
use gpui_component::ActiveTheme;
use gpui_component::Sizable as _;
use gpui_component::button::ButtonVariants as _;
use std::collections::HashMap;

use crate::app::{AccountChip, InboxRow, WhatsAppApp};
use crate::components::{Avatar, parts, render_chat_item};
use crate::responsive::ResponsiveLayout;

pub struct InboxProps {
    pub rows: Vec<InboxRow>,
    pub loaded: bool,
    pub accounts: Vec<AccountChip>,
    pub search_input: Option<Entity<gpui_component::input::InputState>>,
    pub filter: crate::app::ChatFilter,
    pub unread: usize,
    /// The conversation on screen, as (account, chat), to mark its row.
    pub selected: Option<(oxidezap_core::AccountId, String)>,
}

pub fn render_inbox(
    props: InboxProps,
    entity: Entity<WhatsAppApp>,
    layout: ResponsiveLayout,
    cx: &App,
) -> impl IntoElement + use<> {
    let InboxProps {
        rows,
        loaded,
        accounts,
        search_input,
        filter,
        unread,
        selected,
    } = props;
    let metrics = *layout.metrics();
    let chips: HashMap<_, _> = accounts.into_iter().map(|chip| (chip.id, chip)).collect();
    let media = crate::session::Session::retained_media_cache();

    let title = div()
        .flex_shrink_0()
        .h(metrics.sidebar_header_height())
        .flex()
        .items_center()
        .justify_between()
        .pl(metrics.space_xl())
        .pr(metrics.space_lg())
        .child(
            div()
                .text_size(metrics.text_title())
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground)
                .child(crate::tr!(AllAccounts)),
        )
        .child({
            // The same Settings the account list's title bar opens.
            let settings = entity.clone();
            gpui_component::button::Button::new("inbox-open-settings")
                .icon(gpui_component::IconName::Settings)
                .ghost()
                .small()
                .tooltip(crate::tr!(Settings))
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    settings.update(cx, |app, cx| app.open_settings(window, cx));
                })
        });

    let body = if rows.is_empty() {
        div()
            .id("inbox-empty")
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p(metrics.space_xl())
            .text_size(metrics.text_small())
            .text_color(parts::subtle(cx))
            .child(if loaded {
                crate::tr!(NoChatsYet)
            } else {
                crate::tr!(LoadingAllAccounts)
            })
    } else {
        div()
            .id("inbox-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows.into_iter().map(|row| {
                let is_selected = selected
                    .as_ref()
                    .is_some_and(|(account, jid)| *account == row.account && *jid == row.chat.jid);
                let chip = chips.get(&row.account).cloned();
                render_row(
                    row,
                    chip,
                    is_selected,
                    media.clone(),
                    entity.clone(),
                    layout,
                    cx,
                )
            }))
    };

    div()
        .id("unified-inbox")
        .debug_selector(|| "unified-inbox".into())
        .w(layout.sidebar_width())
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(cx.theme().border)
        .child(title)
        .children(
            search_input
                .map(|input| crate::components::chat_list::render_search(input, metrics, cx)),
        )
        .child(crate::components::chat_list::render_filters(
            filter,
            unread,
            entity.clone(),
            metrics,
            cx,
        ))
        .child(body)
}

fn render_row(
    row: InboxRow,
    chip: Option<AccountChip>,
    is_selected: bool,
    media: Option<std::sync::Arc<dyn crate::session::MediaCache>>,
    entity: Entity<WhatsAppApp>,
    layout: ResponsiveLayout,
    cx: &App,
) -> impl IntoElement + use<> {
    let metrics = *layout.metrics();
    let badge = metrics.space_xl();
    let avatar = layout.avatar_size();
    let ground = if is_selected {
        cx.theme().list_active
    } else {
        cx.theme().sidebar
    };
    div()
        .relative()
        .pb(metrics.chat_row_gap())
        .px(metrics.space_md())
        .child(render_chat_item(
            row.chat_row(),
            is_selected,
            entity,
            layout,
            media,
            cx,
        ))
        .when_some(chip, |el, chip| {
            // The account, over the corner of the chat's avatar: the row's
            // own avatar sits at its left padding, centred vertically.
            el.child(
                div()
                    .absolute()
                    .left(metrics.space_md() + metrics.chat_row_padding_x() + avatar - badge * 0.8)
                    .top((layout.chat_list_item_height() + avatar) * 0.5 - badge * 0.8)
                    .rounded_full()
                    .border(metrics.space_xxs())
                    .border_color(ground)
                    .child(
                        Avatar::new(chip.identity.clone(), &chip.short, badge)
                            .picture_source(chip.picture.clone()),
                    ),
            )
        })
}
