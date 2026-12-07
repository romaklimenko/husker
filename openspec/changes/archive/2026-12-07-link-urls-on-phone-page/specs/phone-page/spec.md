## ADDED Requirements

### Requirement: The page links web addresses in rows

The phone page SHALL draw each web address in the title of a row in All tasks, History, and Trash as a link to that address.
The terminal-interface requirement `Find web addresses in task text` defines which text is a web address.
The link shows the address as the task holds it, underlined. The rest of the title stays plain text, and the text of the row does not change.
A tap on the link opens the address in a new browser tab or window, as the requirement `The page opens links in a new tab` defines. A tap elsewhere on the row opens the task's sheet. The checkbox and the Restore button keep their own actions.
The row of a new task that the server has not confirmed yet shows its title as plain text.
The control that opens the sheet has the title and the list or date line of the row as its name for assistive technology.

#### Scenario: Open an address from a row

- **WHEN** a task has the title `Read https://example.com/a.` and the user taps the address in its row
- **THEN** the browser opens `https://example.com/a` in a new tab, and the sheet does not open

#### Scenario: Open the sheet next to an address

- **WHEN** a task has the title `Read https://example.com/a.` and the user taps the word `Read` in its row
- **THEN** the sheet of the task opens, and no tab opens

#### Scenario: Keep a title without an address

- **WHEN** a task has the title `Call www.example.com`
- **THEN** the row shows the title as plain text with no link

### Requirement: The sheet lists the web addresses of its task

The phone page SHALL show, below the Description field of a sheet, a list with the label `Links`, in English and in Danish, that holds a link to each web address in the Title and Description fields.
The list holds the addresses of the Title field first, then those of the Description field, in the order they appear. An address that appears more than once is listed once.
The list follows the text that the fields hold now, including text that the user typed and has not saved. It changes while the user types.
The list is hidden when the fields hold no web address. It shows in a sheet that cannot save too: in Trash, and when the access allows no changes.
A tap on a link opens the address as the requirement `The page opens links in a new tab` defines. Signing out empties the list.

#### Scenario: List a repeated address once

- **WHEN** a task has the title `Read the article` and the description `See https://example.com/a and https://example.com/a`, and the user opens its sheet
- **THEN** the sheet shows `Links` with one link to `https://example.com/a`

#### Scenario: Follow the typing

- **WHEN** the user types ` https://b.dk` at the end of the Title field of a task whose Title and Description fields hold no web address
- **THEN** the `Links` list shows a link to `https://b.dk` before the user saves

### Requirement: The page opens links in a new tab

The phone page SHALL open every link to a web address with `target="_blank"` and `rel="noopener noreferrer"`.
The phone page stays open with its rows, the open sheet, if any, and the text in its fields. Opening a link sends no request to the online server and changes nothing in the sheet. The linked site cannot reach the phone page and gets no `Referer` header from it.
The link goes to the address as the task holds it. The browser encodes characters outside ASCII, such as `Æ`, when it opens the address.

#### Scenario: Return after opening a link from the sheet

- **WHEN** the user types a new description in the sheet, taps a link in the `Links` list, and returns to the phone page
- **THEN** the sheet is open and the Description field holds the typed text

## MODIFIED Requirements

### Requirement: The page shows All tasks first and changes tasks with a tap

The phone page SHALL open on the view All tasks and offer the actions in this table.

| Action | How |
| --- | --- |
| Filter by list | A list selector above the rows. The page hides the rows of other lists and counts each group again. |
| Add a task | A text field and a list selector above the rows. The list selector starts on the filtered list, or else on `suggested_list`. A list the user chooses there stays chosen until the filter or the view changes. |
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
