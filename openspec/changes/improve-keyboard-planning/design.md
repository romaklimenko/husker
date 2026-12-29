## Context

Use two temporary screens for the calendar and command search. Read from source, task navigation and the editor already own separate actions and the editor list picker keeps its draft.

## Goals / Non-Goals

Reduce field traversal and allow several tasks to share one change. Keep date entry local to the terminal. Persistent modes, natural language parsing, recurring tasks, bulk deletion, schema changes and remote APIs are out of scope.

## Decisions

1. Keep the calendar expression separate from the highlighted date. Parse against the local day. Store a concrete date on confirmation. Direct calendar movement uses the highlighted day. An invalid expression blocks Apply.
2. Keep the editor and its text buffers intact while a picker is open. An accepted date replaces one buffer in one undo step. Saving on picker exit would also commit unrelated edits.
3. Save task IDs and versions for marks and open pickers. Use one immediate SQLite transaction for a set of edits. Return the inverse edits with the new versions for one undo. Separate commits would permit partial updates.
4. Repeat a resolved date or list ID. Replaying keys could recalculate the date or select a different list.
5. Use the existing grouped rows for folding. A collapsed heading takes one navigation stop. It has no task actions. Keep the palette on the same action dispatch path as key presses.
6. Extend the existing binding table. If a custom binding uses a proposed default in the same mode, keep the custom binding. Explicit conflicts still fail validation.

## Risks / Trade-offs

- A saved shortcut could shadow an existing custom key. Test old profiles with a custom All tasks key.
- Refresh or sync could replace the task at a row. Check every captured version inside the transaction, including no-ops.
- A weekday prefix can also be a preset. Show the tentative date immediately and accept a longer weekday name before confirmation.
- Small terminals can hide hints. Keep selection, input and validation visible at compact widths.
