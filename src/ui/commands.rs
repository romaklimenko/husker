use super::*;

#[derive(Debug)]
pub(super) struct Commands {
    actions: Vec<Command>,
    pub(super) query: String,
    pub(super) selection: usize,
    origin: (View, Option<(i64, i64)>),
}

#[derive(Debug)]
struct Command {
    action: Action,
    label: &'static str,
    keys: String,
}

impl App {
    fn command_origin(&self) -> (View, Option<(i64, i64)>) {
        (
            self.view,
            self.visible
                .get(self.selection)
                .map(|task| (task.id, task.version)),
        )
    }

    fn offers(&self, action: Action) -> bool {
        if !action.available_in(self.mode())
            || (!self.marks.is_empty() && !selection::allowed_with_marks(action))
        {
            return false;
        }
        let task = self.selected_task().is_some();
        let selection = task || !self.marks.is_empty();
        match action {
            Action::Commands => false,
            Action::Fold => !self.visible.is_empty(),
            Action::Back => {
                !self.marks.is_empty() || self.view != View::Planned || !self.filter.is_empty()
            }
            Action::Undo => self.undo.is_some() && self.view != View::Trash,
            Action::History | Action::NewTask => self.view != View::Trash,
            Action::Plan
            | Action::MoveTask
            | Action::ToggleDone
            | Action::DueToday
            | Action::DueTomorrow
            | Action::DueNextWeek
            | Action::ClearDue => self.view != View::Trash && selection,
            Action::Repeat => selection && self.repeat.is_some(),
            Action::MoveUp | Action::MoveDown => self
                .selected_task()
                .is_some_and(|t| t.status == Status::Open && !t.deleted),
            Action::ToggleCancelled
            | Action::Open
            | Action::EditTitle
            | Action::Mark
            | Action::NewRelated
            | Action::Reopen => task && self.view != View::Trash,
            Action::Restore | Action::Trash | Action::CopyText => task,
            _ => true,
        }
    }

    pub(super) fn open_commands(&mut self, config: &Config) {
        let mut actions = Vec::new();
        for action in Action::ALL
            .into_iter()
            .filter(|action| self.offers(*action))
        {
            let label = match action {
                Action::Trash if self.view == View::Trash => {
                    tr(self.language, "help_delete_forever")
                }
                Action::ToggleDone if !self.marks.is_empty() => tr(self.language, "done_short"),
                Action::Back if !self.marks.is_empty() => tr(self.language, "clear_marks"),
                _ => tr(self.language, &format!("action_{}", action.name())),
            };
            actions.push(Command {
                action,
                label,
                keys: config.keys_in(action, self.mode()),
            });
        }
        actions.sort_by_key(|cmd| (cmd.action != Action::Plan, cmd.label));
        self.screen = Screen::Commands(Commands {
            actions,
            query: String::new(),
            selection: 0,
            origin: self.command_origin(),
        });
    }

    /// Return the chosen action to the same dispatcher as a shortcut.
    pub(super) fn command_key(&mut self, key: KeyEvent) -> Option<Action> {
        let Screen::Commands(commands) = &mut self.screen else {
            return None;
        };
        if let KeyCode::Char(c) = key.code
            && is_printable(key.code, key.modifiers)
        {
            commands.query.push(c);
            commands.selection = 0;
            return None;
        }
        if !key.modifiers.is_empty() {
            return None;
        }
        match key.code {
            KeyCode::Esc => self.screen = Screen::Navigation,
            KeyCode::Backspace => {
                commands.query.pop();
                commands.selection = 0;
            }
            KeyCode::Up => commands.selection = commands.selection.saturating_sub(1),
            KeyCode::Down => {
                commands.selection =
                    (commands.selection + 1).min(commands.matches().count().saturating_sub(1))
            }
            KeyCode::Enter => {
                let action = commands.matches().nth(commands.selection)?.action;
                let origin = commands.origin;
                self.screen = Screen::Navigation;
                if origin == self.command_origin() && self.offers(action) {
                    return Some(action);
                }
                self.show_message(tr(self.language, "selection_changed"), true, Instant::now());
            }
            _ => {}
        }
        None
    }
}

impl Commands {
    fn matches(&self) -> impl Iterator<Item = &Command> {
        let query = self.query.to_lowercase();
        self.actions.iter().filter(move |cmd| {
            cmd.label.to_lowercase().contains(&query) || cmd.action.name().contains(&query)
        })
    }

    pub(super) fn draw(&self, frame: &mut Frame<'_>, area: Rect, language: Language) {
        let area = centered(area, 68, 16);
        let accent = Style::default().fg(Color::Cyan);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(accent)
            .title(tr(language, "action_commands"));
        let inner = block.inner(area);
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        let [query, results] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(inner);
        frame.render_widget(
            Paragraph::new(format!(":{}", self.query)).style(accent),
            query,
        );
        let rows: Vec<_> = self
            .matches()
            .map(|cmd| {
                ListItem::new(Line::from(vec![
                    Span::raw(format!(
                        "{:<width$}",
                        cmd.label,
                        width = usize::from(inner.width.saturating_sub(21))
                    )),
                    Span::styled(
                        format!("  {}", cmd.keys),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]))
            })
            .collect();
        if rows.is_empty() {
            frame.render_widget(Paragraph::new(tr(language, "no_commands")), results);
            return;
        }
        frame.render_stateful_widget(
            List::new(rows)
                .highlight_symbol(HIGHLIGHT_SYMBOL)
                .highlight_style(accent.add_modifier(Modifier::BOLD)),
            results,
            &mut ListState::default().with_selected(Some(self.selection)),
        );
    }
}
