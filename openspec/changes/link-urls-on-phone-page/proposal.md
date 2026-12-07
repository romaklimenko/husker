## Why

The phone page shows a web address in a task as a link that opens with a tap.
A link in a task row opens from the list. The task's sheet lists the web addresses of its Title and Description fields as links.

In version 0.24.0, a web address on the phone page is plain text.
The row title is part of a button that opens the sheet, so a tap on an address opens the sheet.
The sheet shows the title and the description in text fields. A text field cannot hold a link, so the user can only copy the address by hand.
The terminal has shown web addresses as hyperlinks since version 0.24.0. The phone is the other place where the user reads tasks.

## What changes

1. The phone page finds web addresses with the rule the terminal uses, the terminal-interface requirement `Find web addresses in task text`.
2. A row shows each address in its title as an underlined link. A tap on the address opens it. A tap elsewhere on the row opens the sheet, as before.
3. The sheet shows a `Links` list below the Description field. It holds each address of the Title and Description fields once, as the fields read now, and follows the user's typing.
4. A link opens in a new browser tab or window. The phone page stays open with its sheet and the text the user typed. The linked site gets no `Referer` from the phone page.
5. The row keeps its checkbox, its restore button in Trash, and its name for a screen reader. The text that the row shows does not change.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `phone-page`: three new requirements. `The page links web addresses in rows` covers the rows. `The sheet lists the web addresses of its task` covers the sheet. `The page opens links in a new tab` covers how a link opens. The requirement `The page shows All tasks first and changes tasks with a tap` says that a tap on an address does not open the sheet.

## Impact

| File | Change |
| --- | --- |
| `web/logic.js` | New `findLinks`, which returns the web addresses of a text, and `linkParts`, which splits a text into plain parts and addresses. |
| `web/app.js` | Rows draw addresses as links. The sheet draws the `Links` list. Focus returns to the same control after the rows are drawn again. |
| `web/index.html`, `web/app.css` | The `Links` list in the sheet. A row's open button covers the row body under its links. |
| `src/i18n.rs`, `src/online/assets.rs` | The text `Links`, in English and Danish, in `/strings.json`. |
| `src/online/tests.rs` | The size limit of the page files rises from 60 KiB to 72 KiB. |
| `web/logic.test.mjs`, `web/app.test.mjs`, `web/browser-check.mjs` | Tests for the address rule, the rows, the sheet, and where a tap lands. |
| `README.md`, `docs/online.md`, `docs/usage.md` | Describe how to open an address on the phone. |
| `docs/development.md` | The checks for version 0.25.0. |
| `AGENTS.md` | A link in the sheet is allowed as a control that keeps typed text. |
| `Cargo.toml`, `Cargo.lock` | Version 0.25.0. |

Compatibility effects:

1. Stored task text does not change. No configuration, database, sync format, CLI, MCP, or API change is needed. No migration is needed.
2. The online server serves new page files, so the page version changes. A phone starts again with the new files, as the requirement `The service worker keeps one version of the page files` defines.
3. The server must be deployed for phones to get the change. Computers and the server can be updated in any order.
