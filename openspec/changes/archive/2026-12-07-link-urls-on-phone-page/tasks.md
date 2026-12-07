## 1. Find addresses

- [x] 1.1 Add `findLinks` and `linkParts` to `web/logic.js`. Tests in `web/logic.test.mjs` repeat the cases of the Rust tests in `src/links.rs`: letter case, end characters, trailing punctuation, balanced brackets, a scheme inside a word, an empty address, other schemes, non-ASCII text, and a long run of closing brackets.

## 2. Draw the links

- [x] 2.1 In `web/app.js` and `web/app.css`, draw a row body as a `div.body` with the title, the list or date line, and a covering `button.open`. Addresses in the title are `a` elements above the button. Tests in `web/app.test.mjs` check the links, their `target` and `rel`, the button's name, and that the button opens the sheet.
- [x] 2.2 Give the focus back by a `data-focus` key after the rows are drawn again. A test in `web/app.test.mjs` keeps the focus on a link.
- [x] 2.3 Add the `Links` list to the sheet in `web/index.html`, `web/app.js`, and `web/app.css`, with the text `web_links` in `src/i18n.rs` and `src/online/assets.rs`. Tests in `web/app.test.mjs` check the order, the single entry for a repeated address, the update while typing, a read-only sheet, and the empty list after sign-out.
- [x] 2.4 Extend `web/browser-check.mjs`: a task with an address in its title and description. Check the `href`, `target`, and `rel` of the links, that a tap at the link's center lands on the link, that a tap on plain title text lands on the open button and opens the sheet, and the `Links` list in the sheet. Look at the screenshots.

## 3. Documentation and version

- [x] 3.1 Describe how to open an address on the phone page in `docs/online.md` and `README.md`. Add the link rule to `AGENTS.md`.
- [x] 3.2 Raise the version to 0.25.0 in `Cargo.toml` and `Cargo.lock`.
- [x] 3.3 Record the checks for version 0.25.0 in `docs/development.md`.

## 4. Verification

- [x] 4.1 Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `node --test web/logic.test.mjs`, `node --test web/app.test.mjs`, `node web/browser-check.mjs`, and `openspec validate link-urls-on-phone-page --strict`.
- [x] 4.2 Obtain an independent review, fix its findings, and rerun the affected checks.
