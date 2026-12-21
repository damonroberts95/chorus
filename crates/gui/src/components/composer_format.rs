//! WhatsApp text formatting from the composer: bold, italic, strikethrough
//! and monospace, as buttons and shortcuts.
//!
//! WhatsApp formats with markers in the text itself (`*bold*`, `_italic_`,
//! `~strike~`, ```` ```mono``` ````), so a button is an edit, not a style:
//! it wraps the selection in the marker, or unwraps it when the marker is
//! already there, and leaves the same words selected so styles can stack.

use std::ops::Range;

gpui::actions!(
    composer,
    [
        FormatBold,
        FormatItalic,
        FormatStrikethrough,
        FormatMonospace
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextFormat {
    Bold,
    Italic,
    Strikethrough,
    Monospace,
}

impl TextFormat {
    pub const ALL: [Self; 4] = [
        Self::Bold,
        Self::Italic,
        Self::Strikethrough,
        Self::Monospace,
    ];

    pub fn marker(self) -> &'static str {
        match self {
            Self::Bold => "*",
            Self::Italic => "_",
            Self::Strikethrough => "~",
            Self::Monospace => "```",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Bold => "format-bold",
            Self::Italic => "format-italic",
            Self::Strikethrough => "format-strikethrough",
            Self::Monospace => "format-monospace",
        }
    }

    /// What the button shows: the style, drawn in itself.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Bold => "B",
            Self::Italic => "I",
            Self::Strikethrough => "S",
            Self::Monospace => "</>",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Self::Bold => crate::tr!(FormatBoldTip),
            Self::Italic => crate::tr!(FormatItalicTip),
            Self::Strikethrough => crate::tr!(FormatStrikethroughTip),
            Self::Monospace => crate::tr!(FormatMonospaceTip),
        }
    }
}

/// One formatting edit: replace `replace` with `with`, then select `select`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FormatEdit {
    pub replace: Range<usize>,
    pub with: String,
    pub select: Range<usize>,
}

/// Wrap or unwrap `selection` (byte offsets into `text`) in `marker`.
///
/// Unwraps when the markers are inside the selection's edges or just
/// outside them, so pressing a button twice undoes it whichever way the
/// selection was made. An empty selection gets a pair of markers with the
/// caret between them, ready to type into.
pub(crate) fn toggle(text: &str, selection: Range<usize>, marker: &str) -> FormatEdit {
    let Range { start, end } = selection;
    let m = marker.len();
    let selected = &text[start..end];

    // Markers inside the selection: `*word*` selected whole.
    if selected.len() >= 2 * m && selected.starts_with(marker) && selected.ends_with(marker) {
        let inner = &selected[m..selected.len() - m];
        return FormatEdit {
            replace: start..end,
            with: inner.to_owned(),
            select: start..start + inner.len(),
        };
    }
    // Markers just outside it: `word` selected inside `*word*`.
    if start >= m
        && end + m <= text.len()
        && text.is_char_boundary(start - m)
        && text.is_char_boundary(end + m)
        && &text[start - m..start] == marker
        && &text[end..end + m] == marker
    {
        return FormatEdit {
            replace: start - m..end + m,
            with: selected.to_owned(),
            select: start - m..end - m,
        };
    }
    FormatEdit {
        replace: start..end,
        with: format!("{marker}{selected}{marker}"),
        select: start + m..end + m,
    }
}

#[cfg(test)]
mod tests {
    use super::{FormatEdit, toggle};

    fn apply(text: &str, edit: &FormatEdit) -> (String, String) {
        let mut out = text.to_owned();
        out.replace_range(edit.replace.clone(), &edit.with);
        let selected = out[edit.select.clone()].to_owned();
        (out, selected)
    }

    #[test]
    fn wraps_a_selection_and_keeps_it_selected() {
        let text = "hello world";
        let edit = toggle(text, 6..11, "*");
        assert_eq!(apply(text, &edit), ("hello *world*".into(), "world".into()));
    }

    #[test]
    fn pressing_again_unwraps_whichever_way_it_was_selected() {
        let wrapped = "hello *world*";
        // The words, selected inside the markers (what a first press leaves).
        let edit = toggle(wrapped, 7..12, "*");
        assert_eq!(
            apply(wrapped, &edit),
            ("hello world".into(), "world".into())
        );
        // The markers selected along with the words.
        let edit = toggle(wrapped, 6..13, "*");
        assert_eq!(
            apply(wrapped, &edit),
            ("hello world".into(), "world".into())
        );
    }

    #[test]
    fn an_empty_selection_gets_a_pair_with_the_caret_between() {
        let edit = toggle("say ", 4..4, "```");
        assert_eq!(edit.with, "``````");
        assert_eq!(edit.select, 7..7);
    }

    #[test]
    fn styles_stack_and_multibyte_text_is_safe() {
        let text = "olá";
        let bold = toggle(text, 0..text.len(), "*");
        let (text, _) = apply(text, &bold);
        let italic = toggle(&text, bold.select.clone(), "_");
        assert_eq!(apply(&text, &italic).0, "*_olá_*");
    }
}
