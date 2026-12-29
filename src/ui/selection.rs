use super::*;

pub(super) fn allowed_with_marks(action: Action) -> bool {
    matches!(
        action,
        Action::Up
            | Action::Down
            | Action::First
            | Action::Last
            | Action::PageUp
            | Action::PageDown
            | Action::Back
            | Action::Mark
            | Action::Plan
            | Action::MoveTask
            | Action::ToggleDone
            | Action::Repeat
            | Action::Commands
            | Action::Help
            | Action::Refresh
            | Action::ToggleMouse
            | Action::Quit
    ) || due_preset(action).is_some()
}

impl App {
    pub(super) fn toggle_mark(&mut self) {
        if let Some(task) = self.selected_task() {
            let (id, version) = (task.id, task.version);
            if self.marks.remove(&id).is_none() {
                self.marks.insert(id, version);
            }
            self.message = None;
        }
    }

    /// The cursor can be on an unmarked row while a selection is active.
    pub(super) fn target_task(&self) -> Option<&Task> {
        self.selected_task()
            .filter(|task| {
                !task.deleted && (self.marks.is_empty() || self.marks.contains_key(&task.id))
            })
            .or_else(|| {
                self.visible
                    .iter()
                    .find(|task| self.marks.contains_key(&task.id))
            })
    }

    pub(super) fn targets(&self) -> Vec<(i64, i64)> {
        if self.marks.is_empty() {
            self.target_task()
                .map(|task| (task.id, task.version))
                .into_iter()
                .collect()
        } else {
            self.marks
                .iter()
                .map(|(&id, &version)| (id, version))
                .collect()
        }
    }

    pub(super) fn has_hidden_marks(&self) -> bool {
        !self.marks.is_empty()
            && self
                .visible
                .iter()
                .filter(|task| {
                    self.marks.contains_key(&task.id) && !self.folded_rows.contains_key(&task.id)
                })
                .count()
                != self.marks.len()
    }

    pub(super) fn change_selection(
        &mut self,
        targets: Vec<(i64, i64)>,
        edit: TaskEdit,
        store: &mut Store,
    ) -> Result<()> {
        if targets.is_empty() {
            return Ok(());
        }
        if self.has_hidden_marks() {
            bail!(tr(self.language, "hidden_marks"));
        }
        let changes: Vec<_> = targets
            .iter()
            .map(|&(id, version)| TaskChange { id, version, edit })
            .collect();
        let undo = store.change_tasks(&changes)?;
        self.marks.clear();
        let Some(&first) = undo.first() else {
            return self.refresh(store);
        };
        let language = self.language;
        let message = if changes.len() > 1 {
            format!("{}: {}", tr(language, "tasks_changed"), undo.len())
        } else {
            match edit {
                TaskEdit::Due(Some(date)) => format!(
                    "{} {}",
                    tr(language, "planned_for"),
                    date_label(date, language)
                ),
                TaskEdit::Due(None) => match first.edit {
                    TaskEdit::Due(Some(previous)) => format!(
                        "{} ({} {})",
                        tr(language, "due_cleared"),
                        tr(language, "previous_value"),
                        date_label(previous, language)
                    ),
                    _ => tr(language, "due_cleared").into(),
                },
                TaskEdit::List(id) => {
                    let name = self.lists.iter().find(|list| list.id == id).map_or_else(
                        || format!("#{id}"),
                        |list| list.name.replace(['\n', '\r'], " "),
                    );
                    format!("{} {name}", tr(language, "moved_to"))
                }
                TaskEdit::Status(..) => tr(language, "marked_done").into(),
            }
        };
        if !matches!(edit, TaskEdit::Status(..)) {
            self.repeat = Some(edit);
        }
        let reveal: Vec<_> = undo.iter().map(|change| change.id).collect();
        self.undo = Some(UndoEntry {
            task_id: first.id,
            version: first.version,
            kind: UndoKind::Selection(undo),
        });
        self.refresh_showing(store, &reveal)?;
        if targets.len() == 1 {
            self.select_task_id(Some(first.id));
        }
        self.show_message(message, false, Instant::now());
        Ok(())
    }

    pub(super) fn group_layout(&self) -> GroupLayout {
        match self.view {
            View::History(_) => GroupLayout::History,
            View::Trash => GroupLayout::Trash,
            View::Planned | View::List(_) => GroupLayout::Planned,
        }
    }

    pub(super) fn groups(&self, language: Language) -> Vec<crate::planning::RowGroup> {
        group_rows(
            &self.visible,
            &|task| self.is_held(task.id),
            self.group_layout(),
            self.today,
            language,
        )
    }

    pub(super) fn is_folded(&self) -> bool {
        self.visible
            .get(self.selection)
            .is_some_and(|task| self.folded_rows.contains_key(&task.id))
    }

    pub(super) fn toggle_fold(&mut self) {
        let Some(group) = self
            .groups(self.language)
            .into_iter()
            .find(|group| group.rows.iter().any(|row| row.index == self.selection))
        else {
            return;
        };
        let anchor = self.visible[group.rows[0].index].id;
        if !self.folded.remove(&group.key) {
            self.folded.insert(group.key);
        }
        self.rebuild_visible();
        self.select_task_id(Some(anchor));
    }

    /// Keep a single anchor row per collapsed group so normal paging and
    /// scrolling can still reach it. selected_task never returns an anchor.
    pub(super) fn apply_folds(&mut self, reveal: &[i64]) {
        self.folded_rows.clear();
        if self.folded.is_empty() {
            return;
        }
        let mut hidden = vec![false; self.visible.len()];
        let groups = self.groups(self.language);
        if !reveal.is_empty() {
            let reveal: BTreeSet<_> = reveal.iter().copied().collect();
            for group in &groups {
                if group
                    .rows
                    .iter()
                    .any(|row| reveal.contains(&self.visible[row.index].id))
                {
                    self.folded.remove(&group.key);
                }
            }
        }
        for group in groups {
            if self.folded.contains(&group.key) {
                let anchor = self.visible[group.rows[0].index].id;
                self.folded_rows.insert(anchor, group.rows.len());
                for row in &group.rows[1..] {
                    hidden[row.index] = true;
                }
            }
        }
        let mut rows = hidden.into_iter();
        self.visible.retain(|_| !rows.next().unwrap());
    }
}
