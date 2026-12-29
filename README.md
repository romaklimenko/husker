# Husker

Husker is a local todo app for people who manage tasks from a terminal.
Use the keyboard to capture tasks, organize lists, and choose a planned date.
English and Danish interface text are included.

## Build and start Husker

Install Rust 1.88 or newer, then run these commands from this directory:

```text
cargo install --path . --locked
husker
```

Husker opens All tasks and selects your first task for today. Open tasks
planned before today stay above it under Earlier. If nothing is planned
for today, Husker selects the first task after Earlier.
Press `n`, type a title, and press Enter to save.
The new task starts in the same list as the newest task outside Trash,
even if an agent or `husker add` created that task. In a new profile, it
starts in Inbox. See [Start a new task in the right list](docs/usage.md#start-a-new-task-in-the-right-list).

While you write, press Ctrl+L to choose a list or Ctrl+P to open the
calendar. For example, press `n`, type `Pay rent`, press Ctrl+P, type
`+3`, and press Enter. The editor returns to Title with the date set to
three days from today. Press Ctrl+S to save.

On an existing task, press `e` to edit Title or Enter to edit Description.
Press `o` to start another task with the same list and date.
Press `:` to search commands, `?` or F1 for Help, or `q` to quit.

With a task selected, press Space to mark it done, `t` for today, `T` for
tomorrow, `w` for next Monday, or `x` to clear its planned date. These
changes save immediately. Press `u` to undo the last one.

For other dates, press `p` to [open the calendar](docs/usage.md#plan-a-task-with-the-calendar).
For the Monday after next, press `w` for next Monday, then `j` to move
down one week. Check the date and press Enter. Esc cancels.

Press `m` to move a task to another list. To repeat a date or move,
select another task and press `.`. To [change several tasks together](docs/usage.md#change-several-tasks-together),
press `v` on each one, then choose a date, press `m`, or press Space.
One `u` undoes the whole change.

Run the installed `husker` command while someone edits or builds the repository.
On Windows, you can select that copy explicitly:

```powershell
& "$env:USERPROFILE\.cargo\bin\husker.exe"
```

The installed copy leaves the repository's build executable free to replace.
Close Husker and disconnect its MCP clients before running `cargo install` again.
An agent that connects through the [online server](#use-husker-online) starts
no local Husker process, so it can stay connected.
For an existing profile, follow [Update an existing profile](docs/usage.md#update-an-existing-profile).

Your tasks stay on your computer in `~/.husker/tasks.db`, unless you set up
[sync between computers](#sync-between-computers). A new profile starts
with an Inbox list. Use `--profile DIRECTORY` to keep another collection of
tasks:

```text
husker --profile ./work-tasks
```

## Use commands from scripts

Create and find tasks without opening the interface:

```text
husker add "Buy milk #shopping"
husker tasks "milk #shopping"
husker --json tasks
```

Commands print persistent task IDs. Use the ID printed by `add` with `show`,
`edit`, `done`, `cancel`, `reopen`, `trash`, or `restore`.
Run `husker --help` or `husker edit --help` for the available options.

## Connect an agent

Register `husker mcp --list Private` as a local stdio MCP server in your agent's
client settings. Replace `Private` with an existing list name.
Every tool is restricted to that list, including searches and Trash.
Add `--read-only` if the agent should only read tasks.

Use one Husker installation for several projects. Each project can start its
own MCP process with a different `--list` while using the same task database.
Configure Claude Code through a local registration or a shared `.mcp.json`.
Configure Codex through the project's `.codex/config.toml`.
Read [Connect an agent to Husker](docs/mcp.md#use-one-installation-across-projects)
for project setup, custom profiles, and access settings.

An agent can also reach your tasks over HTTPS, without a Husker process on
its computer. See [Use Husker online](#use-husker-online).

## Sync between computers

Husker can keep the same lists and tasks on several computers. It stores
them in one file in Azure Blob Storage that you create in your own Azure
subscription. Each computer keeps its own `tasks.db` and works without a
network.

Sync is off by default. To turn it on, create `sync.toml` in your profile
directory with the URL of that file, then run `husker sync`:

```toml
url = "https://<account>.blob.core.windows.net/husker/tasks.json?<token>"
```

After that, the terminal interface and writable MCP servers sync in the
background. Commands such as `husker add` do not sync. Run `husker sync`
after them.

Read [Sync tasks between computers](docs/sync.md) to create the storage,
add a second computer, and see what happens when two computers change the
same task. The URL is a password, so keep `sync.toml` out of repositories.

## Use Husker online

Husker can run as a server in your own Azure subscription, the online
server. An agent then connects to an HTTPS address and starts no Husker
process on your computer. On Windows, a running `husker mcp` process locks
`husker.exe`, so `cargo install` fails while an agent is connected. With
the online server, the agent stays connected while you install a new build.

The online server reads and writes the sync file, so set up
[sync between computers](#sync-between-computers) first. Your computers
keep their own `tasks.db` and receive changes from the online server at
their next sync.

Deploy the server from PowerShell on Windows or on a Mac, then create an
access token for the agent. On a Mac, run the script with `pwsh`:

```text
./deploy/azure/deploy.ps1 -Subscription <subscription> -ResourceGroup husker -SyncAccount <account> -App <app> -CreatePolicy
husker token --name claude-code --url https://<app>.azurewebsites.net
```

The first deployment is read-only. Run the script again with `-AllowWrites`
after you checked what the agent reads. An access token reaches every list,
or one list with `--list NAME`. It stops working after 365 days, or after
the number of days you give with `--days`.

From Husker 0.18.0, the online server also serves a page for your phone
at `https://<app>.azurewebsites.net/`. Pair the phone once from your
computer:

```text
husker pair --url https://<app>.azurewebsites.net
```

`husker pair` shows a QR code in the terminal. Scan the QR code with the
phone, and the page opens on All tasks with the headings of the terminal.
On the page you add tasks, mark them done, plan them, edit them, and move
them to another list or to Trash. Tap a web address in a task to open
it in a new browser tab. The page needs a connection to save a change.
A task that you add while the server cannot be reached, or cannot save,
stays on the phone, and the page sends it when the server answers again.

Read [Use Husker online](docs/online.md) to deploy the server, connect
Claude Code or Codex, pair a phone, limit an agent or a phone to one list,
and revoke access. The access token is a password, and `online.toml` in
your profile directory holds the key that creates access tokens. Keep both
out of repositories.

## Configure the interface

Press F3, choose English or Dansk, and press Enter to change the interface
language. Husker saves the choice for the next launch. Esc cancels the picker.
An open task draft stays intact. The language shortcut is listed in Help (`?`).

Create or edit `config.toml` in your profile directory to override shortcuts:

```toml
language = "da"

[keys]
quit = ["ctrl+q"]
```

The language picker keeps existing shortcuts and comments in that file.
Run `husker config --example` to print all default settings.
Use `--config FILE` to read an existing configuration file from another path.
If you switch keyboard layouts, set [`russian_navigation = true`](docs/usage.md#navigate-with-a-russian-keyboard-layout)
above `[keys]` to use `о` and `л` for `j` and `k`.

Read [Use Husker](docs/usage.md) for the editor, date groups, search syntax,
History, Trash and permanent deletion, moving tasks, undo, list removal,
configuration, and backups.

Click a task to select it or double-click to edit it. Press F4 to open plain
task text for copying.

Husker underlines web addresses that start with `http://` or `https://` in
task titles and descriptions. In Ghostty on macOS, hold Cmd and Shift and
click an address to open it. Read [Open web addresses in tasks](docs/usage.md#open-web-addresses-in-tasks)
for other terminals and for tmux.

Press `r` or F5 in All tasks or a list view to refresh after another
process changes tasks. F5 refreshes on every screen. In the task editor,
the filter input, and the list pickers, `r` types the letter, so use F5
there. In Trash, `r` restores the selected task, and in History it reopens
the task.
Action messages and errors clear after five seconds. External-update notices
stay until you refresh. The notice names the keys that work on the current
screen, such as `r / F5 Refresh data` in All tasks or `F5 Refresh data` in
the task editor.

Press `/` and type to filter the tasks. The task rows narrow while you
type, and Husker selects the first matching task after Earlier. Press
Enter to keep the filter, or Esc to go back to the filter you
had before you pressed `/`. If the text isn't a valid filter yet, such as
`"milk` with no closing quote, the input border turns red and the rows keep
the last valid results. Read [Find tasks](docs/usage.md#find-tasks) for the
filter syntax.

A word in the filter also matches the date groups Earlier, Today,
Tomorrow, and Sometime by name, in the language you chose with F3. For
example, `tod` lists the tasks planned for today and any task whose text
contains `tod`. In Danish, `dag` lists today's tasks through the name
I dag. Words in a row that start a name count as one phrase, so `i mo`
lists tomorrow's tasks through I morgen. Put the word in double quotes,
such as `"tod"`, to search only titles and descriptions.

In All tasks and list views, the Today heading is bold black on yellow, and
today's tasks are bold. Earlier, Done, and Cancelled are dimmed. Their task
rows are dark gray. The Done headings are green, and the Earlier and
Cancelled headings are dark gray. The selected task stays cyan and bold.

Task rows use the full width. Press Enter to read or edit the description.
Long descriptions wrap in the editor without adding line breaks to your text.
Use Ctrl+Left and Ctrl+Right to move by word, Shift with movement keys to
select text, Ctrl+C to copy the selection, and Ctrl+Z to undo typing.
The editor heading shows an existing task's ID.

Use Up/Down or `k`/`j` to move through tasks. Up on the first task and
Down on the last task keep that task selected. PageUp and PageDown move by
one screen. Press `z` to collapse the current group to its heading.
Press `z` again to show its tasks.

In All tasks and list views, Left, Home, or `g` skips the tasks under
Earlier and selects the first task after them. Right, End, or `G` skips
the done and cancelled tasks at the bottom and selects the last open task.

For example, suppose All tasks shows `Old report` under Earlier,
`Pay rent` under Today, `Call the bank` under Tomorrow, and `Filed taxes`
under Done today. Press Left to select `Pay rent`. Press Right to select
`Call the bank`. Press Down to reach `Filed taxes`. Press Down again, and
`Filed taxes` stays selected, because it's the last task. Press Left to
return to `Pay rent`, then Up to reach `Old report`. Press Up again, and
`Old report` stays selected, because it's the first task.
If every task is under Earlier, Left selects the first task. If no task is
open, for example with the filter `s:done`, Right selects the last task.

When Husker starts, when you open a list, and after you type or apply a
filter, Husker selects the first task after Earlier for you. It does the
same when you clear a filter or return to All tasks and the task you had
selected is gone. A refresh keeps the selected task. See
[Jump past Earlier to today's tasks](docs/usage.md#jump-past-earlier-to-todays-tasks)
and [Jump to the last open task](docs/usage.md#jump-to-the-last-open-task).

The same keys work in History and Trash, which have no Earlier heading.
There, Left, Home, or `g` selects the first task, and Right, End, or `G`
selects the last task, whatever its status. Up and Down stop at the first
and last task there too. In the list pickers and the F3 language picker,
Up and Down stop at the first and last entry. In the language picker, Up
selects English and Down selects Dansk. In the list pickers, letters type
into the picker's filter, so use the arrow keys, Home, End, PageUp, and
PageDown there.
Left and Right keep their cursor and scrolling controls in text fields and
the F4 copy view.
Ctrl+C quits from a task view, History, or the list picker.

Press `l` to open the list picker over your tasks. Choose a list to show a
view such as `All tasks > Work`. If that view has a filter applied, Esc
clears the filter first. Otherwise Esc returns to All tasks with the filter,
selected task, and scroll position you had there.
All tasks is the first picker entry and Trash is last.
All tasks and all-list History prefix task titles with their list, such as
`[Work] Review`. A view scoped to Work does not repeat that label.

Type in the list picker to find a list. Only lists whose name contains the
text stay, ignoring case, and the first name that starts with it is selected. For example,
press `l`, type `hu`, and press Enter to open Husker. The same works when
you choose a list in the task editor and when you move a task with `m`.
Backspace removes the last character. Esc clears the typed text, and a
second Esc closes the picker.

Because letters type in the picker, list management uses Ctrl keys. Press
Ctrl+N to create a list and Ctrl+R to rename the selected one. Press
Delete or Ctrl+D on a list to review its removal, then `y` to confirm.
After confirmation, every task moves to the default list and only the list
is removed. Press F1 for Help and Ctrl+C to quit while the picker is open.
Before Husker 0.19.0, `n`, `r`, and `d` created, renamed, and removed lists
in the picker, and `?` and `q` opened Help and quit. Those characters now
type into the filter. If your `config.toml` sets `new_list`, `rename_list`,
or `delete_list`, see [Update an existing profile](docs/usage.md#update-an-existing-profile).

Use Alt+Up and Alt+Down in the picker to arrange ordinary lists. Clear the
typed text first, because lists don't move while the picker is filtered.
The default list stays first among them and is marked as the default. Husker remembers their order.
On a Mac, Alt is the Option key. To use Option+Up and Option+Down in Terminal.app,
[let an Option key act as Meta or add two key mappings](docs/usage.md#use-optionarrows-in-macos-terminal).
In All tasks and list views, `K` and `J` reorder tasks without Terminal
settings changes. In the list picker, `K` and `J` type text.

Press `d` on a task to move it to Trash. Choose Trash in the list picker
and press `r` to restore the selected task. To remove tasks for good, press
`d` in Trash to delete the selected task forever, or `D` to empty Trash.
Delete or Ctrl+D on the Trash entry in the list picker also empties Trash. Husker
asks you to confirm each of these, and a task deleted forever cannot be
restored or undone.

## Current scope

Husker supports local lists and tasks, plain text descriptions, planned dates,
Trash with restore and permanent deletion, one-step undo of task actions, mouse navigation,
configurable action keys, JSON commands, and local MCP tools.
Optional sync keeps the lists and tasks of several computers the same
through one file in Azure Blob Storage. Azure Blob Storage is the only
storage that sync supports. Settings in `config.toml` are not synced.
The optional online server gives agents the same MCP tools over HTTPS. It
needs sync, and its deployment script supports Azure Functions only. The
online server also serves a page for a phone. The page shows All tasks,
History, and Trash. On the page you can add a task, mark it done, cancel
it, reopen it, plan it, edit its text, and move it to another list or to
Trash. Web addresses in tasks are links on the page. The page needs a
connection to save a change. A new task is the exception: the phone
keeps it and sends it when the server answers again.
The page cannot manage lists, reorder tasks, search, or delete a task
forever.
Write `#words` in titles or descriptions when useful.
Search treats those words as ordinary text.
Concurrent task edits use version checks so an older edit cannot silently
overwrite a newer save.
Open tasks planned before today appear under Earlier, or Tidligere in Danish.
Future open tasks appear under their exact planned dates. Every heading shows
the number of tasks in its group. Today and Tomorrow headings also show the
date, weekday, and ISO week. As you scroll, the first visible group's heading
stays above its tasks in task views and History. Open tasks without dates
appear under Sometime, or Engang in Danish. Tasks completed or cancelled
today appear in Done today or Cancelled today after the open tasks. If
you press Space on a single task without marks, the completed task keeps
its row, dimmed, until you change the view.
Press `h` to see older completed and cancelled tasks in History. Press `r`
there to reopen a task. Same-day completions use their recorded completion
times, newest first. History headings show completion or cancellation dates.
Open the editor to see a historical task's Planned date. History retains
current task records, not every past edit or status change.

Recurrence, reminders, subtasks, priorities, and an event log are not
included. Permanent deletion is available only in the terminal
interface. No command, MCP tool, or action on the phone page deletes a
task forever.

## Work on the project

Read [AGENTS.md](AGENTS.md) for repository instructions.
Substantial features use [OpenSpec](https://github.com/Fission-AI/OpenSpec).
The behavior specs live under `openspec/`.
Read [Build and check Husker](docs/development.md) for the verified workflows
and the first performance measurement.

Run these checks after changing the application:

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
openspec validate --all --strict
```

After a change to the phone page in `web/`, also run its tests. They need
Node.js 20 or newer and no install step:

```text
node --test web/logic.test.mjs
node --test web/app.test.mjs
```
