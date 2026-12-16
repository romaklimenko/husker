## MODIFIED Requirements

### Requirement: The page shows All tasks first and changes tasks with a tap

The phone page SHALL open on the view All tasks and offer the actions in this table.

| Action | How |
| --- | --- |
| Filter by list | A list selector in the header above the rows. The page hides the rows of other lists and counts each group again. |
| Add a task | A text field and a list selector in a floating bar at the bottom of the screen. The list selector starts on the filtered list, or else on `suggested_list`. A list the user chooses there stays chosen until the filter or the view changes. |
| Close or reopen a task | A tap on the row's checkbox, or a button in the sheet. |
| Open a task | A tap on the row outside a web address. A sheet shows the title, the description, the planned date, and the list. The sheet opens without a text field in focus, so the phone's keyboard stays closed. |
| Set the planned date | In the sheet: a button for Today, Tomorrow, Next Monday, or no date. Or a date in the date field, sent with Save. |
| Move to another list | In the sheet: a list selector. |
| Edit the text | In the sheet: the title and description fields and Save. |
| Cancel a task | A button in the sheet. |
| Move a task to Trash | A button in the sheet. The page then offers Undo for a few seconds. |
| See History and Trash | In the menu. Trash restores a task. History opens a task's sheet. |
| Show more rows | In History and Trash, a button under the rows requests the next page. |
| Refresh | A button. The page also refreshes when it becomes visible again and when the phone reports a connection again. |
| Change the language, sign out | In the menu. The menu also names the pairing: the name, the expiry date, and the ID of the access token. |

A task row whose description holds non-whitespace text shows a subtle decorative note indicator without changing the row's accessible text.
The page shows a status change in All tasks before the request returns. When the request fails, the page restores the row and shows a message. Every other change dims its row until the answer arrives.
In All tasks, a task that the user closes, cancels, or reopens stays in its row until the next refresh, whether the user tapped the checkbox or a button in the sheet. In History, a reopened task leaves the view at once.
A change that keeps the row in its place requests `view=none` and puts the `task` of the answer into the row. The page then counts the open tasks of each list again.
A row with a change under way is dimmed. The page accepts no second change of that row and does not open its sheet until the answer arrives.
The page keeps the last answer for All tasks on the phone and shows it at once when it opens. It then requests the current view. A kept view that the page cannot draw is dropped.
In History and Trash, a refresh and a change request as many rows as the page shows, up to 200, so the rows that Show more loaded stay.
When the access allows no changes, the page shows the rows, disables the checkboxes, and hides the other controls that change tasks.
When a change gets no answer, the page restores the row, says that the change may not be saved, and requests the view again.

#### Scenario: Close a task with one tap

- **WHEN** the user taps the checkbox of an open task
- **THEN** the row shows as done at once, and the page sends `{"status": "done"}` for the task with `view=none`
- **AND** the row stays under its heading until the next refresh

#### Scenario: Indicate a task with a description

- **WHEN** a task has a non-empty description and another task has an empty description
- **THEN** the first row shows the decorative note indicator and the second row does not
- **AND** neither row changes its title or metadata text

#### Scenario: Close a task from its sheet

- **WHEN** the user opens a task in All tasks and taps the button that marks it done
- **THEN** the sheet closes, and the row shows as done under the heading it had

#### Scenario: Undo a move to Trash

- **WHEN** the user moves a task to Trash and taps Undo
- **THEN** the page sends `{"deleted": false}` for the task and the row returns

#### Scenario: Show the last view while the server starts

- **WHEN** the user opens the page after a pause in which the online server stopped
- **THEN** the page shows the kept view at once and replaces it when the current view arrives

#### Scenario: Keep the rows of History after a refresh

- **WHEN** History shows 130 rows after Show more, and the user refreshes
- **THEN** the page requests `limit=130` and shows 130 rows

### Requirement: The page keeps its sheets above the keyboard

The phone page SHALL keep an open sheet, the menu, the bottom quick-add bar, and its message above the on-screen keyboard of the phone, where the browser reports the visible part of the page.
The page measures the keyboard only while the page is not zoomed.

#### Scenario: Type a description

- **WHEN** the user taps the description field of a sheet and the keyboard covers the lower 320 pixels of the page
- **THEN** the sheet ends 320 pixels above the bottom of the page

#### Scenario: Type a new task

- **WHEN** the user taps the quick-add text field and the keyboard covers the lower 320 pixels of the page
- **THEN** the quick-add bar rests above the keyboard
