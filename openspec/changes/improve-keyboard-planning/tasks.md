## 1. Actions and data

- [x] 1.1 Test new bindings, existing overrides and opt-in Cyrillic navigation in src/config.rs.
- [x] 1.2 Test date parsing, offsets, calendar movement and boundaries in src/editor_date.rs.
- [x] 1.3 Test atomic edits, rollback and undo in src/store.rs.

## 2. Terminal

- [x] 2.1 Add date and list shortcuts, Title editing and related drafts in src/ui.rs. Test calendar input, validation, draft preservation and relative dates.
- [x] 2.2 Add marks and repeat in src/ui.rs. Test targeting, multi-task writes and undo.
- [x] 2.3 Add folding and command search in src/ui.rs. Test navigation, localization and restricted actions.
- [x] 2.4 Verify hints and Help in both languages in src/i18n.rs and src/ui.rs.

## 3. Documentation and verification

- [x] 3.1 Update README.md and docs/usage.md. Review the guide and specs against the implementation.
- [x] 3.2 Run formatting, Clippy, cargo test and strict OpenSpec validation. Exercise the CLI and TUI in temporary profiles.
- [x] 3.3 Delegate review, fix findings and rerun affected checks.
- [x] 3.4 Set the Husker version to 0.27.0 in Cargo.toml and Cargo.lock. Check that dependency versions stay the same.
- [x] 3.5 Verify the installed release with a temporary profile and record the results in docs/development.md.
