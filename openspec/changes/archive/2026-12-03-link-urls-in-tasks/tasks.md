## 1. Find and mark addresses

- [x] 1.1 Add `src/links.rs` with `find_links`, which returns the byte ranges of web addresses, and unit tests for trailing punctuation, balanced brackets, a scheme inside a word, letter case, and an address with nothing after `://`.
- [x] 1.2 In `src/links.rs`, add the hyperlink target encoding and `mark_links`, which wraps each matching cell in its own OSC 8 hyperlink, with the `ForcedWidth` diff option and the underline modifier. Unit tests cover the cell symbol, the shared `id`, percent-encoding of `Æ`, a wide glyph, scrolling, and a cell whose symbol does not match.
- [x] 1.3 In `src/text_layout.rs`, add `VisualLine::glyphs`, which yields the source byte range and start column of each visible glyph. A unit test covers tabs, wide glyphs, and a wrapped line.

## 2. Draw the links

- [x] 2.1 In `src/ui.rs`, mark the addresses of task titles in `draw_navigation`, with the row indent of the `> ` highlight symbol. A UI test renders a task row with an address and checks the linked and plain cells.
- [x] 2.2 In `src/ui.rs`, mark the addresses in the editor's Title field with its horizontal scroll and in the Description field with its wrapping. A UI test checks a wrapped address on two rows and the unchanged visible text.
- [x] 2.3 In `src/ui.rs`, mark the addresses in the F4 copy view with its scroll offsets. A UI test checks the copy view cells.

## 3. Documentation and version

- [x] 3.1 Describe how to open an address, the terminals that support OSC 8 hyperlinks, and the tmux `hyperlinks` feature in `docs/usage.md` and `README.md`.
- [x] 3.2 Raise the version to 0.24.0 in `Cargo.toml` and `Cargo.lock`.
- [x] 3.3 Record the checks for version 0.24.0 in `docs/development.md`.

## 4. Verification

- [x] 4.1 Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, and `openspec validate link-urls-in-tasks --strict`.
- [x] 4.2 Run the release executable in tmux against a temporary profile with a task whose title and description hold addresses. Confirm with `tmux capture-pane -e` that the OSC 8 sequences reach tmux, and that the visible text is unchanged.
- [x] 4.3 Obtain an independent review, fix its findings, and rerun the affected checks.
