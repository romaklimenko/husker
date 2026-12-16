## Tasks

- [x] Update `web/index.html` and `web/manifest.webmanifest` with the floating bottom quick-add bar, media-aware `theme-color` tags, inline SVG header/add icons, and structured sheet and menu containers. Verify no forbidden strings appear and `cargo test` page integrity checks pass.
- [x] Redesign `web/app.css` with calm light and dark palettes, translucent sticky header, floating bottom quick-add dock, pure CSS rounded-square checkboxes, note indicator mark, inset row hairlines, two-column date preset grid, structured sheet footer, grouped menu, and smooth transitions. Verify styling in headless Chrome screenshots across light and dark modes.
- [x] Update `web/app.js` to set checkbox `data-status`, heading `data-group`, decorative note indicator for non-empty descriptions, and `has-add` / `above-dock` layout state for toast and scroll clearance. Verify `node --test web/logic.test.mjs web/app.test.mjs`.
- [x] Add unit and browser tests in `web/app.test.mjs` and `web/browser-check.mjs` covering the note indicator, checkbox status attribute, and bottom quick-add bar lifting above `--keyboard`. Update `src/online/tests.rs` asset budget if needed.
- [x] Check `docs/online.md` and `README.md` for any description of the phone page layout that needs updating.
- [x] Build `husker` and `fake_blob`, run `node web/browser-check.mjs`, inspect all updated screenshots in `target/browser-check`, and run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.
- [x] Delegate a review, address findings, and rerun affected checks.
