## Why

Open a calendar or choose a list directly while writing a task. Scheduling a task three days from today currently requires calendar arithmetic and a trip through the editor.

## What Changes

1. Preview relative dates in a keyboard calendar and show the distance to planned dates.
2. Jump to Title or a picker, or start a new task with the selected list and date.
3. Mark tasks to plan, move or complete together. Undo the whole change or repeat a date or destination.
4. Fold task groups and search available commands by name.
5. Offer Russian keyboard aliases through the existing shortcut settings.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

1. `terminal-interface` adds keyboard actions and draft pickers.
2. `profiles-localization` adds configurable shortcuts and localized hints.
3. `task-storage` applies a set of versioned changes together.

## Impact

1. The terminal, configuration and SQLite write paths change. Existing profiles need no migration.
2. CLI date syntax, sync format, MCP and the phone page stay unchanged.
3. The README and terminal guide describe the new keys.
4. Cargo.toml and Cargo.lock identify version 0.27.0. The development guide records the release checks.
