# Theme file reference

The window's look is one JSON document, `theme.json`. Settings > Appearance
is an editor for it: every control there writes one of the keys below, and
Save writes the file. You can also edit the file by hand; the window polls it
and applies an edit without a restart.

## Where it lives

| Platform | Location |
|---|---|
| macOS, Linux | `$XDG_CONFIG_HOME/oxidezap/theme.json`, else `~/.config/oxidezap/theme.json` |
| Windows | `%LOCALAPPDATA%\oxidezap\theme.json` |
| Web | the page's local storage; Settings is the only editor |

Settings > Appearance shows the exact path it is using.

## Rules

- **Overrides, not a whole theme.** The file names a preset and lists only
  what differs from it. A two-line file is complete.
- **Loading never fails.** An unknown key, a bad value or a missing file falls
  back to the preset's value for that one thing. Whatever could not be
  applied is listed in Settings > Appearance and written to the log as
  `theme.json: ...`.
- **Unknown top-level sections are reported** (a misspelt `colours` instead of
  `colors` is flagged). A misspelt key inside `colors` or `brand` is reported
  on its own, and the rest of the section still applies.
- Settings writes back only the colours that differ from the preset, plus
  every other key, so a saved file is small and tells you what was changed.

## Keys

| Key | Type | Values | Default |
|---|---|---|---|
| `extends` | string | `tokyo-night`, `tokyo-night-storm`, `tokyo-night-light` | `tokyo-night` |
| `colors` | object | colour role name to colour, see below | `{}` |
| `brand` | object | `message_sent`, `message_received` to colour | `{}` |
| `density` | string | `compact` (spacing at 86%), `comfortable` | `comfortable` |
| `font_size` | number | base size in pixels, 11 to 24. Scales the whole interface, not just text | `16` |
| `language` | string | `en`, `pt` (unknown tags fall back to English) | `en` |
| `app_icon` | string | `original`, `green` (the logo recoloured green). Changes the Dock icon live on macOS and the window icon on X11 | `original` |
| `preview_lines` | number | lines of the last message each chat row shows, 1 to 3; rows grow to fit | `1` |

### Colours

Colours are hex strings: `#rrggbb` or the CSS shorthand `#rgb`. There is no
alpha channel; translucent fills (a selected filter chip, for example) take
their opacity in code.

`colors` keys, in the order Settings lists them:

| Role | Used for |
|---|---|
| `background` | deepest surface: the conversation pane |
| `sidebar` | panels: sidebar, headers, composer chrome |
| `secondary` | cards on a panel: search field, call card, chips |
| `elevated` | popovers, menus, title bar |
| `foreground` | body text |
| `muted_foreground` | secondary text that must stay readable |
| `subtle_foreground` | metadata: timestamps, counters, hints |
| `faint_foreground` | dimmest ink: shortcut labels, drag handles, disabled glyphs |
| `border` | dividers and outlines |
| `list_hover` | a row under the pointer |
| `list_active` | the selected row |
| `primary` | main actions and selection emphasis |
| `ring` | keyboard focus rings; keep it distinct from `primary` so focus never reads as selection |
| `danger` | destructive actions and errors |
| `warning` | warnings |
| `success` | confirmations |
| `info` | neutral notices |
| `scrim` | the ground a fullscreen picture sits on (near-black in every preset) |
| `on_scrim` | text and icons on the scrim |

`brand` keys:

| Role | Used for |
|---|---|
| `message_sent` | your own message bubbles |
| `message_received` | incoming bubbles |

The seven hues given to people (group senders, avatars without a picture,
call speakers) come from the preset and cannot be overridden: they work as a
set that must stay distinguishable, so changing them means changing the
preset.

## Examples

Dark theme with a green accent and green outgoing bubbles:

```json
{
  "extends": "tokyo-night",
  "colors": { "primary": "#25b859", "ring": "#25b859" },
  "brand": { "message_sent": "#1f5c3a" }
}
```

Light, compact, larger text, Portuguese, green Dock icon:

```json
{
  "extends": "tokyo-night-light",
  "density": "compact",
  "font_size": 18,
  "language": "pt",
  "app_icon": "green"
}
```

## For contributors

- The keys and their order come from `crates/gui/src/theme/config.rs`
  (`ThemeFile`, `PALETTE_KEYS`, `BRAND_KEYS`). A new colour role is added
  there, once, and Settings, loading and saving all follow from that table.
- Presets are in `crates/gui/src/theme/palette.rs`.
- Components never use colour literals: read `cx.theme()` (AGENTS.md).
- `ThemeSettings::resolve` is pure, so Settings validates an unsaved draft
  with the same code that loads the file.
