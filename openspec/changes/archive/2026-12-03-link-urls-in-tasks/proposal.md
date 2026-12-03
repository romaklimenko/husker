## Why

Husker shows web addresses in task titles and descriptions as terminal hyperlinks.
The user opens an address the way the terminal opens hyperlinks, such as Cmd+click in Ghostty on macOS or Ctrl+click in Windows Terminal.

In version 0.23.0, a web address in a task is plain text.
The terminal's own address detection reads only the characters on the screen. It fails in two common cases:

1. A long description wraps the address across two visual rows, so each row holds only part of it.
2. A task row cuts off a long title at the window edge, so the visible text is not the whole address.

A terminal hyperlink is an OSC 8 escape sequence that gives the terminal a target address for the cells it wraps.
Husker gives every cell of an address the whole address as its target, so the terminal opens the full address in each of these cases.

## What changes

1. Husker finds `http://` and `https://` addresses in task titles and descriptions. Trailing punctuation such as a full stop or an unmatched closing parenthesis is not part of the address.
2. Task rows in All tasks, list views, History, and Trash mark the addresses in the title as hyperlinks.
3. The task editor marks addresses in the Title and Description fields, including unsaved draft text.
4. The F4 copy view marks addresses in the title and description.
5. Husker underlines the cells of each address, so the user sees where it starts and ends.
6. Husker does not change the displayed text, the cursor, wrapping, or mouse handling. Terminals without hyperlink support show the same text with the underline.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `terminal-interface`: two new requirements. Find web addresses in task text defines which text is an address. Mark web addresses as terminal hyperlinks defines where and how Husker draws the hyperlinks.

## Impact

| File | Change |
| --- | --- |
| `src/links.rs` | New. Finds web addresses and marks their cells as hyperlinks. |
| `src/text_layout.rs` | New `VisualLine::glyphs` gives the source byte range and start column of each visible glyph. |
| `src/ui.rs` | Task rows, the Title and Description fields, and the copy view mark their addresses. |
| `src/lib.rs` | Declares the `links` module. |
| `README.md`, `docs/usage.md` | Describe how to open an address and the tmux `hyperlinks` terminal feature. |
| `docs/development.md` | The checks for version 0.24.0. |
| `Cargo.toml`, `Cargo.lock` | Version 0.24.0. |

Compatibility effects:

1. Stored task text does not change. No configuration, database, sync format, CLI, MCP, online server, or phone page change is needed. No migration is needed.
2. Terminals that ignore OSC 8 show the text with an underline and nothing else.
3. Inside tmux, hyperlinks reach the outer terminal, the terminal that runs tmux, only when tmux 3.4 or newer has the `hyperlinks` terminal feature for that terminal.
