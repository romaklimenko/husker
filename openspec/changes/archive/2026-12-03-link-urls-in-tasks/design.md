## Context

Read from source: `App::draw_navigation` in `src/ui.rs` renders each task row as one `List` item. The `List` indents every row by the width of the `> ` highlight symbol while a row is selected.
Read from source: `draw_input_bordered` and `draw_description` render the editor fields from `TextLayout` visual lines. `VisualLine` keeps the source byte offset and display column of each glyph boundary.
Read from source: the `Screen::CopyText` branch of `App::draw` renders the copy text with a `Paragraph` scrolled by row and column.
Read from source: Ratatui 0.30.2 (`ratatui-core` 0.1.2) has `CellDiffOption::ForcedWidth`. A cell with that option is written with its whole symbol, and the diff skips the cells its width covers.
Read from source: `Buffer::diff` in `ratatui-core` 0.1.2 returns only the cells that differ from the previous frame, so `Terminal::draw` writes only changed cells.
Read from source: every popup and dialog in `src/ui.rs` renders `Clear` over its area first. `Clear` resets each cell, including its diff option.
Read from the user's configuration: Ghostty runs tmux, and tmux sets the `hyperlinks` terminal feature for `xterm-ghostty`.
Measured: in tmux 3.8, `tmux capture-pane -e` shows the OSC 8 sequences that Husker writes, with one `id` per target.

## Goals / Non-goals

Goal: a web address in a task title or description opens in full from any of its visible cells, even when it is wrapped or cut off.
Goal: the displayed text, cursor, wrapping, and mouse hit regions stay exactly as they are.

Out of scope:

1. List names, the filter input, pickers, dialogs, the header, and the footer.
2. Schemes other than `http` and `https`, such as `mailto:` and `file:`, and addresses without a scheme, such as `www.example.com`.
3. A Husker key or click that opens an address. The terminal opens the address.
4. The phone page, CLI output, and MCP results.

## Decisions

### Wrap each cell in its own OSC 8 hyperlink

Each cell of an address holds `ESC ] 8 ; id=<id> ; <target> ESC \`, its glyph, and `ESC ] 8 ; ; ESC \`. The spaces in these sequences are for reading only, and the written bytes contain none.
The cell's diff option is `ForcedWidth` with the glyph's display width.
Ratatui writes only changed cells, as noted under Context, so each cell must open and close its own hyperlink.
The `id` is the same for every cell of one target. Assumed: terminals that honor the `id` highlight the whole address on hover, across wrapped rows too.

Rejected: opening the hyperlink in the first cell and closing it in the last. When only the first cell changes, the open sequence has no close, and the terminal links every cell Ratatui writes after it.
Rejected: writing the sequences to the terminal after `Terminal::draw`. Husker would have to save and restore the cursor and rewrite the cells on every frame, and Ratatui's diff would not know about them.

### Find addresses with a small fixed rule

An address starts with `http://` or `https://`, in any letter case, at the start of the text or after a character that is not a Unicode letter or number.
It ends before Unicode whitespace, a control character, `<`, `>`, `"`, or a backtick.
Then Husker removes a trailing `.`, `,`, `:`, `;`, `!`, `?`, `'`, or `*`, and a trailing `)`, `]`, or `}` that has no matching opening bracket in the address. It repeats this until neither rule removes the last character.
An address needs at least one character after `://` once the trailing characters are removed.
Rejected: a URL parsing crate. Task text holds addresses in sentences and Markdown, and the trailing punctuation rule matters more than strict parsing.

### Percent-encode the target

The OSC 8 target is the UTF-8 address with every byte outside `!` to `~` (0x21 to 0x7E) written as `%` and two uppercase hexadecimal digits, such as `%C3`. The cells still show the address as typed.
The OSC 8 format allows only printable ASCII in the target. Husker also encodes the space, although an address never contains one. Control characters never reach the escape sequence, because an address ends before them.

### Mark only cells that show the expected glyph

Husker computes the cell of each glyph from the visual line, the row's start column, and the scroll offset. It marks a cell only when the cell's symbol equals the glyph.
A glyph that Ratatui joins with a zero-width glyph stays plain. The rest of the address stays linked.
`VisualLine::glyphs` gives drawn columns, not layout columns. It skips tabs, which the line draws as spaces, and it subtracts the columns of other control characters, which Ratatui drops.

### Follow Ratatui's horizontal scroll

Read from source: when the horizontal scroll of a `Paragraph` ends inside a wide glyph, `LineTruncator` in `ratatui-widgets` 0.3.2 draws that glyph in full at the left edge. The rest of the row moves one cell right.
`Links::mark` uses the same rule. The first glyph that is not scrolled away fully sets the column drawn at the left edge. The Title field and the F4 copy view need this rule. Task rows and the Description field do not scroll horizontally.

### Underline addresses

Linked cells get the underline modifier. The user sees which text Husker found, including where trailing punctuation was left out.
Rejected: no style change. Assumed: terminals show a hyperlink only while the pointer is over it with the modifier key held, so the user could not tell an address from plain text.

### Leave clicks to the terminal

Husker keeps mouse capture on. Assumed from Ghostty's documented behavior: Ghostty opens a link on Cmd+click before it reports the click to the program.
Terminals that report the click to Husker instead move the selection or cursor as before. F2 turns mouse capture off for terminals that need it.

## Risks / Trade-offs

Terminals without OSC 8 support show underlined text that does not open. Assumed: most such terminals ignore the sequence.
Assumed: tmux older than 3.4, or tmux without the `hyperlinks` feature for the outer terminal, drops the hyperlinks. The text still shows.
Each linked cell repeats its target, so the first frame with a long address writes more bytes. Unchanged cells are not written again.
Measured in a review: when a linked wide glyph changes to a linked narrow glyph in the same cell, the Ratatui diff does not rewrite the next cell. Some terminals can then keep an underline on that blank cell until it changes. A wide glyph inside an address is rare.
Rolling back means reinstalling 0.23.0. No data changes.
