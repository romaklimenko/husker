## ADDED Requirements

### Requirement: Configure keyboard planning

Husker SHALL expose the following configurable terminal shortcuts with English and Danish labels in Help.

| Action | Default | Scope |
| --- | --- | --- |
| `plan` | `p` | Tasks and History |
| `edit_title` | `e` | Tasks and History |
| `new_related` | `o` | Tasks |
| `mark` | `v` | Tasks and History |
| `repeat` | `.` | Tasks and History |
| `fold` | `z` | Tasks and History |
| `commands` | `:` | Tasks, History and Trash |
| `pick_date` | Ctrl+P | Editor |
| `pick_list` | Ctrl+L | Editor |

Tasks means All tasks and ordinary lists. A configured binding takes priority over a conflicting new default. Explicit conflicts in one mode remain errors. The editor displays the date and list shortcuts beside those fields.

#### Scenario: Preserve an older binding

- **WHEN** an existing profile contains `planned = ["p"]`
- **THEN** `p` still opens All tasks and the calendar command remains available in the palette

### Requirement: Navigate with a Russian keyboard layout

Husker SHALL offer opt-in Russian keyboard equivalents for navigation without changing text input.

The root setting `russian_navigation` defaults to false. When true, Husker adds these aliases if the corresponding Latin navigation key is active and the Cyrillic key is free.

| Alias | Latin key |
| --- | --- |
| `о` | `j` |
| `л` | `k` |
| `п` | `g` |
| `П` | `G` |

In the calendar the setting adds `р` and `д` for day movement and `о` and `л` for week movement. These follow the physical positions of `h`, `l`, `j` and `k`.

#### Scenario: Type in the list filter

- **WHEN** Russian navigation is enabled and the user types `о` in a list picker
- **THEN** the letter enters the filter even though it moves down in task navigation
