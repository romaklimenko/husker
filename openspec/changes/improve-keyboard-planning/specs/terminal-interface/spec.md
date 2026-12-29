## ADDED Requirements

### Requirement: Plan from a calendar

Husker SHALL preview a local planned date in a Monday-first calendar opened from a task in All tasks, a list or History, or from any task editor field.

Start on the existing date or today if unset. For a marked selection, use the cursor task if marked. Otherwise use the first visible marked task.
If the day changes between preview and Enter and the result differs, show the new date and require another Enter. Show the exact day and its distance from today. Accept these keys in the calendar. Calendar input takes precedence over custom global shortcuts.
A single `t` or `w` previews its preset. Typing the rest of a weekday replaces that preview. The sequence `t h` previews yesterday until `u` completes `thu`.

| Input | Result |
| --- | --- |
| Left or `h`, Right or `l` | One day earlier or later |
| Up or `k`, Down or `j` | One week earlier or later |
| `t`, `T`, `w`, `x` | Today, tomorrow, the next strictly future Monday, no date |
| `+N`, `+Nw` | N days or weeks from today, with N a nonnegative decimal integer |
| `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun` | Next strictly future occurrence of that weekday |
| Exact or compact editor date | Same calendar date as in Planned date |
| Backspace | Correct input |
| Esc | Cancel without a change |
| Enter | Apply the preview if valid |

Invalid input, including dates outside years 0001 through 9999, must stay visible and prevent Apply. A task action updates only the date. A draft action replaces only Planned date, as one undoable edit, and returns to the original field.

#### Scenario: Jump beyond next Monday

- **WHEN** today is 2026-12-29 and the user presses `p w j Enter` on a task
- **THEN** the task is planned for Monday 2027-01-11

#### Scenario: Preview an offset across New Year

- **WHEN** today is 2026-12-29 and the user types `+3` in the calendar
- **THEN** the calendar previews 2027-01-01 before any write

### Requirement: Show date feedback

Husker SHALL show relative time beside dated task groups and a live preview or validation hint in the editor's Planned date field.

#### Scenario: Correct an invalid date

- **WHEN** the user types `0230` in Planned date
- **THEN** the editor flags the date before Save and keeps the text available for correction

### Requirement: Jump to a task field

Husker SHALL support direct Title editing, a new task with the selected task's list and date, and an editor shortcut that opens the list picker from any field.

Title editing is available for tasks outside Trash. Creating a related task is available in All tasks and list views. The new draft has empty Title and Description. A picker opened in the editor preserves unrelated fields, cursor and selection.

#### Scenario: Pick a list from Description

- **WHEN** the user presses Ctrl+L while editing Description and chooses Work
- **THEN** focus returns to Description and the draft shows Work without saving

### Requirement: Mark tasks for one change

Husker SHALL toggle marks on individual tasks in All tasks, list views and History and show the mark count.

Date presets, the calendar, move and completion act on the marked tasks only. Completion sets Done and leaves already done tasks alone. Esc clears marks before leaving the view. A successful operation clears marks. An unsuccessful write must never substitute the cursor row. Other single-task edits are unavailable while marks remain.
If refresh or a language change hides any marked task, the entire edit fails. No marked task changes until the selection is visible again or the user clears the marks and selects again.

#### Scenario: Schedule two tasks

- **WHEN** the user presses `v j v T` on two adjacent tasks
- **THEN** both tasks move to tomorrow and one `u` restores both previous dates

### Requirement: Repeat a planned date or list choice

Husker SHALL remember the last successful date or destination change in the running process and let the user apply it to a new selection outside Trash.

Remember the resolved date, including no date, or the destination list ID. A missing destination fails without a write. Undo and unrelated actions do not replace the remembered choice.
When a save changes both the date and the list, remember the date. A new task with no explicit change to either field leaves the previous choice intact.

#### Scenario: Repeat a calendar date

- **WHEN** the user sets a date with the calendar, selects another task and presses `.`
- **THEN** the second task gets the same date and can be undone separately

### Requirement: Fold a group

Husker SHALL let the user collapse a task group outside Trash to one selectable heading with a count and expand it again.

A collapsed heading hides its tasks and cannot receive task writes. Changing views or filtering resets folds.
A collapsed heading replaces its task rows for stepping and paging. The last open task jump and the selection after closing a task skip collapsed groups when an open task is visible.
Enter or the fold shortcut expands a collapsed group. A task change or undo expands a collapsed destination if the affected task matches the filter.

#### Scenario: Skip a group

- **WHEN** Today has three tasks, Tomorrow has one, and the user presses `z` on the second task today
- **THEN** Today shows one collapsed heading and Down reaches the task under Tomorrow

### Requirement: Search task commands

Husker SHALL offer a searchable command palette from task navigation with localized names and current shortcuts.

Typing filters commands. Up and Down select a result. Enter invokes that action under the same restrictions as its shortcut. Esc cancels. An empty result cannot run an action. A change to the selected task identity or version while the palette is open prevents execution.
Search matches the localized label and the action name. Configured global keys cannot intercept typing, Backspace, arrows, Enter or Esc in the palette.

#### Scenario: Find planning

- **WHEN** the user types `:plan` in All tasks and chooses the calendar command
- **THEN** the calendar opens for the selected task

## RENAMED Requirements

- FROM: `### Requirement: Accept compact dates only in the task editor`
- TO: `### Requirement: Accept compact dates in the editor and calendar`

## MODIFIED Requirements

### Requirement: Planning headings are separate from selection

Husker SHALL render open-task date headings and finished-task section headings independently from task rows.
Selecting the first task in a group does not highlight the heading or draw a selection marker on it.
Keyboard movement skips expanded headings. The requirement Fold a group defines the selectable row of a collapsed group. Mouse clicks on a heading do nothing.
Scrolling and mouse hit testing use the same rendered heading and task rows.

#### Scenario: Select the first task in a group

- **WHEN** Today contains one task and that task is selected
- **THEN** the task row receives selection styling and the Today heading keeps its heading styling

#### Scenario: Skip a group heading

- **WHEN** selection moves from the last task in Today to the first task in Tomorrow
- **THEN** the Tomorrow heading is never selected
- **AND** clicking the Tomorrow heading does not change selection

#### Scenario: Keep a finished section heading inert

- **WHEN** the first task under Done today is selected
- **THEN** only the task receives selection styling
- **AND** clicking Done today does not change selection

### Requirement: Show actual dates on task headings

Husker SHALL show one heading per exact due date for open tasks classified as Soon or Next in ordinary task views.
These headings use the calendar-label format from profiles-localization and replace the visible Soon and Next headings.
Today and Tomorrow headings include their actual due dates alongside their localized labels.
Done today and Cancelled today headings include the actual local status date alongside their localized labels.
History's Today and Yesterday headings include their actual recorded status dates alongside their localized labels.
Other known History dates retain calendar-date headings.
Earlier, Sometime, older aggregate Done and Cancelled, and Unknown date remain aggregate or unknown headings without an invented single date.
Every heading in an ordinary task view and in History shows the number of matching task rows in parentheses. Examples include `Today - 2026-11-09 Mon W46 (3)` or `Sometime (1)`.
The count covers the rows under that heading in the current results, so it follows the active filter and includes a held row under the heading it keeps.
Trash has no headings and shows no counts.
Headings do not change sorting, due-filter meanings, manual-reorder eligibility, or stored task data.
Expanded headings remain unselectable, unhighlighted, and inert to mouse clicks.
Collapsed headings retain the count and follow the requirement Fold a group.
Exact dates more than one day from today show the localized distance after the count, for example `2026-11-10 Tue W46 (2) · in 2 days` on November 8.

#### Scenario: Split both future buckets by date

- **WHEN** today is `2026-11-08` and open tasks are due on November 10, 15, and 16
- **THEN** the tasks appear under three exact-date headings in that order
- **AND** no Soon or Next heading is displayed while their due-filter buckets remain unchanged

#### Scenario: Add dates to relative labels

- **WHEN** today is `2026-11-08` and the English interface shows Tomorrow and Done today
- **THEN** their headings include `2026-11-09 Mon W46` and `2026-11-08 Sun W45` respectively
- **AND** Done today uses the status date regardless of the task's due date

#### Scenario: Date relative History headings

- **WHEN** today is `2026-11-08` and History includes tasks with status dates November 8 and 7
- **THEN** Today includes the November 8 calendar label and Yesterday includes the November 7 calendar label

#### Scenario: Preserve aggregate headings

- **WHEN** Earlier contains tasks due on different past dates and Done contains older completions
- **THEN** neither aggregate heading claims one date for all of its tasks

#### Scenario: Count the rows under each heading

- **WHEN** today is `2026-11-08`, two open tasks are due today, three are due tomorrow, and one task was completed today
- **THEN** the headings read `Today - 2026-11-08 Sun W45 (2)`, `Tomorrow - 2026-11-09 Mon W46 (3)`, and `Done today - 2026-11-08 Sun W45 (1)`
- **AND** marking one of the tomorrow tasks done keeps `(3)` on Tomorrow while its row is held, and the next view change shows `(2)` there and `(2)` on Done today

### Requirement: Accept compact dates in the editor and calendar

Husker SHALL accept strict `YYYY-MM-DD` and ASCII digit forms `YYYYMMDD`, `YYMMDD`, and `MMDD` in the task editor's Planned date field and the terminal calendar.
The requirement Plan from a calendar defines additional calendar input and its empty input and validation behavior. The following field rules apply to Planned date.
Parsing trims surrounding whitespace. Empty trimmed input means no due date.
Eight digits contain the full year, month, and day. Six digits use year 2000 plus the two-digit year.
Four digits use the month and day in the injected current local year at normalization or Save, without guessing a future occurrence.
Keyboard and mouse normalization use the local day of that action. A previously normalized explicit year stays fixed across New Year.
Every form must identify a real calendar date. Other lengths, non-ASCII digits, malformed ISO dates, and impossible dates are invalid.
The English error is `Invalid date '{value}'. Use YYYY-MM-DD, YYYYMMDD, YYMMDD, or MMDD.` A Danish equivalent is provided.
CLI, MCP, and query date inputs remain strict `YYYY-MM-DD` and reject compact forms.
No typing mask inserts characters or normalizes partially entered dates.

#### Scenario: Parse the supported forms

- **WHEN** the current local date is `2026-11-08`
- **THEN** `2026-11-09`, `20261109`, `261109`, and `1109` each resolve to `2026-11-09`
- **AND** `991109` resolves to `2099-11-09` and `0101` resolves to `2026-01-01`

#### Scenario: Validate leap dates

- **WHEN** `0229` is parsed in local year 2028 or 2026
- **THEN** it resolves to `2028-02-29` in 2028 and fails in 2026

#### Scenario: Keep external date syntax strict

- **WHEN** compact `20261109` is supplied as a CLI or MCP due date or a query due-date value
- **THEN** the existing strict parser rejects it without writing task data

### Requirement: Undo the last task action

Husker SHALL provide a configurable `undo` action, bound to `u` by default, in ordinary task navigation and History, that reverses the most recent recorded task action of the running process.
Recorded actions are done and cancelled toggles, reopen, Trash, restore, a date change, a manual reorder, a move to another list, and an editor save.
A repeated action and a change to marked tasks each create a single entry when they change data. The requirement Apply versioned task edits together defines the version checks for a selection.
A new recorded action replaces the previous entry. Undo consumes the entry. There is no redo and no second level.
For a single task, undo targets the task by ID and requires the task's current version to equal the version produced by the recorded action.
A different version shows the error `Task {id} changed since the last action. Nothing was undone.` and discards the entry.
A status undo restores the previous status with its previous status-change date and timestamp through the status-restore mutation.
A due undo restores the previous date. A Trash or restore undo restores the previous Trash state.
A move undo restores the previous list. A reorder undo swaps the two tasks again and requires both of their versions to be current.
An editor-save undo restores the previous title, description, planned date, and list of an existing task. Undoing the creation of a task moves the new task to Trash.
After a successful undo the task remains selected if visible, the message shows Undone, and any hold on that task ends. Without an entry the message shows Nothing to undo.
A successful list deletion, Delete forever, or Empty Trash discards the entry. Permanent deletion is not recorded, because a deleted task cannot be restored.
List creation, renaming, reordering, language changes, and filter changes are not recorded and leave the entry in place.

#### Scenario: Undo a cleared date

- **WHEN** a task planned for `2026-11-10` receives `x` and then `u`
- **THEN** its planned date is `2026-11-10` again and the message shows Undone

#### Scenario: Undo a reopen with the original closure time

- **WHEN** a task completed on `2026-11-01` is reopened from History and the user presses `u`
- **THEN** the task is done with `status_changed_on` `2026-11-01` and its original timestamp

#### Scenario: Refuse undo after an external change

- **WHEN** the user completes task 4, another connection edits task 4, and the user presses `u`
- **THEN** task 4 keeps the external edit and the message names task 4 as changed

#### Scenario: Nothing to undo

- **WHEN** the user presses `u` before any recorded action
- **THEN** no task changes and the message shows Nothing to undo

#### Scenario: Undo an edit and a creation

- **WHEN** the user changes a task's title from `Buy milk` to `Buy bread`, saves, and presses `u`
- **THEN** the stored title is `Buy milk` again with the other fields unchanged
- **AND** creating a task with `n` and pressing `u` moves that new task to Trash

#### Scenario: Nothing to undo after a permanent deletion

- **WHEN** the user moves task 4 to Trash, opens Trash, deletes task 9 forever, returns to All tasks, and presses `u`
- **THEN** task 4 stays in Trash and the message shows Nothing to undo
