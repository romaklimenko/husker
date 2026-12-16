## Why

The phone page presents a calmer iPhone interface with a floating bottom quick-add bar, custom rounded-square checkboxes, subtle note indicators, refined light and dark palettes, and structured task and menu sheets.

In version 0.25.0, the phone page stacks two bordered form rows at the top of the screen and renders Unicode box characters for checkboxes.
Dark mode uses harsh yellow headings on slate backgrounds, and the task sheet and menu show flat button grids.
On a tall iPhone screen, the top add bar sits outside one-handed thumb reach, and tasks with notes look identical to tasks without notes in the list.

## What changes

1. The quick-add bar moves to a floating translucent dock at the bottom of the screen, above the safe area and the on-screen keyboard.
2. The sticky top header becomes borderless and translucent, with a prominent list filter title and quiet circular icon buttons for refresh and the menu.
3. Task rows replace Unicode checkbox glyphs with custom rounded-square checkboxes that animate smoothly between open, done, and cancelled states.
4. Task rows with a non-empty description show a subtle decorative note indicator on the trailing edge.
5. Group headings use a calm color hierarchy that distinguishes Earlier and Today without loud yellow accents across every heading.
6. The task sheet gains a drag grabber, smooth open motion, lower-chrome fields, and a two-column grid of date presets.
7. The task sheet separates status and Trash buttons from a sticky footer with Close and Save.
8. The menu groups views, a side-by-side language toggle, session details, sign-out, and close into clear sections.
9. Light and dark palettes adopt neutral graphite dark surfaces and warm off-white light surfaces, with matching `theme-color` metadata and WCAG AA contrast.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `phone-page`: updates `The page shows All tasks first and changes tasks with a tap` to move the quick-add bar to the bottom and show a note indicator on rows with a description.
- `phone-page`: updates `The page keeps its sheets above the keyboard` to keep the bottom quick-add bar above the keyboard as well.

## Impact

| File | Change |
| --- | --- |
| `web/index.html` | Move the add form into the bottom dock, add media-aware `theme-color` tags, add clean SVG icons, and structure sheet and menu containers. |
| `web/app.css` | New WCAG AA light and dark palettes, translucent header and bottom dock, pure CSS checkboxes, note indicator mark, inset hairlines, two-column presets, and grouped menu styling. |
| `web/app.js` | Set checkbox status via `data-status`, add `data-group` to group headings, render the decorative note indicator, and toggle `has-add` on `#app` and `above-dock` on `#toast`. |
| `web/manifest.webmanifest` | Align `background_color` and `theme_color` with the dark graphite palette. |
| `src/online/tests.rs` | Raise the non-PNG page file size budget from 72 KiB to 96 KiB. |
| `web/app.test.mjs`, `web/browser-check.mjs` | Verify the note indicator, checkbox status attribute, dock clearance classes, bottom dock keyboard lift, and light and dark screenshots. |
| `docs/online.md` | Update phone page control placement, menu layout, and sheet footer descriptions. |

Compatibility effects:

1. No API endpoints, request schemas, database tables, sync file format, CLI flags, or MCP tools change.
2. No migration is needed.
3. The server serves updated page files, which changes the service worker page version so paired phones refresh automatically when idle.
4. All existing catalog strings in `src/i18n.rs` remain sufficient without adding new translation keys.
