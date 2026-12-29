## ADDED Requirements

### Requirement: Apply versioned task edits together

Husker SHALL commit all changes to a marked selection in one SQLite transaction, or none if any check or write fails.

Check write access, current membership, expected versions and list destinations inside the write path. Reject deleted tasks. Skip unchanged values after validation. Increment each changed version once. Undo checks the resulting versions and restores previous values including status timestamps in one transaction.

#### Scenario: Reject a stale batch

- **WHEN** a second connection changes the last of three marked tasks before the user applies a date
- **THEN** the first two tasks keep their dates and versions and the external edit remains intact
