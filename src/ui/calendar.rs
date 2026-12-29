use chrono::Datelike;

use super::*;
use crate::editor_date::Calendar;
use crate::i18n::month_name;

#[derive(Clone, Debug)]
enum Target {
    Tasks(Vec<(i64, i64)>),
    Draft(Box<TaskEditor>),
}

#[derive(Clone, Debug)]
pub(super) struct DatePicker {
    target: Target,
    pub(super) calendar: Calendar,
    title: String,
}

impl App {
    pub(super) fn open_calendar(&mut self) {
        let (target, due, title) = if matches!(self.screen, Screen::Editor(_)) {
            let Screen::Editor(editor) = std::mem::replace(&mut self.screen, Screen::Navigation)
            else {
                unreachable!()
            };
            let due = parse_editor_date(&editor.fields[DUE].text, self.today)
                .ok()
                .flatten();
            let title = editor.fields[TITLE].text.clone();
            (Target::Draft(editor), due, title)
        } else if let Some(task) = self.target_task() {
            let title = if self.marks.len() > 1 {
                format!("{}: {}", tr(self.language, "marked"), self.marks.len())
            } else {
                task.title.clone()
            };
            (Target::Tasks(self.targets()), task.due, title)
        } else {
            return;
        };
        self.message = None;
        self.screen = Screen::Calendar(DatePicker {
            target,
            calendar: Calendar::new(due.unwrap_or(self.today)),
            title,
        });
    }

    pub(super) fn calendar_key(
        &mut self,
        key: KeyEvent,
        store: &mut Store,
        config: &Config,
    ) -> Result<()> {
        let Screen::Calendar(picker) = &mut self.screen else {
            unreachable!()
        };
        let calendar = &mut picker.calendar;
        if let KeyCode::Char(c) = key.code
            && is_printable(key.code, key.modifiers)
        {
            let c = match (config.russian_navigation, c) {
                (true, 'р') => 'h',
                (true, 'о') => 'j',
                (true, 'л') => 'k',
                (true, 'д') => 'l',
                _ => c,
            };
            calendar.type_char(c, self.today);
            return Ok(());
        }
        if !key.modifiers.is_empty() {
            return Ok(());
        }
        match key.code {
            KeyCode::Left => calendar.step(-1, self.today),
            KeyCode::Right => calendar.step(1, self.today),
            KeyCode::Up => calendar.step(-7, self.today),
            KeyCode::Down => calendar.step(7, self.today),
            KeyCode::Backspace => {
                calendar.input.pop();
            }
            KeyCode::Enter | KeyCode::Esc => {
                let choice = if key.code == KeyCode::Enter {
                    let Ok(date) = calendar.preview(self.today) else {
                        return Ok(());
                    };
                    Some(date)
                } else {
                    None
                };
                let Screen::Calendar(picker) =
                    std::mem::replace(&mut self.screen, Screen::Navigation)
                else {
                    unreachable!()
                };
                match picker.target {
                    Target::Draft(mut editor) => {
                        if let Some(date) = choice {
                            editor.fields[DUE].replace_all(
                                &date.map(|value| value.to_string()).unwrap_or_default(),
                            );
                        }
                        self.screen = Screen::Editor(editor);
                    }
                    Target::Tasks(targets) => {
                        if let Some(date) = choice {
                            self.change_selection(targets, TaskEdit::Due(date), store)?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn distance(date: NaiveDate, today: NaiveDate, language: Language) -> String {
    match (date - today).num_days() {
        0 => tr(language, "today").to_owned(),
        1 => tr(language, "tomorrow").to_owned(),
        -1 => tr(language, "yesterday").to_owned(),
        days => tr(language, if days > 0 { "in_days" } else { "days_ago" })
            .replace("{}", &days.abs().to_string()),
    }
}

pub(super) fn preview_label(date: NaiveDate, today: NaiveDate, language: Language) -> String {
    format!(
        "{} · {}",
        date_label(date, language),
        distance(date, today, language)
    )
}

impl DatePicker {
    pub(super) fn draw(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        today: NaiveDate,
        language: Language,
    ) {
        let area = centered(area, 48, 16);
        let selected = self.calendar.preview(today);
        let date = selected.ok().flatten().unwrap_or(self.calendar.base);
        let accent = Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::DarkGray);
        let border = if selected.is_err() {
            Color::Red
        } else {
            Color::Cyan
        };
        let title = self.title.replace(['\r', '\n'], " ");
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border))
            .title(format!(" {} | {title} ", tr(language, "plan_short")));
        let inner = block.inner(area);
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        let mut lines = Vec::new();
        if inner.height >= 10 {
            let month = format!("{} {}", month_name(language, date.month()), date.year());
            lines.push(Line::styled(month, accent));
            lines.push(Line::styled(tr(language, "calendar_weekdays"), dim));
            let first = date.with_day(1).unwrap().weekday().num_days_from_monday() as i32;
            for week in 0..6 {
                let mut row = Vec::new();
                for column in 0..7 {
                    let day = (week * 7 + column + 1 - first) as u32;
                    let span = match date.with_day(day) {
                        None => Span::raw("    "),
                        Some(d) if selected == Ok(Some(d)) => {
                            Span::styled(format!("[{day:2}]"), accent)
                        }
                        Some(d) if d == today => {
                            Span::styled(format!(" {day:2} "), Style::default().fg(Color::Yellow))
                        }
                        _ => Span::raw(format!(" {day:2} ")),
                    };
                    row.push(span);
                }
                lines.push(Line::from(row));
            }
        }
        let input = self.calendar.input.trim();
        if input.is_empty() {
            lines.push(Line::styled(tr(language, "date_examples"), dim));
        } else {
            lines.push(Line::styled(format!("> {input}"), accent));
        }
        lines.push(match selected {
            Ok(Some(d)) => Line::styled(preview_label(d, today, language), accent),
            Ok(None) => Line::styled(tr(language, "undated"), accent),
            Err(()) => Line::styled(
                tr(language, "invalid_date"),
                Style::default().fg(Color::Red),
            ),
        });
        if lines.len() + 2 <= usize::from(inner.height) {
            lines.push(Line::from(""));
            lines.push(Line::styled(tr(language, "calendar_presets"), dim));
        }
        frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), inner);
    }
}
