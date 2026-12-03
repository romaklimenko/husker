## ADDED Requirements

### Requirement: Find web addresses in task text

Husker SHALL find a web address in a task title or description wherever `http://` or `https://` appears in any letter case with at least one character after `://`.

The scheme counts only at the start of the title or description, or after a character that is not a Unicode letter or number. So `æhttps://example.com` and `½https://example.com` have no address.
The address ends before the first of these characters: Unicode whitespace, including a no-break space, a control character, `<`, `>`, `"`, or a backtick.
Husker then removes the last character of the address while this table says to remove it. After each removal, Husker checks the new last character.

| Last character | Removed when |
| --- | --- |
| `.` `,` `:` `;` `!` `?` `'` `*` | Always |
| `)` | The address has more `)` than `(` |
| `]` | The address has more `]` than `[` |
| `}` | The address has more `}` than `{` |

If nothing follows `://` once the trailing characters are removed, the text is not an address.
Other schemes, such as `mailto:` and `ftp://`, and addresses without a scheme, such as `www.example.com`, are not addresses.

#### Scenario: Leave out a full stop and a closing parenthesis

- **WHEN** a description contains `(see https://example.com/a.)`
- **THEN** the address is `https://example.com/a`

#### Scenario: Keep balanced parentheses

- **WHEN** a title contains `Read https://en.wikipedia.org/wiki/Rust_(programming_language), then decide`
- **THEN** the address is `https://en.wikipedia.org/wiki/Rust_(programming_language)`

#### Scenario: Ignore a scheme inside a word

- **WHEN** a title contains `xhttps://example.com`
- **THEN** the title has no address

#### Scenario: Ignore a scheme with nothing after it

- **WHEN** a title contains `https://`
- **THEN** the title has no address

### Requirement: Mark web addresses as terminal hyperlinks

Husker SHALL draw every visible cell of a web address in a task title or description as an underlined OSC 8 hyperlink to the whole address.

The requirement Find web addresses in task text defines a web address.
Husker marks addresses in these places:

| Place | Text |
| --- | --- |
| Task rows in All tasks, list views, History, and Trash | The title |
| The task editor's Title field | The draft title |
| The task editor's Description field | The draft description |
| The F4 copy view | The title and description |

Each visible cell links to the whole address, even when the address wraps across rows, scrolls partly out of view, or is cut off at the window edge.
A glyph that shares its cell with a following zero-width glyph stays plain. The other cells of the address stay hyperlinks.
The hyperlink target is the UTF-8 address with every byte outside `!` to `~` (0x21 to 0x7E) written as `%` and two uppercase hexadecimal digits.
Cells of the same target share one OSC 8 `id`, so terminals can highlight the whole address on hover.
Marking an address does not change the displayed characters, the cursor, wrapping, scrolling, mouse hit regions, or the stored text.
List names, the filter input, pickers, dialogs, the header, and the footer have no hyperlinks.
Opening an address is the terminal's action, such as Cmd+click in Ghostty on macOS. Husker adds no key or click to open an address.

#### Scenario: Open a wrapped address in the editor

- **WHEN** the Description field wraps `https://example.com/a/very/long/path` across two visual rows
- **THEN** the cells of the address on both rows are underlined and link to `https://example.com/a/very/long/path`

#### Scenario: Open an address cut off in a task row

- **WHEN** the task row of `Book https://example.com/reservations/2026/table-for-four` is wider than the window
- **THEN** the visible cells of the address are underlined and link to `https://example.com/reservations/2026/table-for-four`
- **AND** the visible characters of the row are the same as without the hyperlink

#### Scenario: Encode non-ASCII characters in the target

- **WHEN** a description contains `https://da.wikipedia.org/wiki/Æble`
- **THEN** the cells show `https://da.wikipedia.org/wiki/Æble`
- **AND** the hyperlink target is `https://da.wikipedia.org/wiki/%C3%86ble`

#### Scenario: Leave other text plain

- **WHEN** a task row shows a status marker, a list name, the title `Call Anna about https://example.com`, and a planned-date suffix
- **THEN** only the cells of `https://example.com` are hyperlinks
- **AND** the status marker, the list name, `Call Anna about `, and the planned-date suffix are plain cells
