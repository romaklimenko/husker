# Terminal interface

## Purpose

Define keyboard and mouse navigation, task editing, copying, list management, and display behavior for terminal users.
Planning and search owns filtering and date groups. Profiles and localization owns language and shortcut settings.

## Requirements

### Requirement: Use keyboard actions

Husker SHALL provide the following default shortcuts in task navigation, History, and Trash and resolve configurable action shortcuts through the selected configuration.

| Key | Action |
| --- | --- |
| Up or `k` | Select the previous task |
| Down or `j` | Select the next task |
| Left, Home, or `g` | Select the first visible task, skipping the rows under Earlier |
| Right, End, or `G` | Select the last visible task. In All tasks and list views, skip done and cancelled tasks while any task is open |
| PageUp or PageDown | Move the selection one displayed page up or down |
| `l` | Open the list picker |
| `h` | Open History from ordinary task navigation, or return from History |
| `t` | Set the selected task due today |
| `T` | Set the selected task due tomorrow |
| `w` | Set the selected task due next week on Monday |
| `x` | Clear the selected task's due date |
| `m` | Move the selected task to another list |
| `u` | Undo the last recorded task action |
| `/` | Edit the task filter |
| Enter | Edit the selected task |
| Esc | Clear an active filter, or return from a scoped task view to All tasks |
| `n` | Create a task from All tasks or a list view |
| `r` | Refresh database contents in All tasks and list views, restore the selected task in Trash, or reopen it in History |
| Space | Toggle the selected task between open and done |
| `c` | Toggle the selected task between open and cancelled |
| `d` or Delete | Move a task to Trash. In Trash, start deleting the selected task forever |
| `D` | Start emptying Trash while Trash is open |
| Alt+Up or `K` | Move an open task before its eligible neighbor |
| Alt+Down or `J` | Move an open task after its eligible neighbor |
| F1 or `?` | Show help with the effective shortcuts |
| F2 | Toggle mouse capture |
| F3 | Choose and save the interface language |
| F4 | Show the selected task's plain text for copying |
| F5 | Refresh database contents on every screen |
| `q` or Ctrl+C | Quit |

The list picker types printable characters into its filter, as the requirement Filter list pickers by typing defines. It uses these default shortcuts.

| Key | Action in the list picker |
| --- | --- |
| Up or Down | Select the previous or next picker entry |
| Left or Home | Select the first picker entry |
| Right or End | Select the last picker entry |
| PageUp or PageDown | Move the selection one displayed page up or down |
| Enter | Choose the selected entry |
| Esc | Clear the picker filter, or cancel the picker when the filter is empty |
| Ctrl+N | Create a list |
| Ctrl+R | Rename the selected ordinary list |
| Ctrl+D or Delete | Start deleting the selected list, or start emptying Trash when the Trash entry is selected |
| Alt+Up or Alt+Down | Move the selected list up or down |
| F1 | Show help |
| F2, F3, or F5 | Toggle mouse capture, choose the language, or refresh |
| Ctrl+C | Quit |

Keyboard Up/Down wrap, First/Last jump, and PageUp/PageDown page according to the selection requirement below.
Ctrl+C quits only in task navigation, History, Trash, and the list picker. Text inputs keep Ctrl+C for Copy selection.
Actions that require a selected task do nothing when no task is selected.
Creating, renaming, moving, or deleting a list requires the picker. All tasks and Trash cannot be renamed, moved, or deleted.
The default ordinary list cannot move or be deleted. Other list moves follow the pinned boundaries defined by task storage.
Task creation, editing, completion, cancellation, moving to Trash, task reordering, moving to another list, and undo are unavailable in Trash.
Restore and Delete forever are available only in Trash. Empty Trash is available in Trash and from the Trash entry of the list picker.
The requirements Delete a Trash task forever and Empty Trash after confirmation define both confirmations.
Task actions do not affect background tasks while the picker is open.
Due-date presets are unavailable in Trash and use the navigation and editor contracts below.
The `profiles-localization` spec owns configuration syntax and binding validation. The optional `all_tasks` action and legacy `planned` alias follow that spec's compatibility rules.
The `all_tasks` action has no default shortcut. Back and the All tasks picker entry provide normal root navigation.
History is unavailable from Trash and the picker.
History supports opening, filtering, copying, due-date presets, status changes, moving tasks to Trash, moving tasks to another list, undo, reopening, help, refreshing, and navigation.
New-task creation and manual reordering are unavailable in History.

#### Scenario: Rebind an action

- **WHEN** configuration binds `quit` to `Ctrl+Q`
- **THEN** Ctrl+Q exits from task navigation or the list picker
- **AND** the help view displays Ctrl+Q as the effective quit shortcut

#### Scenario: Ignore an unavailable action

- **WHEN** a user presses Space while Trash is open
- **THEN** the deleted task keeps its stored status

#### Scenario: Use All tasks while the picker is open

- **WHEN** the picker is open over Work and the user chooses All tasks
- **THEN** the picker closes and All tasks returns with its saved task state

#### Scenario: Quit with Ctrl+C

- **WHEN** a user presses Ctrl+C in task navigation with default bindings
- **THEN** Husker quits and restores the terminal
- **AND** Ctrl+C in a Title field still copies the selection

#### Scenario: Reorder with Shift letters

- **WHEN** two open undated tasks are listed and the user presses `J` on the first
- **THEN** the tasks swap positions as Alt+Down would

#### Scenario: Refresh with r

- **WHEN** All tasks is open with default bindings and the user presses `r`
- **THEN** Husker refreshes database contents exactly as F5 does

#### Scenario: Keep r for Restore and Reopen

- **WHEN** Trash is open and the user presses `r` on a deleted task
- **THEN** the task leaves Trash and no refresh message appears
- **AND** `r` in History reopens the selected task

### Requirement: Edit task fields

Husker SHALL provide a task editor with these fields in this order and save all valid changes together when the user invokes Save.
Default Save shortcuts are Ctrl+S and Ctrl+Enter. Esc and Ctrl+G invoke Discard with the confirmation rules defined below.

| Field | Input |
| --- | --- |
| Title | A nonempty task title |
| List | A read-only selector for an existing ordinary list ID, displayed by its current name |
| Planned date | `YYYY-MM-DD`, `YYYYMMDD`, `YYMMDD`, `MMDD`, or empty for no date |
| Description | Plain text with multiple lines |

Tab selects the next field in this order and wraps from Description to Title. Shift+Tab selects the previous field and wraps from Title to Description.
Enter inserts a newline in Description, opens the picker when List is focused, and invokes Save when Title or Planned date is focused.
Opening an existing task focuses Description. Creating a task focuses Title.
Ordinary text input does not invoke task-navigation writes.
The Planned date field also accepts the preset actions defined below as draft edits. Title and Description retain those characters as ordinary text. List uses its selector controls.
Title, Description, and Planned date text editing follows the field navigation, selection, and history requirements below.
List changes use the picker and its choice history. Saving resolves the selected list by ID, never by name.
Field labels and hints use the selected language.
Validation follows the `task-storage` spec. Invalid input leaves the editor open with its entered text and an error message.
A failed write does not show a saved message.
A successful save shows Created for a new task and Saved for an existing task.

#### Scenario: Save a description and due date

- **WHEN** a user opens a task, enters two description lines, sets its due date to `2026-11-09`, and presses Ctrl+S
- **THEN** both changes persist together
- **AND** Husker returns to navigation and shows the task in the applicable planned group

#### Scenario: Keep invalid input for correction

- **WHEN** a user enters `2026-02-30` as a due date and presses Ctrl+Enter
- **THEN** Husker displays an invalid-date message and keeps the editor open
- **AND** the stored task remains unchanged

#### Scenario: Discard confirmed edits

- **WHEN** a user changes a title, presses Esc or Ctrl+G, and confirms Yes in the discard prompt
- **THEN** Husker returns to navigation without changing the stored task

#### Scenario: Capture a task with Enter

- **WHEN** a user presses `n`, types `Buy milk`, and presses Enter while Title is focused
- **THEN** Husker creates `Buy milk`, returns to navigation, and shows Created

#### Scenario: Keep Enter as a newline in Description

- **WHEN** Description is focused and the user presses Enter
- **THEN** the draft gains a line break and no save occurs

#### Scenario: Plan a new task with two Tabs

- **WHEN** a user presses `n`, types `Pay rent`, presses Tab twice, presses `t`, and presses Enter
- **THEN** Husker creates `Pay rent` planned for today in the list shown in List
- **AND** the first Tab focused List and the second focused Planned date

#### Scenario: Wrap field focus

- **WHEN** Description is focused and the user presses Tab
- **THEN** Title is focused
- **AND** pressing Shift+Tab focuses Description again

### Requirement: Create tasks and lists

Husker SHALL create tasks and lists through input forms without requiring the user to leave the terminal interface.

The new-task action opens the editor with an empty title, description, and due date. New-task actions are unavailable in History and Trash.
A list-scoped task view supplies its list. All tasks supplies the list defined by the requirement Suggest a list for a new task.
Saving an empty or invalid title leaves the editor open. Discarding a new task creates no stored task.
The new-list action defaults to `n` and `N` in the picker. The rename-list action defaults to `r` and `R` there.
A valid new list appears after existing ordinary lists and before Trash in the picker.
Renaming a list preserves its position. A successful create or rename returns to the picker with the saved list selected by ID.
Canceling the list-name form returns to the picker with its prior selected entry and scroll position.
Creating or renaming a list does not change the task view beneath the picker.
The list-name form footer shows the configured Apply and Back keys and the list-name hint.

#### Scenario: Capture a task in a list

- **WHEN** a user chooses Private, presses `n`, enters `Buy milk`, and presses Ctrl+S
- **THEN** Husker creates `Buy milk` in Private
- **AND** the task has no due date

#### Scenario: Create and rename a list

- **WHEN** a user presses `n` or `N` in the picker, enters `Errands`, and saves
- **THEN** the picker reappears with Errands immediately before Trash and selected
- **AND** pressing `r` or `R`, entering `Shopping`, and saving returns to the picker with that same list selected in the same position

#### Scenario: Cancel a list-name form

- **WHEN** a user opens a list-name form from a scrolled picker and presses Esc
- **THEN** the picker returns to its previous selected entry and scroll position without changing a list

### Requirement: Apply task actions

Husker SHALL persist a task action before reporting success and refresh visible tasks after the write.

Done toggles `done` to `open` and changes any other status to `done`.
Cancel toggles `cancelled` to `open` and changes any other status to `cancelled`.
The task-storage spec owns status dates and the fields preserved by Trash and restore.
After an open task becomes done or cancelled, selection moves to the next remaining open task in the previous result order.
If no next open task remains, selection moves to the previous open task.
If no open task remains, selection follows the changed task when visible, or clamps the prior index.
Other actions that remove a task from the results clamp the prior selection index.
An empty result has no selected task.
A task closed from an ordinary task view keeps its row according to the hold requirement.
Each successful action in this requirement records an undo entry and shows a localized result: Marked done, Marked cancelled, Reopened, Moved to Trash, Restored, or Updated for a reorder.
Delete forever and Empty Trash follow their own requirements below. They record no undo entry.

#### Scenario: Complete a planned task

- **WHEN** a user selects an open task and presses Space with default shortcuts
- **THEN** its stored status becomes `done` and its status-change date becomes today
- **AND** the task appears in Done today for the rest of the local day after the view changes
- **AND** selection moves to a nearby open task when one remains

#### Scenario: Complete a task under an open-only filter

- **WHEN** a user completes a task while the active filter is `s:open`
- **THEN** the task leaves the results and the next open row is selected, or the previous open row when no next row remains

#### Scenario: Cancel an undated task

- **WHEN** a user cancels an open task in Sometime
- **THEN** the task moves to Cancelled today with its due date still empty after the view changes
- **AND** selection moves to a nearby open task when one remains

#### Scenario: Report the action

- **WHEN** a user presses `d` on an open task and then opens Trash and presses `r`
- **THEN** the messages show Moved to Trash and then Restored

### Requirement: Filter tasks interactively

Husker SHALL apply the task filter to the current task view while the user types it.

The filter action opens a single-line input above the task rows.
Each edit that leaves valid filter text applies that text to the task rows at once and selects the start item of the matching tasks.
The requirement Select the start item when no task is known defines the start item.
While the text is not valid, the task rows keep the results of the last valid text and the input border is red.
Enter keeps valid filter text, returns to navigation, and selects the start item of the matching tasks. Enter on text that is not valid shows the filter error and keeps the input open.
Esc closes the input and restores the filter, results, held rows, selected task, and scroll position from before the input opened. When a refresh leaves a deleted list while the input is open, Esc restores the All tasks filter instead.
While the input is open, the footer shows the configured Apply, Back, and Copy selection keys and the filter syntax hint.
An empty filter removes text restrictions while preserving any list scope and the default status rules.
Back in navigation with a nonempty applied filter clears that filter, keeps the current view, and keeps the selected task when it is still visible. Otherwise it selects the start item. It does not leave the view.
A list-scoped view combines its list scope with the filter.
History combines its retained list scope and closed-task restriction with the filter.
An empty History filter includes completed and cancelled tasks from every date.
An explicit `s:done` or `s:cancelled` narrows History. `s:open` matches nothing there, and `s:all` does not add open tasks.
Due filters always test stored due dates, including in finished sections and History.
The `planning-search` spec defines accepted syntax.

#### Scenario: Combine list and text filters

- **WHEN** a user applies `l:private milk #shopping` in the All tasks
- **THEN** Husker shows only matching tasks according to the `planning-search` spec

#### Scenario: Narrow results while typing

- **WHEN** All tasks holds `Buy milk` and `Call mom`, and the user presses `/` and types `mi`
- **THEN** only `Buy milk` is listed before the user presses Enter

#### Scenario: Correct an invalid filter

- **WHEN** a user types `"milk`, with an unterminated quoted value, and presses Enter
- **THEN** Husker displays a filter error and keeps the entered filter available for editing
- **AND** all tasks remain listed, because the empty text was the last valid filter text

#### Scenario: Discard a typed filter

- **WHEN** Work is filtered by `milk`, the user presses `/`, replaces the text with `mom`, and presses Esc
- **THEN** Work is filtered by `milk` again with its earlier results and selected task

#### Scenario: Filter History without adding open tasks

- **WHEN** a user applies `s:all milk` in Work's History
- **THEN** results contain only Work's non-Trash done or cancelled tasks matching `milk`, regardless of completion date

#### Scenario: Clear a filter with Back

- **WHEN** Work is filtered by `milk` with task 4 selected and the user presses Esc
- **THEN** Work shows all its tasks with task 4 selected and the filter box is gone
- **AND** a second Esc returns to All tasks

### Requirement: Reorder comparable tasks

Husker SHALL reorder a selected task only within the ordering group defined by the `planning-search` spec.

Manual reordering is available only for open tasks outside History and Trash.
The default shortcuts are Alt+Up or `K` to move before the neighbor and Alt+Down or `J` to move after it.
Dated tasks can move only relative to other open tasks with the same exact due date.
Undated open tasks can move relative to other undated open tasks.
Moving a task does not change its due date, list, or status.
The operation uses adjacent matching rows in the current results. A held closed row is skipped when looking for the neighbor.
At the beginning or end of eligible rows, the move leaves the order unchanged.

#### Scenario: Keep dates unchanged

- **WHEN** the selected task is due `2026-11-09` and its preceding visible task is due `2026-11-08`
- **THEN** Alt+Up leaves the selected task's date and order unchanged

#### Scenario: Keep open and closed tasks separate

- **WHEN** a selected task is done or cancelled, including in History
- **THEN** Alt+Up leaves the selected task's position and status unchanged

### Requirement: Keep the display usable

Husker SHALL keep the selected row visible, handle terminal resizing, and show an explicit empty state when no lists or tasks match the current view.

Task navigation uses the available content width without a side description preview.
The interface shows its current view and active filter.
Action results and errors follow the requirement to expire action messages after five seconds.
Enter opens the task editor at Description. F4 opens plain task text for copying.
A small terminal receives a readable size message instead of causing a panic.

The footer lists hint entries in priority order and packs them into at most two lines at the current width, dropping entries that do not fit. Each entry shows the first configured key and a short label.
Task views list Open, Toggle done, Toggle cancelled, Trash, the four presets as one entry, Undo, Move task, Filter, Lists, New task, History, Back outside All tasks, Help, and Quit.
Trash lists Restore, Delete forever, Empty Trash, and Copy text instead of the task edits. History lists Reopen beside the task edits.
In the task-view section, Help also lists Delete forever with the `trash` keys and Empty Trash with the `empty_trash` keys.
In the list-picker section, Help also lists Empty Trash with the `delete_list` keys.
The list picker footer lists Type to filter, Open, Back, New list, Rename list, Delete list or Empty Trash, Reorder, Help, and Quit.
The editor list picker and move-task picker footers list Type to filter, Choose or Move, Back, and Help.
A footer entry in a list picker shows the first configured key that works there, so it never shows a printable character.
Help shows the available actions and effective shortcuts for the current configuration in sections: task views, list picker, task editor, text editing, filter and list-name forms, confirmations, and everywhere.
The section for the screen that opened Help appears first. Built-in text-editing keys appear with fixed labels.
Help shows every configured key of an action that works in the screens of its section. The list-picker section omits printable keys, and the everywhere section shows the `refresh` keys that work on every screen.
The task-view section lists Refresh with its keys that work in task navigation. Esc closes help without changing stored data.
The configured Up, Down, PageUp, PageDown, First, and Last actions and the mouse wheel scroll help. Mouse clicks in help do nothing.

#### Scenario: Use the full task area

- **WHEN** a user selects a task in a wide terminal
- **THEN** the task rows occupy the available navigation width and no description preview appears beside them

#### Scenario: Scroll through tasks

- **WHEN** a user moves selection below the last visible task
- **THEN** the task list scrolls so the selected task remains visible

#### Scenario: Show an empty filter result

- **WHEN** an applied filter matches no tasks
- **THEN** Husker shows an empty-result message and no task selection

#### Scenario: Show the most-used keys

- **WHEN** All tasks is open in an 80-column English terminal with default bindings
- **THEN** the footer shows `Enter`, `Space`, `c`, `d`, `t/T/w/x`, `u`, `/`, `l`, `n`, `m`, `h`, `?`, and `q` with their labels on two lines

#### Scenario: Show Trash keys

- **WHEN** Trash is open in an 80-column English terminal with default bindings
- **THEN** the footer shows `r Restore`, `d Delete forever`, `D Empty Trash`, and `F4 Copy`
- **AND** the footer does not show `Space Done` or `m Move`

#### Scenario: Open help from the picker

- **WHEN** a user presses F1 in the list picker
- **THEN** the list picker section appears first and the text-editing section lists Ctrl+A with Select the whole field

#### Scenario: Show picker keys that work while typing

- **WHEN** the list picker is open in an 80-column English terminal with default bindings
- **THEN** the footer shows `Ctrl+N New list`, `Ctrl+R Rename list`, `F1 Help`, and `Ctrl+C Quit`
- **AND** the footer shows no `n`, `r`, `?`, or `q` entry

### Requirement: Refresh dates and external changes

Husker SHALL check for external database commits at least once per second and provide a refresh action, F5 by default, in every screen.
In All tasks and list views, `r` also refreshes by default. The `profiles-localization` requirement Key conflict validation limits printable refresh keys to that task navigation.
In this requirement, F5 stands for any key of the refresh action.
The interface SHALL show a localized notice when another database connection changes data, unless a sync made the change.
A commit that increased the `commits` counter in the sync state is a sync commit. It refreshes the tasks without the notice.
The requirement `Sync in the background` defines the message a sync commit shows when it changed lists or tasks.
When the once-per-second check finds lists or tasks changed although the sync commits since the last check changed none, another connection also committed, and the notice appears.

Navigation results refresh automatically. Local date changes recalculate planned groups and default status visibility.
Refresh preserves selection by task or list ID where possible.
Refresh never replaces text being entered in an editor, filter, or list-name form.
An external update during editing shows a notice while preserving the draft and its originally read task version.
F5 acknowledges a notice that was already visible. A newly detected external update still produces a notice.
After leaving an input form, Husker refreshes stored tasks before drawing navigation results.
When the profile has sync settings, F5 also starts a sync.

#### Scenario: Observe a command-line change

- **WHEN** another Husker command adds a matching task while the interface is in navigation mode
- **THEN** the task appears within one refresh interval
- **AND** a notice identifies that another connection changed the database

#### Scenario: Refresh while editing

- **WHEN** another connection changes a task while the user edits its description and the user presses F5
- **THEN** the entered description and original version remain in the editor
- **AND** the interface shows the external-update notice

#### Scenario: Cross local midnight

- **WHEN** the local date advances to the next day
- **THEN** the next navigation refresh places yesterday's due open tasks in Earlier
- **AND** tasks completed yesterday leave the default results

#### Scenario: Notice a script that adds and syncs

- **WHEN** a script runs `husker add "Buy milk"` and `husker sync` within one second while the interface is in navigation mode
- **THEN** the task appears and the notice identifies that another connection changed the database

#### Scenario: Show a task from another device

- **WHEN** a sync adds a task from another device while the interface is in navigation mode
- **THEN** the task appears within one refresh interval with the message `Synced changes from another device.`
- **AND** no external-update notice appears

#### Scenario: Name the refresh keys that work

- **WHEN** another connection changes a task while All tasks is open with default bindings
- **THEN** the notice names `r / F5` as the refresh keys
- **AND** the same notice in the task editor names only F5

### Requirement: Restore the terminal

Husker SHALL restore cooked input and the main screen and disable mouse capture when the interface exits normally, returns an error, or unwinds after a panic.

Husker refuses to start the interface without an interactive terminal.
A failed database operation displays an error without reporting success or discarding editor text.

#### Scenario: Quit the interface

- **WHEN** a user invokes the quit action from navigation
- **THEN** Husker leaves the alternate screen, disables raw input and mouse capture, and returns control to the shell

#### Scenario: Reject redirected input

- **WHEN** Husker starts the interface with noninteractive standard input or output
- **THEN** Husker returns a nonzero exit status with an explanatory error

### Requirement: Localize visible interface text

Husker SHALL obtain terminal labels, field names, help text, action results, and application error messages from the selected English or Danish catalog.

Task text and list names remain unchanged. Date formatting, language selection, fallback behavior, and stable filter tokens follow the `profiles-localization` spec.

#### Scenario: Use Danish labels

- **WHEN** a user starts Husker with Danish selected and opens the task editor
- **THEN** the editor's labels and hints appear in Danish
- **AND** the task's existing title and description remain unchanged

### Requirement: Use mouse navigation

Husker SHALL enable mouse capture by default and let users select navigation rows, open rows, scroll, and focus editor fields with the mouse.

A left click selects a task or picker entry. A second click on the same row within 400 milliseconds opens it.
The mouse wheel moves selection through task rows or picker entries and scrolls help where applicable.
Clicking a text editor field focuses that field and positions its cursor. Clicking the task editor's List selector focuses List and opens its picker.
Mouse hit testing follows the actual visible rows after scrolling, including planning-group headings.
Clicks on headings or outside actionable content do not select another row.
While the picker is open, only its visible entry rows respond to selection and opening.
Clicks on the popup border or outside the popup do nothing. Wheel events outside the popup do nothing.
No mouse event passes through the popup to change or open a background task.
F2 toggles mouse capture so users can use terminal-native selection.

#### Scenario: Open a scrolled task

- **WHEN** the task list has scrolled and the user double-clicks a visible task row
- **THEN** Husker opens the task drawn on that row

#### Scenario: Select text with the terminal

- **WHEN** the user presses F2 to disable mouse capture
- **THEN** Husker stops handling mouse navigation and the terminal receives mouse selection gestures

#### Scenario: Choose a scrolled picker entry

- **WHEN** a user scrolls the picker and double-clicks a visible ordinary list
- **THEN** the picker closes and Husker shows the list drawn on that row

#### Scenario: Protect background tasks

- **WHEN** the picker is open and a user clicks or scrolls over a visible background task outside the popup
- **THEN** neither the task selection nor the picker selection changes and no task opens

### Requirement: Copy plain task text

Husker SHALL provide an F4 copy-text view from task navigation and the task editor.
The view displays the task title, a blank line, and description without borders or inserted wrapping characters.

The editor opens this view with its current draft text, including unsaved changes.
Mouse capture is disabled while the view is open so terminal-native selection can copy multiline text without border glyphs.
Arrow keys scroll vertically and horizontally without changing task data. PageUp and PageDown scroll vertically by one viewport.
Esc returns to the previous screen, preserves the editor draft when present, and restores the earlier mouse-capture setting.

#### Scenario: Copy multiline description text

- **WHEN** a task description contains `First line` and `Second line` separated by a newline and the user opens F4
- **THEN** the copy view contains both lines without a vertical border character at either line edge

#### Scenario: Preserve an unsaved draft

- **WHEN** a user opens F4 from an edited description and presses Esc
- **THEN** the editor returns with the same unsaved text and no database write occurs

### Requirement: Wrap descriptions without changing text

Husker SHALL display Description editor text with visual word wrapping at the available field width without inserting or removing stored characters.

Explicit newlines remain line breaks. Wrapping prefers whitespace boundaries.
A word wider than the field breaks across visual rows at grapheme boundaries.
Unicode display width determines how much text fits. A combining sequence is not split into separate editable characters by wrapping.
The cursor, vertical scrolling, mouse hit regions, and Up and Down movement use the same visual rows as the displayed text.
Up and Down move through visual rows and preserve the nearest available display column.
Resizing recalculates wrapping while preserving the text and cursor's position in that text.
The F4 copy view stays unwrapped and displays the original text.

#### Scenario: Wrap and save a long paragraph

- **WHEN** a description contains one paragraph longer than the field width and the user saves without adding newlines
- **THEN** the editor displays multiple visual rows and the stored description remains the original single paragraph

#### Scenario: Navigate a wrapped line

- **WHEN** a paragraph spans three visual rows and the cursor is on the first row
- **THEN** Down moves the cursor to the second visual row at the nearest available display column
- **AND** clicking the third visual row positions the cursor in the text drawn there

#### Scenario: Preserve Unicode text while resizing

- **WHEN** a description contains wide characters and combining sequences and the terminal becomes narrower
- **THEN** wrapping recalculates without changing the text or splitting a grapheme between visual rows
- **AND** the cursor remains aligned with its text position

### Requirement: Planning headings are separate from selection

Husker SHALL render open-task date headings and finished-task section headings independently from task rows.
Selecting the first task in a group does not highlight the heading or draw a selection marker on it.
Keyboard movement visits task rows only. Mouse clicks on a heading do nothing.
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

### Requirement: Reorder lists from the chooser

Husker SHALL let users move a selected nondefault ordinary list with Alt+Up and Alt+Down in the modal picker.
The move uses the atomic operation defined by task storage and retains selection by list ID.
All tasks remains the first picker entry. The default list remains first among ordinary lists. Trash remains last.
Unavailable moves leave the order and selection unchanged.
While the picker filter has text, Alt+Up and Alt+Down move nothing and show the message `Clear the filter to reorder lists.`

#### Scenario: Keep the order while filtering

- **WHEN** the picker filter is `wo` with Work selected and the user presses Alt+Up
- **THEN** the list order is unchanged and the message `Clear the filter to reorder lists.` appears

#### Scenario: Keep a moved list selected

- **WHEN** the picker shows All tasks, Inbox, Work, Home, Trash and the user selects Home and presses Alt+Up
- **THEN** the picker shows All tasks, Inbox, Home, Work, Trash with Home selected
- **AND** reopening the app keeps the ordinary lists in that order

#### Scenario: Keep fixed rows in place

- **WHEN** the user attempts to move All tasks, the default Inbox list, or Trash
- **THEN** no fixed row moves and no task data changes

### Requirement: Expire action messages after five seconds

Husker SHALL remove a transient action result or error five seconds after setting that message, on the next interface update.
Setting a new message starts a new five-second interval.
Navigation does not extend the interval. Expiration occurs while the user is idle and does not require a key or mouse event.
Removing a message does not alter task data, editor fields, selection, or the current view.
The external database update notice does not expire. It follows the existing refresh and acknowledgement rules.

#### Scenario: Clear a saved result after navigation

- **WHEN** a task save sets the message `Saved` and the user navigates to another list
- **THEN** the message disappears five seconds after the save, even if the user stops typing

#### Scenario: Give a new message its own interval

- **WHEN** an action sets a new message four seconds after the previous message
- **THEN** the new message remains eligible for display for five seconds after the new action

#### Scenario: Expire an editor error without losing text

- **WHEN** an invalid date produces an error in the task editor and five seconds pass
- **THEN** the error disappears and the editor retains every unsaved field

#### Scenario: Keep an external update notice

- **WHEN** another connection changes the database and the external update notice appears
- **THEN** the notice remains after five seconds and through navigation
- **AND** expiring a temporary error does not dismiss the external update notice

### Requirement: Show the existing task ID in the editor

Husker SHALL display the existing task's persistent ID compactly in the task editor heading.
The ID is visible without entering a field or opening the copy view.
The new-task editor has no task ID because no task has been saved.
The ID is a heading label and is not inserted into any task field or the F4 copy text.

#### Scenario: Identify a task while editing

- **WHEN** the user opens task 42
- **THEN** the editor heading includes `#42` while the title and description retain their stored text

#### Scenario: Create a task without a fabricated ID

- **WHEN** the user opens the new-task editor
- **THEN** the heading identifies a new task without displaying a task ID

### Requirement: Navigate and delete field text with standard keys

Husker SHALL support the following built-in editing keys in Title, Description, Planned date, the filter input, and list-name inputs.
The task editor's List selector does not accept text editing.
Configured actions take precedence when their effective shortcuts use the same key in the active input mode.

| Key | Result |
| --- | --- |
| Left or Right | Move one grapheme backward or forward. |
| Up or Down in Description | Move between wrapped visual rows at the nearest available display column. |
| Home or End | Move to the start or end of the current logical line. |
| Ctrl+Home or Ctrl+End | Move to the start or end of the field. |
| Ctrl+Left | Skip preceding whitespace, then move backward over one word or punctuation run. |
| Ctrl+Right | Move forward over the current run, then skip following whitespace. |
| Ctrl+Backspace or Ctrl+Delete | Delete to the boundary selected by Ctrl+Left or Ctrl+Right respectively. |

A logical line ends at an explicit newline, not a visual wrap.
Word runs contain Unicode letters, numbers, and underscores. Whitespace and punctuation or symbols form separate run categories.
Word movement and deletion preserve grapheme boundaries, including combining sequences and joined emoji.
Movement at a field boundary does not change text.

#### Scenario: Move over punctuation separately

- **WHEN** a field contains `alpha,beta` and the cursor is at its end
- **THEN** Ctrl+Left moves to the start of `beta` and a second Ctrl+Left moves before the comma

#### Scenario: Delete a Unicode word

- **WHEN** a field contains `Køb æbler` and its cursor is at the end
- **THEN** Ctrl+Backspace removes `æbler` and preserves `Køb `

#### Scenario: Distinguish field and line boundaries

- **WHEN** Description contains two explicit lines and the cursor is on the second line
- **THEN** Home moves to the second line's start and Ctrl+Home moves to the field's start

### Requirement: Select and replace text within one field

Husker SHALL support keyboard text selection within the active text input field without selecting another field.
Text inputs are Title, Description, Planned date, filter inputs, and list-name inputs. The List selector does not accept text selection or replacement.
Shift+Left and Shift+Right extend selection by grapheme. Shift+Up and Shift+Down extend selection through Description's visual rows.
Shift+Home and Shift+End extend selection to the current logical line's boundaries.
Ctrl+Shift+Left and Ctrl+Shift+Right extend selection using the word-movement rules.
Ctrl+Shift+Home and Ctrl+Shift+End extend selection to the field's boundaries. Ctrl+A selects the entire active field.
Selection uses the same source positions as cursor placement and wrapped text drawing.
The selected text is visibly highlighted. Typing, pasting, Backspace, or Delete replaces or removes the selected range.
Mouse clicks keep their existing cursor-placement behavior. Mouse selection is outside this requirement.
The copy-selection action copies a selected range as defined below. F4 remains available for copying plain task text through the terminal.

#### Scenario: Replace the selected title

- **WHEN** the Title field contains `Buy milk` and the user presses Ctrl+A and types `Read`
- **THEN** the Title field contains `Read` and no other field changes

#### Scenario: Select across a soft wrap

- **WHEN** a Description paragraph wraps across rows and the user extends selection with Shift+Down
- **THEN** the highlight follows the displayed text across those rows without inserting newlines

#### Scenario: Replace a selection with pasted text

- **WHEN** one word is selected in Description and a paste event contains `replacement text`
- **THEN** the selected word is replaced by `replacement text` in one edit

### Requirement: Undo and redo field edits

Husker SHALL provide Ctrl+Z to undo and Ctrl+Y or Ctrl+Shift+Z to redo text edits in the active input field.
Title, Description, Planned date, each filter input, and each list-name input keep separate text histories for their buffer lifetimes.
The List selector keeps a separate history of chosen list IDs and supports the same Undo and Redo keys.
History retains at most 100 undo snapshots per field. A new edit beyond that limit drops the oldest snapshot.
Each printable input event, paste event, or deletion is one undo step. Pure cursor or selection movement creates no undo step.
Undo and redo restore the text, cursor position, and selection anchor from the corresponding snapshot.
A new text edit after undo clears redo history. Undo or redo with no corresponding history does nothing.
Field changes and F4 copy-view round trips preserve the existing field histories.
Saving or discarding an input form ends that form's history. History is not stored in the database.

#### Scenario: Undo in the active field only

- **WHEN** the user edits Title, then Description, and presses Ctrl+Z in Description
- **THEN** only the latest Description edit is undone and the Title edit remains

#### Scenario: Undo and redo a selection replacement

- **WHEN** the user replaces selected text with a paste and presses Ctrl+Z
- **THEN** the previous text and selection return
- **AND** Ctrl+Y restores the pasted replacement and its cursor position

#### Scenario: Start a new edit after undo

- **WHEN** the user undoes an edit and then types different text
- **THEN** Ctrl+Y does not restore the abandoned edit

### Requirement: Confirm discarding changed task fields

Husker SHALL ask for confirmation when Discard would close a task editor whose text fields or selected list ID differ from their initial values.
The rule applies to existing tasks and unsaved new tasks. Cursor movement, selection, and a change fully undone back to the initial text and list ID do not make the editor changed.
An unchanged editor closes immediately when Discard is invoked.
The confirmation initially selects No, which returns to editing without losing text, cursor positions, selections, or histories.
Arrow keys, Tab, or Shift+Tab change the selected No or Yes choice. Enter applies that choice.
`y` discards immediately and `n` returns to editing immediately, in both languages.
The configured Discard action, including Esc and Ctrl+G by default, closes the prompt and returns to the unchanged draft.
Only an explicit Yes closes the changed editor and discards its draft.
Typing, pasting, and Save do not change or save the draft while the prompt is open.
Refresh remains available and preserves the draft, its initially read version, and the confirmation choice.
Filter and list-name forms keep their existing immediate cancellation behavior.

#### Scenario: Keep a changed task by default

- **WHEN** the user edits Description, presses Esc, and presses Enter without changing the confirmation choice
- **THEN** the editor returns with the complete draft and no database write

#### Scenario: Discard a new task explicitly

- **WHEN** the user enters a new title, invokes Discard, selects Yes, and presses Enter
- **THEN** the editor closes without creating a task

#### Scenario: Leave an unchanged editor immediately

- **WHEN** the user only moves the cursor or undoes all text changes and invokes Discard
- **THEN** the editor closes without a confirmation prompt

#### Scenario: Preserve a draft during an external change

- **WHEN** a discard prompt is open and another connection changes the same task before a refresh
- **THEN** the prompt and draft remain intact with the originally read task version
- **AND** choosing No returns to that draft without bypassing the later save's version check

#### Scenario: Answer with a letter

- **WHEN** the discard prompt is open and the user presses `n`, then invokes Discard again and presses `y`
- **THEN** the first key returns to the unchanged draft and the second key discards it

### Requirement: Copy selected input text to the system clipboard

Husker SHALL provide a configurable `copy_selection` action, bound to Ctrl+C by default, in Title, Description, Planned date, the filter input, and list-name inputs.
Copy selection is unavailable in the task editor's List selector and editor list picker.
The action copies only the selected range in the active input to the system clipboard available to the Husker process.
The copied text comes from the original field text, preserving Unicode and explicit newlines without adding visual-wrap characters, labels, or borders.
Copying does not change field text, cursor position, selection, undo history, redo history, or whether task fields differ from their initial values.
Copying does not save task data or add an undo step.
Without a nonempty selection, the action does nothing and leaves the clipboard untouched.
The action does not access the clipboard from navigation, help, the F4 copy view, or discard confirmation.
Selecting text alone never changes the clipboard. Cut commands, direct clipboard paste, mouse selection, and remote clipboard forwarding are outside this requirement.

#### Scenario: Copy a selected Unicode word

- **WHEN** the Description field contains `Køb æbler` with only `æbler` selected and the user presses Ctrl+C
- **THEN** the clipboard receives `æbler` and the entire editor buffer state remains unchanged

#### Scenario: Copy source text across visual rows

- **WHEN** selected Description text spans a soft wrap and one explicit newline
- **THEN** copying includes the explicit newline and adds no newline at the visual wrap

#### Scenario: Copy from a filter or list-name form

- **WHEN** text is selected in the active filter input or list-name input and Copy selection is invoked
- **THEN** only that input's selected text is copied without applying or changing the form

#### Scenario: Preserve the clipboard without a selection

- **WHEN** the clipboard contains `previous text`, the active input has no selected range, and the user presses Ctrl+C
- **THEN** the clipboard still contains `previous text` and the input remains unchanged

#### Scenario: Preserve clean task fields

- **WHEN** a user opens an unchanged task, selects and copies text, and invokes Discard
- **THEN** the editor closes without a dirty-field confirmation

### Requirement: Report clipboard results without losing selected text

Husker SHALL show a localized success message after a successful clipboard write and a localized error after a failed clipboard attempt.
Clipboard messages follow the existing five-second action-message lifetime.
An unavailable clipboard or a failed native clipboard write leaves the input text, selection, cursor, and histories intact.
Selected text containing a NUL character is rejected before the operating-system clipboard is accessed, preserving its previous contents.
The error identifies that copying failed. The task editor retains its F4 copy-text hint so users can fall back to terminal-native copying.
No success message appears when the clipboard write fails.

#### Scenario: Copy successfully

- **WHEN** the native clipboard accepts the selected text
- **THEN** Husker shows a success message in the selected interface language

#### Scenario: Retain a draft after clipboard failure

- **WHEN** the user copies a selected part of an unsaved task description and the clipboard is unavailable
- **THEN** Husker shows a localized error and preserves the full draft and selected range
- **AND** the user can open F4 to copy the draft through the terminal

#### Scenario: Reject a selection that would be truncated

- **WHEN** selected text contains a NUL character and the clipboard contains `previous text`
- **THEN** copying reports an error without accessing the operating-system clipboard
- **AND** the clipboard retains `previous text` and the selected text remains unchanged

### Requirement: Display the list picker over task navigation

Husker SHALL display a centered, bounded modal picker over the current task view without replacing that task view with a full-screen list view.
The picker contains All tasks first, ordinary lists in their persistent display order, and Trash last.
All tasks is a virtual entry without a count. Ordinary lists show open-task counts, and Trash shows its deleted-task count.
The lowest-ID default list has a localized default marker, even after renaming.
Picker hints and help make New list, Rename list, and Delete list discoverable with their configured shortcuts.
While the Trash entry is selected, the Delete list hint reads Empty Trash.
Ordinary task navigation shows the configured History shortcut.
Virtual entries have identities separate from ordinary list IDs. An ordinary list named All tasks remains a separate, valid list with its own count.
Opening the picker does not modify task data or the underlying task view's filter, selection, or scroll position.
Picker selection and scrolling are independent from task selection and scrolling.
The picker keeps its selected entry visible and fits the terminal's available area. The existing small-terminal message applies when the interface cannot fit.
Refresh updates picker entries and counts while preserving the selected entry by identity where possible.
Help opened from the picker returns to the picker with its prior selection and scroll position.
All popup labels, hints, and help entries use the selected language and effective configured shortcuts.
The All tasks entry does not add a stored list or change CLI or MCP list results.

#### Scenario: Show the current scope in a popup

- **WHEN** the user opens the picker from Work
- **THEN** Work's entry is selected in the popup while Work's tasks remain visible behind it

#### Scenario: Return from help

- **WHEN** a user opens help from a scrolled picker and closes help
- **THEN** the picker returns to the same selected entry and scroll position

#### Scenario: Keep an ordinary list with the same name

- **WHEN** an ordinary list is named All tasks
- **THEN** the picker shows the virtual All tasks entry first without a count and the ordinary list separately with its count
- **AND** choosing the ordinary entry scopes tasks to that list's ID

#### Scenario: Identify a renamed default list

- **WHEN** the default Inbox list has been renamed to Personal
- **THEN** Personal keeps the localized default marker and cannot be deleted

### Requirement: Navigate All tasks and lists

Husker SHALL open All tasks as the top-level task view and use a modal list picker to choose an ordinary list or Trash.
The global view heading is `All tasks`. A selected list uses a breadcrumb such as `All tasks > Work`; Trash uses `All tasks > Trash`.
The `lists` action opens the picker from any task view. Back with an empty picker filter cancels the picker. A `lists` key that is not a printable character also cancels it, because printable keys type into the picker filter.
Canceling the picker preserves the underlying view, filter, selected task, and scroll position.
The initial picker selection matches the current scope: the ordinary list by ID, or Trash.
From All tasks or all-list History, the picker selects the ordinary list most recently visited in the running process when it still exists, and All tasks otherwise.
Choosing the current scope closes the picker without resetting task state.
Choosing a different ordinary list or Trash starts that view with an empty filter and its start item selected, if present.
The requirement Select the start item when no task is known defines the start item.
Back with an active filter clears the filter as defined by the filter requirement. Back without a filter from an ordinary list or Trash returns to All tasks. Back at All tasks without a filter leaves it unchanged.
The `all_tasks` action and choosing All tasks also return to All tasks with the saved parent state defined below.
All tasks groups, task ordering, and filter matching follow the `planning-search` spec. Trash shows deleted tasks without planned groups.
Editor save and dirty-discard confirmation keep their existing behavior and return to the task view from which the editor opened.

#### Scenario: Open a list and return to All tasks

- **WHEN** a user in All tasks presses `l`, selects `Work`, and presses Enter with default shortcuts
- **THEN** Husker closes the picker and shows `All tasks > Work` with tasks from Work
- **AND** pressing Esc returns to All tasks instead of opening the picker

#### Scenario: Cancel a list choice

- **WHEN** a user opens the picker from a filtered list view, moves its selection, and presses Esc
- **THEN** the picker closes and the original task filter, selection, and scroll position remain unchanged

#### Scenario: Keep state when choosing the current list

- **WHEN** a user opens the picker from Work and chooses Work again
- **THEN** the picker closes without resetting Work's filter, selected task, or scroll position

#### Scenario: Open Trash

- **WHEN** a user chooses the last picker entry, Trash
- **THEN** Husker shows `All tasks > Trash` with deleted tasks, no planning-group headings, and an empty filter
- **AND** Esc returns to All tasks

#### Scenario: Preselect the last visited list

- **WHEN** a user visits Work, presses Esc to return to All tasks, and presses `l`
- **THEN** the picker opens with Work selected
- **AND** after Work is deleted elsewhere the picker opens with All tasks selected

History is a separate task view defined below. Choosing its underlying task scope in the picker restores its saved origin state.
Choosing another ordinary list exits History and starts that list with an empty filter and its start item selected.
Choosing All tasks exits History and restores the saved root state.
If the current ordinary list is deleted locally or externally, Husker returns to All tasks using the saved root state.
An open task editor keeps its draft when its list is deleted.
A later stale save cannot overwrite the transferred task. List-name validation or task-version validation can reject that save.

#### Scenario: Leave History through its current list

- **WHEN** History was opened from Work and the user chooses Work in the picker
- **THEN** Husker leaves History and restores Work's original filter, task selection, and scroll position

#### Scenario: Recover when the current list is removed

- **WHEN** Work is the current list and another connection deletes Work
- **THEN** Husker returns to All tasks with the saved root state after refreshing
- **AND** any open task editor keeps its entered text and originally read version

### Requirement: Restore All tasks after visiting a scoped view

Husker SHALL retain the All tasks filter, parsed query, selected task ID, and task scroll state when leaving All tasks for an ordinary list or Trash.
Switching between ordinary lists or Trash preserves that original All tasks state.
Back from a scoped view, the `all_tasks` action, and choosing All tasks restore that state against fresh database contents.
If the saved selected task is still visible, it becomes selected again by ID.
If the saved task is no longer visible, Husker selects the start item, as the requirement Select the start item when no task is known defines.
An empty result has no selected task. Rendering clamps the restored scroll position to the available rows and keeps the selected task visible.
Invoking `all_tasks` while already at All tasks preserves the current filter, selection, and scroll position.
The saved All tasks state lasts only for the running process.

#### Scenario: Restore a filtered and scrolled All tasks view

- **WHEN** task 42 is selected in a scrolled All tasks view filtered by `milk`, the user visits Work, and then presses Esc
- **THEN** All tasks returns with filter `milk`, task 42 selected if still visible, and its saved scroll position within current row bounds

#### Scenario: Keep the original parent across list switches

- **WHEN** the user leaves All tasks for Work, switches from Work to Home through the picker, and presses Esc
- **THEN** Husker restores the original All tasks state from before Work was opened

#### Scenario: Recover after the selected task leaves the results

- **WHEN** the saved All tasks task is removed from its results while a scoped view is open
- **THEN** returning to All tasks selects its start item, or no task when the results are empty

### Requirement: Review retained completed and cancelled tasks

Husker SHALL provide History for the current ordinary list or All tasks through the configured `history` action, which defaults to `h`.
History includes all currently done or cancelled non-Trash tasks in that scope, including today and unknown status dates.
History follows the date, timestamp, and ID ordering defined by planning-search.
Tasks completed later on the same local day appear first when their timestamps are known. Unknown completion times are not reconstructed.
History groups tasks under localized Today, Yesterday, calendar-date, or Unknown date headings based on `status_changed_on`.
The display date remains the local calendar date even though same-day ordering uses a UTC timestamp.
The headings identify each task's recorded status date.
History rows do not append the stored planned date as metadata. Task titles, including dates typed into titles, remain unchanged.
The planned date remains available in the editor and retains its row suffix in other task views where the row-suffix requirement shows it.
Unknown closure dates remain Unknown date even when a task has a known planned date.
History uses breadcrumbs such as `All tasks > History` and `All tasks > Work > History`.
History is a view of retained task records. It does not claim to preserve every status transition, edit, or previous task text.
Reopening clears the task's status date and timestamp according to task storage and removes the task from History after the write succeeds.
History starts with an empty filter and remembers the origin view, filter, parsed query, task ID, and scroll state.
The `history` action restores that origin against fresh data, preserving task identity when present and selecting the start item otherwise.
Back with an active History filter clears the filter first. Back without a filter restores the origin in the same way as the `history` action.
The `all_tasks` action returns to the saved root task state. Choosing a picker entry follows the navigation requirement.
History supports filtering, editing, copying, status changes, task Trash, moving tasks to another list, undo, reopening, and reading task descriptions.
Status changes refresh History after the write. Tasks that become open or move to Trash leave its results.
Its empty state explains that no completed or cancelled tasks match and identifies the configured return shortcut.

#### Scenario: Find an old completion

- **WHEN** Work contains a non-Trash task completed last month and the user presses `h` from Work
- **THEN** History shows that task with its recorded status date
- **AND** unrelated lists, open tasks, and Trash tasks are absent

#### Scenario: Keep legacy tasks with unknown dates

- **WHEN** a migrated completed task has no status-change date
- **THEN** History includes it after all tasks with recorded dates and labels the date as unknown

#### Scenario: Reopen from History

- **WHEN** the user selects a done or cancelled task in History and invokes `reopen`
- **THEN** the task becomes open, its status date and timestamp are cleared, and it leaves History
- **AND** Back restores the originating task view with current database contents

#### Scenario: Return to a filtered task view

- **WHEN** task 42 is selected in a scrolled Work view filtered by `milk`, the user opens History, and then presses Esc or `h`
- **THEN** Work returns with filter `milk`, task 42 selected if still visible, and the saved scroll position within current bounds

#### Scenario: Distinguish the completion day from the planned day

- **WHEN** a task planned for November 12 was completed on November 9 and is shown in History
- **THEN** its heading uses the November 9 status date and its row has no November 12 planned-date suffix
- **AND** opening the editor still shows November 12 as Planned date

#### Scenario: Keep an unknown closure date unknown

- **WHEN** a completed task has a planned date but no recorded status date
- **THEN** History places it under Unknown date without appending the planned-date suffix or inventing a closure day

#### Scenario: Clear a History filter with Back

- **WHEN** History is filtered by `milk` and the user presses Esc
- **THEN** History shows all its tasks and remains open
- **AND** a second Esc restores the origin view

### Requirement: Confirm list removal while preserving its tasks

Husker SHALL confirm deletion of an ordinary nondefault list before moving its tasks to the default list and deleting only its list metadata.
The picker uses the configurable `delete_list` action, with `d` and Delete as defaults.
All tasks and the lowest-ID default list are protected and never open a deletion confirmation.
The `delete_list` action on the Trash entry opens the Empty Trash confirmation, which the requirement Empty Trash after confirmation defines. The action never deletes Trash as a list.
The confirmation shows the source name, destination name, and separate counts of open, done, cancelled, and Trash tasks from a consistent store preview.
The confirmation explicitly warns when unfinished tasks exist and states that every task moves to the destination.
No is selected by default. Arrow keys, Tab, and Shift+Tab change the choice. Enter accepts the selected choice.
`y` confirms the current preview immediately and `n` keeps the list immediately, in both languages.
Configured Back cancels to the picker. Other typing, paste, save, and task-action keys do not confirm or change task data.
Configured Refresh is available. A changed preview resets the choice to No and explains that the updated operation requires confirmation again.
The write revalidates the preview atomically according to task storage. A changed result displays the fresh preview and requires a new explicit Yes.
A missing list returns to the picker without moving tasks. A failed write preserves data and shows an error without reporting deletion.
Success keeps the picker open and selects the default destination by ID.
If the removed list was the current task scope, the underlying view returns to All tasks using the saved root state.
Removing another list preserves the underlying task scope. Existing editor drafts retain their text and originally read task versions.
The task-storage requirement owns exact field preservation, version increments, and rollback behavior.
This terminal action adds no CLI command or MCP tool.

#### Scenario: Keep a list by default

- **WHEN** Work has three open tasks and two done tasks and the user starts deleting Work
- **THEN** the confirmation names Work and the default destination and shows the task counts with No selected
- **AND** Enter leaves Work and every task unchanged and returns to the picker

#### Scenario: Preserve every task when removing a list

- **WHEN** the user explicitly chooses Yes for the current confirmed Work preview
- **THEN** every Work task moves to the default list, including completed, cancelled, and Trash tasks
- **AND** only Work's list metadata is deleted and the picker selects the default list

#### Scenario: Reconfirm after an external edit

- **WHEN** another connection adds or changes a source task after the deletion preview was read
- **THEN** attempting confirmation makes no deletion, displays a fresh preview, and selects No
- **AND** only a new explicit Yes for that preview can complete deletion

#### Scenario: Protect the default list and All tasks

- **WHEN** the user invokes Delete on All tasks or the default list
- **THEN** no confirmation opens and no stored data changes

#### Scenario: Confirm with a letter

- **WHEN** the deletion confirmation shows the current Work preview and the user presses `y`
- **THEN** Work is deleted as an explicit Yes would delete it
- **AND** pressing `n` on another confirmation returns to the picker without changes

### Requirement: Change language without leaving the current screen

Husker SHALL provide a modal language picker through the configured `language` action, which defaults to F3.
The picker is available from task navigation, History, the navigation list picker, the editor list picker, task editors, filter editors, list-name editors, and Help.
It is unavailable from task-discard confirmation, list-deletion confirmation, Delete forever confirmation, Empty Trash confirmation, and Copy text.
The choices are English and Dansk. The current language is selected when the picker opens.
Configured Up and Down wrap between English and Dansk. First selects English and Last selects Dansk. Apply saves the choice, and Back cancels without saving.
Background task actions and text editing are inactive while the picker is open. Mouse events do not change the underlying screen.
The global Refresh action remains available and preserves the language choice and underlying drafts.
Opening and canceling the picker preserves the current view, filter, selection, scroll, editor text, cursor, text selection, undo history, and originally read task version.
Successful saving changes localized text immediately and returns to the same underlying screen with that state preserved.
A save failure keeps the picker open with an error and the previous language active.
The profiles-localization spec owns the saved path, configuration preservation, and atomic replacement.
The picker does not translate task text, list names, or filter queries.
Language changes do not count as task edits or make a clean task draft dirty.

#### Scenario: Change language during an edit

- **WHEN** a user edits a task description, opens the language picker, and successfully saves Dansk
- **THEN** the task editor returns with Danish labels and the exact same unsaved text, cursor, selection, undo history, and task version
- **AND** the task has not been saved or otherwise changed in the database

#### Scenario: Cancel from a scrolled list picker

- **WHEN** a user opens the language picker from a scrolled list picker, changes its choice, and presses Esc with default bindings
- **THEN** the list picker returns with its original language, selected row, and scroll position
- **AND** no configuration file is written

#### Scenario: Keep a clean editor clean

- **WHEN** a user opens an unchanged task, changes interface language successfully, and invokes Discard
- **THEN** the editor closes without a changed-task confirmation

#### Scenario: Preserve a draft when language saving fails

- **WHEN** a configuration write fails while the language picker is open over an editor
- **THEN** the picker shows an error without switching language
- **AND** canceling returns to the unchanged editor draft

### Requirement: Apply due-date presets to the selected task

Husker SHALL apply a due-date preset immediately to the originally selected task in ordinary task navigation or History, outside Trash.
The planning-search spec defines the resolved date. The task-storage due-only mutation owns access checks, version validation, field preservation, and no-op behavior.
The action uses the selected task's ID and originally read version. No selected task means no action.
A stale task returns an error without overwriting newer data. A no-op makes no database write or version increment.
After success, the same task remains selected by ID if it still matches the current view and filter.
If it no longer matches, selection clamps the prior index to remaining results. An empty result has no selection.
Presets change no title, description, list, status, status-change date and timestamp, Trash state, or saved position.
Closed tasks remain in their existing status group or History unless a filter excludes their changed due date.
At midnight, the preset uses the new local date but retains the task identity and version from before result refresh.
A changed date shows Planned for followed by the new date label. A cleared date shows Planned date cleared and the previous date label. A no-op shows no message.
A changed date records an undo entry with the previous date.
Errors and action results use the selected language and existing message-lifetime rules.
The four actions appear in Help with configured shortcuts and as one footer entry in task views.

#### Scenario: Move an open task to Tomorrow

- **WHEN** an undated open task is selected on `2026-11-08` and the user presses `T` with default bindings
- **THEN** the stored due date becomes `2026-11-09` and the task moves to Tomorrow
- **AND** that same task remains selected and the message shows Planned for `2026-11-09 Mon W46`

#### Scenario: Leave a due-date filter

- **WHEN** a selected task matches `due:none` and the user invokes Today
- **THEN** its date changes and it leaves the filtered results
- **AND** selection clamps the previous index or becomes empty when no results remain

#### Scenario: Change a date in History

- **WHEN** a done task in History receives Tomorrow
- **THEN** only its due date and version change
- **AND** its status date, timestamp, and History ordering remain unchanged when the active filter still matches

#### Scenario: Keep the original target across midnight

- **WHEN** a selected completed task would leave default results at midnight and the user invokes Today after midnight
- **THEN** the preset targets that task's original ID and version using the new day's date
- **AND** it does not change another task that occupies the same row after refresh

#### Scenario: Ignore a preset in Trash

- **WHEN** a user presses `t`, `T`, `w`, or `x` while Trash is open with default bindings
- **THEN** no task date, status, or version changes

#### Scenario: Report a cleared date

- **WHEN** a task planned for `2026-11-10` receives `x`
- **THEN** the message shows Planned date cleared with `2026-11-10 Tue W46`
- **AND** pressing `x` on an undated task shows no message and writes nothing

### Requirement: Apply due-date presets as whole-field draft edits

Husker SHALL apply a preset to the entire Planned date editor field when that field is focused, without saving the task or changing the focused field.
A dated result replaces the field with its `YYYY-MM-DD` value. Clear due date replaces it with an empty string.
A changed replacement is one undoable edit, regardless of the previous cursor position, selection, or invalid partial input.
The replacement places the cursor at the end and clears the text selection.
Undo restores the original text, cursor, and selection. Redo restores the replacement and its resulting cursor and selection.
An identical replacement changes no buffer state, undo history, task version, or draft dirtiness.
Other editor fields remain unchanged. Existing Save and dirty-discard behavior remains in force.
Today is resolved at the keypress using the current local day. A resolution error leaves the field unchanged.
Manual date entry in the supported editor formats, ordinary text editing, clipboard copying, language selection, and field navigation remain available.
The default letters `t`, `T`, `w`, and `x` remain ordinary text in Title, Description, filter inputs, and list-name inputs.
While Planned date is focused, its localized configured preset hints replace the editor's existing editing-hint row without adding screen height.
Other fields keep their existing editing hints. Preset hints do not appear as new header rows on other screens.

#### Scenario: Replace an incomplete date and undo it

- **WHEN** Planned date contains `2026-` with a partial selection and the user invokes Tomorrow on `2026-11-08`
- **THEN** the field becomes `2026-11-09`, the cursor moves to its end, and selection clears
- **AND** one Undo restores `2026-` with the original cursor and selection
- **AND** the stored task has not changed

#### Scenario: Clear a draft without saving

- **WHEN** Planned date contains `2026-11-09` and the user invokes Clear due date
- **THEN** the field becomes empty and remains focused
- **AND** one Undo restores the prior field state while the stored due date stays unchanged until Save

#### Scenario: Keep other fields literal

- **WHEN** a user types `tTwx` into Description, Title, a filter, or a list-name form with default bindings
- **THEN** the field receives those characters as text and no preset is invoked

#### Scenario: Keep a repeated draft preset unchanged

- **WHEN** Planned date already contains today's exact ISO date and the user invokes Today
- **THEN** its text, cursor, selection, undo history, and draft dirtiness remain unchanged

#### Scenario: Keep editor controls available

- **WHEN** Planned date is focused after using a preset
- **THEN** Ctrl+S saves through the existing validation rules, Tab changes field, Ctrl+Z undoes, and Ctrl+C copies selected input with default bindings

### Requirement: Identify task lists in all-list views

Husker SHALL display the current list name in brackets immediately before the task title in All tasks and all-list History rows.
For example, an open task titled `Buy milk` in Work displays `[ ] [Work] Buy milk` before any existing date text.
An `l:` query filter does not remove the prefix while the containing view remains All tasks or all-list History.
Ordinary list-scoped views, list-scoped History, and Trash do not add this prefix.
The label uses the current list name after refresh, including after renaming or moving tasks between lists.
Embedded carriage returns and newlines in a list name render as spaces, using the same normalization as breadcrumbs.
The prefix occupies the existing task row and adds no extra rows.
This is display metadata only. Stored titles, editor fields, F4 copy text, CLI task titles, and MCP task titles remain unchanged.

#### Scenario: Distinguish matching titles across lists

- **WHEN** All tasks contains tasks titled `Review` in Work and Home
- **THEN** their rows display `[Work] Review` and `[Home] Review` after the status marker
- **AND** editing or copying either task still uses the stored title `Review`

#### Scenario: Keep labels after filtering all-list History

- **WHEN** all-list History applies `l:Work`
- **THEN** each matching task still shows its `[Work]` prefix
- **AND** opening Work's scoped History shows the same tasks without that prefix

#### Scenario: Refresh a renamed list label

- **WHEN** Work is renamed to Office while All tasks is open
- **THEN** the next refresh renders `[Office]` on its task rows without changing their stored titles

### Requirement: Show actual dates on task headings

Husker SHALL show one heading per exact due date for open tasks classified as Soon or Next in ordinary task views.
These headings use the calendar-label format from profiles-localization and replace the visible Soon and Next headings.
Today and Tomorrow headings include their actual due dates alongside their localized labels.
Done today and Cancelled today headings include the actual local status date alongside their localized labels.
History's Today and Yesterday headings include their actual recorded status dates alongside their localized labels.
Other known History dates retain calendar-date headings.
Earlier, Sometime, older aggregate Done and Cancelled, and Unknown date remain aggregate or unknown headings without an invented single date.
Every heading in an ordinary task view and in History ends with the number of task rows displayed under it in parentheses, such as `Today - 2026-11-09 Mon W46 (3)` or `Sometime (1)`.
The count covers the rows under that heading in the current results, so it follows the active filter and includes a held row under the heading it keeps.
Trash has no headings and shows no counts.
Headings do not change sorting, due-filter meanings, manual-reorder eligibility, or stored task data.
Heading rows remain unselectable, unhighlighted, and inert to mouse clicks.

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

### Requirement: Choose a list for a draft by stable identity

Husker SHALL provide a read-only List selector in the task editor backed by a stable ordinary list ID.
The selector displays the current name of that ID. It never exposes an internal ID as editable or copied input.
Tab focuses List without opening the picker. Open or Lists opens the picker, with Enter and `l` as their defaults.
Clicking the List selector focuses it and opens the picker.
Typing, paste, text selection, and Copy selection do nothing in the selector.
Choosing a different list changes only the unsaved selected ID and adds one choice-history step.
Choosing the same ID is a no-op. Ctrl+Z undoes, and Ctrl+Y or Ctrl+Shift+Z redoes, the choice.
The selector retains at most 100 undo snapshots. A new choice after undo clears redo.
Title, Description, Planned date, their cursors, selections, histories, and the originally read task version remain intact.
Save uses the selected ID and the existing task-version guard. A missing selected list prevents Save until a valid replacement is explicitly chosen.
External renames update the displayed name without changing the selected ID or draft dirtiness.
Undo or redo to a deleted list ID retains that unavailable ID until the user explicitly chooses a valid list.
A missing selected ID remains missing. Husker MUST NOT silently match another list by the old name or switch the draft to another list.

#### Scenario: Choose and undo a draft destination

- **WHEN** an unsaved draft belongs to Inbox and the user chooses Work from the editor picker
- **THEN** only the draft's selected list ID changes and the database stays unchanged
- **AND** Ctrl+Z in List restores Inbox while Ctrl+Y restores Work without changing other fields

#### Scenario: Preserve identity across a rename

- **WHEN** Work is selected in a draft and another connection renames that same list to Office
- **THEN** refresh displays Office while preserving the selected ID, draft state, and originally read task version

#### Scenario: Do not retarget a missing list

- **WHEN** a draft's selected list is deleted and another list has the same name
- **THEN** Save does not use the other list and requires an explicit valid choice

#### Scenario: Undo to a deleted destination

- **WHEN** the draft moves from Work to Inbox, Work is deleted externally, and the user undoes the list choice
- **THEN** the draft retains Work's missing ID and Save requires an explicit valid replacement
- **AND** no list is substituted by name or default

### Requirement: Keep editor list picking modal

Husker SHALL display a modal editor list picker containing only ordinary lists in their persistent order with the default-list marker.
Virtual All tasks and Trash entries and all list-management actions are unavailable.
The current draft list is selected when present. Opening the picker does not change the draft if that ID is unavailable.
Configured Up and Down wrap selection. First and Last jump to the corresponding boundary. Open chooses the selected list and returns to the List selector.
Configured Back with an empty picker filter cancels and returns to the unchanged List selector, with Esc as the default. A `lists` key that is not a printable character also cancels.
Printable keys type into the picker filter as the requirement Filter list pickers by typing defines.
Single-click selects a visible row. Double-click on the same row within 400 milliseconds chooses it.
Wheel events move picker selection only inside the popup. Borders, outside clicks, and outside wheel events do nothing.
Background editor fields do not receive popup input.
Refresh preserves the picker selection by ID when present and otherwise clamps its previous index.
Refresh does not replace the draft's chosen ID or text fields.
Help and language-picker round trips preserve the editor picker selection, scroll, and underlying draft state.

#### Scenario: Cancel a destination choice

- **WHEN** a user opens the editor picker, selects Work, and presses Esc with default bindings
- **THEN** the picker closes with the draft's original list and all other field state unchanged

#### Scenario: Keep picker scope separate from navigation

- **WHEN** the editor picker is open
- **THEN** it shows ordinary lists and the default marker without All tasks, Trash, or management actions
- **AND** background fields receive no click or wheel action

#### Scenario: Refresh a removed picker row

- **WHEN** an externally deleted list was selected in the editor picker and the user refreshes
- **THEN** the picker clamps selection to an existing row without changing the draft's selected list ID

#### Scenario: Return from Help or language selection

- **WHEN** the user opens Help or the language picker from a scrolled editor list picker and returns
- **THEN** the editor picker retains its selected list ID and scroll within current bounds
- **AND** all underlying draft fields and their histories remain unchanged

### Requirement: Show empty-date guidance without inserting text

Husker SHALL display the localized Sometime label as a placeholder only when the Planned date buffer is empty. The label is `Sometime` in English and `Engang` in Danish.
The placeholder is not stored text, selected text, copied text, an undo step, or a due date.
The Planned date field title or hint lists `YYYY-MM-DD`, `YYYYMMDD`, `YYMMDD`, and `MMDD` without adding header rows.
Entering text hides the placeholder and renders the actual input.
Saving an empty field stores no due date. An open task without a due date appears under Sometime.

#### Scenario: Save an empty date

- **WHEN** Planned date displays its placeholder and the user saves an otherwise valid task
- **THEN** the stored due date is absent and no placeholder text is stored

#### Scenario: Type into the empty field

- **WHEN** Planned date is empty and the user types `1109`
- **THEN** the buffer contains only `1109`, without placeholder characters

#### Scenario: Show the Danish placeholder

- **WHEN** the language is Danish and a new task's Planned date is empty
- **THEN** the field shows `Engang` as a placeholder and its title still lists the accepted date forms

### Requirement: Accept compact dates only in the task editor

Husker SHALL accept strict `YYYY-MM-DD` and ASCII digit forms `YYYYMMDD`, `YYMMDD`, and `MMDD` in the task editor's Planned date field.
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

### Requirement: Normalize valid dates when leaving the field

Husker SHALL normalize valid Planned date input to `YYYY-MM-DD` when Tab, Shift+Tab, or a click on another editor field moves focus away from Planned date.
Trimmed empty input normalizes to an empty buffer.
A changed normalization is one whole-field undo step, places the cursor at the end, and clears selection.
Undo restores the exact prior text, cursor, and selection. Redo restores the normalized result.
An identical replacement changes no cursor, selection, history, or draft state.
Invalid input stays exact when focus changes and shows an invalid-date error only when Save is attempted.
Typing alone never normalizes the field, including after four digits.
Save parses the current raw input directly and writes the parsed date with the other valid task fields.
A failed parse or write preserves the entered draft for correction.

#### Scenario: Normalize and undo compact input

- **WHEN** today is `2026-11-08`, Planned date contains ` 1109 ` with a selection, and the user presses Tab
- **THEN** Planned date becomes `2026-11-09` and focus advances
- **AND** one Undo in Planned date restores ` 1109 ` and its prior cursor and selection
- **AND** no task write occurs before Save

#### Scenario: Keep partial and invalid input intact

- **WHEN** a user types `2026` and continues typing without leaving Planned date
- **THEN** no automatic four-digit normalization occurs
- **AND** leaving the field with `0230` preserves that invalid text until Save reports its error

#### Scenario: Save without leaving the field

- **WHEN** today is `2026-11-08` and the user enters `261109` in Planned date and presses Ctrl+S
- **THEN** the valid task saves with due date `2026-11-09`

#### Scenario: Resolve the year at the action

- **WHEN** raw `0101` stays in Planned date across the transition from December 31, 2026 to January 1, 2027 and is then saved or normalized
- **THEN** it resolves to `2027-01-01`
- **AND** a value already normalized to `2026-01-01` before that transition keeps its explicit 2026 year

### Requirement: Wrap keyboard selection and jump to boundaries

Husker SHALL wrap configured Up and Down selection and support configured First and Last actions in the following selection modes.

| Mode | Selectable items |
| --- | --- |
| Ordinary task view | Tasks in the current visible query results. |
| History | Closed tasks in the current visible History results. |
| Trash | Tasks in the current visible Trash results. |
| Navigation list picker | All tasks, ordinary lists, and Trash in their existing order. |
| Editor list picker | Ordinary destination lists in their existing order. |
| Move-task picker | Ordinary destination lists in their existing order. |
| Language picker | English, then Dansk. |

Up on the first item selects the end item. Down on the last item selects the start item.
First selects the start item and Last selects the end item without changing result order or applying a picker choice.
The ordinary task view is All tasks or a list view. Its start item is the first task whose row is not under the Earlier heading.
When every visible task in the ordinary task view is under Earlier, its start item is the first task.
A row is under Earlier when the nearest heading above it is Earlier, or Tidligere in Danish. A held row counts under the heading it shows. The `planning-search` spec owns the date groups.
The end item of the ordinary task view is the last visible task whose status is open. While any visible task is open, a done or cancelled task is never the end item, even in a held row.
When no visible task in the ordinary task view is open, its end item is the last task.
In every other mode, the start item is the first item and the end item is the last item. History and Trash have no Earlier heading.
When the last item is also the start item, Down on it keeps it selected. When the first item is also the end item, Up on it keeps it selected.
Up and Down reach every item. When tasks under Earlier precede the start item, Up from the start item selects the last task under Earlier. When done or cancelled tasks follow the end item, Down from the end item selects the first of them.
Default keys are Up or `k` and Down or `j`.
First defaults to Home, `g`, and Left. Last defaults to End, `G`, and Right.
Configured PageUp and PageDown move the selection by the number of selectable rows last displayed in that selection area, not counting heading rows, clamped at the first or last item without wrapping. They are unavailable in the language picker.
In Help, Up, Down, PageUp, PageDown, First, and Last scroll the text by one row, one viewport, or to an end. In Copy text, PageUp and PageDown scroll by one viewport.
An empty result has no selection and each movement action is a no-op. One item stays selected after every movement action.
Group headings remain unselectable and do not count as items.
Selection uses the filtered visible results. After wrapping, jumping, or paging, the selected target is visible within the existing scrollable layout.
Selection does not save tasks, choose a list, change the interface language, or alter task and list positions.
Refresh retains its existing identity-preservation and missing-selection clamping rules. It does not wrap a removed selection.
The requirement Select the start item when no task is known defines when Husker selects the start item without a movement key.
Mouse wheels remain bounded. Text cursor movement, Help and Copy text scrolling, and reordering retain their bounded behavior.
First and Last have no selection action in text fields, the closed List selector, Copy text, or confirmation screens.
Left and Right retain text-cursor movement in text inputs and horizontal scrolling in Copy text.

#### Scenario: Wrap a filtered task list without selecting headings

- **WHEN** a query shows task 3 under Today and task 8 under Tomorrow and task 3 is selected
- **THEN** Up selects task 8 and makes its row visible
- **AND** Down returns to task 3 without selecting either heading

#### Scenario: Jump through a long task view

- **WHEN** a task view with no task under Earlier and no done or cancelled task has more rows than fit on screen and the user invokes Last then First
- **THEN** the last visible-result task and then the first visible-result task are selected and scrolled into view

#### Scenario: Skip Earlier with First and with Down from the last task

- **WHEN** All tasks shows `Old report` under Earlier, `Pay rent` under Today, and `Call the bank` under Tomorrow, and `Old report` is selected
- **THEN** Left selects `Pay rent`
- **AND** Right selects `Call the bank`, and Down then selects `Pay rent`
- **AND** Up then selects `Old report`

#### Scenario: Start after Earlier when nothing is planned today

- **WHEN** a list view shows two tasks under Earlier and one task under Sometime
- **THEN** Home selects the task under Sometime

#### Scenario: Use the first task when every task is under Earlier

- **WHEN** the filter `due:overdue` shows three tasks, all under Earlier, and the third is selected
- **THEN** Down selects the first task, and `g` keeps it selected

#### Scenario: Count a held row under its heading

- **WHEN** All tasks shows one task under Earlier and one under Today, and the user marks the Earlier task done
- **THEN** the done task stays held under Earlier
- **AND** Left selects the task under Today

#### Scenario: Keep the last task when it is the start item

- **WHEN** All tasks shows two tasks under Earlier and one task under Today, and the task under Today is selected
- **THEN** Down keeps the task under Today selected

#### Scenario: Skip closed tasks with Last and with Up from the first task

- **WHEN** All tasks shows `Old report` under Earlier, `Pay rent` under Today, `Call the bank` under Tomorrow, and `Filed taxes` under Done today, and `Old report` is selected
- **THEN** Up selects `Call the bank`
- **AND** Down then selects `Filed taxes`, and Right then selects `Call the bank`

#### Scenario: Use the last task when no task is open

- **WHEN** the filter `s:done` shows three done tasks and the first is selected
- **THEN** Up selects the third task, and `G` keeps it selected

#### Scenario: Skip a held row with Last

- **WHEN** All tasks shows `Pay rent` and `Call mom` under Today and nothing else, and the user marks `Call mom` done
- **THEN** the done task stays held under Today
- **AND** Down selects `Call mom`, and End then selects `Pay rent`

#### Scenario: Place the end item above the start item

- **WHEN** a list view shows `Older report` and `Old report` under Earlier, and `Work done` under Done today
- **THEN** Home selects `Work done` and End selects `Old report`
- **AND** Up on `Older report` selects `Old report`, and Down on `Work done` keeps it selected

#### Scenario: Keep the first task when it is the end item

- **WHEN** a list view shows one task under Today and two tasks under Done today, and the task under Today is selected
- **THEN** Up keeps the task under Today selected

#### Scenario: Wrap History and Trash

- **WHEN** the last visible task is selected in History or Trash and the user invokes Down
- **THEN** the first visible task becomes selected without changing any task data
- **AND** Up then selects the last visible task, even when it is done or cancelled

#### Scenario: Keep empty and single-item results stable

- **WHEN** a selection view has zero or one item and receives Up, Down, First, Last, PageUp, or PageDown
- **THEN** zero items remain unselected and one item remains selected without an error

#### Scenario: Navigate both list pickers

- **WHEN** a navigation list picker or editor list picker receives Up on its first item
- **THEN** its last item is selected without choosing it
- **AND** First returns to the first item and Last selects the last item

#### Scenario: Navigate language choices without applying them

- **WHEN** English is selected in the language picker and the user invokes Up
- **THEN** Dansk becomes selected without saving or changing the active language
- **AND** First selects English and Last selects Dansk

#### Scenario: Keep wheel and non-selection controls bounded

- **WHEN** the user wheels past the last task or picker item
- **THEN** selection remains at that last item
- **AND** text editing, Help/Copy text scrolling, and manual reordering do not wrap at their boundaries

#### Scenario: Page through a long task view

- **WHEN** a task view shows 10 rows, 30 tasks match, and the first task is selected
- **THEN** PageDown selects a task about ten rows further and scrolls it into view
- **AND** repeated PageDown stops at the last task and PageUp returns toward the first

### Requirement: Hold a just-closed task in its row

Husker SHALL keep a task that the user marks done or cancelled from an ordinary task view in its current row and under its previous heading until the view changes.
The held row shows the new status marker and is drawn dimmed. Selection moves as defined by the task-action requirement.
Several held rows keep their relative order, including a row held directly below another held row.
The heading is the one the task would have while open. A held task under Earlier keeps its planned-date suffix. Other held rows omit it.
The hold ends when the user changes the task view, applies or clears a filter, opens History, opens the task editor, creates a task, refreshes manually, or when the local date changes.
The hold also ends when the task's version changes again, the task becomes open, or the task leaves the visible results.
Opening the list picker, the move-task picker, Help, the language picker, or the copy view does not end the hold.
Holding changes no stored data, no ordering outside the current terminal view, and no CLI or MCP result.
History and Trash never hold rows.

#### Scenario: Keep a completed task under Today

- **WHEN** Today lists tasks 3, 4, and 5 and the user presses Space on task 4
- **THEN** task 4 stays between tasks 3 and 5 under Today with an `[x]` marker and task 5 becomes selected
- **AND** the stored task is done and a CLI search lists it in Done today

#### Scenario: Release the hold when leaving the view

- **WHEN** task 4 is held under Today and the user opens Work from the picker and returns to All tasks
- **THEN** task 4 appears under Done today

#### Scenario: Release the hold under an open-only filter

- **WHEN** the filter is `s:open` and the user presses Space on task 4
- **THEN** task 4 leaves the results immediately

#### Scenario: Release the hold after another change

- **WHEN** task 4 is held and another connection edits task 4
- **THEN** the next refresh shows task 4 under Done today

### Requirement: Move the selected task to another list

Husker SHALL provide a configurable `move_task` action, bound to `m` by default, in ordinary task navigation and History outside Trash.
The action opens a modal picker over the current task view containing only ordinary lists in their persistent order with the default marker. The task's current list is selected.
The picker uses the editor list picker key mode. Up, Down, First, Last, PageUp, and PageDown move its selection. Open chooses. Back with an empty picker filter cancels without a write, and so does a `lists` key that is not a printable character.
Printable keys type into the picker filter as the requirement Filter list pickers by typing defines.
Help, Language, Refresh, and mouse behavior follow the editor list picker requirement. The underlying task view receives no popup input.
Choosing the task's current list closes the picker without a write.
Choosing another list changes only the task's list membership through the list-only mutation defined by task storage, using the originally read version.
After a successful move the message shows Moved to and the destination name. The same task remains selected if it is still visible. Otherwise selection clamps to the prior index.
The move records an undo entry with the previous list. A stale version returns an error without changing data.
No selected task, or a task in Trash, means no action.

#### Scenario: Move a task from All tasks

- **WHEN** task 4 in Inbox is selected in All tasks and the user presses `m`, selects Work, and presses Enter
- **THEN** task 4 belongs to Work with its other fields unchanged and its row shows `[Work]`
- **AND** the message shows Moved to Work and task 4 remains selected

#### Scenario: Cancel a move

- **WHEN** the move-task picker is open and the user presses Esc
- **THEN** the picker closes and the task's list and version remain unchanged

#### Scenario: Move a task out of its scoped view

- **WHEN** the user moves the only task in Work to Home while viewing Work
- **THEN** Work shows no tasks and the task appears in Home

### Requirement: Undo the last task action

Husker SHALL provide a configurable `undo` action, bound to `u` by default, in ordinary task navigation and History, that reverses the most recent recorded task action of the running process.
Recorded actions are done and cancelled toggles, reopen, Trash, restore, a due-date preset that changed the date, a manual reorder, a move to another list, and an editor save.
A new recorded action replaces the previous entry. Undo consumes the entry. There is no redo and no second level.
Undo targets the task by ID and requires the task's current version to equal the version produced by the recorded action.
A different version shows the error `Task {id} changed since the last action. Nothing was undone.` and discards the entry.
A status undo restores the previous status with its previous status-change date and timestamp through the status-restore mutation. A due undo restores the previous date. A Trash or restore undo restores the previous Trash state. A move undo restores the previous list. A reorder undo swaps the two tasks again and requires both of their versions to be current.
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

### Requirement: Omit planned-date suffixes under dated headings

Husker SHALL append the planned-date label to a task row only where the row's heading does not already state that date.
Rows show the suffix in Trash, under Earlier, and in the Done today, Cancelled today, Done, and Cancelled sections.
Rows omit the suffix under Today, Tomorrow, exact-date headings, and Sometime. History rows omit it as defined by the History requirement.
A held row follows the heading it keeps. The stored due date, filters, editor fields, and copy text are unchanged.

#### Scenario: Hide a repeated date

- **WHEN** an open task is planned for `2026-11-10` and today is `2026-11-08`
- **THEN** its row under the `2026-11-10 Tue W46` heading shows the title without a date suffix

#### Scenario: Keep informative dates

- **WHEN** an open task planned for `2026-11-01` appears under Earlier, and a task planned for `2026-11-10` is completed today
- **THEN** both rows end with their planned-date labels

### Requirement: Delete a Trash task forever

While Trash is open, Husker SHALL open a Delete forever confirmation when the user invokes the `trash` action on the selected task.
The `trash` action defaults to `d` and Delete. If no task is selected, the `trash` action does nothing.
The confirmation shows the task title with line breaks replaced by spaces, followed by the task ID, such as `Buy milk #7`. A title wraps inside the dialog. A title that needs more than three lines is shortened with `…` before the ID, so the ID, warning, and choices stay visible.
The confirmation also shows the warning `This cannot be undone.`
No is selected by default. Arrow keys, Tab, and Shift+Tab change the choice. Enter accepts the selected choice.
`y` confirms immediately and `n` cancels immediately, in both languages. Configured Back cancels.
Other typing, paste, save, and task-action keys do not confirm or change task data. Configured Refresh is available.
Cancelling returns to Trash with the same filter and selection.
Yes deletes the task through the task-storage requirement Delete one Trash task permanently. The request uses the task version that the confirmation shows.

| Outcome | Interface result |
| --- | --- |
| `Deleted` | Returns to Trash, clamps the prior selection index, and shows `Deleted forever`. |
| `Changed` | Keeps the confirmation open with the current task, selects No, and shows `The task changed. Review it and confirm again.` |
| `NotInTrash` | Returns to Trash and shows the error `This task is no longer in Trash.` |

A refresh while the confirmation is open deletes no data. If the task is still in Trash with another version, the refresh applies the `Changed` row.
If the task is outside Trash or no longer exists, the refresh applies the `NotInTrash` row.
A failed write preserves data and shows an error without reporting deletion.

#### Scenario: Keep a task by default

- **WHEN** a user selects task 7 in Trash, presses `d`, and presses Enter
- **THEN** the confirmation closes and task 7 remains in Trash

#### Scenario: Delete a task forever

- **WHEN** a user selects task 7 in Trash, presses `d`, and presses `y`
- **THEN** task 7 no longer exists, Trash no longer lists task 7, and the message shows `Deleted forever`

#### Scenario: Reconfirm after an external edit

- **WHEN** the confirmation for task 7 is open and another connection changes task 7's title in Trash
- **THEN** after the next refresh the confirmation shows the new title with No selected
- **AND** only a new explicit Yes deletes task 7

#### Scenario: Close after an external restore

- **WHEN** the confirmation for task 7 is open and another connection restores task 7
- **THEN** after the next refresh the confirmation closes, task 7 keeps every field, and the message shows `This task is no longer in Trash.`

### Requirement: Empty Trash after confirmation

Husker SHALL provide a configurable `empty_trash` action, bound to `D` by default, that opens an Empty Trash confirmation while Trash is open.
The `delete_list` action on the Trash entry of the list picker opens the same confirmation.
The `empty_trash` action does nothing in other task views.
If Trash is empty, `empty_trash` in Trash and `delete_list` on the Trash entry show `Trash is empty` and open no confirmation.
The Empty Trash confirmation shows the number of tasks in Trash from a Trash preview, as defined by the task-storage requirement Empty Trash from a confirmed preview.
The confirmation states that every task in Trash is deleted, including tasks that the current filter hides. It also shows the warning `This cannot be undone.`
Choice keys, Back, Refresh, and ignored keys work as in the requirement Delete a Trash task forever.
Cancelling returns to the screen that opened the confirmation: Trash with its filter and selection, or the picker with Trash selected.
Yes empties Trash through the task-storage operation. The request uses the Trash preview that the confirmation shows.

| Outcome | Interface result |
| --- | --- |
| `Emptied` | Returns to the screen that opened the confirmation and shows `Trash emptied`. The picker keeps Trash selected. |
| `Changed` with tasks in Trash | Keeps the confirmation open with the new count, selects No, and shows `Trash changed. Review the count and confirm again.` |
| `Changed` with an empty Trash | Returns to the screen that opened the confirmation and shows `Trash is empty` as an error, so the external update notice does not hide it. |

A refresh while the confirmation is open deletes no data. If Trash no longer matches the Trash preview that the confirmation shows, the refresh applies the matching `Changed` row.
A failed write preserves data and shows an error without reporting deletion.

#### Scenario: Empty Trash from Trash

- **WHEN** Trash is open and holds three tasks, and the user presses `D` and then `y`
- **THEN** none of the three tasks exists, Trash shows no tasks, and the message shows `Trash emptied`

#### Scenario: Empty Trash from the picker

- **WHEN** the picker has Trash selected, Trash holds two tasks, and the user presses `d` and chooses Yes
- **THEN** both tasks no longer exist and the picker stays open with Trash selected

#### Scenario: Count tasks hidden by a filter

- **WHEN** Trash holds five tasks, the filter `milk` shows two of them, and the user presses `D`
- **THEN** the confirmation shows 5 tasks

#### Scenario: Reconfirm a changed Trash

- **WHEN** the Empty Trash confirmation shows 2 tasks and another connection moves a task to Trash
- **THEN** after the next refresh the confirmation shows 3 tasks with No selected
- **AND** no task is deleted until the user confirms again

#### Scenario: Ignore Empty Trash outside Trash

- **WHEN** a user presses `D` in All tasks
- **THEN** no confirmation opens and no task changes

#### Scenario: Report an empty Trash

- **WHEN** Trash is empty and the user presses `D` in Trash or `d` on the Trash picker entry
- **THEN** no confirmation opens and the message shows `Trash is empty`

### Requirement: Suggest a list for a new task

Husker SHALL select a suggested list for a new task created from All tasks. The suggested list is the current list of the newest counted task, which is the counted task with the highest task ID.

A counted task is outside Trash and belongs to an accessible ordinary list. Open, done, and cancelled tasks count.
A task counts with its current list, even when it moved after creation.
How many counted tasks each list holds does not affect the suggestion. A filter applied to All tasks does not change which tasks are counted.
A task that another device created before a local task can get a higher ID when a sync inserts it, as the `device-sync` requirement Local IDs are never reused for another record defines. The suggestion still uses the highest task ID.
When no task is counted, the suggested list is the lowest-ID ordinary list.
The suggestion only sets the draft's initial List value. Choosing another list, undo, redo, and Save follow the requirement Choose a list for a draft by stable identity.
List views, the CLI `add` command, and the MCP `add_task` tool do not use the suggestion.

| Case | Suggested list |
| --- | --- |
| No task outside Trash | The lowest-ID ordinary list |
| The highest-ID task is in Trash | The list of the highest-ID counted task |
| The highest-ID counted task moved after creation | The list it is in now |
| Another list holds more counted tasks | The list of the highest-ID counted task |

#### Scenario: Suggest the list of the newest task

- **WHEN** 9 of the 10 newest tasks are in Labs, the newest task is in Private, and the user presses `n` in All tasks
- **THEN** the editor opens with Private in List and empty Title, Description, and Planned date

#### Scenario: Follow a newer task in another list

- **WHEN** the newest task is in Private, an agent then adds a task to Labs with the MCP `add_task` tool, and the user presses `n` in All tasks
- **THEN** the editor opens with Labs in List

#### Scenario: Ignore tasks in Trash

- **WHEN** task 13 is the highest-ID task and is in Errands and in Trash, task 12 is in Private and outside Trash, and the user presses `n` in All tasks
- **THEN** the editor opens with Private in List

#### Scenario: Count a closed task

- **WHEN** the newest task is a done task in Work and the user presses `n` in All tasks
- **THEN** the editor opens with Work in List

#### Scenario: Count a moved task by its current list

- **WHEN** the newest task was created in Inbox and later moved to Work, and the user presses `n` in All tasks
- **THEN** the editor opens with Work in List

#### Scenario: Fall back to the default list

- **WHEN** every task is in Trash and the user presses `n` in All tasks
- **THEN** the editor opens with the lowest-ID ordinary list in List

#### Scenario: Keep the list of a list view

- **WHEN** the newest task is in Work and the user presses `n` while viewing Private
- **THEN** the editor opens with Private in List

### Requirement: Sync in the background

Husker SHALL sync on a worker thread when the profile has sync settings, so that no key press waits for the network.
A profile has sync settings when its directory contains `sync.toml`, as the device-sync spec defines.
The interface opens with the local tasks before the first sync finishes.

| Trigger | Sync starts |
| --- | --- |
| Start | Immediately. |
| Local change | 60 seconds after the last commit to the database by any process. |
| Timer | 60 seconds after the previous sync ended. |
| Return from idle | On the first key, paste, or mouse event after 60 seconds without one. |
| F5 | Immediately. |
| Exit | Before the terminal is restored, only when the local database holds unsent changes. |

After a failed sync, the next attempt waits for the timer, F5, or a return from idle.
The exit sync shows `Syncing...`, or `Synkroniserer...` in Danish, and makes one attempt that ends within 10 seconds.
When the exit sync fails, Husker restores the terminal, writes a warning to stderr that the changes remain on this computer, and exits successfully.

The interface shows these localized messages. Each follows the requirement `Expire action messages after five seconds`.

| Event | English message | Shown as |
| --- | --- | --- |
| A sync changed local lists or tasks | `Synced changes from another device.` | Message |
| A sync created a conflict copy | `Sync kept both versions of a task. Search for #conflict.` | Message |
| A sync failed, once until a sync succeeds again | `Sync failed: REASON Your changes stay on this computer.` | Error |

REASON is a localized sentence for the failure kind.
The device-sync requirement `A failed sync keeps local data and hides the URL` lists the failure kinds.
A sync that changed nothing locally shows no message.
Sync never replaces text being entered and never changes the selected screen.

#### Scenario: Send a new task after a quiet minute

- **WHEN** the user creates a task and no process commits to the database for 60 seconds
- **THEN** Husker uploads the task without any key press

#### Scenario: Fetch when the user returns

- **WHEN** the user presses a key after five minutes without input
- **THEN** Husker starts a sync and handles the key without waiting for it

#### Scenario: Report a failure once

- **WHEN** the network is unavailable for ten minutes
- **THEN** the interface shows one sync failure message with the offline reason
- **AND** tasks stay editable

#### Scenario: Exit with unsent changes

- **WHEN** the user creates a task and quits ten seconds later
- **THEN** Husker shows `Syncing...`, uploads the task, and exits

#### Scenario: Exit without changes

- **WHEN** the user quits with no unsent changes
- **THEN** Husker exits without a network request

### Requirement: Keep the first visible group's heading on screen

Husker SHALL show the first visible task group's heading above its tasks in ordinary task views and History when the task area has at least two rows.
When the heading's natural position scrolls out of view, it occupies the top row of the task area.
The heading uses its existing localized label, date, count, and styling without a duplicate at its natural position.
Selection remains visible. Heading selection, mouse targets, and page counts follow the existing navigation rules.
With only one available row, Husker shows the selected task. Trash remains without headings.

#### Scenario: Return to the first Tomorrow task in a long list

- **WHEN** a user scrolls a list taller than the screen and returns to its first task, planned for tomorrow
- **THEN** Tomorrow, its date, and its group count appear above that task
- **AND** Danish uses the existing localized heading

#### Scenario: Scroll inside and between groups

- **WHEN** the viewport begins partway through a group
- **THEN** that group's heading appears once above its visible tasks
- **AND** when the first visible task belongs to the next group, the top heading identifies that group

#### Scenario: Preserve interaction after scrolling or resizing

- **WHEN** a user scrolls or resizes a grouped view and clicks a visible task
- **THEN** the displayed task is selected and clicking the retained heading changes nothing
- **AND** PageUp and PageDown count only displayed task rows

#### Scenario: Retain a History heading

- **WHEN** History scrolls into the middle of a status-date group
- **THEN** its existing status-date heading appears above the visible tasks

#### Scenario: Use a one-row task area

- **WHEN** a grouped view has only one row available for tasks
- **THEN** the selected task is visible without a retained heading

#### Scenario: Scroll Trash

- **WHEN** a user scrolls a Trash view taller than the screen
- **THEN** task rows appear without group headings

### Requirement: Filter list pickers by typing

Husker SHALL filter the entries of the list picker, the editor list picker, and the move-task picker by the text the user types while the picker is open.

A printable key adds its character to the picker filter. A printable key is a character key without Ctrl or Alt. Shift is allowed, and AltGr, which terminals report as Ctrl+Alt, also counts.
A printable key never runs an action in these pickers, even when the configuration binds it to one.
Backspace removes the last character of the picker filter. Backspace on an empty filter does nothing.
An entry matches when its visible name contains the filter text, ignoring case. The name excludes the count and the default marker. All tasks and Trash match by their localized names.
Matching entries keep their saved order. After each change that leaves filter text, the selection moves to the first match whose name starts with the filter text, or to the first match when none starts with it. When the filter becomes empty, the selected entry stays selected.
When no entry matches, the popup shows `No matching lists` in English or `Ingen lister passer` in Danish, and Open does nothing.
The popup's bottom border is empty while the filter is empty, and shows `Filter: ` followed by the filter text otherwise. The footer starts with `Type to filter` in English or `Skriv for at filtrere` in Danish, as the requirement Keep the display usable defines.
The popup keeps the height that the unfiltered entries need, so it does not jump while the user types.
Back with filter text clears the filter and keeps the selected entry selected. Back with an empty filter cancels the picker.
Every picker opens with an empty filter. Refresh, Help, and the language picker keep the filter text and the selected entry by identity.
Creating or renaming a list from the list picker clears the filter, so the saved list can be selected.
Mouse clicks and the wheel act on the displayed entries.

| Key in a list picker | Result |
| --- | --- |
| `a` to `z`, `A` to `Z`, digits, space, punctuation, and other characters | Add the character to the filter |
| Backspace | Remove the last filter character |
| Esc | Clear the filter, or cancel the picker when the filter is empty |
| Enter | Choose the selected displayed entry |
| Up, Down, Home, End, Left, Right, PageUp, PageDown | Move the selection among displayed entries |

#### Scenario: Pick a list by its first letters

- **WHEN** the picker shows All tasks, Inbox, Husker, Labs, and Trash and the user types `hu`
- **THEN** the picker shows only Husker, selected, and Enter opens `All tasks > Husker`

#### Scenario: Prefer a name that starts with the text

- **WHEN** the ordinary lists are `Shopping` and `Home` and the user types `ho` in the move-task picker
- **THEN** both lists match and Home is selected

#### Scenario: Type a letter that is also a shortcut

- **WHEN** the list picker is open with default bindings and the user types `j`, `k`, `n`, `r`, `d`, `l`, `q`, or `?`
- **THEN** the character is added to the filter and no selection move, list creation, rename, deletion, cancel, quit, or Help happens

#### Scenario: Clear the filter before closing

- **WHEN** the editor list picker has the filter `la` and the user presses Esc twice
- **THEN** the first Esc clears the filter and keeps the editor picker open, and the second Esc returns to the List selector with the draft unchanged

#### Scenario: Show that nothing matches

- **WHEN** the user types `zz` in the list picker and no entry name contains `zz`
- **THEN** the popup shows `No matching lists` and Enter keeps the picker open

#### Scenario: Keep the border empty until the user types

- **WHEN** English is selected and the user opens the list picker with `l`
- **THEN** the popup's bottom border shows no text and the footer starts with `Type to filter`
- **AND** typing `hu` shows `Filter: hu` in the bottom border

### Requirement: Color planning groups by date and status

Husker SHALL style the planning-group headings and task rows of All tasks and list views by group.

| Group | Heading | Task rows |
| --- | --- | --- |
| Earlier | Dark gray | Dark gray |
| Today | Bold black text on a yellow background | Bold |
| Tomorrow, the dated groups, and Sometime | Yellow | Default color |
| Done today and Done | Green | Dark gray |
| Cancelled today and Cancelled | Dark gray | Dark gray |

The selected row keeps the selection style: cyan, bold, and the `> ` marker.
A just-closed task held in its row keeps the dark gray style under its open heading.
History and Trash keep their styles: yellow headings in History, no headings in Trash, and task rows in the default color.

#### Scenario: Highlight today's tasks

- **WHEN** All tasks shows one task planned today and one planned tomorrow
- **THEN** the Today heading is bold black on yellow and its task row is bold
- **AND** the Tomorrow heading is yellow and its task row uses the default color

#### Scenario: Dim past and finished tasks

- **WHEN** Work shows an open task planned yesterday and a task done today
- **THEN** the Earlier heading and its row are dark gray
- **AND** the Done today heading is green and its row is dark gray

#### Scenario: Keep the selection visible on a dimmed row

- **WHEN** the selected task is in Earlier
- **THEN** its row is cyan and bold with the `> ` marker

### Requirement: Match day names in the task filter

The terminal task filter SHALL let an unquoted text term also match a task when the task's day name, read from the start of one of its words, starts with the term.

An unquoted text term is a text term that is not wholly quoted and does not start with `#`. Field terms such as `l:`, `due:`, and `s:` are not text terms.
The day name is the name of the day that the heading above the task's row shows, in the selected interface language. Each view takes it from a different date.

| View | Day names | Date the name comes from |
| --- | --- | --- |
| All tasks and list views | Earlier, Today, Tomorrow, and Sometime | The date group of the stored due date |
| History | Today and Yesterday | `status_changed_on`, the local date the task was closed |
| Trash | None | Trash has no headings |

In All tasks and list views, the date group comes from the stored due date and the current local date, as the Date groups requirement of the `planning-search` spec defines.

| Date group | `due:` value | English name | Danish name |
| --- | --- | --- | --- |
| Overdue | `overdue` | Earlier | Tidligere |
| Today | `today` | Today | I dag |
| Tomorrow | `tomorrow` | Tomorrow | I morgen |
| Soon | `soon` | None | None |
| Next | `next` | None | None |
| Sometime | `undated` | Sometime | Engang |

Soon and Next have no name to match, because their terminal headings show exact dates, such as `2026-11-20 Fri W47`.
A done or cancelled task in All tasks or a list view has the name of its date group. That is the heading its row shows while it is held, so a held row keeps matching.
In History, a task closed today has the name Today, or I dag in Danish. A task closed yesterday has the name Yesterday, or I går in Danish. A task closed on an earlier date or on an unknown date has no name.
Spaces separate the words of a name, so I dag has the words I and dag.
Two or more adjacent unquoted text terms form one phrase term when their text, joined by single spaces, is the start of a day name that the current view shows, in the selected language. Case is ignored.
Terms are adjacent when no other term stands between them in the filter text. A field term between two words keeps them apart, so `i l:home mo` stays the terms `i` and `mo`.
All tasks and list views check Earlier, Today, Tomorrow, and Sometime. History checks Today and Yesterday. Trash checks no names, so no phrase term forms there.
With Danish selected, `i g` forms a phrase term in History for I går, and stays two terms in All tasks, which has no I går heading. `i mo` stays two terms in History, which has no I morgen heading.
The filter reads the text terms from the left. At each term, the longest run of two or more terms that starts a day name forms one phrase term, and reading continues after that run.
A term that starts no such run stays a separate term. A wholly quoted term or a term that starts with `#` never joins a phrase term, so `"i" mo` stays two terms.
With Danish selected, `i mo` is one phrase term because I morgen starts with it, and `i d` is one phrase term because I dag starts with it. A single `i` stays one term and matches both names.
English day names have one word each, so English filters never form a phrase term. Terms that do not start a day name together, such as `buy milk` or `mo i`, stay separate terms.
A phrase term matches a day name when the lowercase name, read from the start of one of its words, starts with the lowercase phrase. It matches a title or description that contains the phrase, with one space between its words.
A one-word term matches a word when the lowercase word starts with the lowercase term. `to` matches Today and Tomorrow, `tod` matches only Today, and `day` matches no name.
A task matches an unquoted text term when its title or description contains the term, as the `planning-search` spec defines, or when its day name matches the term.
Every term must match, as the Combined filters requirement of the `planning-search` spec defines.
Wholly quoted terms and terms that start with `#` match only titles and descriptions.
Names of the language that is not selected do not match. With Danish selected, `dag` matches I dag, and `tod` matches no day name.
No other heading text matches. That includes weekday names, dates, week numbers, Unknown date, and the status headings Done today, Cancelled today, Done, and Cancelled.
When the interface language changes, an applied filter uses the names of the new language at once and keeps the selected task when it is still visible.

#### Scenario: Narrow from Today and Tomorrow to Today

- **WHEN** today is `2026-11-18`, English is selected, All tasks holds `Call mom` due `2026-11-18`, `Pay rent` due `2026-11-19`, `Book tickets` due `2026-11-20`, and `Fix the toaster` without a due date, and the user presses `/` and types `to`
- **THEN** `Call mom`, `Pay rent`, and `Fix the toaster` are listed, and `Book tickets` is not
- **AND** typing `d` to make `tod` leaves only `Call mom`

#### Scenario: Match Earlier and Sometime

- **WHEN** today is `2026-11-18`, English is selected, and All tasks holds `Renew passport` due `2026-11-17` and `Paint fence` without a due date
- **THEN** the filter `ear` lists `Renew passport`, and the filter `some` lists `Paint fence`

#### Scenario: Match a quoted term against task text only

- **WHEN** All tasks holds the tasks of the scenario Narrow from Today and Tomorrow to Today, English is selected, and the user applies `"to"`
- **THEN** only `Fix the toaster` is listed

#### Scenario: Match Danish names

- **WHEN** All tasks holds the tasks of the scenario Narrow from Today and Tomorrow to Today, Danish is selected, and the user applies `dag`
- **THEN** only `Call mom` is listed
- **AND** the filter `tomorrow` lists no task

#### Scenario: Apply a language change to an applied filter

- **WHEN** All tasks holds the tasks of the scenario Narrow from Today and Tomorrow to Today and is filtered by `dag` with English selected, so no task is listed, and the user chooses Danish with F3
- **THEN** `Call mom` is listed

#### Scenario: Keep a completed task under a date word filter

- **WHEN** English is selected, All tasks is filtered by `tom`, and the user completes `Pay rent`, due `2026-11-19`, with Space on `2026-11-18`
- **THEN** `Pay rent` stays listed as a held row under Tomorrow

#### Scenario: Match the day a task was closed in History

- **WHEN** today is `2026-11-18`, English is selected, `Pay rent` due `2026-11-19` was completed on `2026-11-18`, `Call mom` due `2026-11-18` was completed on `2026-11-17`, and History is filtered by `tod`
- **THEN** only `Pay rent` is listed
- **AND** the filter `yes` lists only `Call mom`, and the filter `tom` lists no task

#### Scenario: Match only task text in Trash

- **WHEN** English is selected, Trash holds `Call mom` due today and `Fix the toaster` without a due date, and the user applies `to`
- **THEN** only `Fix the toaster` is listed

#### Scenario: Match a Danish name typed as two words

- **WHEN** today is `2026-11-18`, Danish is selected, All tasks holds `Pay rent` due `2026-11-19` and `Configure model source` due `2026-11-18`, and the user presses `/` and types `i mo`
- **THEN** only `Pay rent` is listed, because `i mo` starts I morgen and no title contains `i mo`
- **AND** the filter `i` lists both tasks

#### Scenario: Keep other words separate

- **WHEN** Danish is selected, All tasks holds `Buy oat milk` without a due date, and the user applies `buy milk`
- **THEN** `Buy oat milk` is listed, because `buy` and `milk` do not start a day name together and each matches the title

### Requirement: Select the start item when no task is known

Husker SHALL select the start item of a task view whenever it shows rows without a known task to select.

The requirement Wrap keyboard selection and jump to boundaries defines the start item. In All tasks and list views, it is the first task whose row is not under the Earlier heading, or the first task when every visible task is under Earlier. In History and Trash, it is the first task.
A known task is a task that was selected or saved for the view and is still among its visible results.
A filter edit and Enter in the filter input have no known task. They select the start item of the matching tasks even when the selected task still matches.
A refresh, Esc in the filter input, and a language change keep the row position when the selected task leaves the results. They do not select the start item in that case.
A view has saved state in two cases: All tasks after the user leaves it for a list view or Trash, and the view from which History was opened. The requirements Restore All tasks after visiting a scoped view and Review retained completed and cancelled tasks define that state.
The following table lists each situation and the task that Husker selects.

| Situation | Selected task |
| --- | --- |
| Husker starts | The start item of All tasks |
| A list view, Trash, or History opens without saved state | The start item |
| A view returns to its saved state, and the saved task is visible | The saved task |
| A view returns to its saved state, and the saved task is no longer visible | The start item |
| The current list is deleted, and All tasks returns to its saved state | The saved task when visible, otherwise the start item |
| A refresh finds rows in a view that had no selected task | The start item |
| A refresh while a task is selected | The selected task, or the same row position when the task left the results |
| An edit in the filter input leaves valid filter text | The start item of the matching tasks |
| Enter applies valid filter text | The start item of the matching tasks |
| Esc closes the filter input | The task selected before the input opened, or that row position when the task is gone. The start item when no task was selected. |
| The interface language changes | The selected task, or the same row position when the task left the results. The start item when no task was selected. |
| Back clears an applied filter | The selected task when still visible, otherwise the start item |
| Choosing the current scope in the list picker | The selected task stays selected |

An empty view has no selection. Selecting the start item changes no stored data and does not end a held row.

#### Scenario: Start at today's first task

- **WHEN** Husker starts and All tasks shows `Old report` under Earlier, `Pay rent` under Today, and `Someday` under Sometime
- **THEN** `Pay rent` is selected

#### Scenario: Select the start item while typing a filter

- **WHEN** All tasks shows `Work earlier` under Earlier and `Work soon` under a later date, and the user presses `/` and types `work`
- **THEN** `Work soon` is selected after each letter
- **AND** `Work soon` stays selected after Enter

#### Scenario: Replace a saved task that is gone

- **WHEN** All tasks shows `Old report` under Earlier, `Pay rent` under Today, `Call the bank` under Tomorrow, and `Someday` under Sometime. The user leaves All tasks for Work with `Call the bank` selected, `Call the bank` moves to Trash, and the user presses Esc in Work
- **THEN** All tasks returns with `Pay rent`, its start item, selected

#### Scenario: Return to a saved task that is still visible

- **WHEN** the user leaves All tasks for Work with `Someday` selected and presses Esc in Work
- **THEN** All tasks returns with `Someday` selected

#### Scenario: Clear a filter whose selected task is not in the default results

- **WHEN** All tasks holds `Old report` under Earlier and `Pay rent` under Today, the user filters it by `s:done`, and selects `Filed taxes`, which was completed last week
- **THEN** Esc clears the filter and selects `Pay rent`, because the default results do not show `Filed taxes`

#### Scenario: Fill an empty view

- **WHEN** the Later list is empty and open, and a refresh brings `Later old` under Earlier and `Later today` under Today
- **THEN** `Later today` is selected
- **AND** after the user selects `Later old`, a later refresh keeps `Later old` selected

### Requirement: Find web addresses in task text

Husker SHALL find a web address in a task title or description wherever `http://` or `https://` appears in any letter case with at least one character after `://`.

The scheme counts only at the start of the title or description, or after a character that is not a Unicode letter or number. So `æhttps://example.com` and `½https://example.com` have no address.
The address ends before the first of these characters: Unicode whitespace, including a no-break space, a control character, `<`, `>`, `"`, or a backtick.
Husker then removes the last character of the address while this table says to remove it. After each removal, Husker checks the new last character.

| Last character | Removed when |
| --- | --- |
| `.` `,` `:` `;` `!` `?` `'` `*` | Always |
| `)` | The address has more `)` than `(` |
| `]` | The address has more `]` than `[` |
| `}` | The address has more `}` than `{` |

If nothing follows `://` once the trailing characters are removed, the text is not an address.
Other schemes, such as `mailto:` and `ftp://`, and addresses without a scheme, such as `www.example.com`, are not addresses.

#### Scenario: Leave out a full stop and a closing parenthesis

- **WHEN** a description contains `(see https://example.com/a.)`
- **THEN** the address is `https://example.com/a`

#### Scenario: Keep balanced parentheses

- **WHEN** a title contains `Read https://en.wikipedia.org/wiki/Rust_(programming_language), then decide`
- **THEN** the address is `https://en.wikipedia.org/wiki/Rust_(programming_language)`

#### Scenario: Ignore a scheme inside a word

- **WHEN** a title contains `xhttps://example.com`
- **THEN** the title has no address

#### Scenario: Ignore a scheme with nothing after it

- **WHEN** a title contains `https://`
- **THEN** the title has no address

### Requirement: Mark web addresses as terminal hyperlinks

Husker SHALL draw every visible cell of a web address in a task title or description as an underlined OSC 8 hyperlink to the whole address.

The requirement Find web addresses in task text defines a web address.
Husker marks addresses in these places:

| Place | Text |
| --- | --- |
| Task rows in All tasks, list views, History, and Trash | The title |
| The task editor's Title field | The draft title |
| The task editor's Description field | The draft description |
| The F4 copy view | The title and description |

Each visible cell links to the whole address, even when the address wraps across rows, scrolls partly out of view, or is cut off at the window edge.
A glyph that shares its cell with a following zero-width glyph stays plain. The other cells of the address stay hyperlinks.
The hyperlink target is the UTF-8 address with every byte outside `!` to `~` (0x21 to 0x7E) written as `%` and two uppercase hexadecimal digits.
Cells of the same target share one OSC 8 `id`, so terminals can highlight the whole address on hover.
Marking an address does not change the displayed characters, the cursor, wrapping, scrolling, mouse hit regions, or the stored text.
List names, the filter input, pickers, dialogs, the header, and the footer have no hyperlinks.
Opening an address is the terminal's action, such as Cmd+Shift+click in Ghostty on macOS while Husker captures the mouse. Husker adds no key or click to open an address.

#### Scenario: Open a wrapped address in the editor

- **WHEN** the Description field wraps `https://example.com/a/very/long/path` across two visual rows
- **THEN** the cells of the address on both rows are underlined and link to `https://example.com/a/very/long/path`

#### Scenario: Open an address cut off in a task row

- **WHEN** the task row of `Book https://example.com/reservations/2026/table-for-four` is wider than the window
- **THEN** the visible cells of the address are underlined and link to `https://example.com/reservations/2026/table-for-four`
- **AND** the visible characters of the row are the same as without the hyperlink

#### Scenario: Encode non-ASCII characters in the target

- **WHEN** a description contains `https://da.wikipedia.org/wiki/Æble`
- **THEN** the cells show `https://da.wikipedia.org/wiki/Æble`
- **AND** the hyperlink target is `https://da.wikipedia.org/wiki/%C3%86ble`

#### Scenario: Leave other text plain

- **WHEN** a task row shows a status marker, a list name, the title `Call Anna about https://example.com`, and a planned-date suffix
- **THEN** only the cells of `https://example.com` are hyperlinks
- **AND** the status marker, the list name, `Call Anna about `, and the planned-date suffix are plain cells
