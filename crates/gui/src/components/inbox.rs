//! The unified inbox list: every account's recent chats, newest first, each
//! marked with the account it belongs to.

use gpui::prelude::*;
use gpui::{App, Entity, IntoElement, ParentElement, SharedString, Styled, div};
use gpui_component::ActiveTheme;
use gpui_component::Sizable as _;
use gpui_component::button::ButtonVariants as _;
use std::collections::HashMap;

use crate::app::{AccountChip, InboxRow, WhatsAppApp};
use crate::components::{Avatar, parts};
use crate::responsive::ResponsiveLayout;

pub struct InboxProps {
    pub rows: Vec<InboxRow>,
    pub loaded: bool,
    pub accounts: Vec<AccountChip>,
    pub search_input: Option<Entity<gpui_component::input::InputState>>,
    pub filter: crate::app::ChatFilter,
    pub unread: usize,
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
    } = props;
    let metrics = *layout.metrics();
    let chips: HashMap<_, _> = accounts.into_iter().map(|chip| (chip.id, chip)).collect();
    let now_ms = wacore::time::now_millis();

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
            .px(metrics.space_md())
            .children(rows.into_iter().map(|row| {
                let chip = chips.get(&row.account).cloned();
                render_row(row, chip, now_ms, entity.clone(), layout, cx)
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
    now_ms: i64,
    entity: Entity<WhatsAppApp>,
    layout: ResponsiveLayout,
    cx: &App,
) -> impl IntoElement + use<> {
    let metrics = *layout.metrics();
    let account = row.account;
    let chat = row.chat;
    let picture_key = row.picture;
    let jid = chat.jid.clone();
    let id = SharedString::from(format!("inbox-{}-{}", account.get(), jid));
    let unread = chat.has_unread() && !chat.is_muted(now_ms);
    let preview = chat
        .last_message
        .as_ref()
        .map(|message| message.text.clone())
        .unwrap_or_default();
    let time = chat
        .last_message
        .as_ref()
        .and_then(|message| chrono::DateTime::from_timestamp_millis(message.timestamp_ms))
        .map(|at| crate::utils::format_list_time(&at))
        .unwrap_or_default();
    let badge_size = metrics.space_xl();
    let ground = cx.theme().sidebar;
    let hover = cx.theme().list_hover;
    let is_group = jid.ends_with("@g.us");

    let picture = div()
        .relative()
        .flex_shrink_0()
        .child(
            Avatar::new(jid.clone(), &chat.name, layout.avatar_size())
                .group(is_group)
                .on(ground)
                .picture_source(
                    picture_key
                        .as_deref()
                        .and_then(crate::session::get_avatar_image),
                ),
        )
        .when_some(chip, |el, chip| {
            // The account, in the corner: the one fact this list adds over
            // an account's own.
            el.child(
                div()
                    .absolute()
                    .right(-metrics.space_xxs())
                    .bottom(-metrics.space_xxs())
                    .rounded_full()
                    .border(metrics.space_xxs())
                    .border_color(ground)
                    .child(
                        Avatar::new(chip.identity.clone(), &chip.short, badge_size)
                            .picture_source(chip.picture.clone()),
                    ),
            )
        });

    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .gap(metrics.space_md())
        .px(metrics.space_md())
        .py(metrics.space_sm())
        .rounded(metrics.radius_md())
        .hover(move |style| style.bg(hover))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            let jid = jid.clone();
            entity.update(cx, |app, cx| app.open_inbox_chat(account, jid, window, cx));
        })
        .child(picture)
        .child(
            parts::detail_stack()
                .gap(metrics.space_xxs())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.space_sm())
                        .child(
                            parts::one_line()
                                .flex_1()
                                .text_size(metrics.text_body())
                                .text_color(cx.theme().foreground)
                                .when(unread, |el| el.font_weight(gpui::FontWeight::SEMIBOLD))
                                .child(chat.name.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(metrics.text_small())
                                .text_color(if unread {
                                    cx.theme().primary
                                } else {
                                    parts::subtle(cx)
                                })
                                .child(time),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.space_sm())
                        .child(
                            parts::one_line()
                                .flex_1()
                                .text_size(metrics.text_small())
                                .text_color(parts::subtle(cx))
                                .child(preview),
                        )
                        .when(unread && chat.unread > 0, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .min_w(badge_size)
                                    .h(badge_size)
                                    .px(metrics.space_xs())
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(cx.theme().primary)
                                    .text_color(cx.theme().primary_foreground)
                                    .text_size(metrics.text_small())
                                    .child(chat.unread.to_string()),
                            )
                        }),
                ),
        )
}
