## Context

Read from source: `rowElement` in `web/app.js` builds a row as a `div` with a checkbox button and a `button.body` that holds the title and the list or date line.
Read from source: the sheet in `web/index.html` shows the title in an `input` and the description in a `textarea`.
Read from source: `find_links` in `src/links.rs` implements the terminal-interface requirement `Find web addresses in task text`.
Read from source: the content security policy of the page has no `navigate-to` directive, so it does not limit where a link goes.
Read from source: `render` gives the focus back to the row child whose class matches the control that had it. It looks at direct children of the row only.

## Goals / Non-goals

Goal: a web address in a task opens with one tap from a row, or from the sheet when it is in the description.
Goal: the text of a row, the tap that opens the sheet, and the sheet's fields keep working as before.

Out of scope:

1. Rows of new tasks that the server has not confirmed yet. Their text stays plain.
2. Messages, list names, headings, and the menu.
3. Schemes other than `http` and `https`, and addresses without a scheme. The terminal rule excludes them.
4. Showing the description in a row.

## Decisions

### Port the terminal rule to JavaScript

`findLinks` in `web/logic.js` follows `find_links` step by step. It walks the text by code point, checks the previous code point with `\p{Alphabetic}` and `\p{N}`, ends the address at `\p{White_Space}`, `\p{Cc}`, `<`, `>`, `"`, or a backtick, and trims with the same bracket counts.
Rust's `char::is_alphanumeric`, `char::is_whitespace`, and `char::is_control` use the same Unicode properties.
The scheme test is a sticky regular expression without the `u` flag. With the `u` flag, case folding would match `ſ` (U+017F) as `s`, and Rust compares ASCII letters only.
`web/logic.test.mjs` repeats the cases of the Rust tests, so a change to one rule shows up as a failure in the other's cases.
Rejected: the server sends the address ranges with each row. It would change the API and the view for every client, for a rule that only the page needs.

### Cover the row body with the open button

A row body becomes a `div.body` that holds the title, the list or date line, and a transparent `button.open` that covers the whole body.
The title is a `span` with text and `a` elements. The links have `position: relative` and `z-index: 1`, so a tap on a link reaches the link and a tap anywhere else reaches the button.
The button's name for a screen reader is the title and the list or date line, as the old button's text was. The title and the line are hidden from screen readers when the title has no link, so they are not read twice. A title with a link stays readable, so a screen reader reaches the link.
Rejected: an `a` inside the old `button`. HTML does not allow interactive content inside a button, screen readers flatten it, and browsers have handled the click differently.
Rejected: a click handler that opens the address from a `span` inside the button. It would not be a real link: no long-press menu to copy the address, and no link for a screen reader.

### List the addresses in the sheet

The sheet gets a `Links` list between the Description field and the planned date buttons. It holds the addresses of the Title field first, then those of the Description field, each address once.
The list follows the fields as they read now, also unsaved text, as the terminal marks addresses in its editor.
The list is hidden when the fields hold no address. Sign-out empties it, so the hidden page holds no task text.
Rejected: a read-only rendering of the description with links and an Edit button. It changes how every sheet opens and adds a mode that the spec has no place for.

### Open links in a new tab without a referrer

Every link has `target="_blank"` and `rel="noopener noreferrer"`.
A new tab or window keeps the phone page, its open sheet, and the text the user typed. `noopener` keeps the linked site from reaching the page. `noreferrer` keeps the address of the online server from the linked site.
Assumed from browser behavior: a page added to the home screen opens a `_blank` link in the browser or an in-app browser view, and the page stays as it was.

### Raise the size limit of the page files to 72 KiB

The test `the_page_shows_only_catalog_text_and_never_writes_markup` in `src/online/tests.rs` limits the page files without the icons. Measured: they held 61,163 bytes before this change, 277 bytes under the old limit of 60 KiB, and 67,916 bytes after it.
The new limit of 72 KiB leaves room for a small change. A phone loads the files once per release and then reads them from the service worker.
Rejected: removing comments to fit 60 KiB. The address rule would lose the notes that tie it to `src/links.rs`, and the next change would hit the limit again.

### Give the focus back by a key

Each control of a row gets a `data-focus` key: `check`, `open`, `restore`, or `link-N` for the Nth link of the title.
After drawing the rows again, the page looks for the key in all descendants of the row, not only its children.

## Risks / Trade-offs

A short address in a title gives a small tap target. Most addresses are long. The sheet lists every address as a full-width target of 44 pixels.
A tap meant for the sheet can land on an address that fills most of a title. The user then opens the sheet with a tap on the list or date line, the area right of the title, or the space below it.
Assumed: an address that a browser cannot parse, such as `https://[x`, gives a link that does nothing. The terminal links it as well.
Rolling back means deploying version 0.24.0 again. No data changes.
