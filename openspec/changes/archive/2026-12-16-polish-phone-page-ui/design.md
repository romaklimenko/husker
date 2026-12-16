## Context

The phone page is served directly from `web/` as static HTML, CSS, and ES modules with no build step (read from source: `src/online/assets.rs`).
The page must work offline via `web/sw.js`, avoid `innerHTML` or external URLs, use catalog text only, and pass both `web/app.test.mjs` and `web/browser-check.mjs` (read from source: `src/online/tests.rs`).

## Decisions

### Decision: Floating bottom quick-add dock

Move `#add` from below `.bar` to a fixed translucent pill dock at the bottom of `#app`, positioned at `calc(12px + env(safe-area-inset-bottom) + var(--keyboard, 0px))`.
Toggle `has-add` on `#app` so `#app` adds bottom padding and the last row scrolls cleanly above the dock.
Toggle `above-dock` on `#toast` (a sibling of `#app`) so toast messages float above `#add` when the dock is visible.

Reason: On modern iPhones, the bottom edge sits inside natural one-handed thumb reach while the top edge requires shifting grip. Keeping `#add` always visible in `All tasks` preserves one-tap task capture without adding an extra modal composer step.

Rejected alternatives:
- Leaving `#add` pinned at the top: keeps the two-row top chrome that crowds the viewport and sits out of thumb reach.
- Replacing `#add` with a `+` button that opens a new composer dialog: adds an extra tap to capture a task and requires new catalog labels and draft-retention rules.

### Decision: Pure CSS custom checkboxes and note indicators

Render task checkboxes using `<button class="check" data-status="open|done|cancelled">` styled with CSS pseudo-elements (rounded square box, rotated checkmark, or CSS cross mark) instead of Unicode characters (`☐`, `☑`, `☒`).
Render a decorative `<span class="note-mark" aria-hidden="true">` on rows whose trimmed description is non-empty, styled with pure CSS and `pointer-events: none` so tapping near the trailing edge still lands on `.open`.

Reason: Unicode glyphs vary across iOS and desktop fonts and look coarse. Pure CSS shapes render identically at any DPI, animate smoothly, add minimal bytes, avoid `http://www.w3.org/2000/svg` strings forbidden by `src/online/tests.rs`, and work directly with the fake DOM in `web/app.test.mjs`.

Rejected alternatives:
- Inline SVG created via `document.createElementNS`: requires an `http://` namespace string (rejected by `src/online/tests.rs`) and adds mock surface to `web/app.test.mjs`.
- Keeping Unicode glyphs: does not solve uneven alignment and harsh visual weight.

### Decision: Neutral graphite dark mode and warm off-white light mode

Adopt calm WCAG AA dark surfaces (`#1c1e21` background, `#25282e` elevated surfaces, `#2f333b` controls, `#eceef2` primary text, `#939ba9` muted text, `#60a5fa` link accent, `#2563eb` solid button accent) and light surfaces (`#f8f9fb` background, `#ffffff` surfaces, `#eef1f5` controls, `#171a20` primary text, `#5c6473` muted text, `#1d5fd1` accent).
Add media-specific `<meta name="theme-color">` tags for light and dark schemes so iOS Safari chrome matches both modes.
Attach `data-group` with `group.key` on `h2.group` so only `overdue` and `today` carry subtle color emphasis while other headings stay calm.

Reason: Visual inspection of captured mobile screenshots (`target/browser-check/02-all-tasks.png`, `13-one-list-dark.png`, `14-sheet-dark.png`, measured) showed stark `#111827` slate backgrounds with glaring `#fbbf24` headings and heavy `#374151` borders.

Rejected alternatives:
- Pure black OLED background (`#000000`): produces harsh contrast halation on text-heavy lists and makes subtle elevation harder to perceive.

### Decision: Structured bottom sheets with solid keyframe slide-up

Keep `<dialog id="sheet">` and `<dialog id="menu">` as native modal dialogs.
Add a visual grabber handle, a solid opaque slide-up animation (`@keyframes sheet-rise`) with backdrop fade (`@keyframes backdrop-fade`) under `prefers-reduced-motion: no-preference`, and a two-column grid for date presets.
Keep `.action-row.secondary` (`Mark done` / `Reopen`, `Cancel task`, `Move to Trash`) scrolling above a sticky `.actions` footer (`Close` / `Discard changes`, `Save`) so typing with the keyboard open keeps maximum room for fields.
Group `#menu` into Views, a two-column Language segmented toggle, Session info, and Sign out / Close.

Reason: Keeps native modal focus trapping, Escape handling, keyboard-lifting (`--keyboard`), and all existing draft-protection invariants in `web/app.js` intact while eliminating the flat form look. A transform-only keyframe keeps sheets opaque from frame zero without ghosting over rows.

Rejected alternatives:
- `@starting-style` with `opacity: 0` on `dialog[open]`: made sheets render semi-transparent during entry frames (measured in `target/browser-check/04-sheet.png` and `14-sheet-dark.png`).
- Inline expanding cards inside `#rows`: would conflict with existing spec scenarios around modal sheets, keyboard lifting, link lists, and rebase conflict handling while adding significant state complexity.

## Evidence

- `src/online/tests.rs` lines 2990-3088: enforces catalog key parity, forbids `innerHTML`, `style=`, and `http://`/`https://` in page sources, and enforces total non-PNG asset size budget.
- `web/app.test.mjs` lines 17-38: fake `Element` supports `classList.toggle`, `classList.add`, `dataset`, `setAttribute`, `append`, and `replaceChildren`.
- `web/browser-check.mjs` lines 232-244 and 279-287: taps elements via `scrollIntoView({ block: "center" })` and flags interactive targets smaller than `40 x 40 px`.

## Out of scope

- Swipe gestures on task rows or drag-to-reorder tasks.
- Inline card expansion in place of the task sheet.
- Changes to the Rust HTTP API, sync format, CLI, MCP server, or catalog strings.
- Adding external fonts, icon libraries, or a frontend build step.
