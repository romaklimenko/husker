mod calendar;
mod commands;
mod selection;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, IsTerminal, Stdout};
use std::panic::PanicHookInfo;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, NaiveDate, Utc};
use crossterm::cursor::Show;
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::clipboard::{SystemClipboard, TextClipboard};
use crate::config::{Action, Config, Mode, is_printable};
use crate::editor_date::parse_editor_date;
use crate::i18n::{Language, error_message, sync_failure_message, tr};
use crate::input::Input;
use crate::links::{Links, find_links, plain_glyphs};
use crate::model::{Status, Task, TaskInput, TaskList};
use crate::planning::{Bucket, DuePreset, GroupLayout, date_label, group_rows, suggested_list_id};
use crate::query::{Query, visible_history, visible_tasks};
use crate::store::{
    EmptyTrashOutcome, ListDeletionOutcome, ListDeletionPreview, Store, SyncCounters, TaskChange,
    TaskEdit, TaskPurgeOutcome, TrashPreview,
};
use crate::sync::worker::SyncWorker;
use crate::text_buffer::TextBuffer;
use crate::text_layout::TextLayout;

type PanicHook = Arc<dyn Fn(&PanicHookInfo<'_>) + Send + Sync + 'static>;

const MESSAGE_LIFETIME: Duration = Duration::from_secs(5);

/// Marks the selected row of a task list or picker.
const HIGHLIGHT_SYMBOL: &str = "> ";

struct TerminalGuard {
    previous_hook: PanicHook,
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = execute!(
        io::stdout(),
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    );
}

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        if let Err(error) = execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableMouseCapture
        ) {
            restore_terminal();
            return Err(error.into());
        }
        let previous_hook: PanicHook = std::panic::take_hook().into();
        let hook = previous_hook.clone();
        std::panic::set_hook(Box::new(move |info| {
            restore_terminal();
            hook(info);
        }));
        Ok(Self { previous_hook })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
        if !std::thread::panicking() {
            let hook = self.previous_hook.clone();
            std::panic::set_hook(Box::new(move |info| hook(info)));
        }
    }
}

/// How long the exit sync may take before Husker leaves the changes for the next sync.
const EXIT_SYNC_TIMEOUT: Duration = Duration::from_secs(10);

/// Runs the terminal interface. `sync` is the background sync worker of a
/// profile with sync settings.
pub fn run(
    store: &mut Store,
    config: &Config,
    config_path: &Path,
    sync: Option<SyncWorker>,
) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!(tr(config.language, "terminal_required"));
    }
    let mut app = App::new(store, Local::now().date_naive())?;
    let mut config = config.clone();
    let guard = TerminalGuard::enter()?;
    let mut terminal: Terminal<CrosstermBackend<Stdout>> =
        Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut input = Input::terminal();
    let mut refreshed = Instant::now();
    let mut mouse_captured = true;
    loop {
        app.expire_message(Instant::now());
        terminal.draw(|frame| app.draw(frame, &config))?;
        if input.poll(Duration::from_millis(200))? {
            let event = input.read()?;
            if let Some(sync) = &sync
                && matches!(event, Event::Key(_) | Event::Paste(_) | Event::Mouse(_))
            {
                sync.input();
            }
            match event {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if app.handle_key_on_date(key, store, &config, Local::now().date_naive()) {
                        break;
                    }
                }
                Event::Paste(text) => app.paste(&text),
                Event::Mouse(mouse) => {
                    if let Err(error) = app.handle_mouse_on_date(
                        mouse,
                        Instant::now(),
                        store,
                        &config,
                        Local::now().date_naive(),
                    ) {
                        app.set_error(error, &config);
                    }
                }
                _ => {}
            }
            if let Err(error) = app.apply_language_change(&mut config, config_path) {
                app.set_error(error, &config);
            }
        }
        if mouse_captured != app.wants_mouse_capture() {
            mouse_captured = app.wants_mouse_capture();
            if mouse_captured {
                execute!(io::stdout(), EnableMouseCapture)?;
            } else {
                execute!(io::stdout(), DisableMouseCapture)?;
            }
        }
        if refreshed.elapsed() >= Duration::from_secs(1) {
            if let Err(error) =
                app.refresh_changes(store, &config, Local::now().date_naive(), false)
            {
                app.set_error(error, &config);
            }
            refreshed = Instant::now();
        }
        app.report_sync(sync.as_ref(), &config, Instant::now());
    }
    let mut unsent = None;
    if let Some(sync) = sync
        && store.sync_pending().unwrap_or(false)
    {
        app.show_message(tr(config.language, "sync_exit"), false, Instant::now());
        terminal.draw(|frame| app.draw(frame, &config))?;
        unsent = sync.finish(EXIT_SYNC_TIMEOUT);
    }
    drop(terminal);
    drop(guard);
    if let Some(failure) = unsent {
        eprintln!("{}", sync_failure_message(config.language, failure.kind));
    }
    Ok(())
}

/// What the last sync commit did, for the message the interface shows once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SyncNotice {
    Received,
    Conflict,
}

// Task editor buffer indexes. `FIELD_ORDER` decides where each field is drawn and Tab order.
const TITLE: usize = 0;
const DESCRIPTION: usize = 1;
const DUE: usize = 2;
const LIST: usize = 3;
const FIELD_KEYS: [&str; 4] = ["title", "description", "due", "list"];
const FIELD_ORDER: [usize; 4] = [TITLE, LIST, DUE, DESCRIPTION];

fn due_preset(action: Action) -> Option<DuePreset> {
    match action {
        Action::DueToday => Some(DuePreset::Today),
        Action::DueTomorrow => Some(DuePreset::Tomorrow),
        Action::DueNextWeek => Some(DuePreset::NextMonday),
        Action::ClearDue => Some(DuePreset::Clear),
        _ => None,
    }
}

fn navigation_selection(current: usize, count: usize, action: Action) -> usize {
    if count == 0 {
        return 0;
    }
    let last = count - 1;
    let current = current.min(last);
    match action {
        Action::First => 0,
        Action::Last => last,
        Action::Up => current.saturating_sub(1),
        Action::Down => (current + 1).min(last),
        _ => current,
    }
}

/// Moves the selection of a task view. First selects `start` instead of the first row,
/// and Last selects `end` instead of the last row. Up and Down move as
/// `navigation_selection` does and stop at the first and last row.
fn task_selection(current: usize, count: usize, start: usize, end: usize, action: Action) -> usize {
    if count == 0 {
        return 0;
    }
    match action {
        Action::First => start.min(count - 1),
        Action::Last => end.min(count - 1),
        _ => navigation_selection(current, count, action),
    }
}

/// Moves a selection by one displayed page without wrapping.
fn page_selection(current: usize, count: usize, page: usize, down: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let step = page.max(1);
    if down {
        current.saturating_add(step).min(count - 1)
    } else {
        current.min(count - 1).saturating_sub(step)
    }
}

/// Maps screen rows to the full navigation list, retaining a scrolled group's heading.
fn navigation_viewport(
    row_tasks: &[Option<usize>],
    state: &mut ListState,
    height: usize,
) -> Vec<usize> {
    let Some(selected) = state
        .selected()
        .filter(|_| height > 0 && !row_tasks.is_empty())
    else {
        return Vec::new();
    };
    let selected = selected.min(row_tasks.len() - 1);
    let heading = |offset: usize| {
        if height > 1 && row_tasks[offset].is_some() {
            row_tasks[..offset].iter().rposition(Option::is_none)
        } else {
            None
        }
    };
    let mut offset = state
        .offset()
        .min(selected)
        .max(selected.saturating_sub(height - 1));
    while selected - offset >= height - usize::from(heading(offset).is_some()) {
        offset += 1;
    }
    // A natural heading and its retained copy produce the same visible rows.
    // Prefer the natural position so returning Home restores offset zero.
    if height > 1 && offset > 0 && row_tasks[offset - 1].is_none() {
        offset -= 1;
    }
    *state.offset_mut() = offset;
    heading(offset)
        .into_iter()
        .chain(offset..row_tasks.len())
        .take(height)
        .collect()
}

/// `y` or `n` in a confirmation, with Shift allowed for the uppercase letters.
fn confirmation_letter(key: KeyEvent) -> Option<bool> {
    if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
        return None;
    }
    match key.code {
        KeyCode::Char('y' | 'Y') => Some(true),
        KeyCode::Char('n' | 'N') => Some(false),
        _ => None,
    }
}

/// What a key does in a No/Yes confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmKey {
    Cancel,
    Answer(bool),
    Toggle,
    Accept,
    Ignore,
}

/// Maps a key in a No/Yes confirmation. `cancel` is the configured action that leaves it.
fn confirm_key(key: KeyEvent, action: Option<Action>, cancel: Action) -> ConfirmKey {
    if action == Some(cancel) {
        return ConfirmKey::Cancel;
    }
    if let Some(choice) = confirmation_letter(key) {
        return ConfirmKey::Answer(choice);
    }
    let tab = matches!(key.code, KeyCode::Tab | KeyCode::BackTab);
    if key.modifiers.is_empty() {
        match key.code {
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => ConfirmKey::Toggle,
            _ if tab => ConfirmKey::Toggle,
            KeyCode::Enter => ConfirmKey::Accept,
            _ => ConfirmKey::Ignore,
        }
    } else if tab && key.modifiers == KeyModifiers::SHIFT {
        ConfirmKey::Toggle
    } else {
        ConfirmKey::Ignore
    }
}

/// The screen an Empty Trash confirmation returns to.
fn trash_confirmation_origin(from_picker: bool) -> Screen {
    if from_picker {
        Screen::ListPicker
    } else {
        Screen::Navigation
    }
}

/// Packs `key label` hints into at most `max_lines` lines of `width` cells.
/// An entry with an empty key is free text. Entries that do not fit are skipped.
fn pack_hints(entries: &[(String, String)], width: usize, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for (key, label) in entries {
        let text = if key.is_empty() {
            label.clone()
        } else {
            format!("{key} {label}")
        };
        let fits = lines
            .last()
            .is_some_and(|line| line.width() + 3 + text.width() <= width);
        if fits {
            let line = lines.last_mut().expect("a current line exists");
            line.push_str(" | ");
            line.push_str(&text);
        } else if lines.len() < max_lines {
            lines.push(text);
        }
    }
    lines
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeldTask {
    id: i64,
    version: i64,
    after: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
enum UndoKind {
    Status {
        status: Status,
        status_changed_on: Option<NaiveDate>,
        status_changed_at: Option<DateTime<Utc>>,
    },
    Selection(Vec<TaskChange>),
    Deleted(bool),
    Fields(TaskInput),
    Swap {
        other_id: i64,
        other_version: i64,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct UndoEntry {
    task_id: i64,
    version: i64,
    kind: UndoKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HelpOrigin {
    Tasks,
    Lists,
    Editor,
}

enum HelpEntry {
    /// An action with every configured key.
    Action(Action),
    /// An action with the configured keys that work in one mode.
    ActionIn(Action, Mode),
    Builtin(String, &'static str),
}

#[derive(Clone, Debug)]
struct TaskEditor {
    original: Option<Task>,
    fields: [TextBuffer; 4],
    initial_text: [String; 4],
    active: usize,
}

impl TaskEditor {
    fn new(task: Option<Task>, list_id: i64) -> Self {
        let fields = if let Some(task) = &task {
            [
                TextBuffer::new(&task.title),
                TextBuffer::new(&task.description),
                TextBuffer::new(task.due.map(|date| date.to_string()).unwrap_or_default()),
                TextBuffer::new(list_id.to_string()),
            ]
        } else {
            [
                TextBuffer::default(),
                TextBuffer::default(),
                TextBuffer::default(),
                TextBuffer::new(list_id.to_string()),
            ]
        };
        let active = if task.is_some() { DESCRIPTION } else { TITLE };
        Self {
            original: task,
            initial_text: std::array::from_fn(|index| fields[index].text.clone()),
            fields,
            active,
        }
    }

    fn is_dirty(&self) -> bool {
        self.fields
            .iter()
            .zip(&self.initial_text)
            .any(|(field, initial)| field.text != *initial)
    }

    fn selected_list_id(&self) -> Option<i64> {
        self.fields[LIST].text.parse().ok()
    }

    fn choose_list(&mut self, id: i64) {
        self.fields[LIST].replace_all(&id.to_string());
    }

    fn focus_field(&mut self, index: usize, today: NaiveDate) {
        if self.active == DUE
            && index != DUE
            && let Ok(date) = parse_editor_date(&self.fields[DUE].text, today)
        {
            self.fields[DUE].replace_all(&date.map(|date| date.to_string()).unwrap_or_default());
        }
        self.active = index;
    }

    /// The field after (or before) the active one in `FIELD_ORDER`, wrapping at both ends.
    fn adjacent_field(&self, forward: bool) -> usize {
        let count = FIELD_ORDER.len();
        let position = FIELD_ORDER
            .iter()
            .position(|&index| index == self.active)
            .unwrap_or(0);
        let next = if forward {
            (position + 1) % count
        } else {
            (position + count - 1) % count
        };
        FIELD_ORDER[next]
    }

    fn input(&self, lists: &[TaskList], language: Language, today: NaiveDate) -> Result<TaskInput> {
        let due = parse_editor_date(&self.fields[DUE].text, today)?;
        let list_id = lists
            .iter()
            .find(|list| Some(list.id) == self.selected_list_id())
            .map(|list| list.id)
            .with_context(|| tr(language, "unknown_list"))?;
        Ok(TaskInput {
            list_id,
            title: self.fields[TITLE].text.clone(),
            description: self.fields[DESCRIPTION].text.clone(),
            due,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Planned,
    List(i64),
    Trash,
    History(Option<i64>),
}

impl View {
    fn scope(self) -> (Option<i64>, bool) {
        match self {
            Self::Planned => (None, false),
            Self::List(id) => (Some(id), false),
            Self::Trash => (None, true),
            Self::History(list_id) => (list_id, false),
        }
    }
}

#[derive(Debug, Default)]
struct ListPicker {
    /// The index of the selected entry in `entries`.
    selection: usize,
    state: ListState,
    area: Option<Rect>,
    /// Text typed while the picker is open. Only entries whose name contains it are shown.
    filter: String,
    /// The shown entries in saved order.
    entries: Vec<RowIdentity>,
}

impl ListPicker {
    /// A picker over every list, with All tasks first and Trash last when `virtual_entries`
    /// is set, and `selected` selected when it is shown.
    fn new(
        lists: &[TaskList],
        virtual_entries: bool,
        selected: RowIdentity,
        language: Language,
    ) -> Self {
        let mut picker = Self {
            entries: picker_entries(lists, virtual_entries, "", language),
            ..Self::default()
        };
        picker.select(selected);
        picker
    }

    fn selected(&self) -> Option<RowIdentity> {
        self.entries.get(self.selection).copied()
    }

    /// Selects `identity` when it is shown. Returns false when it is not.
    fn select(&mut self, identity: RowIdentity) -> bool {
        let found = self.entries.iter().position(|entry| *entry == identity);
        if let Some(index) = found {
            self.selection = index;
        }
        self.clamp();
        found.is_some()
    }

    fn clamp(&mut self) {
        self.selection = self.selection.min(self.entries.len().saturating_sub(1));
        self.state
            .select((!self.entries.is_empty()).then_some(self.selection));
    }

    /// Recomputes the shown entries after the lists changed, keeping the selected entry.
    fn rebuild(&mut self, lists: &[TaskList], virtual_entries: bool, language: Language) {
        let selected = self.selected();
        self.entries = picker_entries(lists, virtual_entries, &self.filter, language);
        if let Some(identity) = selected {
            self.select(identity);
        }
        self.clamp();
    }

    /// Replaces the filter text and selects the first entry whose name starts with it,
    /// or the first shown entry.
    fn set_filter(
        &mut self,
        filter: String,
        lists: &[TaskList],
        virtual_entries: bool,
        language: Language,
    ) {
        let selected = self.selected();
        self.filter = filter;
        self.entries = picker_entries(lists, virtual_entries, &self.filter, language);
        // A scroll offset from the longer list would hide matches above the selection.
        self.state = ListState::default();
        if self.filter.is_empty() {
            self.selection = 0;
            if let Some(identity) = selected {
                self.select(identity);
            }
        } else {
            let prefix = self.filter.to_lowercase();
            self.selection = self
                .entries
                .iter()
                .position(|entry| {
                    picker_entry_name(*entry, lists, language)
                        .to_lowercase()
                        .starts_with(&prefix)
                })
                .unwrap_or(0);
        }
        self.clamp();
    }

    /// Handles a key that edits the filter. Returns false for other keys.
    fn filter_key(
        &mut self,
        key: KeyEvent,
        lists: &[TaskList],
        virtual_entries: bool,
        language: Language,
    ) -> bool {
        let mut filter = self.filter.clone();
        match key.code {
            KeyCode::Char(character) if is_printable(key.code, key.modifiers) => {
                filter.push(character);
            }
            KeyCode::Backspace if key.modifiers.is_empty() => {
                let Some((start, _)) = filter.grapheme_indices(true).next_back() else {
                    return true;
                };
                filter.truncate(start);
            }
            _ => return false,
        }
        self.set_filter(filter, lists, virtual_entries, language);
        true
    }
}

/// The visible name of a picker entry without its count or default marker.
fn picker_entry_name(entry: RowIdentity, lists: &[TaskList], language: Language) -> String {
    match entry {
        RowIdentity::AllTasks => tr(language, "all_tasks").to_owned(),
        RowIdentity::Trash => tr(language, "trash").to_owned(),
        RowIdentity::List(id) => lists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.replace(['\r', '\n'], " "))
            .unwrap_or_default(),
        RowIdentity::Task(_) => String::new(),
    }
}

/// The picker entries whose name contains `filter`, ignoring case, in saved order.
fn picker_entries(
    lists: &[TaskList],
    virtual_entries: bool,
    filter: &str,
    language: Language,
) -> Vec<RowIdentity> {
    let mut entries = Vec::new();
    if virtual_entries {
        entries.push(RowIdentity::AllTasks);
    }
    entries.extend(lists.iter().map(|list| RowIdentity::List(list.id)));
    if virtual_entries {
        entries.push(RowIdentity::Trash);
    }
    let filter = filter.to_lowercase();
    entries.retain(|entry| {
        picker_entry_name(*entry, lists, language)
            .to_lowercase()
            .contains(&filter)
    });
    entries
}

struct PlannedBookmark {
    filter: String,
    query: Query,
    selected_task: Option<i64>,
    list_state: ListState,
}

#[derive(Debug)]
enum Screen {
    Navigation,
    Calendar(calendar::DatePicker),
    Commands(commands::Commands),
    ListPicker,
    DeleteListConfirm {
        preview: Box<ListDeletionPreview>,
        delete: bool,
        changed: bool,
    },
    /// Delete forever confirmation for one task in Trash, opened from the Trash view.
    PurgeTaskConfirm {
        task: Box<Task>,
        delete: bool,
        changed: bool,
    },
    /// Empty Trash confirmation, opened from the Trash view or the list picker.
    EmptyTrashConfirm {
        preview: TrashPreview,
        delete: bool,
        changed: bool,
        from_picker: bool,
    },
    Editor(Box<TaskEditor>),
    EditorListPicker {
        editor: Box<TaskEditor>,
        picker: ListPicker,
    },
    MoveTaskPicker {
        targets: Vec<(i64, i64)>,
        picker: ListPicker,
    },
    ConfirmDiscard {
        editor: Box<TaskEditor>,
        discard: bool,
    },
    Filter(TextBuffer),
    ListName {
        id: Option<i64>,
        buffer: TextBuffer,
    },
    Help {
        previous: Box<Screen>,
    },
    Language {
        selected: Language,
        previous: Box<Screen>,
    },
    CopyText {
        text: String,
        row: u16,
        column: u16,
        previous: Box<Screen>,
    },
}

impl Screen {
    /// The popup picker of the editor or move-task screen, through Help or the language picker.
    fn editor_picker(&self) -> Option<&ListPicker> {
        match self {
            Self::EditorListPicker { picker, .. } | Self::MoveTaskPicker { picker, .. } => {
                Some(picker)
            }
            Self::Help { previous } | Self::Language { previous, .. } => previous.editor_picker(),
            _ => None,
        }
    }

    fn editor_picker_mut(&mut self) -> Option<&mut ListPicker> {
        match self {
            Self::EditorListPicker { picker, .. } | Self::MoveTaskPicker { picker, .. } => {
                Some(picker)
            }
            Self::Help { previous } | Self::Language { previous, .. } => {
                previous.editor_picker_mut()
            }
            _ => None,
        }
    }

    fn help_origin(&self) -> HelpOrigin {
        match self {
            Self::ListPicker => HelpOrigin::Lists,
            Self::EditorListPicker { .. } => HelpOrigin::Editor,
            Self::Help { previous } | Self::Language { previous, .. } => previous.help_origin(),
            _ => HelpOrigin::Tasks,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowIdentity {
    AllTasks,
    List(i64),
    Task(i64),
    Trash,
}

#[derive(Clone, Copy, Debug)]
enum MouseTarget {
    Row(usize),
    PickerRow(usize),
    EditorListRow(usize),
    EditorField {
        index: usize,
        scroll_row: usize,
        scroll_column: usize,
    },
}

struct TransientMessage {
    text: String,
    is_error: bool,
    created_at: Instant,
}

struct App {
    clipboard: Box<dyn TextClipboard>,
    view: View,
    screen: Screen,
    lists: Vec<TaskList>,
    tasks: Vec<Task>,
    visible: Vec<Task>,
    query: Query,
    filter: String,
    selection: usize,
    list_state: ListState,
    help_scroll: usize,
    help_rows: usize,
    help_page: usize,
    page_rows: usize,
    copy_page: usize,
    held: Vec<HeldTask>,
    undo: Option<UndoEntry>,
    marks: BTreeMap<i64, i64>,
    repeat: Option<TaskEdit>,
    folded: BTreeSet<String>,
    /// A collapsed heading occupies the first task's row, without any task actions.
    folded_rows: BTreeMap<i64, usize>,
    last_list: Option<i64>,
    today: NaiveDate,
    message: Option<TransientMessage>,
    data_version: i64,
    external_update: bool,
    sync_counters: SyncCounters,
    sync_notice: Option<SyncNotice>,
    sync_requested: bool,
    /// True while `refresh_changes` runs its refresh.
    periodic_refresh: bool,
    /// Set when a refresh found a change by another program.
    external_seen: bool,
    mouse_enabled: bool,
    mouse_targets: Vec<(Rect, MouseTarget)>,
    last_click: Option<(RowIdentity, Instant)>,
    picker: ListPicker,
    planned_bookmark: Option<PlannedBookmark>,
    history_origin: Option<(View, PlannedBookmark)>,
    pending_language: Option<Language>,
    description_width: usize,
    /// The interface language of the last key or frame. Virtual picker entries and the day
    /// names that filter words match use it.
    language: Language,
    /// The filter state from before the filter input opened, restored by Back.
    filter_origin: Option<FilterOrigin>,
    /// True while the text in the filter input does not parse.
    filter_invalid: bool,
}

/// What the filter input restores when the user discards the typed text.
struct FilterOrigin {
    selected_task: Option<i64>,
    selection: usize,
    list_state: ListState,
    held: Vec<HeldTask>,
}

impl App {
    fn new(store: &Store, today: NaiveDate) -> Result<Self> {
        let mut app = Self {
            clipboard: Box::new(SystemClipboard::default()),
            view: View::Planned,
            screen: Screen::Navigation,
            lists: Vec::new(),
            tasks: Vec::new(),
            visible: Vec::new(),
            query: Query::default(),
            filter: String::new(),
            selection: 0,
            list_state: ListState::default(),
            help_scroll: 0,
            help_rows: 0,
            help_page: 10,
            page_rows: 10,
            copy_page: 10,
            held: Vec::new(),
            undo: None,
            marks: BTreeMap::new(),
            repeat: None,
            folded: BTreeSet::new(),
            folded_rows: BTreeMap::new(),
            last_list: None,
            today,
            message: None,
            data_version: store.data_version()?,
            external_update: false,
            sync_counters: store.sync_counters()?,
            sync_notice: None,
            sync_requested: false,
            periodic_refresh: false,
            external_seen: false,
            mouse_enabled: true,
            mouse_targets: Vec::new(),
            last_click: None,
            picker: ListPicker::default(),
            planned_bookmark: None,
            history_origin: None,
            pending_language: None,
            description_width: 79,
            language: Language::En,
            filter_origin: None,
            filter_invalid: false,
        };
        app.refresh(store)?;
        Ok(app)
    }

    fn mode(&self) -> Mode {
        match self.screen {
            Screen::Calendar(_) | Screen::Commands(_) => Mode::Popup,
            Screen::ListPicker => Mode::Lists,
            Screen::DeleteListConfirm { .. }
            | Screen::PurgeTaskConfirm { .. }
            | Screen::EmptyTrashConfirm { .. } => Mode::DeleteConfirm,
            Screen::Editor(ref editor) if editor.active == DUE => Mode::DueField,
            Screen::Editor(ref editor) if editor.active == LIST => Mode::ListField,
            Screen::Editor(_) => Mode::Editor,
            Screen::EditorListPicker { .. } | Screen::MoveTaskPicker { .. } => {
                Mode::EditorListPicker
            }
            Screen::ConfirmDiscard { .. } => Mode::ConfirmDiscard,
            Screen::Filter(_) => Mode::Filter,
            Screen::ListName { .. } => Mode::ListName,
            Screen::Help { .. } => Mode::Help,
            Screen::Language { .. } => Mode::Language,
            Screen::CopyText { .. } => Mode::CopyText,
            Screen::Navigation if matches!(self.view, View::History(_)) => Mode::History,
            Screen::Navigation if self.view == View::Trash => Mode::Trash,
            Screen::Navigation => Mode::Tasks,
        }
    }

    fn refresh(&mut self, store: &Store) -> Result<()> {
        self.refresh_showing(store, &[])
    }

    fn refresh_showing(&mut self, store: &Store, reveal: &[i64]) -> Result<()> {
        let data_version = store.data_version()?;
        let mut unexplained = false;
        if data_version != self.data_version {
            // A sync commit is not a change by another program. It gets its own
            // message instead of the notice that stays until F5.
            let counters = store.sync_counters()?;
            if counters.commits == self.sync_counters.commits {
                self.external_update = true;
                self.external_seen = true;
            } else if counters.conflicts != self.sync_counters.conflicts {
                self.sync_notice = Some(SyncNotice::Conflict);
            } else if counters.applied != self.sync_counters.applied {
                if self.sync_notice.is_none() {
                    self.sync_notice = Some(SyncNotice::Received);
                }
            } else {
                // The sync commit changed no list or task. If they differ anyway,
                // another program committed in the same interval.
                unexplained = self.periodic_refresh;
            }
            self.sync_counters = counters;
        }
        let mut selected_task = self.visible.get(self.selection).map(|task| task.id);
        let mut view_reset = false;
        let lists = store.lists()?;
        let tasks = store.tasks()?;
        if unexplained && (lists != self.lists || tasks != self.tasks) {
            self.external_update = true;
            self.external_seen = true;
        }
        self.lists = lists;
        self.tasks = tasks;
        if let Some(id) = self.view.scope().0
            && !self.lists.iter().any(|list| list.id == id)
        {
            self.history_origin = None;
            // An open filter input now belongs to All tasks, so Back restores its state.
            self.filter_origin = None;
            let bookmark = self.planned_bookmark.take();
            selected_task = self.restore_view_state(View::Planned, bookmark);
            view_reset = true;
        }
        self.rebuild_visible_showing(reveal);
        if view_reset {
            self.select_task_or_start(selected_task);
        } else {
            self.reselect(selected_task);
        }
        self.rebuild_pickers();
        self.data_version = data_version;
        Ok(())
    }

    /// Recomputes the task rows of the current view from the loaded tasks and the query.
    /// Filter words also match the date group names of the interface language.
    fn rebuild_visible(&mut self) {
        self.rebuild_visible_showing(&[]);
    }

    fn rebuild_visible_showing(&mut self, reveal: &[i64]) {
        let (list_id, trash) = self.view.scope();
        let query = self.query.clone().with_group_names(self.language);
        self.visible = if matches!(self.view, View::History(_)) {
            visible_history(&self.tasks, &self.lists, &query, list_id, self.today)
        } else {
            visible_tasks(&self.tasks, &self.lists, &query, list_id, trash, self.today)
        };
        self.apply_holds();
        self.apply_folds(reveal);
        self.clamp_selection();
    }

    fn refresh_changes(
        &mut self,
        store: &Store,
        config: &Config,
        today: NaiveDate,
        manual: bool,
    ) -> Result<()> {
        self.set_language(config.language);
        let external = store.data_version()? != self.data_version;
        let date_changed = self.today != today;
        self.today = today;
        if manual || date_changed {
            self.held.clear();
        }
        self.external_seen = false;
        let outcome_message = if external || date_changed || manual {
            // Only this refresh may compare stored tasks with the loaded ones. A
            // refresh after the user's own action would see that action as a difference.
            self.periodic_refresh = true;
            let refreshed = self.refresh(store);
            self.periodic_refresh = false;
            refreshed?;
            self.refresh_confirmation(store, config)?
        } else {
            false
        };
        if self.external_seen {
            self.external_update = true;
        } else if manual {
            self.external_update = false;
        }
        if manual && !outcome_message {
            self.show_message(tr(config.language, "refreshed"), false, Instant::now());
        }
        Ok(())
    }

    /// Rechecks an open deletion confirmation against fresh data, resetting the choice to No
    /// when its target changed. Returns true when it closed the confirmation with a message.
    fn refresh_confirmation(&mut self, store: &Store, config: &Config) -> Result<bool> {
        let language = config.language;
        match &mut self.screen {
            Screen::DeleteListConfirm {
                preview,
                delete,
                changed,
            } => {
                if !self.lists.iter().any(|list| list.id == preview.list_id) {
                    self.screen = Screen::ListPicker;
                    self.show_message(tr(language, "list_delete_missing"), true, Instant::now());
                    return Ok(true);
                }
                let current = store.preview_list_deletion(preview.list_id)?;
                if current != **preview {
                    **preview = current;
                    *delete = false;
                    *changed = true;
                }
            }
            Screen::PurgeTaskConfirm {
                task,
                delete,
                changed,
            } => {
                let Some(current) = self
                    .tasks
                    .iter()
                    .find(|current| current.id == task.id && current.deleted)
                else {
                    self.screen = Screen::Navigation;
                    self.show_message(tr(language, "task_left_trash"), true, Instant::now());
                    return Ok(true);
                };
                if current.version != task.version {
                    **task = current.clone();
                    *delete = false;
                    *changed = true;
                }
            }
            Screen::EmptyTrashConfirm {
                preview,
                delete,
                changed,
                from_picker,
            } => {
                let current = store.preview_empty_trash()?;
                if current.count == 0 {
                    self.screen = trash_confirmation_origin(*from_picker);
                    // An error is not hidden behind the external update notice.
                    self.show_message(tr(language, "trash_empty"), true, Instant::now());
                    return Ok(true);
                }
                if current != *preview {
                    *preview = current;
                    *delete = false;
                    *changed = true;
                }
            }
            _ => {}
        }
        Ok(false)
    }

    fn wants_mouse_capture(&self) -> bool {
        self.mouse_enabled && !matches!(self.screen, Screen::CopyText { .. })
    }

    fn open_copy_text(&mut self) {
        let text = match &self.screen {
            Screen::Editor(editor) => {
                format!(
                    "{}\n\n{}",
                    editor.fields[TITLE].text, editor.fields[DESCRIPTION].text
                )
            }
            Screen::Navigation => {
                let Some(task) = self.selected_task() else {
                    return;
                };
                format!("{}\n\n{}", task.title, task.description)
            }
            _ => return,
        };
        let previous = Box::new(std::mem::replace(&mut self.screen, Screen::Navigation));
        self.screen = Screen::CopyText {
            text,
            row: 0,
            column: 0,
            previous,
        };
        self.last_click = None;
    }

    fn row_identity(&self, index: usize) -> Option<RowIdentity> {
        self.visible
            .get(index)
            .map(|task| RowIdentity::Task(task.id))
    }

    fn set_language(&mut self, language: Language) {
        if self.language != language {
            self.language = language;
            self.rebuild_pickers();
            // Filter words match date group names, which change with the language.
            let selected_task = self.selected_task().map(|task| task.id);
            self.rebuild_visible();
            self.reselect(selected_task);
        }
    }

    /// Recomputes the shown entries of the list picker and an open editor or move-task
    /// picker from the current lists, keeping each selected entry where possible.
    fn rebuild_pickers(&mut self) {
        let language = self.language;
        self.picker.rebuild(&self.lists, true, language);
        if let Some(picker) = self.screen.editor_picker_mut() {
            picker.rebuild(&self.lists, false, language);
        }
    }

    /// Sends a filter key to the open picker. Returns false when the key does not edit
    /// a picker filter.
    fn picker_filter_key(&mut self, key: KeyEvent) -> bool {
        let language = self.language;
        match &mut self.screen {
            Screen::ListPicker => self.picker.filter_key(key, &self.lists, true, language),
            Screen::EditorListPicker { picker, .. } | Screen::MoveTaskPicker { picker, .. } => {
                picker.filter_key(key, &self.lists, false, language)
            }
            _ => false,
        }
    }

    fn open_picker(&mut self) {
        let identity = match self.view {
            View::Planned | View::History(None) => self
                .last_list
                .filter(|id| self.lists.iter().any(|list| list.id == *id))
                .map_or(RowIdentity::AllTasks, RowIdentity::List),
            View::List(id) | View::History(Some(id)) => RowIdentity::List(id),
            View::Trash => RowIdentity::Trash,
        };
        self.picker = ListPicker::new(&self.lists, true, identity, self.language);
        self.screen = Screen::ListPicker;
        self.last_click = None;
    }

    fn choose_picker(&mut self, store: &Store) -> Result<()> {
        let view = match self.picker.selected() {
            Some(RowIdentity::AllTasks) => View::Planned,
            Some(RowIdentity::List(id)) => View::List(id),
            Some(RowIdentity::Trash) => View::Trash,
            _ => return Ok(()),
        };
        self.set_view(view, store)
    }

    fn open_editor_list_picker(&mut self, store: &Store) -> Result<()> {
        self.refresh(store)?;
        let Screen::Editor(editor) = std::mem::replace(&mut self.screen, Screen::Navigation) else {
            unreachable!()
        };
        // Without a draft list, or with one that no longer exists, the first list is selected.
        let selected = editor
            .selected_list_id()
            .map_or(RowIdentity::AllTasks, RowIdentity::List);
        let picker = ListPicker::new(&self.lists, false, selected, self.language);
        self.screen = Screen::EditorListPicker { editor, picker };
        self.last_click = None;
        Ok(())
    }

    fn close_editor_list_picker(&mut self) {
        let Screen::EditorListPicker { editor, .. } =
            std::mem::replace(&mut self.screen, Screen::Navigation)
        else {
            unreachable!()
        };
        self.screen = Screen::Editor(editor);
        self.last_click = None;
    }

    fn choose_editor_list(&mut self, store: &Store, config: &Config) -> Result<()> {
        let Some(RowIdentity::List(id)) =
            self.screen.editor_picker().and_then(ListPicker::selected)
        else {
            return Ok(());
        };
        self.refresh(store)?;
        self.lists
            .iter()
            .find(|list| list.id == id)
            .with_context(|| tr(config.language, "list_unavailable"))?;
        self.close_editor_list_picker();
        if let Screen::Editor(editor) = &mut self.screen {
            editor.choose_list(id);
        }
        Ok(())
    }

    fn handle_mouse_on_date(
        &mut self,
        mouse: MouseEvent,
        now: Instant,
        store: &mut Store,
        config: &Config,
        today: NaiveDate,
    ) -> Result<()> {
        let date_changed = self.today != today;
        self.today = today;
        if date_changed {
            self.held.clear();
        }
        let result = self.handle_mouse(mouse, now, store, config);
        let refresh = if date_changed {
            self.refresh(store)
        } else {
            Ok(())
        };
        result.and(refresh)
    }

    fn handle_mouse(
        &mut self,
        mouse: MouseEvent,
        now: Instant,
        store: &mut Store,
        config: &Config,
    ) -> Result<()> {
        if !self.wants_mouse_capture() || !mouse.modifiers.is_empty() {
            return Ok(());
        }
        if matches!(
            mouse.kind,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) {
            self.last_click = None;
            let down = mouse.kind == MouseEventKind::ScrollDown;
            match &mut self.screen {
                Screen::Navigation => {
                    self.selection = if down {
                        self.selection.saturating_add(1)
                    } else {
                        self.selection.saturating_sub(1)
                    };
                    self.clamp_selection();
                }
                Screen::ListPicker => {
                    if self.picker.area.is_some_and(|area| {
                        mouse.column >= area.x
                            && mouse.column < area.right()
                            && mouse.row >= area.y
                            && mouse.row < area.bottom()
                    }) {
                        self.picker.selection = if down {
                            self.picker.selection.saturating_add(1)
                        } else {
                            self.picker.selection.saturating_sub(1)
                        };
                        self.picker.clamp();
                    }
                }
                Screen::EditorListPicker { picker, .. } | Screen::MoveTaskPicker { picker, .. } => {
                    if picker.area.is_some_and(|area| {
                        mouse.column >= area.x
                            && mouse.column < area.right()
                            && mouse.row >= area.y
                            && mouse.row < area.bottom()
                    }) {
                        picker.selection = if down {
                            picker.selection.saturating_add(1)
                        } else {
                            picker.selection.saturating_sub(1)
                        };
                        picker.clamp();
                    }
                }
                Screen::Help { .. } => {
                    self.help_scroll = if down {
                        self.help_scroll.saturating_add(1)
                    } else {
                        self.help_scroll.saturating_sub(1)
                    };
                    self.clamp_help_scroll();
                }
                _ => {}
            }
            return Ok(());
        }
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
            return Ok(());
        }
        let hit = self
            .mouse_targets
            .iter()
            .find(|(rect, _)| {
                mouse.column >= rect.x
                    && mouse.column < rect.right()
                    && mouse.row >= rect.y
                    && mouse.row < rect.bottom()
            })
            .copied();
        let Some((rect, target)) = hit else {
            self.last_click = None;
            return Ok(());
        };
        match target {
            MouseTarget::EditorListRow(index)
                if matches!(
                    self.screen,
                    Screen::EditorListPicker { .. } | Screen::MoveTaskPicker { .. }
                ) =>
            {
                let Some(identity) = self
                    .screen
                    .editor_picker()
                    .and_then(|picker| picker.entries.get(index).copied())
                else {
                    return Ok(());
                };
                let double_click = self.last_click.is_some_and(|(previous, at)| {
                    previous == identity
                        && now.saturating_duration_since(at) <= Duration::from_millis(400)
                });
                let moving = matches!(self.screen, Screen::MoveTaskPicker { .. });
                if let Screen::EditorListPicker { picker, .. }
                | Screen::MoveTaskPicker { picker, .. } = &mut self.screen
                {
                    picker.selection = index;
                    picker.clamp();
                }
                if double_click {
                    self.last_click = None;
                    if moving {
                        self.choose_move_destination(store, config)?;
                    } else {
                        self.choose_editor_list(store, config)?;
                    }
                } else {
                    self.last_click = Some((identity, now));
                }
            }
            MouseTarget::PickerRow(index) if matches!(self.screen, Screen::ListPicker) => {
                let Some(identity) = self.picker.entries.get(index).copied() else {
                    return Ok(());
                };
                let double_click = self.last_click.is_some_and(|(previous, at)| {
                    previous == identity
                        && now.saturating_duration_since(at) <= Duration::from_millis(400)
                });
                self.picker.selection = index;
                self.picker.clamp();
                if double_click {
                    self.last_click = None;
                    self.choose_picker(store)?;
                } else {
                    self.last_click = Some((identity, now));
                }
            }
            MouseTarget::Row(index) if matches!(self.screen, Screen::Navigation) => {
                let Some(identity) = self.row_identity(index) else {
                    return Ok(());
                };
                let double_click = self.last_click.is_some_and(|(previous, at)| {
                    previous == identity
                        && now.saturating_duration_since(at) <= Duration::from_millis(400)
                });
                self.selection = index;
                self.clamp_selection();
                if double_click {
                    self.last_click = None;
                    self.open_selection(store)?;
                } else {
                    self.last_click = Some((identity, now));
                }
            }
            MouseTarget::EditorField {
                index,
                scroll_row,
                scroll_column,
            } => {
                self.last_click = None;
                if let Screen::Editor(editor) = &mut self.screen {
                    editor.focus_field(index, self.today);
                    let row = scroll_row + usize::from(mouse.row - rect.y);
                    let column = scroll_column + usize::from(mouse.column - rect.x);
                    if index == DESCRIPTION {
                        let layout = TextLayout::new(
                            &editor.fields[index].text,
                            usize::from(rect.width.saturating_sub(1)),
                        );
                        editor.fields[index].set_cursor(layout.cursor_at(row, column), false);
                    } else if index != LIST {
                        editor.fields[index].set_cursor_position(row, column);
                    }
                }
                if index == LIST && matches!(self.screen, Screen::Editor(_)) {
                    self.open_editor_list_picker(store)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn clamp_help_scroll(&mut self) {
        self.help_scroll = self
            .help_scroll
            .min(self.help_rows.saturating_sub(self.help_page.max(1)));
    }

    /// Keeps just-closed tasks in their previous rows until the view changes.
    fn apply_holds(&mut self) {
        let visible = &self.visible;
        self.held.retain(|hold| {
            visible.iter().any(|task| {
                task.id == hold.id
                    && task.version == hold.version
                    && task.status != Status::Open
                    && !task.deleted
            })
        });
        // Place a hold after its anchor row is placed, so chains of held rows keep their order.
        let depth = |hold: &HeldTask| {
            let mut depth = 0;
            let mut anchor = hold.after;
            while let Some(id) = anchor.filter(|_| depth < self.held.len()) {
                match self.held.iter().find(|held| held.id == id) {
                    Some(held) => {
                        depth += 1;
                        anchor = held.after;
                    }
                    None => break,
                }
            }
            depth
        };
        let mut ordered = self.held.clone();
        ordered.sort_by_key(depth);
        for hold in ordered {
            let Some(from) = self.visible.iter().position(|task| task.id == hold.id) else {
                continue;
            };
            let task = self.visible.remove(from);
            let to = match hold.after {
                None => 0,
                Some(after) => self
                    .visible
                    .iter()
                    .position(|task| task.id == after)
                    .map_or(from.min(self.visible.len()), |index| index + 1),
            };
            self.visible.insert(to, task);
        }
    }

    fn is_held(&self, id: i64) -> bool {
        self.held.iter().any(|hold| hold.id == id)
    }

    fn row_count(&self) -> usize {
        self.visible.len()
    }

    /// The row that First selects: in All tasks and list views,
    /// the first row that is not under the Earlier heading. A held row counts under the
    /// heading it shows. Without such a row, and in History and Trash, it is row 0.
    fn first_row_from_today(&self) -> usize {
        if !matches!(self.view, View::Planned | View::List(_)) {
            return 0;
        }
        group_rows(
            &self.visible,
            &|task| self.is_held(task.id),
            GroupLayout::Planned,
            self.today,
            self.language,
        )
        .iter()
        .find(|group| group.key != Bucket::Overdue.key())
        .and_then(|group| group.rows.first())
        .map_or(0, |row| row.index)
    }

    /// The row that Last selects: in All tasks and list views, the
    /// last open task. A done or cancelled task is skipped, even in a held row. Without an
    /// open task, and in History and Trash, it is the last row.
    fn last_open_row(&self) -> usize {
        let last = self.row_count().saturating_sub(1);
        if !matches!(self.view, View::Planned | View::List(_)) {
            return last;
        }
        self.visible
            .iter()
            .rposition(|task| self.is_open_row(task))
            .unwrap_or(last)
    }

    fn is_open_row(&self, task: &Task) -> bool {
        task.status == Status::Open && !self.folded_rows.contains_key(&task.id)
    }

    fn clamp_selection(&mut self) {
        self.selection = self.selection.min(self.row_count().saturating_sub(1));
    }

    fn selected_task(&self) -> Option<&Task> {
        self.visible
            .get(self.selection)
            .filter(|task| !self.folded_rows.contains_key(&task.id))
    }

    fn show_message(&mut self, text: impl Into<String>, is_error: bool, now: Instant) {
        self.message = Some(TransientMessage {
            text: text.into(),
            is_error,
            created_at: now,
        });
    }

    /// Passes an F5 request to the sync worker and shows what sync did or why it failed.
    fn report_sync(&mut self, sync: Option<&SyncWorker>, config: &Config, now: Instant) {
        let requested = std::mem::take(&mut self.sync_requested);
        if let Some(notice) = self.sync_notice.take() {
            let key = match notice {
                SyncNotice::Received => "sync_received",
                SyncNotice::Conflict => "sync_conflict",
            };
            self.show_message(tr(config.language, key), false, now);
        }
        let Some(sync) = sync else {
            return;
        };
        if requested {
            sync.sync_now();
        }
        if let Some(failure) = sync.take_failure() {
            self.show_message(
                sync_failure_message(config.language, failure.kind),
                true,
                now,
            );
        }
    }

    fn expire_message(&mut self, now: Instant) {
        if self.message.as_ref().is_some_and(|message| {
            now.saturating_duration_since(message.created_at) >= MESSAGE_LIFETIME
        }) {
            self.message = None;
        }
    }

    fn set_error(&mut self, error: anyhow::Error, config: &Config) {
        self.show_message(
            format!(
                "{}: {}",
                tr(config.language, "error"),
                error_message(config.language, &error)
            ),
            true,
            Instant::now(),
        );
    }

    fn copy_selection(&mut self, config: &Config) -> Result<()> {
        let buffer = match &self.screen {
            Screen::Editor(editor) if editor.active != LIST => &editor.fields[editor.active],
            Screen::Filter(buffer) | Screen::ListName { buffer, .. } => buffer,
            _ => return Ok(()),
        };
        let Some(selection) = buffer.selection() else {
            return Ok(());
        };
        let text = buffer.text[selection].to_owned();
        self.clipboard
            .set_text(&text)
            .with_context(|| tr(config.language, "copy_failed"))?;
        self.show_message(tr(config.language, "copied"), false, Instant::now());
        Ok(())
    }

    fn apply_language_change(&mut self, config: &mut Config, path: &Path) -> Result<()> {
        let Some(language) = self.pending_language.take() else {
            return Ok(());
        };
        config.save_language(path, language)?;
        config.language = language;
        let Screen::Language { previous, .. } =
            std::mem::replace(&mut self.screen, Screen::Navigation)
        else {
            unreachable!()
        };
        self.screen = *previous;
        self.last_click = None;
        self.show_message(tr(language, "language_saved"), false, Instant::now());
        Ok(())
    }

    fn handle_key(&mut self, key: KeyEvent, store: &mut Store, config: &Config) -> bool {
        self.last_click = None;
        self.set_language(config.language);
        match self.dispatch_key(key, store, config) {
            Ok(quit) => quit,
            Err(error) => {
                self.set_error(error, config);
                false
            }
        }
    }

    fn handle_key_on_date(
        &mut self,
        key: KeyEvent,
        store: &mut Store,
        config: &Config,
        today: NaiveDate,
    ) -> bool {
        let date_changed = self.today != today;
        let new_preview = date_changed
            && key.code == KeyCode::Enter
            && matches!(&self.screen, Screen::Calendar(picker)
                if picker.calendar.preview(self.today) != picker.calendar.preview(today));
        self.today = today;
        if date_changed {
            self.held.clear();
            if !self.marks.is_empty() || new_preview {
                if let Err(error) = self.refresh(store) {
                    self.set_error(error, config);
                    return false;
                }
                if new_preview || self.marks.is_empty() {
                    self.show_message(tr(config.language, "review_date"), false, Instant::now());
                    return false;
                }
            }
        }
        let quit = self.handle_key(key, store, config);
        if date_changed
            && let Err(error) = self.refresh(store)
            && !self
                .message
                .as_ref()
                .is_some_and(|message| message.is_error)
        {
            self.set_error(error, config);
        }
        quit
    }

    fn dispatch_key(&mut self, key: KeyEvent, store: &mut Store, config: &Config) -> Result<bool> {
        let mut action = config.action(key, self.mode());
        if action.is_none() && matches!(self.screen, Screen::Commands(_)) {
            action = self.command_key(key);
            if action.is_none() {
                return Ok(false);
            }
        }
        if action.is_none() && self.picker_filter_key(key) {
            return Ok(false);
        }
        if let Some(preset) = action.and_then(due_preset)
            && let Screen::Editor(editor) = &mut self.screen
            && editor.active == DUE
        {
            let value = preset
                .resolve(self.today)?
                .map(|date| date.to_string())
                .unwrap_or_default();
            editor.fields[DUE].replace_all(&value);
            return Ok(false);
        }
        match action {
            Some(Action::PickDate) => {
                self.open_calendar();
                return Ok(false);
            }
            Some(Action::Language) => {
                let previous = Box::new(std::mem::replace(&mut self.screen, Screen::Navigation));
                self.screen = Screen::Language {
                    selected: config.language,
                    previous,
                };
                self.pending_language = None;
                return Ok(false);
            }
            Some(Action::CopySelection) => {
                self.copy_selection(config)?;
                return Ok(false);
            }
            Some(Action::Refresh) => {
                self.sync_requested = true;
                self.refresh_changes(store, config, Local::now().date_naive(), true)?;
                return Ok(false);
            }
            Some(Action::ToggleMouse) => {
                self.mouse_enabled = !self.mouse_enabled;
                self.last_click = None;
                self.show_message(
                    tr(
                        config.language,
                        if self.mouse_enabled {
                            "mouse_on"
                        } else {
                            "mouse_off"
                        },
                    ),
                    false,
                    Instant::now(),
                );
                return Ok(false);
            }
            Some(Action::CopyText) => {
                self.open_copy_text();
                return Ok(false);
            }
            _ => {}
        }
        let moving = matches!(self.screen, Screen::MoveTaskPicker { .. });
        match &mut self.screen {
            Screen::EditorListPicker { picker, .. } | Screen::MoveTaskPicker { picker, .. } => {
                match action {
                    Some(action @ (Action::Up | Action::Down | Action::First | Action::Last)) => {
                        picker.selection =
                            navigation_selection(picker.selection, picker.entries.len(), action);
                        picker.clamp();
                    }
                    Some(action @ (Action::PageUp | Action::PageDown)) => {
                        let page = picker.area.map_or(10, |area| usize::from(area.height));
                        picker.selection = page_selection(
                            picker.selection,
                            picker.entries.len(),
                            page,
                            action == Action::PageDown,
                        );
                        picker.clamp();
                    }
                    Some(Action::Open) => {
                        if moving {
                            self.choose_move_destination(store, config)?;
                        } else {
                            self.choose_editor_list(store, config)?;
                        }
                    }
                    Some(Action::Back) if !picker.filter.is_empty() => {
                        picker.set_filter(String::new(), &self.lists, false, config.language);
                    }
                    Some(Action::Back | Action::Lists) => {
                        if moving {
                            self.screen = Screen::Navigation;
                            self.last_click = None;
                        } else {
                            self.close_editor_list_picker();
                        }
                        self.refresh(store)?;
                    }
                    Some(Action::Help) => self.open_help(),
                    _ => {}
                }
                return Ok(false);
            }
            Screen::Language { selected, .. } => {
                match action {
                    Some(action @ (Action::Up | Action::Down | Action::First | Action::Last)) => {
                        let index = usize::from(*selected == Language::Da);
                        *selected = if navigation_selection(index, 2, action) == 0 {
                            Language::En
                        } else {
                            Language::Da
                        };
                    }
                    Some(Action::Apply) => self.pending_language = Some(*selected),
                    Some(Action::Back) => {
                        let Screen::Language { previous, .. } =
                            std::mem::replace(&mut self.screen, Screen::Navigation)
                        else {
                            unreachable!()
                        };
                        self.screen = *previous;
                        self.pending_language = None;
                    }
                    _ => {}
                }
                return Ok(false);
            }
            Screen::ListPicker => {
                match action {
                    Some(Action::Quit) => return Ok(true),
                    Some(Action::Back) if !self.picker.filter.is_empty() => {
                        self.picker
                            .set_filter(String::new(), &self.lists, true, config.language);
                    }
                    Some(Action::Back | Action::Lists) => {
                        self.screen = Screen::Navigation;
                        self.refresh(store)?;
                    }
                    Some(Action::AllTasks) => self.set_view(View::Planned, store)?,
                    Some(Action::Open) => self.choose_picker(store)?,
                    Some(action @ (Action::Up | Action::Down | Action::First | Action::Last)) => {
                        self.picker.selection = navigation_selection(
                            self.picker.selection,
                            self.picker.entries.len(),
                            action,
                        );
                        self.picker.clamp();
                    }
                    Some(action @ (Action::PageUp | Action::PageDown)) => {
                        let page = self.picker.area.map_or(10, |area| usize::from(area.height));
                        self.picker.selection = page_selection(
                            self.picker.selection,
                            self.picker.entries.len(),
                            page,
                            action == Action::PageDown,
                        );
                        self.picker.clamp();
                    }
                    Some(Action::NewList) => {
                        self.screen = Screen::ListName {
                            id: None,
                            buffer: TextBuffer::default(),
                        };
                    }
                    Some(Action::RenameList) => {
                        if let Some(RowIdentity::List(id)) = self.picker.selected()
                            && let Some(list) = self.lists.iter().find(|list| list.id == id)
                        {
                            self.screen = Screen::ListName {
                                id: Some(id),
                                buffer: TextBuffer::new(&list.name),
                            };
                        }
                    }
                    Some(Action::DeleteList) => match self.picker.selected() {
                        Some(RowIdentity::List(id)) => {
                            if self.lists.iter().map(|list| list.id).min() == Some(id) {
                                self.show_message(
                                    tr(config.language, "default_list_cannot_delete"),
                                    false,
                                    Instant::now(),
                                );
                            } else {
                                self.screen = Screen::DeleteListConfirm {
                                    preview: Box::new(store.preview_list_deletion(id)?),
                                    delete: false,
                                    changed: false,
                                };
                            }
                        }
                        Some(RowIdentity::Trash) => {
                            self.confirm_empty_trash(store, config, true)?
                        }
                        _ => {}
                    },
                    Some(Action::MoveUp | Action::MoveDown) if !self.picker.filter.is_empty() => {
                        self.show_message(
                            tr(config.language, "clear_filter_to_reorder"),
                            false,
                            Instant::now(),
                        );
                    }
                    Some(Action::MoveUp | Action::MoveDown) => {
                        if let Some(RowIdentity::List(id)) = self.picker.selected() {
                            store.move_list(id, action == Some(Action::MoveDown))?;
                            self.refresh(store)?;
                        }
                    }
                    Some(Action::Help) => self.open_help(),
                    _ => {}
                }
                return Ok(false);
            }
            Screen::DeleteListConfirm { delete, .. }
            | Screen::PurgeTaskConfirm { delete, .. }
            | Screen::EmptyTrashConfirm { delete, .. } => {
                match confirm_key(key, action, Action::Back) {
                    ConfirmKey::Cancel => self.cancel_deletion(store)?,
                    ConfirmKey::Answer(choice) => {
                        *delete = choice;
                        self.finish_deletion(store, config)?;
                    }
                    ConfirmKey::Toggle => *delete = !*delete,
                    ConfirmKey::Accept => self.finish_deletion(store, config)?,
                    ConfirmKey::Ignore => {}
                }
                return Ok(false);
            }
            Screen::ConfirmDiscard { discard, .. } => {
                match confirm_key(key, action, Action::Discard) {
                    ConfirmKey::Cancel => self.finish_discard_confirmation(false, store)?,
                    ConfirmKey::Answer(choice) => {
                        self.finish_discard_confirmation(choice, store)?
                    }
                    ConfirmKey::Toggle => *discard = !*discard,
                    ConfirmKey::Accept => {
                        let discard = *discard;
                        self.finish_discard_confirmation(discard, store)?;
                    }
                    ConfirmKey::Ignore => {}
                }
                return Ok(false);
            }
            Screen::CopyText {
                text, row, column, ..
            } => {
                let last_row = text
                    .lines()
                    .count()
                    .saturating_sub(1)
                    .min(u16::MAX as usize) as u16;
                let page = self.copy_page.clamp(1, u16::MAX as usize) as u16;
                match action {
                    Some(Action::Close) => {
                        let Screen::CopyText { previous, .. } =
                            std::mem::replace(&mut self.screen, Screen::Navigation)
                        else {
                            unreachable!()
                        };
                        self.screen = *previous;
                        self.refresh(store)?;
                    }
                    Some(Action::Up) => *row = row.saturating_sub(1),
                    Some(Action::Down) => *row = row.saturating_add(1).min(last_row),
                    Some(Action::PageUp) => *row = row.saturating_sub(page),
                    Some(Action::PageDown) => *row = row.saturating_add(page).min(last_row),
                    Some(Action::ScrollLeft) => *column = column.saturating_sub(1),
                    Some(Action::ScrollRight) => {
                        let widest = text.lines().map(UnicodeWidthStr::width).max().unwrap_or(0);
                        *column = column
                            .saturating_add(1)
                            .min(widest.saturating_sub(1).min(u16::MAX as usize) as u16);
                    }
                    _ => {}
                }
                return Ok(false);
            }
            Screen::Editor(editor) => {
                match action {
                    Some(Action::PickList) => self.open_editor_list_picker(store)?,
                    Some(Action::Open | Action::Lists) if editor.active == LIST => {
                        self.open_editor_list_picker(store)?
                    }
                    Some(Action::Save) => self.save_editor(store, config)?,
                    Some(Action::Discard) => {
                        if editor.is_dirty() {
                            let Screen::Editor(editor) =
                                std::mem::replace(&mut self.screen, Screen::Navigation)
                            else {
                                unreachable!()
                            };
                            self.screen = Screen::ConfirmDiscard {
                                editor,
                                discard: false,
                            };
                        } else {
                            self.screen = Screen::Navigation;
                            self.refresh(store)?;
                        }
                    }
                    Some(Action::NextField) => {
                        editor.focus_field(editor.adjacent_field(true), self.today);
                    }
                    Some(Action::PreviousField) => {
                        editor.focus_field(editor.adjacent_field(false), self.today);
                    }
                    _ => {
                        if key.code == KeyCode::Enter
                            && key.modifiers.is_empty()
                            && matches!(editor.active, TITLE | DUE)
                        {
                            self.save_editor(store, config)?;
                        } else if editor.active == LIST {
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && !key.modifiers.contains(KeyModifiers::ALT)
                                && matches!(key.code, KeyCode::Char('z' | 'Z' | 'y' | 'Y'))
                            {
                                editor.fields[LIST].key(key, false);
                            }
                        } else if editor.active == DESCRIPTION
                            && matches!(key.code, KeyCode::Up | KeyCode::Down)
                        {
                            editor.fields[DESCRIPTION].move_wrapped_vertical(
                                key.code == KeyCode::Down,
                                self.description_width,
                                key.modifiers.contains(KeyModifiers::SHIFT),
                            );
                        } else {
                            editor.fields[editor.active].key(key, editor.active == DESCRIPTION);
                        }
                    }
                }
                return Ok(false);
            }
            Screen::Filter(buffer) => {
                match action {
                    Some(Action::Apply) => {
                        let query = Query::parse(&buffer.text)?;
                        self.filter = buffer.text.clone();
                        self.query = query;
                        self.screen = Screen::Navigation;
                        self.filter_origin = None;
                        self.filter_invalid = false;
                        self.held.clear();
                        let view = self.view;
                        self.refresh(store)?;
                        // A refresh that left a deleted list already chose the selection.
                        if self.view == view {
                            self.select_start();
                        }
                        self.message = None;
                    }
                    Some(Action::Discard | Action::Back) => self.discard_typed_filter(store)?,
                    _ => {
                        let before = buffer.text.clone();
                        buffer.key(key, false);
                        if buffer.text != before {
                            let text = buffer.text.clone();
                            self.apply_typed_filter(&text);
                        }
                    }
                }
                return Ok(false);
            }
            Screen::ListName { id, buffer } => {
                match action {
                    Some(Action::Apply) => {
                        let list = if let Some(id) = id {
                            store.rename_list(*id, &buffer.text)?
                        } else {
                            store.create_list(&buffer.text)?
                        };
                        self.screen = Screen::ListPicker;
                        // The saved list may not match the filter, so the filter is cleared.
                        self.picker.filter.clear();
                        self.refresh(store)?;
                        self.picker.select(RowIdentity::List(list.id));
                        self.show_message(tr(config.language, "saved"), false, Instant::now());
                    }
                    Some(Action::Discard | Action::Back) => {
                        self.screen = Screen::ListPicker;
                        self.refresh(store)?;
                    }
                    _ => {
                        buffer.key(key, false);
                    }
                }
                return Ok(false);
            }
            Screen::Help { .. } => {
                match action {
                    Some(Action::Close | Action::Back) => {
                        let Screen::Help { previous } =
                            std::mem::replace(&mut self.screen, Screen::Navigation)
                        else {
                            unreachable!()
                        };
                        self.screen = *previous;
                        self.refresh(store)?;
                    }
                    Some(Action::Up) => self.help_scroll = self.help_scroll.saturating_sub(1),
                    Some(Action::Down) => self.help_scroll = self.help_scroll.saturating_add(1),
                    Some(Action::PageUp) => {
                        self.help_scroll = self.help_scroll.saturating_sub(self.help_page.max(1));
                    }
                    Some(Action::PageDown) => {
                        self.help_scroll = self.help_scroll.saturating_add(self.help_page.max(1));
                    }
                    Some(Action::First) => self.help_scroll = 0,
                    Some(Action::Last) => self.help_scroll = usize::MAX,
                    _ => {}
                }
                self.clamp_help_scroll();
                return Ok(false);
            }
            Screen::Calendar(_) => {
                self.calendar_key(key, store, config)?;
                return Ok(false);
            }
            Screen::Commands(_) => return Ok(false),
            Screen::Navigation => {}
        }
        let Some(action) = action else {
            return Ok(false);
        };
        if !self.marks.is_empty() && !selection::allowed_with_marks(action) {
            self.show_message(tr(config.language, "finish_marks"), true, Instant::now());
            return Ok(false);
        }
        if matches!(action, Action::Plan | Action::MoveTask) && self.has_hidden_marks() {
            self.show_message(tr(config.language, "hidden_marks"), true, Instant::now());
            return Ok(false);
        }
        if let Some(preset) = due_preset(action) {
            if self.view != View::Trash {
                self.change_selection(
                    self.targets(),
                    TaskEdit::Due(preset.resolve(self.today)?),
                    store,
                )?;
            }
            return Ok(false);
        };
        match action {
            Action::Quit => return Ok(true),
            Action::Commands => self.open_commands(config),
            Action::Plan => self.open_calendar(),
            Action::Mark => self.toggle_mark(),
            Action::Back if !self.marks.is_empty() => self.marks.clear(),
            Action::ToggleDone if !self.marks.is_empty() => self.change_selection(
                self.targets(),
                TaskEdit::Status(Status::Done, Some(self.today), Some(Utc::now())),
                store,
            )?,
            Action::Repeat => {
                if let Some(edit) = self.repeat {
                    self.change_selection(self.targets(), edit, store)?;
                } else {
                    self.show_message(tr(config.language, "no_repeat"), false, Instant::now());
                }
            }
            Action::Fold => self.toggle_fold(),
            Action::Open if self.is_folded() => self.toggle_fold(),
            Action::EditTitle => {
                self.open_selection(store)?;
                if let Screen::Editor(editor) = &mut self.screen {
                    editor.active = TITLE;
                }
            }
            Action::NewRelated => {
                if let Some(task) = self.selected_task() {
                    let mut editor = TaskEditor::new(None, task.list_id);
                    let due = task.due.map(|date| date.to_string()).unwrap_or_default();
                    editor.initial_text[DUE] = due.clone();
                    editor.fields[DUE] = TextBuffer::new(due);
                    self.screen = Screen::Editor(Box::new(editor));
                    self.message = None;
                    self.held.clear();
                }
            }
            action @ (Action::Up | Action::Down | Action::First | Action::Last) => {
                let start = self.first_row_from_today();
                let end = self.last_open_row();
                self.selection =
                    task_selection(self.selection, self.row_count(), start, end, action);
                self.clamp_selection();
            }
            action @ (Action::PageUp | Action::PageDown) => {
                self.selection = page_selection(
                    self.selection,
                    self.row_count(),
                    self.page_rows,
                    action == Action::PageDown,
                );
                self.clamp_selection();
            }
            Action::Lists => {
                self.refresh(store)?;
                self.open_picker();
            }
            Action::AllTasks => self.set_view(View::Planned, store)?,
            Action::Back if !self.filter.is_empty() => self.clear_filter(store)?,
            Action::Back | Action::History if matches!(self.view, View::History(_)) => {
                let origin = self
                    .history_origin
                    .as_ref()
                    .map_or(View::Planned, |(view, _)| *view);
                self.set_view(origin, store)?;
            }
            Action::History if self.view != View::Trash => self.open_history(store)?,
            Action::Back if self.view != View::Planned => self.set_view(View::Planned, store)?,
            Action::Open => self.open_selection(store)?,
            Action::NewTask if matches!(self.view, View::Planned | View::List(_)) => {
                self.new_task()
            }
            Action::Filter => {
                if !self.folded.is_empty() {
                    let anchor = self.visible.get(self.selection).map(|task| task.id);
                    self.folded.clear();
                    self.rebuild_visible();
                    self.select_task_id(anchor);
                }
                self.filter_origin = Some(FilterOrigin {
                    selected_task: self.selected_task().map(|task| task.id),
                    selection: self.selection,
                    list_state: self.list_state,
                    held: self.held.clone(),
                });
                self.filter_invalid = false;
                self.screen = Screen::Filter(TextBuffer::new(&self.filter));
            }
            Action::Help => self.open_help(),
            Action::MoveTask => self.open_move_picker(store)?,
            Action::Undo if self.view != View::Trash => self.undo_last(store, config)?,
            Action::Trash if self.view == View::Trash => self.confirm_task_purge(),
            Action::EmptyTrash => {
                if self.view == View::Trash {
                    self.confirm_empty_trash(store, config, false)?;
                }
            }
            _ => self.task_action(action, store, config)?,
        }
        Ok(false)
    }

    fn open_help(&mut self) {
        let previous = Box::new(std::mem::replace(&mut self.screen, Screen::Navigation));
        self.screen = Screen::Help { previous };
        self.help_scroll = 0;
        self.last_click = None;
    }

    /// Removes the applied filter and keeps the current view and selected task. Without a
    /// visible selected task, it selects the row that First selects.
    fn clear_filter(&mut self, store: &Store) -> Result<()> {
        self.folded.clear();
        let selected = self.selected_task().map(|task| task.id);
        self.filter.clear();
        self.query = Query::default();
        self.held.clear();
        let view = self.view;
        self.refresh(store)?;
        // A refresh that left a deleted list already chose the selection.
        if self.view == view {
            self.select_task_or_start(selected);
        }
        Ok(())
    }

    fn open_move_picker(&mut self, store: &Store) -> Result<()> {
        let targets = self.targets();
        let Some(task) = self.target_task() else {
            return Ok(());
        };
        let list_id = task.list_id;
        self.refresh(store)?;
        let picker = ListPicker::new(
            &self.lists,
            false,
            RowIdentity::List(list_id),
            self.language,
        );
        self.screen = Screen::MoveTaskPicker { targets, picker };
        self.last_click = None;
        Ok(())
    }

    fn choose_move_destination(&mut self, store: &mut Store, _config: &Config) -> Result<()> {
        let Screen::MoveTaskPicker { targets, picker } = &self.screen else {
            return Ok(());
        };
        let Some(RowIdentity::List(id)) = picker.selected() else {
            return Ok(());
        };
        let targets = targets.clone();
        self.screen = Screen::Navigation;
        self.last_click = None;
        self.change_selection(targets, TaskEdit::List(id), store)
    }

    fn undo_last(&mut self, store: &mut Store, config: &Config) -> Result<()> {
        let Some(entry) = self.undo.take() else {
            self.show_message(
                tr(config.language, "nothing_to_undo"),
                false,
                Instant::now(),
            );
            return Ok(());
        };
        let current = store.task(entry.task_id)?;
        let changed = |id: i64| {
            anyhow::anyhow!("Task {id} changed since the last action. Nothing was undone.")
        };
        if current.version != entry.version {
            return Err(changed(entry.task_id));
        }
        let mut reveal = vec![entry.task_id];
        match entry.kind {
            UndoKind::Status {
                status,
                status_changed_on,
                status_changed_at,
            } => {
                store.restore_status(
                    current.id,
                    current.version,
                    status,
                    status_changed_on,
                    status_changed_at,
                )?;
            }
            UndoKind::Selection(changes) => {
                store.change_tasks(&changes)?;
                reveal = changes.iter().map(|change| change.id).collect();
            }
            UndoKind::Deleted(previous) => {
                store.set_deleted(current.id, current.version, previous)?;
            }
            UndoKind::Fields(previous) => {
                store.update_task(current.id, current.version, &previous)?;
            }
            UndoKind::Swap {
                other_id,
                other_version,
            } => {
                let other = store.task(other_id)?;
                if other.version != other_version {
                    return Err(changed(other_id));
                }
                store.swap_positions(&current, &other)?;
            }
        }
        self.held.retain(|hold| hold.id != entry.task_id);
        self.refresh_showing(store, &reveal)?;
        self.select_task_id(Some(entry.task_id));
        self.show_message(tr(config.language, "undone"), false, Instant::now());
        Ok(())
    }

    fn paste(&mut self, text: &str) {
        match &mut self.screen {
            Screen::Calendar(picker) => picker
                .calendar
                .input
                .extend(text.chars().filter(|c| !c.is_control())),
            Screen::Commands(commands) => {
                commands
                    .query
                    .extend(text.chars().filter(|c| !c.is_control()));
                commands.selection = 0;
            }
            Screen::Editor(editor) if editor.active != LIST => {
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                let normalized = if editor.active == DESCRIPTION {
                    normalized
                } else {
                    normalized.replace('\n', " ")
                };
                editor.fields[editor.active].insert(&normalized);
            }
            Screen::Filter(buffer) => {
                if buffer.insert(&text.replace(['\r', '\n'], " ")) {
                    let text = buffer.text.clone();
                    self.apply_typed_filter(&text);
                }
            }
            Screen::ListName { buffer, .. } => {
                buffer.insert(&text.replace(['\r', '\n'], " "));
            }
            Screen::ListPicker => {
                let filter = format!("{}{}", self.picker.filter, text.replace(['\r', '\n'], " "));
                self.picker
                    .set_filter(filter, &self.lists, true, self.language);
            }
            Screen::EditorListPicker { picker, .. } | Screen::MoveTaskPicker { picker, .. } => {
                let filter = format!("{}{}", picker.filter, text.replace(['\r', '\n'], " "));
                picker.set_filter(filter, &self.lists, false, self.language);
            }
            _ => {}
        }
    }

    /// Applies filter text typed into the open filter input to the task rows at once.
    /// Text that does not parse keeps the rows of the last valid text.
    fn apply_typed_filter(&mut self, text: &str) {
        match Query::parse(text) {
            Ok(query) => {
                self.query = query;
                self.filter_invalid = false;
                self.rebuild_visible();
                self.select_start();
            }
            Err(_) => self.filter_invalid = true,
        }
    }

    /// Closes the filter input and restores the filter, results, held rows, selected
    /// task, and scroll position from before it opened.
    fn discard_typed_filter(&mut self, store: &Store) -> Result<()> {
        self.screen = Screen::Navigation;
        self.filter_invalid = false;
        // The applied filter text always parsed. It changes only on Enter, or when a
        // refresh leaves a deleted list, so the rows match the filter that is shown.
        self.query = Query::parse(&self.filter).unwrap_or_default();
        let Some(origin) = self.filter_origin.take() else {
            return self.refresh(store);
        };
        self.held = origin.held;
        self.list_state = origin.list_state;
        self.refresh(store)?;
        match origin.selected_task {
            Some(id) => {
                self.selection = origin.selection;
                self.select_task_id(Some(id));
            }
            None => self.select_start(),
        }
        Ok(())
    }

    fn finish_discard_confirmation(&mut self, discard: bool, store: &Store) -> Result<()> {
        let Screen::ConfirmDiscard { editor, .. } =
            std::mem::replace(&mut self.screen, Screen::Navigation)
        else {
            unreachable!()
        };
        if discard {
            self.refresh(store)?;
        } else {
            self.screen = Screen::Editor(editor);
        }
        Ok(())
    }

    fn set_view(&mut self, view: View, store: &Store) -> Result<()> {
        self.screen = Screen::Navigation;
        self.last_click = None;
        if view == self.view {
            return self.refresh(store);
        }
        for visited in [self.view, view] {
            if let View::List(id) | View::History(Some(id)) = visited {
                self.last_list = Some(id);
            }
        }
        if let Some((origin, bookmark)) = self.history_origin.take() {
            if view == origin {
                let selected_task = self.restore_view_state(view, Some(bookmark));
                self.refresh(store)?;
                if self.view == view {
                    self.select_task_id(selected_task);
                }
                return Ok(());
            }
            if origin == View::Planned {
                self.planned_bookmark = Some(bookmark);
            }
        }
        if self.view == View::Planned {
            self.planned_bookmark = Some(self.bookmark());
        }
        let bookmark = if view == View::Planned {
            self.planned_bookmark.take()
        } else {
            None
        };
        let selected_task = self.restore_view_state(view, bookmark);
        self.refresh(store)?;
        if self.view == view {
            self.select_task_id(selected_task);
        }
        Ok(())
    }

    fn bookmark(&self) -> PlannedBookmark {
        PlannedBookmark {
            filter: self.filter.clone(),
            query: self.query.clone(),
            selected_task: self.selected_task().map(|task| task.id),
            list_state: self.list_state,
        }
    }

    fn restore_view_state(&mut self, view: View, bookmark: Option<PlannedBookmark>) -> Option<i64> {
        self.view = view;
        self.marks.clear();
        self.folded.clear();
        self.folded_rows.clear();
        self.selection = 0;
        self.list_state = ListState::default();
        self.visible.clear();
        self.held.clear();
        self.filter.clear();
        self.query = Query::default();
        let selected_task = bookmark
            .as_ref()
            .and_then(|bookmark| bookmark.selected_task);
        if let Some(bookmark) = bookmark {
            self.list_state = bookmark.list_state;
            self.filter = bookmark.filter;
            self.query = bookmark.query;
        }
        selected_task
    }

    /// Selects the row that First selects. Used when no task is known for the rows.
    fn select_start(&mut self) {
        self.selection = self.first_row_from_today();
        self.clamp_selection();
    }

    /// Selects the task again after the rows changed. A task that left the rows keeps its
    /// row position. Without a selected task, it selects the row that First selects.
    fn reselect(&mut self, selected_task: Option<i64>) {
        match selected_task {
            Some(id) => self.select_task_id(Some(id)),
            None => self.select_start(),
        }
    }

    /// Selects the task when it is visible, and the row that First selects otherwise.
    fn select_task_or_start(&mut self, selected_task: Option<i64>) {
        match self
            .visible
            .iter()
            .position(|task| Some(task.id) == selected_task)
        {
            Some(index) => self.selection = index,
            None => self.select_start(),
        }
        self.clamp_selection();
    }

    fn select_task_id(&mut self, selected_task: Option<i64>) {
        if let Some(index) = self
            .visible
            .iter()
            .position(|task| Some(task.id) == selected_task)
        {
            self.selection = index;
        }
        self.clamp_selection();
    }

    fn open_history(&mut self, store: &Store) -> Result<()> {
        self.history_origin = Some((self.view, self.bookmark()));
        self.restore_view_state(View::History(self.view.scope().0), None);
        self.refresh(store)?;
        Ok(())
    }

    /// Closes a deletion confirmation without deleting, returning to the screen that opened it.
    fn cancel_deletion(&mut self, store: &Store) -> Result<()> {
        self.screen = match self.screen {
            Screen::DeleteListConfirm { .. }
            | Screen::EmptyTrashConfirm {
                from_picker: true, ..
            } => Screen::ListPicker,
            _ => Screen::Navigation,
        };
        self.refresh(store)
    }

    /// Applies the selected choice of the open deletion confirmation.
    fn finish_deletion(&mut self, store: &mut Store, config: &Config) -> Result<()> {
        match self.screen {
            Screen::DeleteListConfirm { .. } => self.finish_list_deletion(store, config),
            Screen::PurgeTaskConfirm { .. } => self.finish_task_purge(store, config),
            Screen::EmptyTrashConfirm { .. } => self.finish_empty_trash(store, config),
            _ => Ok(()),
        }
    }

    /// Opens the Delete forever confirmation for the selected task in Trash.
    fn confirm_task_purge(&mut self) {
        if let Some(task) = self.selected_task().filter(|task| task.deleted) {
            self.screen = Screen::PurgeTaskConfirm {
                task: Box::new(task.clone()),
                delete: false,
                changed: false,
            };
        }
    }

    fn finish_task_purge(&mut self, store: &mut Store, config: &Config) -> Result<()> {
        let Screen::PurgeTaskConfirm { task, delete, .. } = &self.screen else {
            return Ok(());
        };
        if !delete {
            return self.cancel_deletion(store);
        }
        let language = config.language;
        match store.purge_task(task.id, task.version)? {
            TaskPurgeOutcome::Deleted => {
                self.screen = Screen::Navigation;
                // A deleted task cannot be restored, so no earlier action can be undone safely.
                self.undo = None;
                self.refresh(store)?;
                self.show_message(tr(language, "deleted_forever"), false, Instant::now());
            }
            TaskPurgeOutcome::Changed(current) => {
                self.screen = Screen::PurgeTaskConfirm {
                    task: Box::new(current),
                    delete: false,
                    changed: true,
                };
                self.refresh(store)?;
            }
            TaskPurgeOutcome::NotInTrash => {
                self.screen = Screen::Navigation;
                self.refresh(store)?;
                self.show_message(tr(language, "task_left_trash"), true, Instant::now());
            }
        }
        Ok(())
    }

    /// Opens the Empty Trash confirmation, or reports an empty Trash without opening it.
    fn confirm_empty_trash(
        &mut self,
        store: &Store,
        config: &Config,
        from_picker: bool,
    ) -> Result<()> {
        let preview = store.preview_empty_trash()?;
        if preview.count == 0 {
            self.show_message(tr(config.language, "trash_empty"), false, Instant::now());
        } else {
            self.screen = Screen::EmptyTrashConfirm {
                preview,
                delete: false,
                changed: false,
                from_picker,
            };
        }
        Ok(())
    }

    fn finish_empty_trash(&mut self, store: &mut Store, config: &Config) -> Result<()> {
        let Screen::EmptyTrashConfirm {
            preview,
            delete,
            from_picker,
            ..
        } = &self.screen
        else {
            return Ok(());
        };
        if !delete {
            return self.cancel_deletion(store);
        }
        let from_picker = *from_picker;
        let language = config.language;
        match store.empty_trash(preview)? {
            EmptyTrashOutcome::Emptied(_) => {
                self.screen = trash_confirmation_origin(from_picker);
                self.undo = None;
                self.refresh(store)?;
                self.show_message(tr(language, "trash_emptied"), false, Instant::now());
            }
            EmptyTrashOutcome::Changed(preview) if preview.count == 0 => {
                // Another connection emptied Trash. An error is not hidden behind the external
                // update notice, which the refresh below sets.
                self.screen = trash_confirmation_origin(from_picker);
                self.refresh(store)?;
                self.show_message(tr(language, "trash_empty"), true, Instant::now());
            }
            EmptyTrashOutcome::Changed(preview) => {
                self.screen = Screen::EmptyTrashConfirm {
                    preview,
                    delete: false,
                    changed: true,
                    from_picker,
                };
                self.refresh(store)?;
            }
        }
        Ok(())
    }

    fn finish_list_deletion(&mut self, store: &mut Store, config: &Config) -> Result<()> {
        let Screen::DeleteListConfirm {
            preview, delete, ..
        } = &self.screen
        else {
            return Ok(());
        };
        if !delete {
            return self.cancel_deletion(store);
        }
        let destination = preview.destination_id;
        match store.delete_list(preview)? {
            ListDeletionOutcome::Deleted => {
                self.screen = Screen::ListPicker;
                self.undo = None;
                self.refresh(store)?;
                self.picker.select(RowIdentity::List(destination));
                self.show_message(tr(config.language, "list_deleted"), false, Instant::now());
            }
            ListDeletionOutcome::Changed(preview) => {
                self.screen = Screen::DeleteListConfirm {
                    preview: Box::new(preview),
                    delete: false,
                    changed: true,
                };
                self.refresh(store)?;
            }
            ListDeletionOutcome::Missing => {
                self.screen = Screen::ListPicker;
                self.refresh(store)?;
                self.show_message(
                    tr(config.language, "list_delete_missing"),
                    true,
                    Instant::now(),
                );
            }
        }
        Ok(())
    }

    fn open_selection(&mut self, _store: &Store) -> Result<()> {
        if self.marks.is_empty()
            && let Some(task) = self.selected_task().filter(|task| !task.deleted).cloned()
        {
            let list_id = task.list_id;
            self.screen = Screen::Editor(Box::new(TaskEditor::new(Some(task), list_id)));
            self.message = None;
            self.held.clear();
        }
        Ok(())
    }

    fn new_task(&mut self) {
        let list_id = match self.view {
            View::List(id) => self
                .lists
                .iter()
                .find(|list| list.id == id)
                .map(|list| list.id),
            _ => suggested_list_id(&self.tasks, &self.lists),
        };
        if let Some(list_id) = list_id {
            self.screen = Screen::Editor(Box::new(TaskEditor::new(None, list_id)));
            self.message = None;
            self.held.clear();
        }
    }

    fn save_editor(&mut self, store: &mut Store, config: &Config) -> Result<()> {
        let Screen::Editor(editor) = &self.screen else {
            return Ok(());
        };
        if let Some(original) = &editor.original
            && store.task(original.id)?.version != original.version
        {
            bail!(
                "Task {} changed in another process. Reload it before saving.",
                original.id
            );
        }
        let input = editor.input(&store.lists()?, config.language, self.today)?;
        let (task, kind, message) = if let Some(original) = &editor.original {
            (
                store.update_task(original.id, original.version, &input)?,
                UndoKind::Fields(TaskInput::from(original)),
                "saved",
            )
        } else {
            (
                store.create_task(&input)?,
                UndoKind::Deleted(true),
                "created",
            )
        };
        // A date explicitly chosen during capture is repeatable too. A
        // prefilled date or list on its own does not replace the last action.
        if editor.initial_text[DUE] != task.due.map(|date| date.to_string()).unwrap_or_default() {
            self.repeat = Some(TaskEdit::Due(task.due));
        } else if editor.initial_text[LIST] != task.list_id.to_string() {
            self.repeat = Some(TaskEdit::List(task.list_id));
        }
        self.undo = Some(UndoEntry {
            task_id: task.id,
            version: task.version,
            kind,
        });
        self.screen = Screen::Navigation;
        self.refresh_showing(store, &[task.id])?;
        self.select_task_id(Some(task.id));
        self.show_message(tr(config.language, message), false, Instant::now());
        Ok(())
    }

    fn task_action(&mut self, action: Action, store: &mut Store, config: &Config) -> Result<()> {
        let Some(task) = self.selected_task().cloned() else {
            return Ok(());
        };
        if task.deleted && !matches!(action, Action::Restore) {
            return Ok(());
        }
        let language = config.language;
        let closing = task.status == Status::Open
            && matches!(action, Action::ToggleDone | Action::ToggleCancelled);
        let next_open = closing
            .then(|| {
                self.visible
                    .iter()
                    .skip(self.selection + 1)
                    .find(|task| self.is_open_row(task))
                    .or_else(|| {
                        self.visible[..self.selection]
                            .iter()
                            .rev()
                            .find(|task| self.is_open_row(task))
                    })
                    .map(|task| task.id)
            })
            .flatten();
        let previous_row = self
            .selection
            .checked_sub(1)
            .and_then(|index| self.visible.get(index))
            .map(|task| task.id);
        let status_undo = UndoKind::Status {
            status: task.status,
            status_changed_on: task.status_changed_on,
            status_changed_at: task.status_changed_at,
        };
        let (updated, kind, message) = match action {
            Action::ToggleDone => {
                let status = if task.status == Status::Done {
                    Status::Open
                } else {
                    Status::Done
                };
                let updated = store.set_status(task.id, task.version, status)?;
                let message = if status == Status::Done {
                    "marked_done"
                } else {
                    "reopened"
                };
                (updated, status_undo, message)
            }
            Action::ToggleCancelled => {
                let status = if task.status == Status::Cancelled {
                    Status::Open
                } else {
                    Status::Cancelled
                };
                let updated = store.set_status(task.id, task.version, status)?;
                let message = if status == Status::Cancelled {
                    "marked_cancelled"
                } else {
                    "reopened"
                };
                (updated, status_undo, message)
            }
            Action::Trash => (
                store.set_deleted(task.id, task.version, true)?,
                UndoKind::Deleted(false),
                "deleted",
            ),
            Action::Restore if task.deleted => (
                store.set_deleted(task.id, task.version, false)?,
                UndoKind::Deleted(true),
                "restored",
            ),
            Action::Reopen if matches!(self.view, View::History(_)) => (
                store.set_status(task.id, task.version, Status::Open)?,
                status_undo,
                "reopened",
            ),
            Action::MoveUp | Action::MoveDown => {
                if task.status != Status::Open || matches!(self.view, View::History(_)) {
                    return Ok(());
                }
                let step = |index: usize| {
                    if matches!(action, Action::MoveUp) {
                        index.checked_sub(1)
                    } else {
                        index.checked_add(1)
                    }
                };
                // Held rows are closed tasks that only look like neighbors.
                let mut index = step(self.selection);
                let other = loop {
                    let Some(candidate) = index.and_then(|index| self.visible.get(index)) else {
                        return Ok(());
                    };
                    if self.is_held(candidate.id) {
                        index = index.and_then(step);
                        continue;
                    }
                    break candidate;
                };
                if self.folded_rows.contains_key(&other.id)
                    || task.due != other.due
                    || (task.status == Status::Open) != (other.status == Status::Open)
                {
                    return Ok(());
                }
                store.swap_positions(&task, other)?;
                let (other_id, other_version) = (other.id, other.version);
                // A successful swap increments both versions exactly once.
                let mut updated = task.clone();
                updated.version += 1;
                (
                    updated,
                    UndoKind::Swap {
                        other_id,
                        other_version: other_version + 1,
                    },
                    "updated",
                )
            }
            _ => return Ok(()),
        };
        self.undo = Some(UndoEntry {
            task_id: task.id,
            version: updated.version,
            kind,
        });
        self.held.retain(|hold| hold.id != task.id);
        if closing && !matches!(self.view, View::History(_)) {
            self.held.push(HeldTask {
                id: task.id,
                version: updated.version,
                after: previous_row,
            });
        }
        self.refresh_showing(store, &[task.id])?;
        self.select_task_id(next_open);
        self.show_message(tr(language, message), false, Instant::now());
        Ok(())
    }

    fn draw(&mut self, frame: &mut Frame<'_>, config: &Config) {
        self.set_language(config.language);
        self.mouse_targets.clear();
        self.picker.area = None;
        if let Some(picker) = self.screen.editor_picker_mut() {
            picker.area = None;
        }
        let area = frame.area();
        let language = config.language;
        if area.width < 38
            || area.height < 10
            || (matches!(
                self.screen,
                Screen::Editor(_)
                    | Screen::EditorListPicker { .. }
                    | Screen::ConfirmDiscard { .. }
                    | Screen::DeleteListConfirm { .. }
                    | Screen::PurgeTaskConfirm { .. }
                    | Screen::EmptyTrashConfirm { .. }
            ) && area.height < 18)
        {
            frame.render_widget(
                Paragraph::new(tr(language, "terminal_too_small")).wrap(Wrap { trim: false }),
                area,
            );
            return;
        }
        let hint_lines = pack_hints(&self.footer_hints(config), usize::from(area.width), 2);
        let sections = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(if matches!(self.screen, Screen::Editor(_)) {
                    3
                } else {
                    2
                }),
                Constraint::Min(1),
                Constraint::Length(hint_lines.len() as u16 + 2),
            ])
            .split(area);
        let view_title = match self.view {
            View::Planned | View::History(None) => tr(language, "all_tasks").to_owned(),
            View::Trash => format!("{} > {}", tr(language, "all_tasks"), tr(language, "trash")),
            View::List(id) | View::History(Some(id)) => {
                self.lists.iter().find(|list| list.id == id).map_or_else(
                    || tr(language, "all_tasks").to_owned(),
                    |list| {
                        format!(
                            "{} > {}",
                            tr(language, "all_tasks"),
                            list.name.replace(['\r', '\n'], " ")
                        )
                    },
                )
            }
        };
        let view_title = if matches!(self.view, View::History(_)) {
            format!("{view_title} > {}", tr(language, "history"))
        } else {
            view_title
        };
        let editor = match &self.screen {
            Screen::Editor(editor)
            | Screen::ConfirmDiscard { editor, .. }
            | Screen::EditorListPicker { editor, .. } => Some(editor),
            _ => None,
        };
        let header = if let Some(editor) = editor {
            let title = editor.original.as_ref().map_or_else(
                || tr(language, "new_task").to_owned(),
                |task| format!("{} #{}", tr(language, "editor"), task.id),
            );
            format!("Husker  |  {title}  |  {view_title}")
        } else {
            format!(
                "Husker  |  {view_title}  |  {}",
                date_label(self.today, language)
            )
        };
        let header = if self.marks.is_empty() {
            header
        } else {
            format!(
                "{} {}  |  {header}",
                tr(language, "marked"),
                self.marks.len()
            )
        };
        let mut header = header;
        if matches!(self.screen, Screen::Navigation) && self.marks.is_empty() {
            let mut hints = vec![(
                config.primary_key(Action::Commands),
                tr(language, "commands_short").into(),
            )];
            if self.view != View::Trash {
                hints.push((
                    config.primary_key(Action::Plan),
                    tr(language, "plan_short").into(),
                ));
                hints.push((
                    config.primary_key(Action::Mark),
                    tr(language, "mark_short").into(),
                ));
            }
            let space = usize::from(area.width).saturating_sub(header.width());
            if let Some(hint) = pack_hints(&hints, space.saturating_sub(3), 1).first()
                && hint.width() + 3 <= space
            {
                header.push_str(&" ".repeat(space - hint.width()));
                header.push_str(hint);
            }
        }
        let mut header_lines = vec![Line::from(header)];
        if matches!(&self.screen, Screen::Editor(editor) if editor.active == DUE) {
            header_lines.push(Line::from(format!(
                "{} {} | {} {} | {} {} | {} {}",
                config.keys_for(Action::DueToday),
                tr(language, "today"),
                config.keys_for(Action::DueTomorrow),
                tr(language, "tomorrow"),
                config.keys_for(Action::DueNextWeek),
                tr(language, "next_monday"),
                config.keys_for(Action::ClearDue),
                tr(language, "clear_due"),
            )));
        } else if matches!(&self.screen, Screen::Editor(editor) if editor.active == LIST) {
            header_lines.push(Line::from(format!(
                "{} / {} {} | {}",
                config.keys_for(Action::Open),
                config.keys_for(Action::Lists),
                tr(language, "list_picker"),
                tr(language, "list_keys_hint")
            )));
        } else if matches!(self.screen, Screen::Editor(_)) {
            header_lines.push(Line::from(format!(
                "{} {} | {}",
                config.keys_for(Action::CopySelection),
                tr(language, "copy_short"),
                tr(language, "editor_keys_hint"),
            )));
        }
        frame.render_widget(
            Paragraph::new(header_lines)
                .block(Block::default().borders(Borders::BOTTOM))
                .style(Style::default().fg(Color::Cyan)),
            sections[0],
        );
        match &self.screen {
            Screen::Calendar(picker) => picker.draw(frame, sections[1], self.today, language),
            Screen::Commands(commands) => commands.draw(frame, sections[1], language),
            Screen::EditorListPicker { .. } => {
                self.draw_editor_list_picker(frame, sections[1], config)
            }
            Screen::Language { selected, .. } => {
                draw_language_picker(frame, sections[1], *selected, language)
            }
            Screen::ListPicker => {
                let list_state = self.list_state;
                self.draw_task_view(frame, sections[1], config);
                self.list_state = list_state;
                self.mouse_targets.clear();
                self.draw_list_picker(frame, sections[1], language);
            }
            Screen::MoveTaskPicker { .. } => {
                let list_state = self.list_state;
                self.draw_task_view(frame, sections[1], config);
                self.list_state = list_state;
                self.mouse_targets.clear();
                self.draw_move_task_picker(frame, sections[1], language);
            }
            Screen::DeleteListConfirm {
                preview,
                delete,
                changed,
            } => {
                draw_list_deletion(frame, sections[1], preview, *delete, *changed, language);
            }
            Screen::PurgeTaskConfirm {
                task,
                delete,
                changed,
            } => {
                draw_task_purge(frame, sections[1], task, *delete, *changed, language);
            }
            Screen::EmptyTrashConfirm {
                preview,
                delete,
                changed,
                ..
            } => {
                draw_empty_trash(frame, sections[1], preview, *delete, *changed, language);
            }
            Screen::ConfirmDiscard { editor, discard } => {
                let _ = draw_editor(frame, sections[1], editor, &self.lists, config, self.today);
                draw_discard_confirmation(frame, sections[1], *discard, language);
            }
            Screen::Editor(editor) => {
                self.mouse_targets =
                    draw_editor(frame, sections[1], editor, &self.lists, config, self.today);
                if let Some((rect, _)) = self.mouse_targets.iter().find(|(_, target)| {
                    matches!(
                        target,
                        MouseTarget::EditorField {
                            index: DESCRIPTION,
                            ..
                        }
                    )
                }) {
                    self.description_width = usize::from(rect.width.saturating_sub(1));
                }
            }
            Screen::Help { .. } => {
                let lines = help_lines(config, self.screen.help_origin());
                self.help_rows = lines.len();
                self.help_page = usize::from(sections[1].height.saturating_sub(1));
                self.clamp_help_scroll();
                draw_help(frame, sections[1], config, lines, self.help_scroll);
            }
            Screen::CopyText {
                text, row, column, ..
            } => {
                self.copy_page = usize::from(sections[1].height);
                frame.render_widget(
                    Paragraph::new(text.as_str()).scroll((*row, *column)),
                    sections[1],
                );
                link_copy_text(frame.buffer_mut(), sections[1], text, *row, *column);
            }
            Screen::ListName { id, buffer } => {
                let title = tr(
                    language,
                    if id.is_some() {
                        "rename_list"
                    } else {
                        "new_list"
                    },
                );
                let _ = draw_input(
                    frame,
                    Rect {
                        height: 3,
                        ..sections[1]
                    },
                    title,
                    buffer,
                    true,
                );
            }
            _ => {
                let body = if matches!(self.screen, Screen::Filter(_)) || !self.filter.is_empty() {
                    let parts = Layout::vertical([Constraint::Length(3), Constraint::Min(1)])
                        .split(sections[1]);
                    if let Screen::Filter(buffer) = &self.screen {
                        // A red border shows that the rows still follow the last valid text.
                        let border = if self.filter_invalid {
                            Color::Red
                        } else {
                            Color::Cyan
                        };
                        let _ = draw_input_bordered(
                            frame,
                            parts[0],
                            tr(language, "filter"),
                            buffer,
                            true,
                            None,
                            border,
                        );
                    } else {
                        frame.render_widget(
                            Paragraph::new(self.filter.as_str()).block(
                                Block::default()
                                    .borders(Borders::ALL)
                                    .title(tr(language, "filter")),
                            ),
                            parts[0],
                        );
                    }
                    parts[1]
                } else {
                    sections[1]
                };
                self.draw_navigation(frame, body, config);
            }
        }
        let mut footer: Vec<_> = hint_lines
            .into_iter()
            .map(|line| Line::from(Span::styled(line, Style::default().fg(Color::DarkGray))))
            .collect();
        let external_notice = format!(
            "{}  {} {}",
            tr(language, "external_update"),
            config.keys_in(Action::Refresh, self.mode()),
            tr(language, "action_refresh")
        );
        let notice = if self
            .message
            .as_ref()
            .is_some_and(|message| message.is_error)
        {
            self.message
                .as_ref()
                .map(|message| (message.text.as_str(), message.is_error))
        } else if self.external_update {
            Some((external_notice.as_str(), false))
        } else {
            self.message
                .as_ref()
                .map(|message| (message.text.as_str(), message.is_error))
        };
        if let Some((message, error)) = notice {
            footer.push(Line::from(Span::styled(
                message,
                Style::default().fg(if error { Color::Red } else { Color::Green }),
            )));
        }
        frame.render_widget(
            Paragraph::new(footer).block(Block::default().borders(Borders::TOP)),
            sections[2],
        );
    }

    /// The footer entries of the current screen in priority order.
    fn footer_hints(&self, config: &Config) -> Vec<(String, String)> {
        let language = config.language;
        let key = |action: Action| config.primary_key_in(action, self.mode());
        let label = |name: &str| tr(language, name).to_owned();
        let pair = |action: Action, name: &str| (key(action), label(name));
        let text = |name: &str| (String::new(), label(name));
        let arrows = |up: Action, down: Action| format!("{}/{}", key(up), key(down));
        match &self.screen {
            Screen::Calendar(_) => vec![
                text("calendar_moves"),
                ("Enter".into(), label("action_apply")),
                ("Esc".into(), label("action_back")),
            ],
            Screen::Commands(_) => vec![
                (
                    format!("{}/{}", label("key_up"), label("key_down")),
                    label("choose_short"),
                ),
                ("Enter".into(), label("action_open")),
                ("Esc".into(), label("action_back")),
            ],
            Screen::EditorListPicker { .. } => vec![
                text("picker_filter_hint"),
                pair(Action::Open, "choose_short"),
                pair(Action::Back, "action_back"),
                pair(Action::Help, "help"),
            ],
            Screen::MoveTaskPicker { .. } => vec![
                text("picker_filter_hint"),
                pair(Action::Open, "move_short"),
                pair(Action::Back, "action_back"),
                pair(Action::Help, "help"),
            ],
            Screen::Language { .. } => vec![
                (arrows(Action::Up, Action::Down), label("choose_short")),
                pair(Action::Apply, "action_apply"),
                pair(Action::Back, "action_back"),
            ],
            Screen::ListPicker => vec![
                text("picker_filter_hint"),
                pair(Action::Open, "action_open"),
                pair(Action::Back, "action_back"),
                pair(Action::NewList, "new_list"),
                pair(Action::RenameList, "rename_list"),
                pair(
                    Action::DeleteList,
                    if self.picker.selected() == Some(RowIdentity::Trash) {
                        "action_empty_trash"
                    } else {
                        "action_delete_list"
                    },
                ),
                (
                    arrows(Action::MoveUp, Action::MoveDown),
                    label("reorder_short"),
                ),
                pair(Action::Help, "help"),
                pair(Action::Quit, "action_quit"),
            ],
            Screen::DeleteListConfirm { .. }
            | Screen::PurgeTaskConfirm { .. }
            | Screen::EmptyTrashConfirm { .. } => vec![
                ("y".into(), label("yes")),
                ("n".into(), label("no")),
                (label("help_arrows"), label("choose_short")),
                (config.display_key("enter"), label("confirm_short")),
                pair(Action::Back, "action_back"),
            ],
            Screen::ConfirmDiscard { .. } => vec![
                ("y".into(), label("yes")),
                ("n".into(), label("no")),
                (label("help_arrows"), label("choose_short")),
                (config.display_key("enter"), label("confirm_short")),
                pair(Action::Discard, "keep_editing"),
            ],
            Screen::Editor(_) => vec![
                pair(Action::Save, "action_save"),
                pair(Action::Discard, "action_discard"),
                pair(Action::NextField, "action_next_field"),
                pair(Action::CopyText, "action_copy_text"),
            ],
            Screen::CopyText { .. } => vec![
                text("copy_hint"),
                (
                    arrows(Action::PageUp, Action::PageDown),
                    label("page_short"),
                ),
                pair(Action::Close, "action_close"),
            ],
            Screen::Filter(_) => vec![
                pair(Action::Apply, "action_apply"),
                pair(Action::Back, "action_discard"),
                pair(Action::CopySelection, "copy_short"),
                text("filter_hint"),
            ],
            Screen::ListName { .. } => vec![
                pair(Action::Apply, "action_apply"),
                pair(Action::Back, "action_discard"),
                pair(Action::CopySelection, "copy_short"),
                text("list_hint"),
            ],
            Screen::Help { .. } => vec![
                (arrows(Action::Up, Action::Down), label("scroll_short")),
                (
                    arrows(Action::PageUp, Action::PageDown),
                    label("page_short"),
                ),
                pair(Action::Close, "action_close"),
            ],
            Screen::Navigation if !self.marks.is_empty() => vec![
                pair(Action::Mark, "mark_short"),
                pair(Action::Plan, "plan_short"),
                pair(Action::MoveTask, "move_short"),
                pair(Action::ToggleDone, "done_short"),
                pair(Action::Back, "clear_marks"),
                pair(Action::Commands, "commands_short"),
            ],
            Screen::Navigation => {
                let mut hints = Vec::new();
                if self.view == View::Trash {
                    hints.push(pair(Action::Restore, "action_restore"));
                    hints.push(pair(Action::Trash, "delete_forever_short"));
                    hints.push(pair(Action::EmptyTrash, "action_empty_trash"));
                    hints.push(pair(Action::CopyText, "copy_short"));
                } else {
                    hints.extend([
                        pair(Action::Open, "edit_short"),
                        pair(Action::ToggleDone, "done_short"),
                        pair(Action::ToggleCancelled, "cancel_short"),
                        pair(Action::Trash, "trash_short"),
                        (
                            format!(
                                "{}/{}/{}/{}",
                                key(Action::DueToday),
                                key(Action::DueTomorrow),
                                key(Action::DueNextWeek),
                                key(Action::ClearDue)
                            ),
                            label("date_short"),
                        ),
                    ]);
                    if matches!(self.view, View::History(_)) {
                        hints.push(pair(Action::Reopen, "action_reopen"));
                    }
                    hints.push(pair(Action::Undo, "undo_short"));
                    hints.push(pair(Action::MoveTask, "move_short"));
                }
                hints.push(pair(Action::Filter, "filter"));
                hints.push(pair(Action::Lists, "lists"));
                if matches!(self.view, View::Planned | View::List(_)) {
                    hints.push(pair(Action::NewTask, "new_task"));
                }
                if matches!(self.view, View::Planned | View::List(_)) {
                    hints.push(pair(Action::History, "history"));
                }
                if !self.filter.is_empty() {
                    hints.push(pair(Action::Back, "clear_filter_short"));
                } else if self.view != View::Planned {
                    hints.push(pair(Action::Back, "action_back"));
                }
                hints.push(pair(Action::Help, "help"));
                hints.push(pair(Action::Quit, "action_quit"));
                hints
            }
        }
    }

    fn draw_task_view(&mut self, frame: &mut Frame<'_>, area: Rect, config: &Config) {
        let language = config.language;
        let body = if !self.filter.is_empty() {
            let parts = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(area);
            frame.render_widget(
                Paragraph::new(self.filter.as_str()).block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(tr(language, "filter")),
                ),
                parts[0],
            );
            parts[1]
        } else {
            area
        };
        self.draw_navigation(frame, body, config);
    }

    fn draw_list_picker(&mut self, frame: &mut Frame<'_>, area: Rect, language: Language) {
        let trash_count = self.tasks.iter().filter(|task| task.deleted).count();
        self.mouse_targets = draw_list_popup(
            frame,
            area,
            &mut self.picker,
            PopupLists {
                lists: &self.lists,
                trash_count,
                total: self.lists.len() + 2,
            },
            tr(language, "list_picker"),
            language,
        )
        .into_iter()
        .map(|(rect, index)| (rect, MouseTarget::PickerRow(index)))
        .collect();
    }

    fn draw_editor_list_picker(&mut self, frame: &mut Frame<'_>, area: Rect, config: &Config) {
        let language = config.language;
        let Screen::EditorListPicker { editor, picker } = &mut self.screen else {
            unreachable!()
        };
        let _ = draw_editor(frame, area, editor, &self.lists, config, self.today);
        self.mouse_targets = draw_list_popup(
            frame,
            area,
            picker,
            PopupLists {
                lists: &self.lists,
                trash_count: 0,
                total: self.lists.len(),
            },
            tr(language, "list_picker"),
            language,
        )
        .into_iter()
        .map(|(rect, index)| (rect, MouseTarget::EditorListRow(index)))
        .collect();
    }

    fn draw_move_task_picker(&mut self, frame: &mut Frame<'_>, area: Rect, language: Language) {
        let Screen::MoveTaskPicker { picker, .. } = &mut self.screen else {
            unreachable!()
        };
        self.mouse_targets = draw_list_popup(
            frame,
            area,
            picker,
            PopupLists {
                lists: &self.lists,
                trash_count: 0,
                total: self.lists.len(),
            },
            tr(language, "move_task_picker"),
            language,
        )
        .into_iter()
        .map(|(rect, index)| (rect, MouseTarget::EditorListRow(index)))
        .collect();
    }

    fn draw_navigation(&mut self, frame: &mut Frame<'_>, area: Rect, config: &Config) {
        let language = config.language;
        let history = matches!(self.view, View::History(_));
        self.page_rows = usize::from(area.height);
        if self.visible.is_empty() {
            self.list_state.select(None);
            let text = if history {
                format!(
                    "{}\n{} {}",
                    tr(language, "no_history"),
                    config.keys_for(Action::Back),
                    tr(language, "action_back")
                )
            } else {
                tr(language, "no_tasks").to_owned()
            };
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
            return;
        }
        let layout = self.group_layout();
        let groups = self.groups(language);
        let mut rows = Vec::new();
        let mut row_tasks = Vec::new();
        let mut row_links = Vec::new();
        let mut collapsed = BTreeSet::new();
        for group in &groups {
            let (heading_style, row_style) = group_styles(layout, &group.key);
            if let Some(label) = &group.label {
                let first = group.rows[0].index;
                let folded = self.folded_rows.get(&self.visible[first].id);
                let mut label = if let Some(count) = folded {
                    collapsed.insert(rows.len());
                    if self.selection == first {
                        self.list_state.select(Some(rows.len()));
                    }
                    format!("+ {label} ({count})")
                } else {
                    format!("{label} ({})", group.rows.len())
                };
                let date = if history {
                    self.visible[first].status_changed_on
                } else {
                    self.visible[first].due
                };
                if group.key.as_bytes().first().is_some_and(u8::is_ascii_digit)
                    && let Some(date) = date
                    && (date - self.today).num_days().abs() > 1
                {
                    label.push_str(&format!(
                        " · {}",
                        calendar::distance(date, self.today, language)
                    ));
                }
                rows.push(ListItem::new(Line::from(Span::styled(
                    label,
                    heading_style,
                ))));
                row_tasks.push(None);
                row_links.push(None);
                if folded.is_some() {
                    continue;
                }
            }
            for row in &group.rows {
                let index = row.index;
                let task = &self.visible[index];
                if index == self.selection {
                    self.list_state.select(Some(rows.len()));
                }
                let marker = match task.status {
                    Status::Open => "[ ]",
                    Status::Done => "[x]",
                    Status::Cancelled => "[-]",
                };
                let date = task
                    .due
                    .filter(|_| row.show_date)
                    .map(|date| format!("  {}", date_label(date, language)))
                    .unwrap_or_default();
                let title = task.title.replace(['\r', '\n'], " ");
                let list_label = if matches!(self.view, View::Planned | View::History(None)) {
                    let name = self
                        .lists
                        .iter()
                        .find(|list| list.id == task.list_id)
                        .map(|list| list.name.replace(['\r', '\n'], " "))
                        .unwrap_or_else(|| format!("#{}", task.list_id));
                    format!("[{name}] ")
                } else {
                    String::new()
                };
                let mark = if self.marks.contains_key(&task.id) {
                    "* "
                } else {
                    ""
                };
                let text = format!("{mark}{marker} {list_label}{title}{date}");
                let title_start = mark.len() + marker.len() + 1 + list_label.len();
                let links: Vec<_> = find_links(&title)
                    .into_iter()
                    .map(|link| title_start + link.start..title_start + link.end)
                    .collect();
                row_links.push((!links.is_empty()).then(|| (text.clone(), links)));
                let style = if row.held {
                    Style::default().fg(Color::DarkGray)
                } else {
                    row_style
                };
                let line = Line::from(Span::styled(text, style));
                rows.push(ListItem::new(line));
                row_tasks.push(Some(index));
            }
        }
        let viewport =
            navigation_viewport(&row_tasks, &mut self.list_state, usize::from(area.height));
        let mut viewport_state = ListState::default().with_selected(
            viewport
                .iter()
                .position(|row| Some(*row) == self.list_state.selected()),
        );
        frame.render_stateful_widget(
            List::new(viewport.iter().map(|row| rows[*row].clone()))
                .highlight_style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol(HIGHLIGHT_SYMBOL),
            area,
            &mut viewport_state,
        );
        // The list indents every row by the highlight symbol while a row is selected.
        let indent = if viewport_state.selected().is_some() {
            HIGHLIGHT_SYMBOL.width() as u16
        } else {
            0
        };
        for (row, source_row) in viewport.iter().enumerate() {
            if let Some((text, links)) = row_links[*source_row].take() {
                let row = Rect::new(
                    area.x + indent,
                    area.y + row as u16,
                    area.width.saturating_sub(indent),
                    1,
                );
                Links::new(&text, links).mark(frame.buffer_mut(), row, 0, plain_glyphs(&text));
            }
        }
        let mut selectable_rows = 0;
        for (row, source_row) in viewport.iter().enumerate() {
            if collapsed.contains(source_row) {
                selectable_rows += 1;
            } else if let Some(index) = row_tasks[*source_row] {
                selectable_rows += 1;
                self.mouse_targets.push((
                    Rect::new(area.x, area.y + row as u16, area.width, 1),
                    MouseTarget::Row(index),
                ));
            }
        }
        // Each collapsed group takes one navigation stop.
        self.page_rows = selectable_rows.max(1);
    }
}

/// The heading style and task-row style of a planning group. Today stands out, while
/// past and closed groups are dimmed. History and Trash keep the plain styles.
fn group_styles(layout: GroupLayout, key: &str) -> (Style, Style) {
    let plain = (Style::default().fg(Color::Yellow), Style::default());
    if layout != GroupLayout::Planned {
        return plain;
    }
    let dim = Style::default().fg(Color::DarkGray);
    match key {
        "today" => (
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        "overdue" | "cancelled_today" | "cancelled" => (dim, dim),
        "done_today" | "done" => (Style::default().fg(Color::Green), dim),
        _ => plain,
    }
}

/// The text of a picker entry: a list with its open-task count and default marker,
/// All tasks without a count, or Trash with its deleted-task count.
fn picker_row(
    entry: RowIdentity,
    lists: &[TaskList],
    trash_count: usize,
    language: Language,
) -> String {
    let name = picker_entry_name(entry, lists, language);
    match entry {
        RowIdentity::List(id) => {
            let default_id = lists.iter().map(|list| list.id).min();
            let marker = if Some(id) == default_id {
                format!(" [{}]", tr(language, "default_list"))
            } else {
                String::new()
            };
            let count = lists
                .iter()
                .find(|list| list.id == id)
                .map_or(0, |list| list.count);
            format!("{name} ({count}){marker}")
        }
        RowIdentity::Trash => format!("{name} ({trash_count})"),
        RowIdentity::AllTasks | RowIdentity::Task(_) => name,
    }
}

/// What a list popup draws its rows from.
struct PopupLists<'a> {
    lists: &'a [TaskList],
    trash_count: usize,
    /// The number of entries without a filter, which sets the popup height.
    total: usize,
}

fn draw_list_popup(
    frame: &mut Frame<'_>,
    area: Rect,
    picker: &mut ListPicker,
    source: PopupLists<'_>,
    title: &str,
    language: Language,
) -> Vec<(Rect, usize)> {
    let rows: Vec<ListItem<'static>> = picker
        .entries
        .iter()
        .map(|entry| {
            ListItem::new(picker_row(
                *entry,
                source.lists,
                source.trash_count,
                language,
            ))
        })
        .collect();
    let count = rows.len();
    let width = area.width.saturating_sub(4).min(60);
    // The unfiltered count sets the height, so the popup does not shrink while typing.
    let height = area
        .height
        .min((source.total.max(1) + 2).min(u16::MAX as usize) as u16);
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let mut block = Block::default().borders(Borders::ALL).title(title);
    // The footer tells the user to type, so the border shows only typed text.
    if !picker.filter.is_empty() {
        block = block.title_bottom(format!(
            " {}: {} ",
            tr(language, "filter"),
            picker.filter.replace(['\r', '\n'], " ")
        ));
    }
    let inner = block.inner(popup);
    frame.render_widget(Clear, popup);
    if rows.is_empty() {
        let empty = if picker.filter.is_empty() {
            "no_lists"
        } else {
            "no_matching_lists"
        };
        frame.render_widget(Paragraph::new(tr(language, empty)).block(block), popup);
    } else {
        frame.render_stateful_widget(
            List::new(rows)
                .block(block)
                .highlight_style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol(HIGHLIGHT_SYMBOL),
            popup,
            &mut picker.state,
        );
    }
    picker.area = Some(inner);
    (picker.state.offset()..count)
        .take(usize::from(inner.height))
        .enumerate()
        .map(|(row, index)| {
            (
                Rect::new(inner.x, inner.y + row as u16, inner.width, 1),
                index,
            )
        })
        .collect()
}

fn draw_input(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    buffer: &TextBuffer,
    active: bool,
) -> (Rect, usize, usize) {
    draw_input_placeholder(frame, area, title, buffer, active, None)
}

fn draw_input_placeholder(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    buffer: &TextBuffer,
    active: bool,
    placeholder: Option<&str>,
) -> (Rect, usize, usize) {
    let border = if active { Color::Cyan } else { Color::DarkGray };
    draw_input_bordered(frame, area, title, buffer, active, placeholder, border)
}

fn draw_input_bordered(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    buffer: &TextBuffer,
    active: bool,
    placeholder: Option<&str>,
    border: Color,
) -> (Rect, usize, usize) {
    let block = Block::default()
        .borders(Borders::TOP | Borders::BOTTOM)
        .title(title)
        .border_style(Style::default().fg(border));
    let inner = block.inner(area);
    let layout = TextLayout::new(&buffer.text, usize::MAX);
    let (row, column) = buffer.cursor_position();
    let scroll_y = row.saturating_sub(inner.height.saturating_sub(1) as usize);
    let scroll_x = column.saturating_sub(inner.width.saturating_sub(1) as usize);
    let lines = if let Some(placeholder) = placeholder.filter(|_| buffer.text.is_empty()) {
        vec![Line::from(Span::styled(
            placeholder,
            Style::default().fg(Color::DarkGray),
        ))]
    } else {
        layout
            .lines
            .iter()
            .map(|line| Line::from(line.text.as_str()))
            .collect::<Vec<_>>()
    };
    frame.render_widget(
        Paragraph::new(lines).block(block).scroll((
            scroll_y.min(u16::MAX as usize) as u16,
            scroll_x.min(u16::MAX as usize) as u16,
        )),
        area,
    );
    draw_text_selection(frame, inner, buffer, &layout, scroll_y, scroll_x);
    if active && inner.width > 0 && inner.height > 0 {
        frame.set_cursor_position((
            inner.x + (column - scroll_x) as u16,
            inner.y + (row - scroll_y) as u16,
        ));
    }
    (inner, scroll_y, scroll_x)
}

fn draw_editor(
    frame: &mut Frame<'_>,
    area: Rect,
    editor: &TaskEditor,
    lists: &[TaskList],
    config: &Config,
    today: NaiveDate,
) -> Vec<(Rect, MouseTarget)> {
    let language = config.language;
    // Description takes the remaining height. The other fields are one line each.
    let rows = Layout::vertical(FIELD_ORDER.map(|index| {
        if index == DESCRIPTION {
            Constraint::Min(3)
        } else {
            Constraint::Length(3)
        }
    }))
    .split(area);
    let mut targets = Vec::with_capacity(FIELD_ORDER.len());
    for (&index, &area) in FIELD_ORDER.iter().zip(rows.iter()) {
        let key = FIELD_KEYS[index];
        let (inner, scroll_row, scroll_column) = if index == DESCRIPTION {
            draw_description(
                frame,
                area,
                tr(language, key),
                &editor.fields[index],
                index == editor.active,
            )
        } else if index == LIST {
            let block = Block::default()
                .borders(Borders::TOP | Borders::BOTTOM)
                .title(format!(
                    "{}  {}",
                    tr(language, key),
                    config.keys_for(Action::PickList)
                ))
                .border_style(Style::default().fg(if editor.active == LIST {
                    Color::Cyan
                } else {
                    Color::DarkGray
                }));
            let inner = block.inner(area);
            let name = lists
                .iter()
                .find(|list| Some(list.id) == editor.selected_list_id())
                .map(|list| list.name.replace(['\r', '\n'], " "))
                .unwrap_or_else(|| tr(language, "list_unavailable").to_owned());
            frame.render_widget(Paragraph::new(name).block(block), area);
            (inner, 0, 0)
        } else if index == DUE {
            let value = parse_editor_date(&editor.fields[DUE].text, today);
            let color = match value {
                Err(_) => Color::Red,
                _ if editor.active == DUE => Color::Cyan,
                _ => Color::DarkGray,
            };
            let hint = match value {
                Ok(Some(date)) => calendar::preview_label(date, today, language),
                Ok(None) => tr(language, "due_format_hint").to_owned(),
                Err(_) => format!(
                    "{} · {}",
                    tr(language, "invalid_date"),
                    tr(language, "due_format_hint")
                ),
            };
            draw_input_bordered(
                frame,
                area,
                &format!(
                    "{}  {}  {hint}",
                    tr(language, key),
                    config.keys_for(Action::PickDate)
                ),
                &editor.fields[index],
                index == editor.active,
                Some(tr(language, "undated")),
                color,
            )
        } else {
            let (inner, scroll_row, scroll_column) = draw_input(
                frame,
                area,
                tr(language, key),
                &editor.fields[index],
                index == editor.active,
            );
            if index == TITLE {
                let text = &editor.fields[index].text;
                link_field(
                    frame.buffer_mut(),
                    inner,
                    text,
                    &TextLayout::new(text, usize::MAX),
                    (scroll_row, scroll_column),
                );
            }
            (inner, scroll_row, scroll_column)
        };
        targets.push((
            inner,
            MouseTarget::EditorField {
                index,
                scroll_row,
                scroll_column,
            },
        ));
    }
    targets
}

fn draw_description(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    buffer: &TextBuffer,
    active: bool,
) -> (Rect, usize, usize) {
    let block = Block::default()
        .borders(Borders::TOP | Borders::BOTTOM)
        .title(title)
        .border_style(Style::default().fg(if active { Color::Cyan } else { Color::DarkGray }));
    let inner = block.inner(area);
    // Keep one cell for an insertion cursor after a full visual line.
    let layout = TextLayout::new(&buffer.text, usize::from(inner.width.saturating_sub(1)));
    let (row, column) = layout.cursor_position(buffer.cursor);
    let scroll_row = row.saturating_sub(usize::from(inner.height.saturating_sub(1)));
    let lines: Vec<Line<'_>> = layout
        .lines
        .iter()
        .skip(scroll_row)
        .take(usize::from(inner.height))
        .map(|line| Line::from(line.text.as_str()))
        .collect();
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(lines), inner);
    draw_text_selection(frame, inner, buffer, &layout, scroll_row, 0);
    link_field(
        frame.buffer_mut(),
        inner,
        &buffer.text,
        &layout,
        (scroll_row, 0),
    );
    if active && inner.width > 0 && inner.height > 0 {
        frame.set_cursor_position((
            inner.x + column.min(usize::from(inner.width - 1)) as u16,
            inner.y + (row - scroll_row) as u16,
        ));
    }
    (inner, scroll_row, 0)
}

/// Marks the web addresses of a text field drawn from `layout` as hyperlinks.
/// `scroll` is the first visual row and the first column drawn in `inner`.
fn link_field(
    buffer: &mut Buffer,
    inner: Rect,
    text: &str,
    layout: &TextLayout,
    (scroll_row, scroll_column): (usize, usize),
) {
    let links = Links::find(text);
    if links.is_empty() {
        return;
    }
    for (offset, line) in layout
        .lines
        .iter()
        .skip(scroll_row)
        .take(usize::from(inner.height))
        .enumerate()
    {
        let row = Rect::new(inner.x, inner.y + offset as u16, inner.width, 1);
        links.mark(buffer, row, scroll_column, line.glyphs(text));
    }
}

/// Marks the web addresses of the copy view, which a `Paragraph` draws line by
/// line from row `scroll_row` and column `scroll_column`.
fn link_copy_text(
    buffer: &mut Buffer,
    area: Rect,
    text: &str,
    scroll_row: u16,
    scroll_column: u16,
) {
    for (offset, line) in text
        .split('\n')
        .skip(usize::from(scroll_row))
        .take(usize::from(area.height))
        .enumerate()
    {
        let row = Rect::new(area.x, area.y + offset as u16, area.width, 1);
        Links::find(line).mark(buffer, row, usize::from(scroll_column), plain_glyphs(line));
    }
}

fn draw_text_selection(
    frame: &mut Frame<'_>,
    inner: Rect,
    buffer: &TextBuffer,
    layout: &TextLayout,
    scroll_row: usize,
    scroll_column: usize,
) {
    let Some(selection) = buffer.selection() else {
        return;
    };
    for visible_row in 0..usize::from(inner.height) {
        let Some(columns) = layout.selection_columns(scroll_row + visible_row, &selection) else {
            continue;
        };
        let start = columns.start.max(scroll_column);
        let end = columns.end.min(scroll_column + usize::from(inner.width));
        if start < end {
            frame.buffer_mut().set_style(
                Rect::new(
                    inner.x + (start - scroll_column) as u16,
                    inner.y + visible_row as u16,
                    (end - start) as u16,
                    1,
                ),
                Style::default().fg(Color::White).bg(Color::Blue),
            );
        }
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn draw_language_picker(frame: &mut Frame<'_>, area: Rect, selected: Language, language: Language) {
    let width = area.width.saturating_sub(4).min(32);
    let height = area.height.min(4);
    let dialog = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let mut state =
        ListState::default().with_selected(Some(if selected == Language::En { 0 } else { 1 }));
    frame.render_widget(Clear, dialog);
    frame.render_stateful_widget(
        List::new([ListItem::new("English"), ListItem::new("Dansk")])
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(tr(language, "language_picker")),
            )
            .highlight_symbol(HIGHLIGHT_SYMBOL)
            .highlight_style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
        dialog,
        &mut state,
    );
}

fn draw_list_deletion(
    frame: &mut Frame<'_>,
    area: Rect,
    preview: &ListDeletionPreview,
    delete: bool,
    changed: bool,
    language: Language,
) {
    let mut paragraphs = vec![
        (
            format!(
                "{} #{}",
                preview.list_name.replace(['\r', '\n'], " "),
                preview.list_id
            ),
            Color::Cyan,
        ),
        (
            format!(
                "{} {}",
                tr(language, "move_tasks_to"),
                preview.destination_name.replace(['\r', '\n'], " ")
            ),
            Color::White,
        ),
        (
            format!("{}: {}", tr(language, "unfinished"), preview.open_count),
            if preview.open_count > 0 {
                Color::Yellow
            } else {
                Color::White
            },
        ),
        (
            format!("{}: {}", tr(language, "done"), preview.done_count),
            Color::White,
        ),
        (
            format!("{}: {}", tr(language, "cancelled"), preview.cancelled_count),
            Color::White,
        ),
        (
            format!("{}: {}", tr(language, "trashed"), preview.trashed_count),
            Color::White,
        ),
        (tr(language, "list_delete_hint").to_owned(), Color::White),
    ];
    if changed {
        paragraphs.push((
            tr(language, "list_delete_changed").to_owned(),
            Color::Yellow,
        ));
    }
    draw_deletion_dialog(
        frame,
        area,
        "delete_list_confirm",
        paragraphs,
        delete,
        language,
    );
}

fn draw_task_purge(
    frame: &mut Frame<'_>,
    area: Rect,
    task: &Task,
    delete: bool,
    changed: bool,
    language: Language,
) {
    let title = task.title.replace(['\r', '\n'], " ");
    let inner_width = usize::from(deletion_dialog_width(area).saturating_sub(2));
    let mut paragraphs = vec![
        (
            shortened_title(&title, &format!(" #{}", task.id), inner_width),
            Color::Cyan,
        ),
        (tr(language, "cannot_undo").to_owned(), Color::Yellow),
    ];
    if changed {
        paragraphs.push((tr(language, "task_purge_changed").to_owned(), Color::Yellow));
    }
    draw_deletion_dialog(
        frame,
        area,
        "delete_forever_confirm",
        paragraphs,
        delete,
        language,
    );
}

fn draw_empty_trash(
    frame: &mut Frame<'_>,
    area: Rect,
    preview: &TrashPreview,
    delete: bool,
    changed: bool,
    language: Language,
) {
    let mut paragraphs = vec![
        (
            format!("{}: {}", tr(language, "trashed"), preview.count),
            Color::Cyan,
        ),
        (tr(language, "empty_trash_hint").to_owned(), Color::White),
        (tr(language, "cannot_undo").to_owned(), Color::Yellow),
    ];
    if changed {
        paragraphs.push((tr(language, "trash_changed").to_owned(), Color::Yellow));
    }
    draw_deletion_dialog(
        frame,
        area,
        "empty_trash_confirm",
        paragraphs,
        delete,
        language,
    );
}

/// Wrapped lines a task title may use in the Delete forever dialog.
const PURGE_TITLE_LINES: usize = 3;

/// Joins `title` and `suffix`, shortening the title with an ellipsis so the result wraps
/// into at most `PURGE_TITLE_LINES` lines of `width` cells. The suffix is always kept.
fn shortened_title(title: &str, suffix: &str, width: usize) -> String {
    let fits = |text: &str| TextLayout::new(text, width).lines.len() <= PURGE_TITLE_LINES;
    let full = format!("{title}{suffix}");
    if fits(&full) {
        return full;
    }
    let characters: Vec<char> = title.chars().collect();
    let shortened = |count: usize| {
        let kept: String = characters[..count].iter().collect();
        format!("{}…{suffix}", kept.trim_end())
    };
    // Find the longest title prefix that still fits.
    let (mut low, mut high) = (0, characters.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        if fits(&shortened(middle)) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    shortened(low)
}

fn deletion_dialog_width(area: Rect) -> u16 {
    area.width.saturating_sub(4).min(72)
}

/// Draws a centered No/Yes deletion dialog with wrapped, colored paragraphs.
fn draw_deletion_dialog(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    paragraphs: Vec<(String, Color)>,
    delete: bool,
    language: Language,
) {
    let width = deletion_dialog_width(area);
    let mut lines: Vec<Line<'_>> = paragraphs
        .into_iter()
        .flat_map(|(text, color)| {
            TextLayout::new(&text, usize::from(width.saturating_sub(2)))
                .lines
                .into_iter()
                .map(move |line| Line::from(Span::styled(line.text, Style::default().fg(color))))
        })
        .collect();
    let height = lines.len().saturating_add(4);
    if height > usize::from(area.height) {
        frame.render_widget(
            Paragraph::new(tr(language, "terminal_too_small")).wrap(Wrap { trim: false }),
            area,
        );
        return;
    }
    let dialog = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height as u16) / 2,
        width,
        height as u16,
    );
    let choice = |label, selected| {
        Span::styled(
            format!("  {}  ", tr(language, label)),
            if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            },
        )
    };
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        choice("no", !delete),
        Span::raw("    "),
        choice("yes", delete),
    ]));
    frame.render_widget(Clear, dialog);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .title(tr(language, title)),
        ),
        dialog,
    );
    frame.set_cursor_position((dialog.x + 1, dialog.y + dialog.height - 2));
}

fn draw_discard_confirmation(frame: &mut Frame<'_>, area: Rect, discard: bool, language: Language) {
    let width = area.width.saturating_sub(4).min(48);
    let height = area.height.min(5);
    let dialog = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let choice = |label, selected| {
        Span::styled(
            format!("  {}  ", tr(language, label)),
            if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            },
        )
    };
    frame.render_widget(Clear, dialog);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                choice("no", !discard),
                Span::raw("    "),
                choice("yes", discard),
            ]),
        ])
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(tr(language, "discard_confirm")),
        ),
        dialog,
    );
    frame.set_cursor_position((dialog.x + 1, dialog.y + 1));
}

/// Help sections in display order, with the opening screen's section first.
fn help_sections(config: &Config, origin: HelpOrigin) -> Vec<(&'static str, Vec<HelpEntry>)> {
    let language = config.language;
    let action = HelpEntry::Action;
    let builtin = |keys: String, label: &'static str| HelpEntry::Builtin(keys, label);
    let keys = |names: &[&str]| {
        names
            .iter()
            .map(|name| config.display_key(name))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let arrows = tr(language, "help_arrows");
    // Enter saves only while no configured editor action claims it.
    let enter_saves = config
        .action(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            Mode::Editor,
        )
        .is_none();
    let mut editor_entries = vec![action(Action::Save)];
    if enter_saves {
        editor_entries.push(builtin(keys(&["enter"]), "help_enter_saves"));
    }
    editor_entries.extend([
        action(Action::Discard),
        action(Action::PickList),
        action(Action::PickDate),
        builtin("h/l · j/k".into(), "calendar_help"),
        builtin("+3 · +2w · fri".into(), "calendar_dates"),
        action(Action::NextField),
        action(Action::PreviousField),
        builtin(
            format!(
                "{} / {}",
                config.primary_key(Action::Open),
                config.primary_key(Action::Lists)
            ),
            "help_list_field",
        ),
        action(Action::DueToday),
        action(Action::DueTomorrow),
        action(Action::DueNextWeek),
        action(Action::ClearDue),
        action(Action::CopySelection),
        action(Action::CopyText),
    ]);
    let mut sections = vec![
        (
            "help_tasks",
            [
                Action::Up,
                Action::Down,
                Action::First,
                Action::Last,
                Action::PageUp,
                Action::PageDown,
                Action::Open,
                Action::EditTitle,
                Action::Plan,
                Action::Mark,
                Action::Repeat,
                Action::Fold,
                Action::Commands,
                Action::NewRelated,
                Action::NewTask,
                Action::Filter,
                Action::Lists,
                Action::History,
                Action::AllTasks,
                Action::Back,
                Action::ToggleDone,
                Action::ToggleCancelled,
                Action::Trash,
                Action::Restore,
                Action::EmptyTrash,
                Action::Reopen,
                Action::MoveTask,
                Action::DueToday,
                Action::DueTomorrow,
                Action::DueNextWeek,
                Action::ClearDue,
                Action::MoveUp,
                Action::MoveDown,
                Action::Undo,
                Action::Refresh,
                Action::CopyText,
                Action::Quit,
            ]
            .into_iter()
            .flat_map(|item| {
                // In Trash, the trash keys delete the selected task forever.
                let extra = (item == Action::Trash)
                    .then(|| builtin(config.keys_for(Action::Trash), "help_delete_forever"));
                // A printable refresh key works only in task navigation.
                let entry = if item == Action::Refresh {
                    HelpEntry::ActionIn(item, Mode::Tasks)
                } else {
                    action(item)
                };
                std::iter::once(entry).chain(extra)
            })
            .collect(),
        ),
        (
            "help_lists",
            std::iter::once(builtin(
                tr(language, "help_typed_text").to_owned(),
                "help_picker_filter",
            ))
            .chain(std::iter::once(builtin(
                keys(&["backspace"]),
                "help_picker_backspace",
            )))
            .chain(
                [
                    Action::Open,
                    Action::Back,
                    Action::NewList,
                    Action::RenameList,
                    Action::DeleteList,
                    Action::MoveUp,
                    Action::MoveDown,
                    Action::Quit,
                ]
                .into_iter()
                .flat_map(|item| {
                    // On the Trash entry, the delete_list keys empty Trash.
                    let extra = (item == Action::DeleteList).then(|| {
                        builtin(
                            config.keys_in(Action::DeleteList, Mode::Lists),
                            "help_empty_trash_entry",
                        )
                    });
                    std::iter::once(HelpEntry::ActionIn(item, Mode::Lists)).chain(extra)
                }),
            )
            .collect(),
        ),
        ("help_editor", editor_entries),
        (
            "help_text",
            vec![
                builtin(keys(&["ctrl+left", "ctrl+right"]), "help_word_move"),
                builtin(keys(&["ctrl+backspace", "ctrl+delete"]), "help_word_delete"),
                builtin(keys(&["home", "end"]), "help_line_edges"),
                builtin(keys(&["ctrl+home", "ctrl+end"]), "help_field_edges"),
                builtin(format!("Shift+{arrows}"), "help_select"),
                builtin(keys(&["ctrl+a"]), "help_select_all"),
                builtin(keys(&["ctrl+z"]), "help_undo_text"),
                builtin(keys(&["ctrl+y", "ctrl+shift+z"]), "help_redo_text"),
                builtin(keys(&["enter"]), "help_newline"),
            ],
        ),
        (
            "help_forms",
            vec![
                action(Action::Apply),
                action(Action::Back),
                action(Action::CopySelection),
            ],
        ),
        (
            "help_confirm",
            vec![
                builtin(
                    format!("{arrows} / {}", keys(&["tab"])),
                    "help_choose_option",
                ),
                builtin(keys(&["enter"]), "help_confirm_choice"),
                builtin("y / n".into(), "help_yes_no"),
                builtin(keys(&["esc"]), "help_cancel"),
            ],
        ),
        (
            "help_everywhere",
            [
                Action::Help,
                Action::Close,
                Action::Language,
                Action::Refresh,
                Action::ToggleMouse,
                Action::ScrollLeft,
                Action::ScrollRight,
            ]
            .into_iter()
            .map(|item| {
                // Only the refresh keys that work on every screen belong here.
                if item == Action::Refresh {
                    HelpEntry::ActionIn(item, Mode::Help)
                } else {
                    action(item)
                }
            })
            .collect(),
        ),
    ];
    let first = match origin {
        HelpOrigin::Tasks => 0,
        HelpOrigin::Lists => 1,
        HelpOrigin::Editor => 2,
    };
    let section = sections.remove(first);
    sections.insert(0, section);
    sections
}

fn help_lines(config: &Config, origin: HelpOrigin) -> Vec<Line<'static>> {
    let language = config.language;
    let mut lines = Vec::new();
    for (index, (title, entries)) in help_sections(config, origin).into_iter().enumerate() {
        if index > 0 {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            tr(language, title).to_owned(),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )));
        for entry in entries {
            let (keys, label) = match entry {
                HelpEntry::Action(action) => (
                    config.keys_for(action),
                    tr(language, &format!("action_{}", action.name())).to_owned(),
                ),
                HelpEntry::ActionIn(action, mode) => (
                    config.keys_in(action, mode),
                    tr(language, &format!("action_{}", action.name())).to_owned(),
                ),
                HelpEntry::Builtin(keys, label) => (keys, tr(language, label).to_owned()),
            };
            lines.push(Line::from(format!("{keys:<30} {label}")));
        }
    }
    lines
}

fn draw_help(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &Config,
    lines: Vec<Line<'static>>,
    scroll: usize,
) {
    frame.render_widget(
        Paragraph::new(lines)
            .block(Block::default().title(tr(config.language, "help")))
            .scroll((scroll.min(u16::MAX as usize) as u16, 0)),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planning::{Bucket, history_group_label, ordinary_group_label};
    use crate::query::parse_date;
    use crate::sync::remote::testing::MemoryRemote;
    use crate::sync::worker::Cadence;
    use crate::sync::{FailureKind, sync_once};
    use ratatui::backend::TestBackend;
    use tempfile::TempDir;

    impl App {
        /// The list-picker entry shown at `index`.
        fn picker_identity(&self, index: usize) -> Option<RowIdentity> {
            self.picker.entries.get(index).copied()
        }

        fn select_picker_identity(&mut self, identity: RowIdentity) {
            self.picker.select(identity);
        }
    }

    struct RecordingClipboard {
        writes: Arc<std::sync::Mutex<Vec<String>>>,
        fail: bool,
    }

    impl TextClipboard for RecordingClipboard {
        fn set_text(&mut self, text: &str) -> Result<()> {
            if self.fail {
                bail!("Clipboard unavailable in test");
            }
            self.writes.lock().unwrap().push(text.to_owned());
            Ok(())
        }
    }

    fn record_clipboard(app: &mut App, fail: bool) -> Arc<std::sync::Mutex<Vec<String>>> {
        let writes = Arc::new(std::sync::Mutex::new(Vec::new()));
        app.clipboard = Box::new(RecordingClipboard {
            writes: writes.clone(),
            fail,
        });
        writes
    }

    #[test]
    fn copy_selection_uses_source_text_without_changing_editor_state() {
        let (_directory, mut store, config) = fixture();
        let mut value = input(1, "Copy test");
        value.description =
            "Skip Køb æbler og pærer fra den lange indkøbsliste\n👩‍💻 e\u{301} End".into();
        let task = store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let writes = record_clipboard(&mut app, false);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.fields[DESCRIPTION].set_cursor(5, false);
        editor.fields[DESCRIPTION].set_cursor(value.description.len() - 4, true);
        let before = editor.fields.clone();
        rendered(&mut app, &config, 38, 24);
        assert!(!app.handle_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &mut store,
            &config
        ));
        assert_eq!(
            *writes.lock().unwrap(),
            ["Køb æbler og pærer fra den lange indkøbsliste\n👩‍💻 e\u{301}"]
        );
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields, before);
        assert!(!editor.is_dirty());
        assert_eq!(store.task(task.id).unwrap(), task);
        assert_eq!(
            app.message.as_ref().unwrap().text,
            tr(config.language, "copied")
        );
        assert!(!app.message.as_ref().unwrap().is_error);
    }

    #[test]
    fn copy_failure_keeps_selection_history_and_unsaved_text() {
        let (_directory, mut store, mut config) = fixture();
        config.language = Language::Da;
        let mut app = App::new(&store, today()).unwrap();
        let writes = record_clipboard(&mut app, true);
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Unsaved draft");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        let before = editor.fields.clone();
        app.handle_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields, before);
        assert!(editor.is_dirty());
        assert!(writes.lock().unwrap().is_empty());
        let message = app.message.as_ref().unwrap();
        assert!(message.is_error);
        assert!(message.text.contains(tr(Language::Da, "copy_failed")));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(&app.screen, Screen::Editor(editor) if !editor.is_dirty()));
    }

    #[test]
    fn copying_filter_and_list_selections_preserves_terminal_paste() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        let writes = record_clipboard(&mut app, false);
        for list_input in [false, true] {
            let mut buffer = TextBuffer::new("first second");
            buffer.set_cursor(6, false);
            buffer.set_cursor(12, true);
            app.screen = if list_input {
                Screen::ListName { id: None, buffer }
            } else {
                Screen::Filter(buffer)
            };
            app.handle_key(
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                &mut store,
                &config,
            );
            app.paste("replacement");
            let buffer = match &app.screen {
                Screen::ListName { buffer, .. } | Screen::Filter(buffer) => buffer,
                _ => panic!(),
            };
            assert_eq!(buffer.text, "first replacement");
            app.handle_key(
                KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
                &mut store,
                &config,
            );
            let buffer = match &app.screen {
                Screen::ListName { buffer, .. } | Screen::Filter(buffer) => buffer,
                _ => panic!(),
            };
            assert_eq!(buffer.text, "first second");
            assert_eq!(buffer.selection(), Some(6..12));
        }
        assert_eq!(*writes.lock().unwrap(), ["second", "second"]);
    }

    #[test]
    fn copy_without_selection_and_outside_inputs_never_writes_clipboard() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        let writes = record_clipboard(&mut app, false);
        let copy = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        app.handle_key(copy, &mut store, &config);
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Draft");
        app.handle_key(copy, &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(copy, &mut store, &config);
        assert!(matches!(app.screen, Screen::ConfirmDiscard { .. }));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        app.handle_key(copy, &mut store, &config);
        assert!(matches!(app.screen, Screen::CopyText { .. }));
        assert!(writes.lock().unwrap().is_empty());
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 8).unwrap()
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(letter: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
    }

    fn fixture() -> (TempDir, Store, Config) {
        let directory = TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("tasks.db")).unwrap();
        let config = Config::load(&directory.path().join("config.toml"), false).unwrap();
        (directory, store, config)
    }

    fn input(list_id: i64, title: &str) -> TaskInput {
        TaskInput {
            list_id,
            title: title.to_owned(),
            description: String::new(),
            due: None,
        }
    }

    fn rendered(app: &mut App, config: &Config, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame, config)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    mod keyboard_planning;

    #[test]
    fn action_message_expires_at_five_seconds_without_input() {
        let (_directory, store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        let now = Instant::now();
        app.show_message(tr(config.language, "saved"), false, now);
        app.expire_message(now + Duration::from_millis(4_999));
        assert!(rendered(&mut app, &config, 100, 24).contains(tr(config.language, "saved")));
        app.expire_message(now + Duration::from_secs(5));
        assert!(app.message.is_none());
        assert!(!rendered(&mut app, &config, 100, 24).contains(tr(config.language, "saved")));
    }

    #[test]
    fn replacing_a_message_starts_its_own_timeout() {
        let (_directory, store, _config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        let now = Instant::now();
        app.show_message("Saved", false, now);
        app.show_message("Updated", false, now + Duration::from_secs(4));
        app.expire_message(now + Duration::from_secs(5));
        assert_eq!(app.message.as_ref().unwrap().text, "Updated");
        app.expire_message(now + Duration::from_millis(8_999));
        assert!(app.message.is_some());
        app.expire_message(now + Duration::from_secs(9));
        assert!(app.message.is_none());
    }

    #[test]
    fn navigation_does_not_extend_message_timeout_or_change_on_expiry() {
        let (_directory, mut store, config) = fixture();
        let list = store.create_list("Work").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let now = Instant::now();
        app.show_message("Saved", false, now);
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.message.as_ref().unwrap().created_at, now);
        let view = app.view;
        let selection = app.selection;
        assert_eq!(view, View::List(list.id));
        app.expire_message(now + Duration::from_secs(5));
        assert!(app.message.is_none());
        assert_eq!(app.view, view);
        assert_eq!(app.selection, selection);
        assert!(matches!(app.screen, Screen::Navigation));
    }

    #[test]
    fn external_notice_survives_routine_and_error_message_expiration() {
        let (_directory, store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        let now = Instant::now();
        app.external_update = true;
        app.show_message("Saved", false, now);
        app.expire_message(now + Duration::from_secs(5));
        assert!(app.external_update);
        assert!(
            rendered(&mut app, &config, 120, 24).contains(tr(config.language, "external_update"))
        );
        app.show_message("Temporary error", true, now + Duration::from_secs(6));
        app.expire_message(now + Duration::from_millis(10_999));
        let screen = rendered(&mut app, &config, 120, 24);
        assert!(screen.contains("Temporary error"));
        assert!(!screen.contains(tr(config.language, "external_update")));
        app.expire_message(now + Duration::from_secs(11));
        assert!(app.message.is_none());
        assert!(
            rendered(&mut app, &config, 120, 24).contains(tr(config.language, "external_update"))
        );
        app.expire_message(now + Duration::from_secs(60));
        assert!(app.external_update);
    }

    #[test]
    fn expiring_invalid_date_error_preserves_every_editor_field() {
        let (_directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let Screen::Editor(editor) = &mut app.screen else {
            panic!("Expected the task editor");
        };
        editor.fields[TITLE] = TextBuffer::new("Changed title");
        editor.fields[DESCRIPTION] = TextBuffer::new("Unsaved description\nSecond line");
        editor.fields[DUE] = TextBuffer::new("not-a-date");
        editor.active = DUE;
        editor.fields[DUE].cursor = 3;
        let draft = editor.clone();
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let message = app.message.as_ref().unwrap();
        assert!(message.is_error);
        let now = message.created_at;
        app.expire_message(now + Duration::from_secs(5));
        assert!(app.message.is_none());
        let Screen::Editor(editor) = &app.screen else {
            panic!("Expected the task editor to remain open");
        };
        assert_eq!(editor.active, draft.active);
        assert_eq!(editor.original, draft.original);
        for (field, original) in editor.fields.iter().zip(&draft.fields) {
            assert_eq!(field.text, original.text);
            assert_eq!(field.cursor, original.cursor);
        }
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn unicode_cursor_edits_complete_characters() {
        let mut buffer = TextBuffer::new("æø界");
        buffer.key(key(KeyCode::Left), false);
        buffer.key(key(KeyCode::Backspace), false);
        assert_eq!(buffer.text, "æ界");
        assert_eq!(buffer.cursor, "æ".len());
        buffer.key(key(KeyCode::Delete), false);
        buffer.key(key(KeyCode::Char('å')), false);
        assert_eq!(buffer.text, "æå");
        assert_eq!(buffer.cursor_position(), (0, 2));
    }

    #[test]
    fn printable_altgr_characters_are_kept_without_inserting_control_shortcuts() {
        let mut buffer = TextBuffer::default();
        buffer.key(
            KeyEvent::new(
                KeyCode::Char('@'),
                KeyModifiers::CONTROL | KeyModifiers::ALT,
            ),
            false,
        );
        buffer.key(
            KeyEvent::new(
                KeyCode::Char('\\'),
                KeyModifiers::CONTROL | KeyModifiers::ALT,
            ),
            false,
        );
        buffer.key(
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
            false,
        );
        buffer.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT), false);
        assert_eq!(buffer.text, "@\\");
    }

    #[test]
    fn multiline_cursor_moves_by_characters_and_handles_short_lines() {
        let mut buffer = TextBuffer::new("æble\nø\nbanan");
        buffer.key(key(KeyCode::Up), true);
        assert_eq!(buffer.cursor, "æble\nø".len());
        buffer.key(key(KeyCode::Up), true);
        assert_eq!(buffer.cursor, "æ".len());
        buffer.key(key(KeyCode::Home), true);
        buffer.key(key(KeyCode::Char('Å')), true);
        assert!(buffer.text.starts_with("Åæble"));
    }

    #[test]
    fn editor_saves_multiline_text_and_invalid_date_keeps_buffer() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Køb mælk");
        // Title, List, Planned date, Description.
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.paste("2026-02-30");
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.paste("To kartoner\nHavremælk");
        app.handle_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(store.tasks().unwrap().is_empty());
        if let Screen::Editor(editor) = &mut app.screen {
            editor.fields[DUE] = TextBuffer::new("2026-11-09");
        }
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Navigation));
        let task = &store.tasks().unwrap()[0];
        assert_eq!(task.title, "Køb mælk");
        assert_eq!(task.description, "To kartoner\nHavremælk");
        assert_eq!(task.due, today().succ_opt());
    }

    #[test]
    fn discard_does_not_create_and_navigation_letters_are_text_in_editor() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        for character in "qlpd".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "qlpd")
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(
            app.screen,
            Screen::ConfirmDiscard { discard: false, .. }
        ));
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert!(store.tasks().unwrap().is_empty());
    }

    #[test]
    fn clearing_a_due_date_keeps_the_other_task_fields() {
        let (_directory, mut store, config) = fixture();
        let list = store.lists().unwrap()[0].clone();
        let mut task_input = input(list.id, "Milk");
        task_input.due = Some(today());
        let task = store.create_task(&task_input).unwrap();
        let mut editor = TaskEditor::new(Some(task), list.id);
        editor.fields[DUE] = TextBuffer::default();
        let fields = editor.input(&[list], config.language, today()).unwrap();
        assert!(fields.due.is_none());
        assert_eq!(fields.title, "Milk");
    }

    #[test]
    fn stale_save_keeps_editor_and_external_update() {
        let (_directory, mut store, config) = fixture();
        let list_id = store.lists().unwrap()[0].id;
        let task = store.create_task(&input(list_id, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.active == DESCRIPTION));
        store
            .update_task(task.id, task.version, &input(list_id, "External"))
            .unwrap();
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert_eq!(store.task(task.id).unwrap().title, "External");
        assert!(app.message.as_ref().unwrap().is_error);
    }

    #[test]
    fn filter_error_retains_previous_results_and_input() {
        let (_directory, mut store, config) = fixture();
        let list_id = store.lists().unwrap()[0].id;
        store.create_task(&input(list_id, "Milk")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("\"unfinished");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(&app.screen, Screen::Filter(buffer) if buffer.text == "\"unfinished"));
        assert_eq!(app.visible.len(), 1);
        assert!(app.filter.is_empty());
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert!(app.filter.is_empty());
    }

    #[test]
    fn help_scroll_reaches_all_effective_shortcuts() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('?')), &mut store, &config);
        let first = rendered(&mut app, &config, 80, 12);
        assert!(first.contains(tr(config.language, "help_tasks")));
        assert!(first.contains(tr(config.language, "action_up")));
        assert!(first.contains("Up / k"));
        for _ in 0..200 {
            app.handle_key(key(KeyCode::Down), &mut store, &config);
        }
        let last = rendered(&mut app, &config, 80, 12);
        assert!(last.contains(tr(config.language, "action_scroll_right")));
        assert_eq!(app.help_scroll, app.help_rows - app.help_page);
        app.handle_key(key(KeyCode::Home), &mut store, &config);
        assert_eq!(app.help_scroll, 0);
        app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        assert_eq!(app.help_scroll, app.help_page);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(app.help_scroll, app.help_rows - app.help_page);
        app.handle_key(key(KeyCode::PageUp), &mut store, &config);
        assert_eq!(app.help_scroll, app.help_rows - 2 * app.help_page);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        app.open_picker();
        app.handle_key(key(KeyCode::F(1)), &mut store, &config);
        let picker_help = rendered(&mut app, &config, 80, 40);
        let lists_at = picker_help.find(tr(config.language, "help_lists")).unwrap();
        let tasks_at = picker_help.find(tr(config.language, "help_tasks")).unwrap();
        assert!(lists_at < tasks_at);
        assert!(picker_help.contains("Ctrl+N"));
        assert!(picker_help.contains(tr(config.language, "help_picker_filter")));
        let text_help = rendered(&mut app, &config, 80, 120);
        assert!(text_help.contains(tr(config.language, "help_select_all")));
        assert!(text_help.contains("Ctrl+A"));
        assert!(text_help.contains("Ctrl+Shift+Z"));
        assert!(text_help.contains("Alt+Up / K"));
        assert!(text_help.contains("q / Ctrl+C"));
        // Task views list `r` for Refresh. Everywhere lists only F5.
        let refresh = tr(config.language, "action_refresh");
        assert_eq!(text_help.matches(refresh).count(), 2, "{text_help}");
        assert!(text_help.contains(&format!("{:<30} {refresh}", "r / F5")));
        assert!(text_help.contains(&format!(" {:<30} {refresh}", "F5")));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
    }

    #[test]
    fn list_forms_create_rename_and_discard() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.paste("Ærinder");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(
                store
                    .lists()
                    .unwrap()
                    .iter()
                    .find(|list| list.name == "Ærinder")
                    .unwrap()
                    .id
            ))
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        if let Screen::ListName { buffer, .. } = &mut app.screen {
            *buffer = TextBuffer::new("Shopping");
        }
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(
            store
                .lists()
                .unwrap()
                .iter()
                .any(|list| list.name == "Shopping")
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.paste("Discarded");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert!(
            !store
                .lists()
                .unwrap()
                .iter()
                .any(|list| list.name == "Discarded")
        );
    }

    #[test]
    fn navigation_scroll_and_reordering_preserve_date_boundaries() {
        let (_directory, mut store, config) = fixture();
        let list_id = store.lists().unwrap()[0].id;
        for index in 0..30 {
            let mut value = input(list_id, &format!("Task {index:02}"));
            value.due = Some(if index < 2 {
                today()
            } else {
                today().succ_opt().unwrap()
            });
            store.create_task(&value).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        for _ in 0..29 {
            app.handle_key(key(KeyCode::Down), &mut store, &config);
        }
        assert!(rendered(&mut app, &config, 80, 12).contains("Task 29"));
        app.selection = 1;
        let moving = app.visible[1].id;
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(app.visible[0].id, moving);
        assert_eq!(app.selection, 0);
        app.selection = 2;
        let boundary = app.visible[2].clone();
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(app.visible[2].id, boundary.id);
        assert_eq!(store.task(boundary.id).unwrap().version, boundary.version);
    }

    #[test]
    fn trash_rejects_status_changes_and_restores_original_task() {
        let (_directory, mut store, config) = fixture();
        let list_id = store.lists().unwrap()[0].id;
        let task = store.create_task(&input(list_id, "Milk")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        assert!(app.visible.is_empty());
        app.set_view(View::Trash, &store).unwrap();
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(store.task(task.id).unwrap().status, Status::Open);
        app.handle_key(key(KeyCode::Char('r')), &mut store, &config);
        assert!(!store.task(task.id).unwrap().deleted);
        assert!(app.visible.is_empty());
    }

    fn shift(character: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(character), KeyModifiers::SHIFT)
    }

    fn message(app: &App) -> &str {
        app.message
            .as_ref()
            .map_or("", |message| message.text.as_str())
    }

    #[test]
    fn delete_forever_defaults_to_no_and_clears_undo() {
        let (_directory, mut store, config) = fixture();
        let kept = store.create_task(&input(1, "Kept")).unwrap();
        for title in ["First", "Second"] {
            let task = store.create_task(&input(1, title)).unwrap();
            store.set_deleted(task.id, task.version, true).unwrap();
        }
        let first = store.tasks().unwrap()[1].clone();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        assert!(store.task(kept.id).unwrap().deleted);
        assert!(app.undo.is_some());
        app.set_view(View::Trash, &store).unwrap();
        app.select_task_id(Some(first.id));
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        assert!(matches!(
            app.screen,
            Screen::PurgeTaskConfirm { delete: false, .. }
        ));
        let display = rendered(&mut app, &config, 90, 24);
        for text in [
            "Delete this task forever?",
            &format!("First #{}", first.id),
            "This cannot be undone.",
            "y Yes",
        ] {
            assert!(display.contains(text), "Missing {text}");
        }
        // Enter on the default No, Esc, and n all keep the task.
        for keys in [
            vec![key(KeyCode::Enter)],
            vec![key(KeyCode::Esc)],
            vec![key(KeyCode::Tab), key(KeyCode::Char('n'))],
        ] {
            if !matches!(app.screen, Screen::PurgeTaskConfirm { .. }) {
                app.handle_key(key(KeyCode::Delete), &mut store, &config);
            }
            app.paste("Yes");
            for event in keys {
                app.handle_key(event, &mut store, &config);
            }
            assert!(matches!(app.screen, Screen::Navigation));
            assert_eq!(store.task(first.id).unwrap(), first);
            assert_eq!(app.selected_task().unwrap().id, first.id);
        }
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert!(store.task(first.id).is_err());
        assert!(app.visible.iter().all(|task| task.id != first.id));
        assert_eq!(message(&app), "Deleted forever");
        assert!(app.undo.is_none());
        app.set_view(View::Planned, &store).unwrap();
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(message(&app), "Nothing to undo");
        assert!(store.task(kept.id).unwrap().deleted);
    }

    #[test]
    fn delete_forever_reconfirms_external_edits_and_closes_after_restore() {
        let (directory, mut store, config) = fixture();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let task = store.set_deleted(task.id, task.version, true).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::Trash, &store).unwrap();
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        let mut renamed = TaskInput::from(&task);
        renamed.title = "Renamed elsewhere".into();
        let renamed = external
            .update_task(task.id, task.version, &renamed)
            .unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(matches!(
            &app.screen,
            Screen::PurgeTaskConfirm { task, delete: false, changed: true }
                if task.title == "Renamed elsewhere"
        ));
        let display = rendered(&mut app, &config, 90, 24);
        assert!(display.contains("The task changed. Review it and confirm again."));
        // A change between refreshes is caught by the store when confirming.
        let mut edited = TaskInput::from(&renamed);
        edited.description = "Edited again".into();
        let edited = external
            .update_task(task.id, renamed.version, &edited)
            .unwrap();
        app.handle_key(key(KeyCode::Char('y')), &mut store, &config);
        assert!(matches!(
            &app.screen,
            Screen::PurgeTaskConfirm { task, delete: false, changed: true }
                if task.version == edited.version
        ));
        assert_eq!(store.task(task.id).unwrap(), edited);
        let restored = external
            .set_deleted(task.id, edited.version, false)
            .unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(message(&app), "This task is no longer in Trash.");
        assert_eq!(store.task(task.id).unwrap(), restored);
        // A restore that the terminal has not seen yet also deletes nothing.
        let trashed = store.set_deleted(task.id, restored.version, true).unwrap();
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        let restored = external
            .set_deleted(task.id, trashed.version, false)
            .unwrap();
        app.handle_key(key(KeyCode::Char('y')), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(message(&app), "This task is no longer in Trash.");
        assert_eq!(store.task(task.id).unwrap(), restored);
    }

    #[test]
    fn empty_trash_counts_hidden_tasks_and_reconfirms_a_changed_trash() {
        let (directory, mut store, config) = fixture();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let open = store.create_task(&input(1, "Open")).unwrap();
        for title in ["Milk one", "Milk two", "Bread"] {
            let task = store.create_task(&input(1, title)).unwrap();
            store.set_deleted(task.id, task.version, true).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(shift('D'), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.tasks().unwrap().len(), 4);
        app.set_view(View::Trash, &store).unwrap();
        app.filter = "milk".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(app.visible.len(), 2);
        app.handle_key(shift('D'), &mut store, &config);
        assert!(matches!(
            app.screen,
            Screen::EmptyTrashConfirm {
                delete: false,
                from_picker: false,
                ..
            }
        ));
        let display = rendered(&mut app, &config, 90, 24);
        for text in [
            "Empty Trash?",
            "In Trash: 3",
            "including tasks the filter hides",
            "This cannot be undone.",
        ] {
            assert!(display.contains(text), "Missing {text}");
        }
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.filter, "milk");
        assert_eq!(store.tasks().unwrap().len(), 4);
        app.handle_key(shift('D'), &mut store, &config);
        app.handle_key(key(KeyCode::Left), &mut store, &config);
        external.set_deleted(open.id, open.version, true).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(matches!(
            &app.screen,
            Screen::EmptyTrashConfirm { preview, delete: false, changed: true, .. }
                if preview.count == 4
        ));
        let display = rendered(&mut app, &config, 90, 24);
        assert!(display.contains("Trash changed. Review the count and confirm again."));
        app.handle_key(key(KeyCode::Char('y')), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert!(store.tasks().unwrap().is_empty());
        assert!(app.visible.is_empty());
        assert_eq!(message(&app), "Trash emptied");
        app.handle_key(shift('D'), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(message(&app), "Trash is empty");
    }

    #[test]
    fn empty_trash_from_the_picker_returns_to_the_trash_entry() {
        let (directory, mut store, config) = fixture();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        for title in ["One", "Two"] {
            let task = store.create_task(&input(1, title)).unwrap();
            store.set_deleted(task.id, task.version, true).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        app.select_picker_identity(RowIdentity::Trash);
        assert!(rendered(&mut app, &config, 100, 24).contains("Ctrl+D Empty Trash"));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::Trash)
        );
        assert!(store.tasks().unwrap().is_empty());
        assert_eq!(message(&app), "Trash emptied");
        assert!(rendered(&mut app, &config, 100, 24).contains("Trash (0)"));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(message(&app), "Trash is empty");
        // Trash emptied elsewhere closes the open confirmation.
        let task = store.create_task(&input(1, "Three")).unwrap();
        store.set_deleted(task.id, task.version, true).unwrap();
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        assert!(matches!(app.screen, Screen::EmptyTrashConfirm { .. }));
        let preview = external.preview_empty_trash().unwrap();
        external.empty_trash(&preview).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(message(&app), "Trash is empty");
        assert!(app.external_update);
        assert!(rendered(&mut app, &config, 100, 24).contains("Trash is empty"));
    }

    #[test]
    fn delete_forever_shortens_a_long_title_and_keeps_the_id() {
        let (_directory, mut store, config) = fixture();
        let title = "Very long title ".repeat(70);
        let task = store.create_task(&input(1, &title)).unwrap();
        store.set_deleted(task.id, task.version, true).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::Trash, &store).unwrap();
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        for (width, height) in [(80, 24), (38, 18)] {
            let display = rendered(&mut app, &config, width, height);
            let id = format!("#{}", task.id);
            for text in ["Delete", "…", id.as_str(), "This cannot be undone.", "Yes"] {
                assert!(display.contains(text), "Missing {text} at {width}x{height}");
            }
            assert!(!display.contains(tr(config.language, "terminal_too_small")));
        }
        assert_eq!(shortened_title("Buy milk", " #7", 40), "Buy milk #7");
        let long = shortened_title(&"word ".repeat(50), " #7", 20);
        assert!(long.ends_with("… #7"));
        assert!(TextLayout::new(&long, 20).lines.len() <= PURGE_TITLE_LINES);
    }

    #[test]
    fn help_lists_delete_forever_and_empty_trash() {
        let (_directory, store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::Trash, &store).unwrap();
        app.open_help();
        let help = rendered(&mut app, &config, 100, 80);
        assert!(help.contains("Delete forever in Trash"));
        assert!(help.contains("Empty Trash from the Trash entry"));
        let empty_trash = help_lines(&config, HelpOrigin::Tasks)
            .iter()
            .map(|line| line.to_string())
            .find(|line| line.ends_with(" Empty Trash"))
            .unwrap();
        assert!(empty_trash.starts_with("D "));
    }

    #[test]
    fn renderer_localizes_labels_and_handles_small_windows() {
        let (_directory, store, mut config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        assert!(rendered(&mut app, &config, 80, 24).contains(tr(config.language, "no_tasks")));
        config.language = Language::Da;
        app.open_picker();
        assert!(rendered(&mut app, &config, 80, 24).contains("Papirkurv"));
        let small = rendered(&mut app, &config, 20, 5);
        assert!(!small.trim().is_empty());
        app.new_task();
        let editor = rendered(&mut app, &config, 80, 24);
        for field in FIELD_KEYS {
            assert!(editor.contains(tr(config.language, field)));
        }
    }

    #[test]
    fn refresh_preserves_selection_and_reclassifies_at_midnight() {
        let (_directory, mut store, _config) = fixture();
        let list_id = store.lists().unwrap()[0].id;
        let mut value = input(list_id, "Today");
        value.due = Some(today());
        let task = store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        store.create_task(&input(list_id, "New task")).unwrap();
        app.today = today().succ_opt().unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(app.selected_task().unwrap().id, task.id);
        assert_eq!(
            Bucket::for_task(&app.visible[0], app.today).key(),
            "overdue"
        );
        assert_eq!(app.visible.len(), 2);
    }

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn escape_requires_explicit_confirmation_for_existing_and_new_task_edits() {
        let (_directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Keep this title")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Unsaved description");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(
            app.screen,
            Screen::ConfirmDiscard { discard: false, .. }
        ));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == "Unsaved description")
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Discard new task");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(
            app.screen,
            Screen::ConfirmDiscard { discard: false, .. }
        ));
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.tasks().unwrap(), vec![task]);
    }

    #[test]
    fn clean_or_fully_undone_drafts_close_without_confirmation() {
        let (_directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Temporary edit");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Temporary new title");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.tasks().unwrap(), vec![task]);
    }

    #[test]
    fn discard_confirmation_accepts_both_shift_tab_event_forms() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Keep this draft");
        for code in [KeyCode::BackTab, KeyCode::Tab] {
            app.handle_key(key(KeyCode::Esc), &mut store, &config);
            assert!(matches!(
                app.screen,
                Screen::ConfirmDiscard { discard: false, .. }
            ));
            let shift_tab = KeyEvent::new(code, KeyModifiers::SHIFT);
            app.handle_key(shift_tab, &mut store, &config);
            assert!(matches!(
                app.screen,
                Screen::ConfirmDiscard { discard: true, .. }
            ));
            app.handle_key(shift_tab, &mut store, &config);
            assert!(matches!(
                app.screen,
                Screen::ConfirmDiscard { discard: false, .. }
            ));
            app.handle_key(key(KeyCode::Enter), &mut store, &config);
            assert!(
                matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "Keep this draft")
            );
        }
        assert!(store.tasks().unwrap().is_empty());
    }

    #[test]
    fn confirmation_preserves_draft_history_and_version_during_external_refresh() {
        let (directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Local description");
        app.handle_key(
            KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        let Screen::Editor(draft) = &app.screen else {
            panic!()
        };
        let draft = draft.clone();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        external
            .update_task(task.id, task.version, &input(1, "Changed elsewhere"))
            .unwrap();
        app.handle_key(key(KeyCode::F(5)), &mut store, &config);
        app.paste("Ignored paste");
        app.handle_key(key(KeyCode::Char('x')), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(app.external_update);
        let Screen::ConfirmDiscard { editor, discard } = &app.screen else {
            panic!()
        };
        assert!(*discard);
        assert_eq!(editor.fields, draft.fields);
        assert_eq!(editor.original, draft.original);
        assert_eq!(editor.active, draft.active);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields, draft.fields);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(app.message.as_ref().unwrap().is_error);
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert_eq!(store.task(task.id).unwrap().title, "Changed elsewhere");
    }

    #[test]
    fn editor_heading_has_id_but_copy_text_and_new_task_do_not() {
        let (_directory, mut store, mut config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        assert!(rendered(&mut app, &config, 80, 24).contains("Sometime"));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(rendered(&mut app, &config, 80, 24).contains(&format!("Edit task #{}", task.id)));
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        assert!(matches!(&app.screen, Screen::CopyText { text, .. } if text == "Original\n\n"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        config.language = Language::Da;
        assert!(rendered(&mut app, &config, 80, 24).contains("Engang"));
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(screen.contains("Ny opgave"));
        assert!(!screen.contains(&format!("#{}", task.id)));
    }

    #[test]
    fn selected_description_uses_visual_rows_after_resizing() {
        let (_directory, mut store, config) = fixture();
        let mut value = input(1, "Selection");
        value.description = "one two three four five six seven eight ".repeat(4);
        store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.fields[DESCRIPTION].set_cursor(4, false);
        editor.fields[DESCRIPTION].set_cursor(80, true);
        for width in [38, 80] {
            let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
            terminal.draw(|frame| app.draw(frame, &config)).unwrap();
            let (rect, MouseTarget::EditorField { scroll_row, .. }) = app
                .mouse_targets
                .iter()
                .find(|(_, target)| {
                    matches!(
                        target,
                        MouseTarget::EditorField {
                            index: DESCRIPTION,
                            ..
                        }
                    )
                })
                .copied()
                .unwrap()
            else {
                panic!()
            };
            let layout = TextLayout::new(&value.description, usize::from(rect.width - 1));
            let mut highlighted = 0;
            for y in 0..rect.height {
                let selected = layout.selection_columns(scroll_row + usize::from(y), &(4..80));
                for x in 0..rect.width {
                    let expected = selected
                        .as_ref()
                        .is_some_and(|columns| columns.contains(&usize::from(x)));
                    let actual =
                        terminal.backend().buffer()[(rect.x + x, rect.y + y)].bg == Color::Blue;
                    assert_eq!(actual, expected, "width {width}, column {x}, row {y}");
                    highlighted += usize::from(actual);
                }
            }
            assert!(highlighted > 0);
            assert!(
                matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == value.description && editor.fields[DESCRIPTION].selection() == Some(4..80))
            );
        }
    }

    #[test]
    fn unwrapped_selection_tracks_horizontal_scroll_and_tab_cells() {
        let mut buffer = TextBuffer::new("a\t界b");
        buffer.set_cursor(0, false);
        buffer.set_cursor(buffer.text.len(), true);
        let mut terminal = Terminal::new(TestBackend::new(6, 3)).unwrap();
        let completed = terminal
            .draw(|frame| {
                draw_input(frame, frame.area(), "Title", &buffer, true);
            })
            .unwrap();
        // Terminal diffs omit the trailing cell covered by a wide glyph.
        let rendered = completed.buffer;
        assert_eq!(rendered[(0, 1)].symbol(), " ");
        assert_eq!(rendered[(2, 1)].symbol(), "界");
        for x in 0..5 {
            assert_eq!(rendered[(x, 1)].bg, Color::Blue);
        }
        assert_ne!(rendered[(5, 1)].bg, Color::Blue);
        assert_eq!(terminal.backend().buffer()[(2, 1)].bg, Color::Blue);
    }

    #[test]
    fn field_history_and_selection_survive_field_changes_and_copy_view() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Initial title");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.paste("Replacement title");
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.paste("Description");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "Replacement title" && editor.fields[DESCRIPTION].text.is_empty())
        );
        app.handle_key(
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "Initial title" && editor.fields[TITLE].selection() == Some(0..13))
        );
        app.handle_key(
            KeyEvent::new(
                KeyCode::Char('Z'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "Replacement title")
        );
    }

    #[test]
    fn picker_selection_tracks_scope_and_external_list_changes() {
        let (_directory, mut store, config) = fixture();
        store.create_list("Zulu").unwrap();
        let selected = store.create_list("Private").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(selected.id));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        store.rename_list(selected.id, "Home").unwrap();
        store.create_list("AAA").unwrap();
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(selected.id))
        );
        app.select_picker_identity(RowIdentity::Trash);
        store.create_list("Another").unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(app.picker.selection, app.lists.len() + 1);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        app.set_view(View::Planned, &store).unwrap();
        app.new_task();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(1))
        );
    }

    #[test]
    fn mouse_hits_visible_tasks_after_scrolling_and_ignores_group_headings() {
        let (_directory, mut store, config) = fixture();
        for index in 0..12 {
            let mut value = input(1, &format!("Task {index:02}"));
            value.due = Some(today() + chrono::Duration::days(index / 3));
            store.create_task(&value).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        rendered(&mut app, &config, 80, 12);
        let (first, _) = app.mouse_targets[0];
        app.selection = 1;
        let now = Instant::now();
        app.handle_mouse(
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                first.x,
                first.y - 1,
            ),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.selection, 1);
        app.selection = 11;
        app.clamp_selection();
        let screen = rendered(&mut app, &config, 80, 12);
        assert!(app.list_state.offset() > 0);
        let (rect, MouseTarget::Row(index)) = app.mouse_targets[0] else {
            panic!()
        };
        let expected = app.visible[index].clone();
        assert!(
            screen
                .chars()
                .skip(usize::from(rect.y) * 80)
                .take(80)
                .collect::<String>()
                .contains(&expected.title)
        );
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x + 5, rect.y),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.selected_task().unwrap().id, expected.id);
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x + 5, rect.y),
            now + Duration::from_millis(200),
            &mut store,
            &config,
        )
        .unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.original.as_ref().unwrap().id == expected.id)
        );
    }

    #[test]
    fn mouse_supports_list_open_wheel_editor_cursor_and_capture_toggle() {
        let (_directory, mut store, config) = fixture();
        let mut value = input(1, "First");
        value.description = "Æble\n界x".into();
        store.create_task(&value).unwrap();
        store.create_task(&input(1, "Second")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        rendered(&mut app, &config, 80, 24);
        let (rect, _) = app.mouse_targets[1];
        let now = Instant::now();
        for elapsed in [0, 100] {
            app.handle_mouse(
                mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
                now + Duration::from_millis(elapsed),
                &mut store,
                &config,
            )
            .unwrap();
        }
        assert_eq!(app.view, View::List(1));
        app.handle_mouse(
            mouse(MouseEventKind::ScrollDown, 0, 0),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.selection, 1);
        app.handle_key(key(KeyCode::F(2)), &mut store, &config);
        app.handle_mouse(
            mouse(MouseEventKind::ScrollUp, 0, 0),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.selection, 1);
        app.handle_key(key(KeyCode::F(2)), &mut store, &config);
        app.handle_mouse(
            mouse(MouseEventKind::ScrollUp, 0, 0),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        rendered(&mut app, &config, 80, 24);
        let (rect, _) = app
            .mouse_targets
            .iter()
            .find(|(_, target)| {
                matches!(
                    target,
                    MouseTarget::EditorField {
                        index: DESCRIPTION,
                        ..
                    }
                )
            })
            .copied()
            .unwrap();
        app.handle_mouse(
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                rect.x + 2,
                rect.y + 1,
            ),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        app.paste("!");
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.active == DESCRIPTION && editor.fields[DESCRIPTION].text == "Æble\n界!x")
        );
    }

    #[test]
    fn copy_view_has_plain_lines_and_keeps_unsaved_text_and_mouse_setting() {
        let (_directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Title")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("First line\nSecond line");
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        assert!(!app.wants_mouse_capture());
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(!screen.contains('│'));
        assert!(
            matches!(&app.screen, Screen::CopyText { text, .. } if text == "Title\n\nFirst line\nSecond line")
        );
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert!(matches!(
            &app.screen,
            Screen::CopyText {
                row: 1,
                column: 1,
                ..
            }
        ));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(app.wants_mouse_capture());
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == "First line\nSecond line")
        );
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::F(2)), &mut store, &config);
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(!app.wants_mouse_capture());
    }

    #[test]
    fn external_refresh_keeps_editor_version_and_reports_changes() {
        let (directory, mut store, mut config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Unsaved local text");
        external
            .update_task(task.id, task.version, &input(1, "Changed elsewhere"))
            .unwrap();
        app.refresh_changes(&store, &config, today(), true).unwrap();
        assert!(app.external_update);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == "Unsaved local text" && editor.original.as_ref().unwrap().version == task.version)
        );
        config.language = Language::Da;
        assert!(
            rendered(&mut app, &config, 120, 24).contains("Databasen er opdateret et andet sted")
        );
        app.refresh_changes(&store, &config, today(), true).unwrap();
        assert!(!app.external_update);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(app.message.as_ref().unwrap().is_error);
        assert_eq!(store.task(task.id).unwrap().title, "Changed elsewhere");
    }

    #[test]
    fn external_refresh_and_midnight_update_visible_tasks_without_losing_selection() {
        let (directory, mut store, config) = fixture();
        let first = store.create_task(&input(1, "First")).unwrap();
        let second = store.create_task(&input(1, "Second")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.selection = 1;
        external
            .set_status_on(first.id, first.version, Status::Done, today())
            .unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(app.external_update);
        assert_eq!(app.visible.len(), 2);
        assert_eq!(app.selected_task().unwrap().id, second.id);
        app.refresh_changes(&store, &config, today().succ_opt().unwrap(), false)
            .unwrap();
        assert_eq!(app.visible.len(), 1);
        assert_eq!(app.selected_task().unwrap().id, second.id);
    }

    #[test]
    fn ordinary_navigation_refresh_does_not_consume_an_external_notice() {
        let (directory, store, _config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        external.create_list("Created elsewhere").unwrap();
        app.set_view(View::Planned, &store).unwrap();
        assert!(app.external_update);
        assert!(
            app.lists
                .iter()
                .any(|list| list.name == "Created elsewhere")
        );
    }

    #[test]
    fn help_wheel_scrolls_and_clicks_change_nothing() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('?')), &mut store, &config);
        let first = rendered(&mut app, &config, 80, 12);
        assert!(app.mouse_targets.is_empty());
        let now = Instant::now();
        app.handle_mouse(
            mouse(MouseEventKind::ScrollDown, 5, 5),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.help_scroll, 1);
        let scrolled = rendered(&mut app, &config, 80, 12);
        assert_ne!(first, scrolled);
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), 5, 5),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.help_scroll, 1);
        assert!(matches!(app.screen, Screen::Help { .. }));
        app.handle_mouse(
            mouse(MouseEventKind::ScrollUp, 5, 5),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        app.handle_mouse(
            mouse(MouseEventKind::ScrollUp, 5, 5),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.help_scroll, 0);
    }

    #[test]
    fn task_rows_use_full_width_and_group_headings_keep_their_style() {
        let (_directory, mut store, config) = fixture();
        let mut value = input(1, &format!("Long title {} visible end", "x".repeat(90)));
        value.description = "Description must not appear beside tasks".into();
        store.create_task(&value).unwrap();
        store.create_task(&input(1, "Second task")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(140, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let buffer = terminal.backend().buffer();
        let screen: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(screen.contains("visible end"));
        assert!(!screen.contains(&value.description));
        let (rect, _) = app.mouse_targets[0];
        assert_eq!(rect.width, 140);
        let heading = &buffer[(rect.x + 2, rect.y - 1)];
        let selected = &buffer[(rect.x + 2, rect.y)];
        assert_eq!(heading.fg, Color::Yellow);
        assert!(!heading.modifier.contains(Modifier::BOLD));
        assert_eq!(selected.fg, Color::Cyan);
        assert!(selected.modifier.contains(Modifier::BOLD));
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let heading = &terminal.backend().buffer()[(rect.x + 2, rect.y - 1)];
        assert_eq!(heading.fg, Color::Yellow);
        assert!(!heading.modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn description_wraps_visual_cursor_navigation_and_mouse_without_changing_text() {
        let (_directory, mut store, config) = fixture();
        let description = format!("{} four five six seven", "A".repeat(30));
        let mut value = input(1, "Wrapped description");
        value.description = description.clone();
        let task = store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        if let Screen::Editor(editor) = &mut app.screen {
            editor.fields[DESCRIPTION].cursor = 41;
        }
        let screen = rendered(&mut app, &config, 38, 24);
        assert!(screen.contains("five six seven"));
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == 5)
        );
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == 41)
        );
        let (rect, _) = app
            .mouse_targets
            .iter()
            .find(|(_, target)| {
                matches!(
                    target,
                    MouseTarget::EditorField {
                        index: DESCRIPTION,
                        ..
                    }
                )
            })
            .copied()
            .unwrap();
        app.handle_mouse(
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                rect.x + 7,
                rect.y + 1,
            ),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == 43)
        );
        app.paste("!");
        let expected = description.replacen("six", "si!x", 1);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == expected)
        );
        rendered(&mut app, &config, 120, 24);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(store.task(task.id).unwrap().description, expected);
        assert!(!expected.contains('\n'));
    }

    #[test]
    fn wrapped_description_scrolls_to_cursor_and_keeps_tabs_and_graphemes() {
        let (_directory, mut store, config) = fixture();
        let description = format!(
            "Header\n\n{}\nEnd\t界e\u{301}👨‍👩‍👧‍👦",
            "several words on a wrapped line ".repeat(25)
        );
        let mut value = input(1, "Long description");
        value.description = description.clone();
        let task = store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let screen = rendered(&mut app, &config, 38, 18);
        assert!(screen.contains("End "));
        let (_, MouseTarget::EditorField { scroll_row, .. }) = app
            .mouse_targets
            .iter()
            .find(|(_, target)| {
                matches!(
                    target,
                    MouseTarget::EditorField {
                        index: DESCRIPTION,
                        ..
                    }
                )
            })
            .copied()
            .unwrap()
        else {
            panic!()
        };
        assert!(scroll_row > 0);
        app.handle_key(key(KeyCode::Left), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == description.len() - "👨‍👩‍👧‍👦".len())
        );
        app.handle_key(key(KeyCode::Left), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == description.len() - "e\u{301}👨‍👩‍👧‍👦".len())
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(store.task(task.id).unwrap().description, description);
    }

    #[test]
    fn wrapped_vertical_boundaries_keep_the_original_byte_offset() {
        let mut buffer = TextBuffer::new("hello   world");
        buffer.cursor = 7;
        buffer.move_wrapped_vertical(false, 5, false);
        assert_eq!(buffer.cursor, 7);
        buffer.cursor = buffer.text.len();
        buffer.move_wrapped_vertical(true, 5, false);
        assert_eq!(buffer.cursor, buffer.text.len());
    }

    #[test]
    fn list_shortcuts_keep_default_and_trash_fixed_and_preserve_selected_id() {
        let (_directory, mut store, config) = fixture();
        let first = store.create_list("Work").unwrap();
        let second = store.create_list("Home").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        assert_eq!(app.lists[0].id, 1);
        app.select_picker_identity(RowIdentity::List(1));
        app.handle_key(
            KeyEvent::new(KeyCode::Down, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(app.lists[0].id, 1);
        app.select_picker_identity(RowIdentity::List(second.id));
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(
            app.lists.iter().map(|list| list.id).collect::<Vec<_>>(),
            [1, second.id, first.id]
        );
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(second.id))
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(second.id))
        );
        assert_eq!(app.picker.selection, 2);
        app.select_picker_identity(RowIdentity::Trash);
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(app.picker.selection, app.lists.len() + 1);
        app.handle_key(
            KeyEvent::new(KeyCode::Down, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(app.picker.selection, app.lists.len() + 1);
    }

    #[test]
    fn picker_open_cancel_and_same_scope_choice_preserve_task_scroll_and_filter() {
        let (_directory, mut store, config) = fixture();
        for index in 0..30 {
            store
                .create_task(&input(1, &format!("Keep task {index}")))
                .unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "keep".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.selection = 22;
        rendered(&mut app, &config, 80, 12);
        let task_id = app.selected_task().unwrap().id;
        let offset = app.list_state.offset();
        let selected_row = app.list_state.selected();
        assert!(offset > 0);
        for close in [KeyCode::Esc, KeyCode::Enter] {
            app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
            rendered(&mut app, &config, 80, 12);
            assert_eq!(app.list_state.offset(), offset);
            assert_eq!(app.list_state.selected(), selected_row);
            assert!(
                app.mouse_targets
                    .iter()
                    .all(|(_, target)| matches!(target, MouseTarget::PickerRow(_)))
            );
            app.handle_key(key(close), &mut store, &config);
            assert!(matches!(app.screen, Screen::Navigation));
            assert_eq!(app.view, View::Planned);
            assert_eq!(app.filter, "keep");
            assert_eq!(app.selected_task().unwrap().id, task_id);
            assert_eq!(app.list_state.offset(), offset);
        }
        app.handle_key(key(KeyCode::Char('a')), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, task_id);
        assert_eq!(app.list_state.offset(), offset);
    }

    #[test]
    fn every_parent_route_restores_planned_bookmark_across_child_switches() {
        let (_directory, mut store, _) = fixture();
        let config = Config::from_toml("[keys]\nall_tasks = ['ctrl+a']").unwrap();
        let work = store.create_list("Work").unwrap();
        for index in 0..30 {
            store
                .create_task(&input(1, &format!("Keep task {index}")))
                .unwrap();
        }
        store.create_task(&input(work.id, "Child task")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "keep".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.selection = 20;
        rendered(&mut app, &config, 80, 12);
        let task_id = app.selected_task().unwrap().id;
        let offset = app.list_state.offset();
        for route in 0..3 {
            app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
            app.select_picker_identity(RowIdentity::List(work.id));
            app.handle_key(key(KeyCode::Enter), &mut store, &config);
            assert_eq!(app.view, View::List(work.id));
            assert!(app.filter.is_empty());
            assert_eq!(app.selection, 0);
            assert!(rendered(&mut app, &config, 80, 12).contains("All tasks > Work"));
            app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
            app.select_picker_identity(RowIdentity::Trash);
            app.handle_key(key(KeyCode::Enter), &mut store, &config);
            assert_eq!(app.view, View::Trash);
            if route == 0 {
                app.handle_key(key(KeyCode::Esc), &mut store, &config);
            } else {
                app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
                if route == 1 {
                    app.handle_key(
                        KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
                        &mut store,
                        &config,
                    );
                } else {
                    app.select_picker_identity(RowIdentity::AllTasks);
                    app.handle_key(key(KeyCode::Enter), &mut store, &config);
                }
            }
            assert_eq!(app.view, View::Planned);
            assert!(matches!(app.screen, Screen::Navigation));
            assert_eq!(app.filter, "keep");
            assert_eq!(app.visible.len(), 30);
            assert_eq!(app.selected_task().unwrap().id, task_id);
            rendered(&mut app, &config, 80, 12);
            assert_eq!(app.list_state.offset(), offset);
        }
    }

    #[test]
    fn planned_bookmark_restores_by_id_and_starts_over_when_the_saved_task_leaves_results() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let first = store.create_task(&input(1, "Keep first")).unwrap();
        let second = store.create_task(&input(1, "Keep second")).unwrap();
        let third = store.create_task(&input(1, "Keep third")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "keep".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        external.swap_positions(&first, &second).unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, first.id);
        assert_eq!(app.selection, 1);
        app.selection = 2;
        app.set_view(View::List(work.id), &store).unwrap();
        external
            .update_task(third.id, third.version, &input(1, "No longer matching"))
            .unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.filter, "keep");
        assert_eq!(app.visible.len(), 2);
        // No task is under Earlier, so the start row is the first row.
        assert_eq!(app.selection, 0);
        assert_eq!(app.selected_task().unwrap().id, second.id);
        assert!(app.external_update);
    }

    #[test]
    fn picker_forms_help_and_external_refresh_keep_selection_by_list_id() {
        let (directory, mut store, config) = fixture();
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let selected = store.lists().unwrap()[20].clone();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(selected.id));
        rendered(&mut app, &config, 80, 12);
        let offset = app.picker.state.offset();
        assert!(offset > 0);
        app.handle_key(key(KeyCode::F(1)), &mut store, &config);
        rendered(&mut app, &config, 80, 12);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(app.picker.state.offset(), offset);
        for action in ['n', 'r'] {
            app.handle_key(ctrl(action), &mut store, &config);
            app.paste("Cancel this edit");
            app.handle_key(key(KeyCode::Esc), &mut store, &config);
            assert!(matches!(app.screen, Screen::ListPicker));
            assert_eq!(
                app.picker_identity(app.picker.selection),
                Some(RowIdentity::List(selected.id))
            );
            assert_eq!(app.picker.state.offset(), offset);
        }
        // A filter is cleared when a new list is saved, so the new list can be selected.
        for character in "List 2".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert_eq!(app.picker.filter, "List 2");
        app.handle_key(ctrl('n'), &mut store, &config);
        app.paste("New list");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let created = store
            .lists()
            .unwrap()
            .into_iter()
            .find(|list| list.name == "New list")
            .unwrap();
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(created.id))
        );
        assert_eq!(app.picker.filter, "");
        external
            .rename_list(created.id, "Renamed elsewhere")
            .unwrap();
        external.move_list(created.id, false).unwrap();
        external.create_list("Added elsewhere").unwrap();
        app.refresh_changes(&store, &config, today(), true).unwrap();
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(created.id))
        );
        assert!(app.external_update);
        assert!(matches!(app.screen, Screen::ListPicker));
    }

    #[test]
    fn virtual_picker_rows_are_distinct_from_same_named_ordinary_lists() {
        let (_directory, mut store, config) = fixture();
        let ordinary = store.create_list("All tasks").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let (rect, _) = app.mouse_targets[0];
        let first_row = (rect.x..rect.right())
            .map(|x| terminal.backend().buffer()[(x, rect.y)].symbol())
            .collect::<String>();
        assert!(first_row.contains("All tasks"));
        assert!(!first_row.contains('('));
        for identity in [RowIdentity::AllTasks, RowIdentity::Trash] {
            app.select_picker_identity(identity);
            app.handle_key(ctrl('r'), &mut store, &config);
            assert!(matches!(app.screen, Screen::ListPicker));
            for code in [KeyCode::Up, KeyCode::Down] {
                app.handle_key(KeyEvent::new(code, KeyModifiers::ALT), &mut store, &config);
                assert_eq!(app.picker_identity(app.picker.selection), Some(identity));
            }
        }
        assert_eq!(store.lists().unwrap().len(), 2);
        app.select_picker_identity(RowIdentity::List(ordinary.id));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::List(ordinary.id));
        assert!(rendered(&mut app, &config, 80, 24).contains("All tasks > All tasks"));
    }

    #[test]
    fn picker_mouse_stays_inside_scrolled_and_resized_popup() {
        let (_directory, mut store, config) = fixture();
        for index in 0..30 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        store.create_task(&input(1, "Background task")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        rendered(&mut app, &config, 80, 12);
        let area = app.picker.area.unwrap();
        let now = Instant::now();
        for event in [
            mouse(MouseEventKind::ScrollDown, 0, 0),
            mouse(MouseEventKind::Down(MouseButton::Left), area.x, area.y - 1),
        ] {
            app.handle_mouse(event, now, &mut store, &config).unwrap();
        }
        assert_eq!(app.picker.selection, 0);
        assert_eq!(app.selection, 0);
        for _ in 0..20 {
            app.handle_mouse(
                mouse(MouseEventKind::ScrollDown, area.x, area.y),
                now,
                &mut store,
                &config,
            )
            .unwrap();
        }
        rendered(&mut app, &config, 60, 18);
        assert!(app.picker.state.offset() > 0);
        let (rect, MouseTarget::PickerRow(index)) = app.mouse_targets[0] else {
            panic!()
        };
        let Some(RowIdentity::List(expected)) = app.picker_identity(index) else {
            panic!()
        };
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert!(matches!(app.screen, Screen::ListPicker));
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
            now + Duration::from_millis(100),
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.view, View::List(expected));
        assert!(matches!(app.screen, Screen::Navigation));
    }

    #[test]
    fn picker_and_parent_navigation_use_configured_actions() {
        let (_directory, mut store, _) = fixture();
        let work = store.create_list("Work").unwrap();
        let config = Config::from_toml("[keys]\nlists = ['ctrl+l']\nback = ['ctrl+b']\nplanned = ['ctrl+p']\nopen = ['ctrl+o']").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        assert!(rendered(&mut app, &config, 100, 24).contains("Ctrl+L"));
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        let control = |letter| KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);
        app.handle_key(control('l'), &mut store, &config);
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(control('o'), &mut store, &config);
        assert_eq!(app.view, View::List(work.id));
        assert!(rendered(&mut app, &config, 100, 24).contains("Ctrl+B"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::List(work.id));
        app.handle_key(control('l'), &mut store, &config);
        app.handle_key(control('b'), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.view, View::List(work.id));
        app.handle_key(control('l'), &mut store, &config);
        app.handle_key(control('p'), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert!(matches!(app.screen, Screen::Navigation));
    }

    #[test]
    fn history_restores_each_origin_and_root_bookmark_through_navigation() {
        let (_directory, mut store, _) = fixture();
        let config = Config::from_toml("[keys]\nall_tasks = ['ctrl+a']").unwrap();
        let work = store.create_list("Work").unwrap();
        let other = store.create_list("Other").unwrap();
        for list_id in [1, work.id] {
            for index in 0..25 {
                store
                    .create_task(&input(list_id, &format!("Keep {index}")))
                    .unwrap();
            }
            let task = store
                .create_task(&input(list_id, "Old finished task"))
                .unwrap();
            store
                .set_status_on(
                    task.id,
                    task.version,
                    Status::Done,
                    today().pred_opt().unwrap(),
                )
                .unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "keep l:Inbox".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.selection = 20;
        rendered(&mut app, &config, 90, 14);
        let root_id = app.selected_task().unwrap().id;
        let root_state = app.list_state;
        for list_view in [View::Planned, View::List(work.id)] {
            app.set_view(list_view, &store).unwrap();
            if matches!(list_view, View::List(_)) {
                app.filter = "keep".into();
                app.query = Query::parse(&app.filter).unwrap();
                app.refresh(&store).unwrap();
                app.selection = 18;
            }
            rendered(&mut app, &config, 90, 14);
            let origin_id = app.selected_task().unwrap().id;
            let origin_filter = app.filter.clone();
            let origin_state = app.list_state;
            for route in 0..3 {
                app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
                assert_eq!(app.view, View::History(list_view.scope().0));
                assert!(app.filter.is_empty());
                assert!(app.visible.iter().all(|task| task.status == Status::Done));
                app.filter = "s:done".into();
                app.query = Query::parse(&app.filter).unwrap();
                app.refresh(&store).unwrap();
                if route == 2 {
                    app.open_picker();
                    app.choose_picker(&store).unwrap();
                } else if route == 0 {
                    app.handle_key(key(KeyCode::Esc), &mut store, &config);
                    assert_eq!(app.view, View::History(list_view.scope().0));
                    assert!(app.filter.is_empty());
                    app.handle_key(key(KeyCode::Esc), &mut store, &config);
                } else {
                    app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
                }
                assert_eq!(app.view, list_view);
                assert_eq!(app.filter, origin_filter);
                assert_eq!(app.selected_task().unwrap().id, origin_id);
                assert_eq!(app.list_state, origin_state);
            }
        }
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(other.id));
        app.choose_picker(&store).unwrap();
        assert_eq!(app.view, View::List(other.id));
        assert!(app.filter.is_empty());
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert_eq!(app.filter, "keep l:Inbox");
        assert_eq!(app.selected_task().unwrap().id, root_id);
        assert_eq!(app.list_state, root_state);
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(app.selected_task().unwrap().id, root_id);
        assert_eq!(app.list_state, root_state);
    }

    #[test]
    fn history_keeps_its_scope_through_editor_filter_copy_help_and_status_actions() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(work.id, "Finished task")).unwrap();
        store
            .set_status_on(
                task.id,
                task.version,
                Status::Done,
                today().pred_opt().unwrap(),
            )
            .unwrap();
        let second = store
            .create_task(&input(work.id, "Cancelled task"))
            .unwrap();
        store
            .set_status_on(second.id, second.version, Status::Cancelled, today())
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        assert_eq!(app.mode(), Mode::History);
        let before = store.tasks().unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.tasks().unwrap(), before);
        for open in [KeyCode::F(4), KeyCode::Char('?')] {
            app.handle_key(key(open), &mut store, &config);
            app.handle_key(key(KeyCode::Esc), &mut store, &config);
            assert!(matches!(app.screen, Screen::Navigation));
            assert_eq!(app.view, View::History(Some(work.id)));
        }
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("s:done");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.visible.len(), 1);
        assert_eq!(app.selected_task().unwrap().id, task.id);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Updated description");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(app.view, View::History(Some(work.id)));
        assert_eq!(
            store.task(task.id).unwrap().description,
            "Updated description"
        );
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Discard this");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::History(Some(work.id)));
        app.handle_key(key(KeyCode::Char('r')), &mut store, &config);
        assert!(app.visible.is_empty());
        assert_eq!(store.task(task.id).unwrap().status, Status::Open);
        assert_eq!(store.task(task.id).unwrap().status_changed_on, None);
        assert!(rendered(&mut app, &config, 90, 24).contains("No completed or cancelled tasks"));
        app.filter.clear();
        app.query = Query::default();
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        assert!(store.task(second.id).unwrap().deleted);
        assert!(app.visible.is_empty());
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::List(work.id));
        assert_eq!(app.selected_task().unwrap().id, task.id);
        app.set_view(View::Trash, &store).unwrap();
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        assert_eq!(app.view, View::Trash);
    }

    #[test]
    fn finished_and_history_headings_match_status_dates_and_stay_inert() {
        let (directory, mut store, config) = fixture();
        store.create_task(&input(1, "Still open")).unwrap();
        let mut ids = Vec::new();
        for (title, status, date) in [
            ("Done now", Status::Done, today()),
            ("Cancelled now", Status::Cancelled, today()),
            ("Done yesterday", Status::Done, today().pred_opt().unwrap()),
            ("Unknown completion", Status::Done, today()),
        ] {
            let task = store.create_task(&input(1, title)).unwrap();
            store
                .set_status_on(task.id, task.version, status, date)
                .unwrap();
            ids.push(task.id);
        }
        rusqlite::Connection::open(directory.path().join("tasks.db"))
            .unwrap()
            .execute(
                "UPDATE tasks SET status_changed_on = NULL, status_changed_at = NULL WHERE id = ?1",
                [ids[3]],
            )
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let screen = rendered(&mut app, &config, 90, 24);
        assert!(screen.find("Still open").unwrap() < screen.find("Done today").unwrap());
        assert!(screen.find("Done today").unwrap() < screen.find("Done now").unwrap());
        assert!(screen.find("Cancelled today").unwrap() < screen.find("Cancelled now").unwrap());
        assert!(!screen.contains("Done yesterday"));
        app.open_history(&store).unwrap();
        assert_eq!(
            app.visible.iter().map(|task| task.id).collect::<Vec<_>>(),
            [ids[1], ids[0], ids[2], ids[3]]
        );
        let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let screen = rendered(&mut app, &config, 90, 24);
        for heading in ["All tasks > History", "Today", "Yesterday", "Unknown date"] {
            assert!(screen.contains(heading), "Missing {heading}");
        }
        let first_row = app
            .mouse_targets
            .iter()
            .find_map(|(rect, target)| matches!(target, MouseTarget::Row(0)).then_some(*rect))
            .unwrap();
        let heading_y = first_row.y - 1;
        assert_eq!(
            terminal.backend().buffer()[(first_row.x + 2, heading_y)].fg,
            Color::Yellow
        );
        assert_eq!(
            terminal.backend().buffer()[(first_row.x + 2, first_row.y)].fg,
            Color::Cyan
        );
        assert!(
            !app.mouse_targets
                .iter()
                .any(|(rect, _)| rect.y == heading_y)
        );
        app.selection = 2;
        app.handle_mouse(
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                first_row.x,
                heading_y,
            ),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.selection, 2);
    }

    #[test]
    fn finishing_tasks_selects_next_open_then_previous_and_preserves_due_dates() {
        let (_directory, mut store, config) = fixture();
        let first = store.create_task(&input(1, "First")).unwrap();
        let second = store.create_task(&input(1, "Second")).unwrap();
        let third = store.create_task(&input(1, "Third")).unwrap();
        let mut app = App::new(&store, Local::now().date_naive()).unwrap();
        app.selection = 1;
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, third.id);
        assert_eq!(store.task(second.id).unwrap().due, None);
        app.handle_key(key(KeyCode::Char('c')), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, first.id);
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, first.id);
        let closed = store.tasks().unwrap();
        app.handle_key(
            KeyEvent::new(KeyCode::Down, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(store.tasks().unwrap(), closed);
        app.filter = "s:open".into();
        app.query = Query::parse(&app.filter).unwrap();
        let task = store.task(first.id).unwrap();
        store
            .set_status(task.id, task.version, Status::Open)
            .unwrap();
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Char('c')), &mut store, &config);
        assert!(app.visible.is_empty());
        assert!(app.selected_task().is_none());
    }

    #[test]
    fn list_deletion_defaults_to_no_protects_virtual_rows_and_keeps_all_task_kinds() {
        let (_directory, mut store, config) = fixture();
        store.rename_list(1, "Personal").unwrap();
        let work = store.create_list("Work").unwrap();
        for (status, deleted) in [
            (Status::Open, false),
            (Status::Done, false),
            (Status::Cancelled, false),
            (Status::Done, true),
        ] {
            let task = store.create_task(&input(work.id, status.as_str())).unwrap();
            let task = store
                .set_status_on(task.id, task.version, status, today())
                .unwrap();
            if deleted {
                store.set_deleted(task.id, task.version, true).unwrap();
            }
        }
        let original = store.tasks().unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        assert!(rendered(&mut app, &config, 100, 24).contains("Personal (0) [default]"));
        for identity in [RowIdentity::AllTasks, RowIdentity::List(1)] {
            app.select_picker_identity(identity);
            app.handle_key(key(KeyCode::Delete), &mut store, &config);
            assert!(matches!(app.screen, Screen::ListPicker));
        }
        // Delete on Trash offers to empty it instead of deleting a list.
        app.select_picker_identity(RowIdentity::Trash);
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        assert!(matches!(
            app.screen,
            Screen::EmptyTrashConfirm {
                delete: false,
                from_picker: true,
                ..
            }
        ));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(store.tasks().unwrap(), original);
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        let display = rendered(&mut app, &config, 90, 24);
        for text in [
            "Delete this list?",
            "Move all tasks to Personal",
            "Unfinished: 1",
            "Done: 1",
            "Cancelled: 1",
            "In Trash: 1",
        ] {
            assert!(display.contains(text), "Missing {text}");
        }
        assert!(app.mouse_targets.is_empty());
        assert!(matches!(
            app.screen,
            Screen::DeleteListConfirm { delete: false, .. }
        ));
        app.paste("Yes");
        for event in [
            key(KeyCode::Char(' ')),
            key(KeyCode::Char('d')),
            key(KeyCode::F(4)),
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
        ] {
            app.handle_key(event, &mut store, &config);
        }
        assert!(matches!(
            app.screen,
            Screen::DeleteListConfirm { delete: false, .. }
        ));
        assert_eq!(store.tasks().unwrap(), original);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(store.lists().unwrap().len(), 2);
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(1))
        );
        assert_eq!(store.lists().unwrap().len(), 1);
        for mut task in original {
            task.list_id = 1;
            task.version += 1;
            assert_eq!(store.task(task.id).unwrap(), task);
        }
    }

    #[test]
    fn deletion_refresh_and_write_races_require_new_yes_and_handle_missing_lists() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        external
            .create_task(&input(work.id, "Added after prompt"))
            .unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::DeleteListConfirm { preview, delete: false, changed: true } if preview.open_count == 1)
        );
        assert_eq!(store.lists().unwrap().len(), 2);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        external.rename_list(work.id, "Renamed elsewhere").unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(
            matches!(&app.screen, Screen::DeleteListConfirm { preview, delete: false, changed: true } if preview.list_name == "Renamed elsewhere")
        );
        assert!(rendered(&mut app, &config, 90, 24).contains("The list changed."));
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        external.rename_list(1, "New destination name").unwrap();
        app.refresh_changes(&store, &config, today(), true).unwrap();
        assert!(
            matches!(&app.screen, Screen::DeleteListConfirm { preview, delete: false, .. } if preview.destination_name == "New destination name")
        );
        let preview = external.preview_list_deletion(work.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.refresh_changes(&store, &config, today(), true).unwrap();
        assert!(matches!(app.screen, Screen::ListPicker));
        assert!(
            app.message
                .as_ref()
                .unwrap()
                .text
                .contains("deleted elsewhere")
        );
        assert!(app.external_update);
        assert!(rendered(&mut app, &config, 90, 24).contains("deleted elsewhere"));
        assert_eq!(store.tasks().unwrap()[0].list_id, 1);
    }

    #[test]
    fn deleting_current_scope_restores_root_and_unrelated_scope_stays_open() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let other = store.create_list("Other").unwrap();
        let root_task = store.create_task(&input(1, "Keep parent")).unwrap();
        store.create_task(&input(work.id, "Child task")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "keep".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(other.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::List(work.id));
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert_eq!(app.filter, "keep");
        assert_eq!(app.selected_task().unwrap().id, root_task.id);
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(1))
        );
    }

    #[test]
    fn external_list_deletion_preserves_drafts_and_does_not_restore_a_stale_history_origin() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let root_task = store.create_task(&input(1, "Parent")).unwrap();
        let child = store.create_task(&input(work.id, "Child")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.open_history(&store).unwrap();
        let preview = external.preview_list_deletion(work.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert_eq!(app.selected_task().unwrap().id, root_task.id);
        assert_ne!(app.selected_task().unwrap().id, child.id);

        let another = store.create_list("Another").unwrap();
        let task = store.create_task(&input(another.id, "Edit me")).unwrap();
        app.refresh(&store).unwrap();
        app.set_view(View::List(another.id), &store).unwrap();
        app.open_selection(&store).unwrap();
        app.paste("Unsaved description");
        let preview = external.preview_list_deletion(another.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert_eq!(app.view, View::Planned);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == "Unsaved description" && editor.original.as_ref().unwrap().version == task.version)
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(
            app.message
                .as_ref()
                .unwrap()
                .text
                .contains("changed in another process")
        );
        assert!(store.task(task.id).unwrap().description.is_empty());
    }

    #[test]
    fn new_actions_use_configured_shortcuts_and_localized_hints() {
        let (_directory, mut store, _) = fixture();
        let config = Config::from_toml("language = 'da'\n[keys]\nhistory = ['ctrl+h']\nreopen = ['ctrl+r']\ndelete_list = ['ctrl+d']\nback = ['ctrl+b']").unwrap();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(work.id, "Done")).unwrap();
        store
            .set_status_on(task.id, task.version, Status::Done, today())
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        assert!(rendered(&mut app, &config, 100, 24).contains("Ctrl+H Historik"));
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let display = rendered(&mut app, &config, 100, 24);
        assert!(display.contains("Alle opgaver > Historik"));
        assert!(display.contains("Ctrl+R"));
        app.open_picker();
        let display = rendered(&mut app, &config, 100, 24);
        assert!(display.contains("[standard]"));
        assert!(display.contains("Ctrl+D"));
        assert!(display.contains(tr(Language::Da, "rename_list")));
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(rendered(&mut app, &config, 100, 24).contains("Flyt alle opgaver til Inbox"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::DeleteListConfirm { .. }));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(app.view, View::History(None));
        assert_eq!(store.task(task.id).unwrap().list_id, work.id);
    }

    #[test]
    fn language_save_preserves_the_entire_editor_and_writes_the_selected_path() {
        let (directory, mut store, _) = fixture();
        let path = directory.path().join("shared.toml");
        std::fs::write(
            &path,
            "# Keep this comment\nlanguage = 'en'\n[keys]\nquit = ['ctrl+q']\n",
        )
        .unwrap();
        let mut config = Config::load(&path, true).unwrap();
        let task = store.create_task(&input(1, "Keep task text")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        app.paste("Unsaved æble\nsecond line");
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        let draft = editor.clone();
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        assert!(matches!(
            app.screen,
            Screen::Language {
                selected: Language::En,
                ..
            }
        ));
        assert!(rendered(&mut app, &config, 90, 24).contains("Choose a language"));
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(config.language, Language::En);
        assert!(matches!(app.screen, Screen::Language { .. }));
        app.apply_language_change(&mut config, &path).unwrap();
        assert_eq!(config.language, Language::Da);
        assert_eq!(Config::load(&path, true).unwrap().language, Language::Da);
        assert_eq!(config.keys_for(Action::Quit), "Ctrl+Q");
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# Keep this comment"));
        assert!(saved.contains("quit = ['ctrl+q']"));
        assert!(!directory.path().join("config.toml").exists());
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields, draft.fields);
        assert_eq!(editor.active, draft.active);
        assert_eq!(editor.initial_text, draft.initial_text);
        assert_eq!(editor.original, draft.original);
        assert_eq!(store.task(task.id).unwrap(), task);
        let screen = rendered(&mut app, &config, 90, 24);
        assert!(screen.contains("Beskrivelse"));
        assert!(screen.contains("Sproget er gemt."));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(&app.screen, Screen::Editor(editor) if !editor.is_dirty()));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
    }

    #[test]
    fn language_cancel_preserves_picker_scroll_and_blocks_background_actions() {
        let (directory, mut store, mut config) = fixture();
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        app.picker.selection = 20;
        app.picker.clamp();
        rendered(&mut app, &config, 90, 14);
        let selection = app.picker.selection;
        let scroll = app.picker.state;
        let original_lists = store.lists().unwrap();
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.paste("Rename this");
        for code in [
            KeyCode::Char('N'),
            KeyCode::Char('R'),
            KeyCode::Delete,
            KeyCode::Char('l'),
        ] {
            app.handle_key(key(code), &mut store, &config);
        }
        rendered(&mut app, &config, 90, 14);
        assert!(app.mouse_targets.is_empty());
        app.handle_mouse(
            mouse(MouseEventKind::ScrollDown, 20, 8),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), 20, 8),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert!(matches!(
            app.screen,
            Screen::Language {
                selected: Language::Da,
                ..
            }
        ));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.apply_language_change(&mut config, &directory.path().join("config.toml"))
            .unwrap();
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(app.picker.selection, selection);
        assert_eq!(app.picker.state, scroll);
        assert_eq!(config.language, Language::En);
        assert_eq!(store.lists().unwrap(), original_lists);
        assert!(!directory.path().join("config.toml").exists());
    }

    #[test]
    fn failed_language_save_keeps_the_previous_language_and_draft_until_cancelled() {
        let (directory, mut store, mut config) = fixture();
        let blocked_parent = directory.path().join("not-a-directory");
        std::fs::write(&blocked_parent, "Preserve this file").unwrap();
        let path = blocked_parent.join("config.toml");
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        app.paste("Keep this draft");
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        let draft = editor.clone();
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let error = app.apply_language_change(&mut config, &path).unwrap_err();
        app.set_error(error, &config);
        assert_eq!(config.language, Language::En);
        assert!(matches!(
            app.screen,
            Screen::Language {
                selected: Language::Da,
                ..
            }
        ));
        assert!(rendered(&mut app, &config, 120, 24).contains("Could not save language"));
        assert_eq!(
            std::fs::read_to_string(&blocked_parent).unwrap(),
            "Preserve this file"
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields, draft.fields);
        assert_eq!(editor.original, draft.original);
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn language_picker_uses_configured_controls_and_preserves_nested_screens() {
        let (directory, mut store, _) = fixture();
        let mut config = Config::from_toml("[keys]\nlanguage = ['f6']\nup = ['ctrl+k']\ndown = ['ctrl+j']\napply = ['ctrl+enter']\nback = ['ctrl+b']").unwrap();
        let path = directory.path().join("config.toml");
        let mut app = App::new(&store, today()).unwrap();
        let control = |code| KeyEvent::new(code, KeyModifiers::CONTROL);
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        for screen in [
            Screen::Filter(TextBuffer::new("l:Inbox")),
            Screen::ListName {
                id: None,
                buffer: TextBuffer::new("New list draft"),
            },
            Screen::Help {
                previous: Box::new(Screen::ListPicker),
            },
        ] {
            let expected = format!("{screen:?}");
            app.screen = screen;
            app.handle_key(key(KeyCode::F(6)), &mut store, &config);
            app.handle_key(key(KeyCode::Down), &mut store, &config);
            assert!(matches!(
                app.screen,
                Screen::Language {
                    selected: Language::En,
                    ..
                }
            ));
            app.handle_key(control(KeyCode::Char('j')), &mut store, &config);
            app.handle_key(control(KeyCode::Char('k')), &mut store, &config);
            app.handle_key(control(KeyCode::Char('j')), &mut store, &config);
            app.handle_key(key(KeyCode::Enter), &mut store, &config);
            assert!(app.pending_language.is_none());
            app.handle_key(control(KeyCode::Enter), &mut store, &config);
            app.apply_language_change(&mut config, &path).unwrap();
            assert_eq!(format!("{:?}", app.screen), expected);
            assert_eq!(config.language, Language::Da);
            app.handle_key(key(KeyCode::F(6)), &mut store, &config);
            assert!(matches!(
                app.screen,
                Screen::Language {
                    selected: Language::Da,
                    ..
                }
            ));
            app.handle_key(control(KeyCode::Char('b')), &mut store, &config);
            assert_eq!(format!("{:?}", app.screen), expected);
            config.language = Language::En;
        }
        assert_eq!(Config::load(&path, true).unwrap().language, Language::Da);
        assert!(store.tasks().unwrap().is_empty());
        assert_eq!(store.lists().unwrap().len(), 1);
    }

    #[test]
    fn language_changes_leave_clean_editors_clean_and_do_not_open_above_confirmations() {
        let (directory, mut store, mut config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let work = store.create_list("Work").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.apply_language_change(&mut config, &directory.path().join("config.toml"))
            .unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        app.open_selection(&store).unwrap();
        app.paste("Unsaved");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        assert!(matches!(app.screen, Screen::ConfirmDiscard { .. }));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        assert!(matches!(app.screen, Screen::CopyText { .. }));
        app.screen = Screen::Navigation;
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        assert!(matches!(app.screen, Screen::DeleteListConfirm { .. }));
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn due_presets_change_only_due_and_keep_selected_task_for_open_and_history_rows() {
        let (_directory, mut store, config) = fixture();
        let monday = parse_date("2026-11-09").unwrap();
        let work = store.create_list("Work").unwrap();
        let mut original_input = input(work.id, "Preserve this title #tag");
        original_input.description = "First line\nSecond line æble".into();
        let task = store.create_task(&original_input).unwrap();
        store.create_task(&input(1, "Other task")).unwrap();
        let mut app = App::new(&store, monday).unwrap();
        for status in [Status::Open, Status::Done, Status::Cancelled] {
            let current = store.task(task.id).unwrap();
            store
                .set_status_on(task.id, current.version, status, monday.pred_opt().unwrap())
                .unwrap();
            app.set_view(View::List(work.id), &store).unwrap();
            if status != Status::Open {
                app.open_history(&store).unwrap();
            }
            app.refresh(&store).unwrap();
            assert_eq!(app.selected_task().unwrap().id, task.id);
            for (key_code, due) in [
                (KeyCode::Char('t'), Some(monday)),
                (KeyCode::Char('T'), Some(parse_date("2026-11-10").unwrap())),
                (KeyCode::Char('w'), Some(parse_date("2026-11-16").unwrap())),
                (KeyCode::Char('x'), None),
            ] {
                let mut expected = store.task(task.id).unwrap();
                expected.due = due;
                expected.version += 1;
                app.handle_key(key(key_code), &mut store, &config);
                assert_eq!(store.task(task.id).unwrap(), expected);
                assert_eq!(app.selected_task().unwrap().id, task.id);
                app.handle_key(key(key_code), &mut store, &config);
                assert_eq!(store.task(task.id).unwrap(), expected);
            }
        }
    }

    #[test]
    fn due_preset_filter_departure_clamps_and_stale_noop_does_not_overwrite() {
        let (directory, mut store, config) = fixture();
        let first = store.create_task(&input(1, "First")).unwrap();
        let second = store.create_task(&input(1, "Second")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "due:none".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Char('t')), &mut store, &config);
        assert_eq!(store.task(first.id).unwrap().due, Some(today()));
        assert_eq!(app.visible.len(), 1);
        assert_eq!(app.selected_task().unwrap().id, second.id);
        let mut external_input = input(1, "Changed elsewhere");
        external_input.due = Some(today());
        let updated = external
            .update_task(second.id, second.version, &external_input)
            .unwrap();
        app.handle_key(key(KeyCode::Char('x')), &mut store, &config);
        assert_eq!(store.task(second.id).unwrap(), updated);
        assert!(
            app.message
                .as_ref()
                .unwrap()
                .text
                .contains("changed in another process")
        );
        assert_eq!(app.selected_task().unwrap().version, second.version);
        app.refresh(&store).unwrap();
        assert!(app.selected_task().is_none());
        let before = store.tasks().unwrap();
        app.handle_key(key(KeyCode::Char('t')), &mut store, &config);
        assert_eq!(store.tasks().unwrap(), before);
        let removed = store
            .set_deleted(first.id, store.task(first.id).unwrap().version, true)
            .unwrap();
        app.set_view(View::Trash, &store).unwrap();
        for letter in ['t', 'T', 'w', 'x'] {
            app.handle_key(key(KeyCode::Char(letter)), &mut store, &config);
        }
        assert_eq!(store.task(first.id).unwrap(), removed);
    }

    #[test]
    fn due_field_presets_are_single_undo_edits_and_save_only_when_requested() {
        let (_directory, mut store, config) = fixture();
        let mut value = input(1, "Keep title");
        value.due = Some(parse_date("2026-11-12").unwrap());
        let task = store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        // An existing task opens at Description. Planned date is just above it.
        app.handle_key(
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert_eq!(app.mode(), Mode::DueField);
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.fields[DUE].insert("3");
        editor.fields[DUE].set_cursor(2, false);
        editor.fields[DUE].set_cursor(5, true);
        let old_text = editor.fields[DUE].text.clone();
        let old_cursor = editor.fields[DUE].cursor;
        let old_selection = editor.fields[DUE].selection();
        let title = editor.fields[TITLE].clone();
        let description = editor.fields[DESCRIPTION].clone();
        let list = editor.fields[LIST].clone();
        app.handle_key(key(KeyCode::Char('t')), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields[DUE].text, "2026-11-08");
        assert_eq!(editor.fields[DUE].cursor, 10);
        assert!(editor.fields[DUE].selection().is_none());
        assert_eq!(editor.fields[TITLE], title);
        assert_eq!(editor.fields[DESCRIPTION], description);
        assert_eq!(editor.fields[LIST], list);
        assert_eq!(editor.active, DUE);
        assert_eq!(store.task(task.id).unwrap(), task);
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.fields[DUE].set_cursor(2, false);
        editor.fields[DUE].set_cursor(5, true);
        let unchanged = editor.fields[DUE].clone();
        app.handle_key(key(KeyCode::Char('t')), &mut store, &config);
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE] == unchanged));
        let copied = record_clipboard(&mut app, false);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(*copied.lock().unwrap(), vec!["26-".to_owned()]);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.fields[DUE].text, old_text);
        assert_eq!(editor.fields[DUE].cursor, old_cursor);
        assert_eq!(editor.fields[DUE].selection(), old_selection);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "2026-11-12")
        );
        for _ in 0..2 {
            app.handle_key(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
                &mut store,
                &config,
            );
        }
        app.handle_key(key(KeyCode::Char('x')), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text.is_empty())
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "2026-11-08")
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.task(task.id).unwrap().due, Some(today()));
    }

    #[test]
    fn due_preset_letters_remain_text_elsewhere_and_hints_use_configured_localized_keys() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.new_task();
        for index in [0, 1] {
            let Screen::Editor(editor) = &mut app.screen else {
                panic!()
            };
            editor.active = index;
            let original = editor.fields[index].text.clone();
            for letter in ['t', 'T', 'w', 'x'] {
                app.handle_key(key(KeyCode::Char(letter)), &mut store, &config);
            }
            assert!(
                matches!(&app.screen, Screen::Editor(editor) if editor.fields[index].text == format!("{original}tTwx"))
            );
        }
        for screen in [
            Screen::Filter(TextBuffer::default()),
            Screen::ListName {
                id: None,
                buffer: TextBuffer::default(),
            },
        ] {
            app.screen = screen;
            for letter in ['t', 'T', 'w', 'x'] {
                app.handle_key(key(KeyCode::Char(letter)), &mut store, &config);
            }
            assert!(
                matches!(&app.screen, Screen::Filter(buffer) | Screen::ListName { buffer, .. } if buffer.text == "tTwx")
            );
        }
        let config = Config::from_toml("language = 'da'\n[keys]\ndue_today = ['ctrl+t']\ndue_tomorrow = ['ctrl+u']\ndue_next_week = ['ctrl+w']\nclear_due = ['ctrl+x']").unwrap();
        app.new_task();
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = DUE;
        let display = rendered(&mut app, &config, 130, 24);
        for text in [
            "Ctrl+T",
            "Ctrl+U",
            "Ctrl+W",
            "Ctrl+X",
            "I dag",
            "I morgen",
            tr(Language::Da, "next_monday"),
            tr(Language::Da, "clear_due"),
        ] {
            assert!(display.contains(text), "Missing {text}");
        }
        app.handle_key(key(KeyCode::Char('t')), &mut store, &config);
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "t"));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "2026-11-08")
        );
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        assert_eq!(app.mode(), Mode::Editor);
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.active == DESCRIPTION));
        assert!(!rendered(&mut app, &config, 130, 24).contains(tr(Language::Da, "next_monday")));
        assert!(store.tasks().unwrap().is_empty());
    }

    #[test]
    fn midnight_presets_use_the_new_day_without_mutating_a_replacement_selection() {
        let (_directory, mut store, config) = fixture();
        let open = store.create_task(&input(1, "Open task")).unwrap();
        let finished = store
            .create_task(&input(1, "Finished yesterday at midnight"))
            .unwrap();
        let finished = store
            .set_status_on(finished.id, finished.version, Status::Done, today())
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.select_task_id(Some(finished.id));
        let tomorrow = today().succ_opt().unwrap();
        app.handle_key_on_date(key(KeyCode::Char('t')), &mut store, &config, tomorrow);
        let mut expected = finished;
        expected.due = Some(tomorrow);
        expected.version += 1;
        assert_eq!(store.task(expected.id).unwrap(), expected);
        assert_eq!(store.task(open.id).unwrap(), open);
        assert_eq!(app.today, tomorrow);
        assert_eq!(app.selected_task().unwrap().id, open.id);
        app.open_selection(&store).unwrap();
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = DUE;
        editor.fields[DESCRIPTION].insert("Keep unsaved text");
        let next_day = tomorrow.succ_opt().unwrap();
        app.handle_key_on_date(key(KeyCode::Char('t')), &mut store, &config, next_day);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == next_day.to_string() && editor.fields[DESCRIPTION].text == "Keep unsaved text" && editor.original.as_ref().unwrap().version == open.version)
        );
        assert_eq!(store.task(open.id).unwrap(), open);
    }

    #[test]
    fn all_list_row_labels_follow_scope_renames_and_moves_without_changing_task_text() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let home = store.create_list("Home").unwrap();
        let mut value = input(work.id, "Review");
        value.description = "Original description".into();
        let work_task = store.create_task(&value).unwrap();
        let home_task = store.create_task(&input(home.id, "Review")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let screen = rendered(&mut app, &config, 90, 24);
        assert!(screen.contains("[ ] [Work] Review"));
        assert!(screen.contains("[ ] [Home] Review"));
        let task_rows: Vec<_> = app
            .mouse_targets
            .iter()
            .filter_map(|(rect, target)| matches!(target, MouseTarget::Row(_)).then_some(rect.y))
            .collect();
        assert_eq!(task_rows.len(), 2);
        assert_eq!(task_rows[1], task_rows[0] + 1);
        app.filter = "l:Work".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        assert!(rendered(&mut app, &config, 90, 24).contains("[Work] Review"));
        app.open_copy_text();
        assert!(
            matches!(&app.screen, Screen::CopyText { text, .. } if text == "Review\n\nOriginal description")
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.open_selection(&store).unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "Review")
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(store.task(work_task.id).unwrap(), work_task);
        assert_eq!(store.task(home_task.id).unwrap(), home_task);
        app.filter.clear();
        app.query = Query::default();
        store.rename_list(work.id, "Office\r\nTeam").unwrap();
        app.refresh(&store).unwrap();
        let screen = rendered(&mut app, &config, 90, 24);
        assert!(screen.contains("[Office  Team] Review"));
        assert_eq!(
            app.mouse_targets
                .iter()
                .filter(|(_, target)| matches!(target, MouseTarget::Row(_)))
                .count(),
            2
        );
        value.list_id = home.id;
        let moved = store
            .update_task(work_task.id, work_task.version, &value)
            .unwrap();
        app.refresh(&store).unwrap();
        let screen = rendered(&mut app, &config, 90, 24);
        assert!(!screen.contains("[Office  Team]"));
        assert_eq!(screen.matches("[Home] Review").count(), 2);
        store
            .set_status_on(moved.id, moved.version, Status::Done, today())
            .unwrap();
        store
            .set_status_on(home_task.id, home_task.version, Status::Cancelled, today())
            .unwrap();
        app.refresh(&store).unwrap();
        app.open_history(&store).unwrap();
        app.filter = "l:Home".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(
            rendered(&mut app, &config, 90, 24)
                .matches("[Home] Review")
                .count(),
            2
        );
        app.set_view(View::List(home.id), &store).unwrap();
        assert!(!rendered(&mut app, &config, 90, 24).contains("[Home]"));
        app.open_history(&store).unwrap();
        assert!(!rendered(&mut app, &config, 90, 24).contains("[Home]"));
        let moved = store.task(moved.id).unwrap();
        store.set_deleted(moved.id, moved.version, true).unwrap();
        app.set_view(View::Trash, &store).unwrap();
        let screen = rendered(&mut app, &config, 90, 24);
        assert!(screen.contains("Review"));
        assert!(!screen.contains("[Home]"));
    }

    #[test]
    fn compact_dates_normalize_only_on_field_exit_and_keep_one_undo_step() {
        let (_directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        app.handle_key(
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        let display = rendered(&mut app, &config, 80, 24);
        for format in ["YYYY-MM-DD", "YYYYMMDD", "YYMMDD", "MMDD"] {
            assert!(display.contains(format));
        }
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text.is_empty() && !editor.is_dirty())
        );
        let copied = record_clipboard(&mut app, false);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(copied.lock().unwrap().is_empty());
        for (raw, exit) in [("20261109", 0), (" 261109 ", 1), ("1109", 2)] {
            let Screen::Editor(editor) = &mut app.screen else {
                panic!()
            };
            editor.active = DUE;
            editor.fields[DUE] = TextBuffer::default();
            for character in raw.chars() {
                app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
            }
            assert!(
                matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == raw)
            );
            if exit == 2 {
                rendered(&mut app, &config, 80, 24);
                let (rect, _) = app
                    .mouse_targets
                    .iter()
                    .find(|(_, target)| {
                        matches!(target, MouseTarget::EditorField { index: TITLE, .. })
                    })
                    .copied()
                    .unwrap();
                app.handle_mouse(
                    mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
                    Instant::now(),
                    &mut store,
                    &config,
                )
                .unwrap();
            } else {
                app.handle_key(
                    if exit == 0 {
                        key(KeyCode::Tab)
                    } else {
                        KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)
                    },
                    &mut store,
                    &config,
                );
            }
            let Screen::Editor(editor) = &mut app.screen else {
                panic!()
            };
            assert_eq!(editor.fields[DUE].text, "2026-11-09");
            editor.active = DUE;
            app.handle_key(
                KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
                &mut store,
                &config,
            );
            assert!(
                matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == raw)
            );
            app.handle_key(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
                &mut store,
                &config,
            );
            let Screen::Editor(editor) = &app.screen else {
                panic!()
            };
            let normalized = editor.fields[DUE].clone();
            app.handle_key(key(KeyCode::Tab), &mut store, &config);
            assert!(
                matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE] == normalized)
            );
            assert_eq!(store.task(task.id).unwrap(), task);
        }
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = DUE;
        editor.fields[DUE].replace_all("2026-");
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "2026-" && editor.active == DESCRIPTION)
        );
        assert!(app.message.as_ref().unwrap().is_error);
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn compact_dates_use_the_new_year_for_keyboard_mouse_and_save() {
        let (_directory, mut store, config) = fixture();
        let december = parse_date("2026-12-31").unwrap();
        let january = parse_date("2027-01-01").unwrap();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, december).unwrap();
        app.open_selection(&store).unwrap();
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = DUE;
        editor.fields[DUE].insert("0102");
        app.handle_key_on_date(key(KeyCode::Tab), &mut store, &config, january);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "2027-01-02")
        );
        app.today = december;
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = DUE;
        editor.fields[DUE].replace_all("0103");
        rendered(&mut app, &config, 80, 24);
        let (rect, _) = app
            .mouse_targets
            .iter()
            .find(|(_, target)| matches!(target, MouseTarget::EditorField { index: TITLE, .. }))
            .copied()
            .unwrap();
        app.handle_mouse_on_date(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
            Instant::now(),
            &mut store,
            &config,
            january,
        )
        .unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "2027-01-03")
        );
        app.today = december;
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = DUE;
        editor.fields[DUE].replace_all("0104");
        app.handle_key_on_date(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
            january,
        );
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(
            store.task(task.id).unwrap().due,
            Some(parse_date("2027-01-04").unwrap())
        );
    }

    #[test]
    fn editor_list_picker_changes_only_the_draft_and_supports_cancel_undo_and_save() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        store.create_list("All tasks").unwrap();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        app.paste("Unsaved description");
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        assert_eq!(app.mode(), Mode::ListField);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        let before = editor.clone();
        let copied = record_clipboard(&mut app, false);
        app.paste("Must not type a list");
        for code in [
            KeyCode::Char('x'),
            KeyCode::Delete,
            KeyCode::Backspace,
            KeyCode::Home,
        ] {
            app.handle_key(key(code), &mut store, &config);
        }
        app.handle_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(copied.lock().unwrap().is_empty());
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.fields == before.fields));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        rendered(&mut app, &config, 80, 24);
        assert_eq!(app.mouse_targets.len(), 3);
        assert!(
            app.mouse_targets
                .iter()
                .all(|(_, target)| matches!(target, MouseTarget::EditorListRow(_)))
        );
        // Pasted and typed text goes to the picker filter, never to the draft.
        app.paste("Filter paste");
        for event in [
            key(KeyCode::Char('N')),
            key(KeyCode::Char('R')),
            key(KeyCode::Delete),
            key(KeyCode::F(4)),
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
        ] {
            app.handle_key(event, &mut store, &config);
        }
        assert!(matches!(
            &app.screen,
            Screen::EditorListPicker { picker, .. }
                if picker.filter == "Filter pasteNR" && picker.entries.is_empty()
        ));
        assert!(rendered(&mut app, &config, 80, 24).contains("No matching lists"));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(
            &app.screen,
            Screen::EditorListPicker { picker, .. } if picker.filter.is_empty()
        ));
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields == before.fields && editor.active == LIST)
        );
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.selected_list_id(), Some(work.id));
        assert_eq!(editor.fields[..3], before.fields[..3]);
        assert_eq!(editor.original, before.original);
        assert_eq!(editor.active, LIST);
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(1))
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        let saved = store.task(task.id).unwrap();
        assert_eq!(saved.list_id, work.id);
        assert_eq!(saved.description, "Unsaved description");
        assert_eq!(saved.title, task.title);
        assert_eq!(saved.version, task.version + 1);
    }

    #[test]
    fn editor_list_identity_survives_rename_but_never_retargets_a_deleted_choice() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.active = LIST;
        let clean = editor.fields.clone();
        external.rename_list(1, "Personal").unwrap();
        app.refresh(&store).unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields == clean && !editor.is_dirty())
        );
        assert!(rendered(&mut app, &config, 80, 24).contains("Personal"));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields == clean && !editor.is_dirty())
        );
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let preview = external.preview_list_deletion(work.id).unwrap();
        external.delete_list(&preview).unwrap();
        let replacement = external.create_list("Work").unwrap();
        app.refresh(&store).unwrap();
        assert!(
            rendered(&mut app, &config, 80, 24).contains(tr(config.language, "list_unavailable"))
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(work.id))
        );
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(replacement.id))
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(work.id))
        );
        assert!(
            rendered(&mut app, &config, 80, 24).contains(tr(config.language, "list_unavailable"))
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let preview = external.preview_list_deletion(replacement.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::EditorListPicker { .. }));
        assert!(app.message.as_ref().unwrap().is_error);
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(replacement.id))
        );
    }

    #[test]
    fn editor_list_picker_preserves_scrolled_state_through_help_language_and_refresh() {
        let (directory, mut store, mut config) = fixture();
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.picker.selection = 7;
        app.picker.clamp();
        let navigation_picker = app.picker.state;
        app.open_selection(&store).unwrap();
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = LIST;
        }
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        for _ in 0..22 {
            app.handle_key(key(KeyCode::Down), &mut store, &config);
        }
        rendered(&mut app, &config, 80, 18);
        let picker = app.screen.editor_picker().unwrap();
        let selected = app.lists[picker.selection].id;
        let offset = picker.state.offset();
        assert!(offset > 0);
        assert_eq!(app.picker.state, navigation_picker);
        app.handle_key(key(KeyCode::F(1)), &mut store, &config);
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        external.rename_list(selected, "Renamed selection").unwrap();
        external.move_list(selected, false).unwrap();
        app.refresh_changes(&store, &config, today(), true).unwrap();
        assert_eq!(
            app.lists[app.screen.editor_picker().unwrap().selection].id,
            selected
        );
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.apply_language_change(&mut config, &directory.path().join("config.toml"))
            .unwrap();
        assert!(matches!(app.screen, Screen::Help { .. }));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::EditorListPicker { .. }));
        assert_eq!(
            app.lists[app.screen.editor_picker().unwrap().selection].id,
            selected
        );
        assert_eq!(app.screen.editor_picker().unwrap().state.offset(), offset);
        let display = rendered(&mut app, &config, 80, 18);
        assert!(display.contains("Renamed selection"));
        assert!(display.contains("Vælg en liste"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(1) && !editor.is_dirty())
        );
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn editor_list_mouse_opens_and_chooses_only_visible_popup_rows() {
        let (_directory, mut store, config) = fixture();
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = DUE;
            editor.fields[DUE].insert("1109");
        }
        rendered(&mut app, &config, 80, 24);
        let (field, _) = app
            .mouse_targets
            .iter()
            .find(|(_, target)| matches!(target, MouseTarget::EditorField { index: LIST, .. }))
            .copied()
            .unwrap();
        let now = Instant::now();
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), field.x, field.y),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert!(
            matches!(&app.screen, Screen::EditorListPicker { editor, .. } if editor.active == LIST && editor.fields[DUE].text == "2026-11-09")
        );
        rendered(&mut app, &config, 80, 18);
        let inner = app.screen.editor_picker().unwrap().area.unwrap();
        rendered(&mut app, &config, 20, 8);
        assert!(app.screen.editor_picker().unwrap().area.is_none());
        app.handle_mouse(
            mouse(MouseEventKind::ScrollDown, inner.x, inner.y),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.screen.editor_picker().unwrap().selection, 0);
        rendered(&mut app, &config, 80, 18);
        app.handle_mouse(
            mouse(MouseEventKind::ScrollDown, 0, 0),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.screen.editor_picker().unwrap().selection, 0);
        for _ in 0..20 {
            app.handle_mouse(
                mouse(MouseEventKind::ScrollDown, inner.x, inner.y),
                now,
                &mut store,
                &config,
            )
            .unwrap();
        }
        rendered(&mut app, &config, 60, 24);
        let (rect, MouseTarget::EditorListRow(index)) = app.mouse_targets[0] else {
            panic!()
        };
        let expected = app.lists[index].id;
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
            now,
            &mut store,
            &config,
        )
        .unwrap();
        assert!(matches!(app.screen, Screen::EditorListPicker { .. }));
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
            now + Duration::from_millis(100),
            &mut store,
            &config,
        )
        .unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(expected) && editor.active == LIST)
        );
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn editor_list_picker_uses_configured_actions_and_stale_task_saves_still_fail() {
        let (directory, mut store, _) = fixture();
        let config =
            Config::from_toml("[keys]\nopen = ['ctrl+o']\nlists = ['ctrl+l']\nback = ['ctrl+b']")
                .unwrap();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(work.id, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = LIST;
        }
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Editor(_)));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::EditorListPicker { .. }));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        let display = rendered(&mut app, &config, 100, 24);
        assert!(display.contains("Ctrl+O / Ctrl+L"));
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let preview = external.preview_list_deletion(work.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.refresh(&store).unwrap();
        app.handle_key(
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(1) && editor.original.as_ref().unwrap().version == task.version)
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(
            app.message
                .as_ref()
                .unwrap()
                .text
                .contains("changed in another process")
        );
        assert_eq!(store.task(task.id).unwrap().version, task.version + 1);
    }

    #[test]
    fn returning_home_keeps_tomorrow_heading_in_a_long_list() {
        let (_directory, mut store, mut config) = fixture();
        for index in 0..30 {
            let mut value = input(1, &format!("Tomorrow task {index:02}"));
            value.due = Some(today().succ_opt().unwrap());
            store.create_task(&value).unwrap();
        }
        for language in [Language::En, Language::Da] {
            config.language = language;
            let mut app = App::new(&store, today()).unwrap();
            for height in [12, 10, 24] {
                app.handle_key(key(KeyCode::End), &mut store, &config);
                rendered(&mut app, &config, 100, height);
                app.handle_key(key(KeyCode::Home), &mut store, &config);
                let screen = rendered(&mut app, &config, 100, height);
                let heading = format!(
                    "{} (30)",
                    ordinary_group_label(&app.visible[0], today(), language)
                );
                assert!(screen.contains(&heading), "{screen}");
                assert!(screen.contains("> [ ] [Inbox] Tomorrow task 00"));
                assert_eq!(screen.matches(&heading).count(), 1);
                assert_eq!(app.list_state.offset(), 0);
                assert_eq!(rendered(&mut app, &config, 100, height), screen);
            }
        }
    }

    #[test]
    fn scrolled_group_headings_match_visible_tasks_and_mouse_targets() {
        for view in [
            View::Planned,
            View::List(1),
            View::History(None),
            View::History(Some(1)),
            View::Trash,
        ] {
            let (_directory, mut store, mut config) = fixture();
            for index in 0..18 {
                let mut value = input(1, &format!("Task {index:02}"));
                value.due = Some(today() + chrono::Duration::days(1 + index / 6));
                let task = store.create_task(&value).unwrap();
                if matches!(view, View::History(_)) {
                    store
                        .set_status_on(
                            task.id,
                            task.version,
                            Status::Done,
                            today() - chrono::Duration::days(1 + index / 6),
                        )
                        .unwrap();
                } else if view == View::Trash {
                    store.set_deleted(task.id, task.version, true).unwrap();
                }
            }
            let mut app = App::new(&store, today()).unwrap();
            app.set_view(view, &store).unwrap();
            for language in [Language::En, Language::Da] {
                config.language = language;
                for height in [8, 2, 1, 0, 6] {
                    for selected in [0, 5, 6, 11, 12, 17, 0, 17, 6] {
                        app.selection = selected;
                        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
                        let mut previous = None;
                        for _ in 0..2 {
                            app.mouse_targets.clear();
                            terminal
                                .draw(|frame| app.draw_navigation(frame, frame.area(), &config))
                                .unwrap();
                            let buffer = terminal.backend().buffer();
                            let row_text = |y| {
                                (0..100)
                                    .map(|x| buffer[(x, y)].symbol())
                                    .collect::<String>()
                            };
                            if height == 0 {
                                assert!(app.mouse_targets.is_empty());
                                continue;
                            }
                            assert_eq!(app.page_rows, app.mouse_targets.len());
                            let selected_row = app
                                .mouse_targets
                                .iter()
                                .find(|(_, target)| {
                                    matches!(target, MouseTarget::Row(index) if *index == selected)
                                })
                                .expect("selected task must stay visible")
                                .0;
                            assert!(row_text(selected_row.y).starts_with("> "));
                            for (rect, target) in &app.mouse_targets {
                                let MouseTarget::Row(index) = target else {
                                    panic!("unexpected mouse target");
                                };
                                assert!(row_text(rect.y).contains(&app.visible[*index].title));
                            }
                            if height > 1 && view != View::Trash {
                                let (rect, MouseTarget::Row(index)) = app.mouse_targets[0] else {
                                    panic!("missing first visible task");
                                };
                                assert_eq!(rect.y, 1);
                                let first = &app.visible[index];
                                let label = if matches!(view, View::History(_)) {
                                    history_group_label(first.status_changed_on, today(), language)
                                } else {
                                    ordinary_group_label(first, today(), language)
                                };
                                let date = if matches!(view, View::History(_)) {
                                    first.status_changed_on
                                } else {
                                    first.due
                                }
                                .unwrap();
                                let suffix = if (date - today()).num_days().abs() > 1 {
                                    format!(" · {}", calendar::distance(date, today(), language))
                                } else {
                                    String::new()
                                };
                                assert_eq!(row_text(0).trim(), format!("{label} (6){suffix}"));
                                assert_eq!(buffer[(2, 0)].fg, Color::Yellow);
                                assert!(!buffer[(2, 0)].modifier.contains(Modifier::BOLD));
                                assert!(app.mouse_targets.iter().all(|(rect, _)| rect.y != 0));
                            } else {
                                assert!(row_text(0).contains("Task "));
                            }
                            let current = (buffer.clone(), app.list_state.offset());
                            if let Some(previous) = &previous {
                                assert_eq!(&current, previous, "repeated frame must stay stable");
                            }
                            previous = Some(current);
                        }
                        if height > 1 && view != View::Trash {
                            app.handle_mouse(
                                mouse(MouseEventKind::Down(MouseButton::Left), 2, 0),
                                Instant::now(),
                                &mut store,
                                &config,
                            )
                            .unwrap();
                            assert_eq!(app.selection, selected);
                            let (rect, MouseTarget::Row(index)) = app.mouse_targets[0] else {
                                panic!();
                            };
                            app.handle_mouse(
                                mouse(MouseEventKind::Down(MouseButton::Left), 2, rect.y),
                                Instant::now(),
                                &mut store,
                                &config,
                            )
                            .unwrap();
                            assert_eq!(app.selection, index);
                            app.last_click = None;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn dated_navigation_headings_split_future_days_and_keep_scroll_hits_aligned() {
        let (_directory, mut store, config) = fixture();
        for (index, days) in [0, 1, 2, 2, 3, 30].into_iter().enumerate() {
            let mut value = input(1, &format!("Scheduled {index}"));
            value.due = Some(today() + chrono::Duration::days(days));
            store.create_task(&value).unwrap();
        }
        let done = store.create_task(&input(1, "Finished")).unwrap();
        store
            .set_status_on(done.id, done.version, Status::Done, today())
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let buffer = terminal.backend().buffer();
        // Headings are yellow text, black on yellow for Today, or green for Done today.
        let headings: Vec<_> = (0..30)
            .filter(|row| {
                let cell = &buffer[(2, *row)];
                cell.fg == Color::Yellow || cell.bg == Color::Yellow || cell.fg == Color::Green
            })
            .map(|row| {
                (0..100)
                    .map(|column| buffer[(column, row)].symbol())
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .collect();
        let mut expected = vec![
            format!("Today - {} (1)", date_label(today(), Language::En)),
            format!(
                "Tomorrow - {} (1)",
                date_label(today().succ_opt().unwrap(), Language::En)
            ),
        ];
        for (days, count) in [(2, 2), (3, 1), (30, 1)] {
            expected.push(format!(
                "{} ({count}) · in {days} days",
                date_label(today() + chrono::Duration::days(days), Language::En)
            ));
        }
        expected.push(format!(
            "Done today - {} (1)",
            date_label(today(), Language::En)
        ));
        assert_eq!(headings, expected);
        app.selection = app.visible.len() - 1;
        rendered(&mut app, &config, 100, 10);
        assert!(app.list_state.offset() > 0);
        let (rect, MouseTarget::Row(index)) = app.mouse_targets[0] else {
            panic!()
        };
        let expected_id = app.visible[index].id;
        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.selected_task().unwrap().id, expected_id);
    }

    #[test]
    fn keyboard_steps_and_jumps_follow_filtered_task_rows_without_writing() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        for category in ["open", "history", "trash"] {
            for index in 0..8 {
                let prefix = if index % 4 == 3 { "Skip" } else { "Keep" };
                let mut value = input(work.id, &format!("{prefix} {category} {index}"));
                value.due = Some(today() + chrono::Duration::days(index % 3 - 1));
                let task = store.create_task(&value).unwrap();
                if category == "history" {
                    store
                        .set_status_on(
                            task.id,
                            task.version,
                            Status::Done,
                            today() - chrono::Duration::days(index % 3 + 1),
                        )
                        .unwrap();
                } else if category == "trash" {
                    store.set_deleted(task.id, task.version, true).unwrap();
                }
            }
        }
        store.create_task(&input(1, "Keep another list")).unwrap();
        let baseline = store.tasks().unwrap();
        let mut readonly =
            Store::open_for_mcp(&directory.path().join("tasks.db"), None, true).unwrap();
        let mut app = App::new(&readonly, today()).unwrap();
        for view in [
            View::Planned,
            View::List(work.id),
            View::Trash,
            View::History(None),
            View::History(Some(work.id)),
        ] {
            match view {
                View::History(scope) => {
                    app.set_view(scope.map_or(View::Planned, View::List), &readonly)
                        .unwrap();
                    app.open_history(&readonly).unwrap();
                }
                _ => app.set_view(view, &readonly).unwrap(),
            }
            app.filter = "keep".into();
            app.query = Query::parse(&app.filter).unwrap();
            app.refresh(&readonly).unwrap();
            app.selection = 0;
            let ids = app.visible.iter().map(|task| task.id).collect::<Vec<_>>();
            assert!(ids.len() >= 6);
            let last = ids.len() - 1;
            // All tasks and the Work list show `Keep open 0` and `Keep open 6` under
            // Earlier. First skips them. History and Trash have no Earlier heading.
            let start: usize = if matches!(view, View::Planned | View::List(_)) {
                2
            } else {
                0
            };
            for (code, expected) in [
                (KeyCode::Up, 0),
                (KeyCode::Down, 1),
                (KeyCode::Left, start),
                (KeyCode::Up, start.saturating_sub(1)),
                (KeyCode::Char('k'), start.saturating_sub(2)),
                (KeyCode::Char('k'), 0),
                (KeyCode::Char('G'), last),
                (KeyCode::Char('j'), last),
                (KeyCode::Down, last),
                (KeyCode::End, last),
                (KeyCode::Char('g'), start),
                (KeyCode::Char('G'), last),
                (KeyCode::Home, start),
                (KeyCode::Right, last),
                (KeyCode::Left, start),
            ] {
                app.handle_key(key(code), &mut readonly, &config);
                assert_eq!(
                    app.selected_task().unwrap().id,
                    ids[expected],
                    "{view:?} {code:?}"
                );
                rendered(&mut app, &config, 90, 10);
                assert!(app.mouse_targets.iter().any(
                    |(_, target)| matches!(target, MouseTarget::Row(index) if *index == expected)
                ));
                if expected == 0 {
                    assert!(app.list_state.offset() <= 1);
                } else if expected == last {
                    assert!(app.list_state.offset() > 0);
                }
            }
            app.selection = 0;
            app.handle_mouse(
                mouse(MouseEventKind::ScrollUp, 0, 4),
                Instant::now(),
                &mut readonly,
                &config,
            )
            .unwrap();
            assert_eq!(app.selection, 0);
            app.handle_key(key(KeyCode::End), &mut readonly, &config);
            app.handle_mouse(
                mouse(MouseEventKind::ScrollDown, 0, 4),
                Instant::now(),
                &mut readonly,
                &config,
            )
            .unwrap();
            assert_eq!(app.selection, ids.len() - 1);
        }
        app.set_view(View::Planned, &readonly).unwrap();
        for (filter, count) in [("No matching task", 0), ("\"Keep open 0\"", 1)] {
            app.filter = filter.into();
            app.query = Query::parse(filter).unwrap();
            app.refresh(&readonly).unwrap();
            for code in [
                KeyCode::Up,
                KeyCode::Down,
                KeyCode::Home,
                KeyCode::End,
                KeyCode::Char('g'),
                KeyCode::Char('G'),
            ] {
                app.handle_key(key(code), &mut readonly, &config);
                assert_eq!(app.selection, 0);
                assert_eq!(app.visible.len(), count);
            }
            rendered(&mut app, &config, 90, 10);
            assert_eq!(app.list_state.selected().is_some(), count == 1);
        }
        assert_eq!(readonly.tasks().unwrap(), baseline);
        app.filter = "Keep open".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&readonly).unwrap();
        app.handle_key(key(KeyCode::End), &mut readonly, &config);
        let removed = app.selected_task().unwrap().clone();
        let count = app.visible.len();
        store
            .set_deleted(removed.id, removed.version, true)
            .unwrap();
        let changed = store.tasks().unwrap();
        app.refresh(&readonly).unwrap();
        assert_eq!(app.visible.len(), count - 1);
        assert_eq!(app.selection, count - 2);
        assert_eq!(readonly.tasks().unwrap(), changed);
    }

    #[test]
    fn default_selection_starts_after_earlier() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let later = store.create_list("Later").unwrap();
        let day = |offset: i64| Some(today() + chrono::Duration::days(offset));
        let mut ids = std::collections::HashMap::new();
        for (list_id, title, due) in [
            (work.id, "Work earlier", day(-2)),
            (1, "Old report", day(-1)),
            (1, "Pay rent", day(0)),
            (1, "Call the bank", day(1)),
            (1, "Pick up parcel", day(2)),
            (work.id, "Work soon", day(3)),
            (1, "Someday", None),
        ] {
            let mut value = input(list_id, title);
            value.due = due;
            ids.insert(title, store.create_task(&value).unwrap().id);
        }
        let title = |app: &App| {
            app.selected_task()
                .map_or_else(String::new, |task| task.title.clone())
        };
        let select = |app: &mut App, wanted: &str| {
            app.selection = app
                .visible
                .iter()
                .position(|task| task.title == wanted)
                .unwrap();
        };

        let mut app = App::new(&store, today()).unwrap();
        assert_eq!(title(&app), "Pay rent", "startup");
        app.set_view(View::List(work.id), &store).unwrap();
        assert_eq!(title(&app), "Work soon", "opening a list");
        app.set_view(View::Planned, &store).unwrap();
        // A refresh keeps the row position of a selected task that left the results.
        select(&mut app, "Pick up parcel");
        let gone = store.task(ids["Pick up parcel"]).unwrap();
        store.set_deleted(gone.id, gone.version, true).unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(title(&app), "Work soon", "a refresh keeps the row position");

        // Each edit of the filter and Enter select the start row of the matches.
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        for letter in "work".chars() {
            app.handle_key(key(KeyCode::Char(letter)), &mut store, &config);
            assert_eq!(title(&app), "Work soon", "typing {letter}");
        }
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.filter, "work");
        assert_eq!(title(&app), "Work soon", "Enter");
        // Clearing a filter keeps a visible selected task.
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Work earlier");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(app.filter.is_empty());
        assert_eq!(title(&app), "Work earlier", "clearing keeps the task");
        // Clearing a filter without a selected task selects the start row.
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("nothing matches");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(app.visible.is_empty());
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(title(&app), "Pay rent", "clearing an empty result");
        // Enter without an edit selects the start row too.
        select(&mut app, "Someday");
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(title(&app), "Pay rent", "Enter without an edit");
        // Clearing a filter after its selected task is gone selects the start row.
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("work");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(title(&app), "Work soon");
        let gone = store.task(ids["Work soon"]).unwrap();
        store.set_deleted(gone.id, gone.version, true).unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(app.filter.is_empty());
        assert_eq!(title(&app), "Pay rent", "clearing after the task is gone");

        // Returning to All tasks selects its saved task while it is visible.
        select(&mut app, "Someday");
        app.set_view(View::List(work.id), &store).unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert_eq!(title(&app), "Someday", "a saved task stays selected");
        // A saved task that left the results no longer keeps its row position.
        select(&mut app, "Call the bank");
        app.set_view(View::List(work.id), &store).unwrap();
        let gone = store.task(ids["Call the bank"]).unwrap();
        store.set_deleted(gone.id, gone.version, true).unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert_eq!(title(&app), "Pay rent", "a saved task that is gone");

        // An empty view that receives tasks selects its start row.
        select(&mut app, "Work earlier");
        app.set_view(View::List(later.id), &store).unwrap();
        assert!(app.visible.is_empty());
        // The tasks arrive while the filter input is open, and the typed `old` selects
        // `Later old`. Esc restores no task, because none was selected when the input
        // opened, so it selects the start row.
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        for (title, due) in [("Later old", day(-1)), ("Later today", day(0))] {
            let mut value = input(later.id, title);
            value.due = due;
            store.create_task(&value).unwrap();
        }
        app.refresh(&store).unwrap();
        app.paste("old");
        assert_eq!(title(&app), "Later old");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(
            title(&app),
            "Later today",
            "tasks arriving in an empty view"
        );
        // A refresh keeps a selected task.
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        app.refresh(&store).unwrap();
        assert_eq!(title(&app), "Later old", "a refresh keeps the task");

        // When the current list is deleted, All tasks returns. Its saved task, Work
        // earlier in row 0, is gone, so the start row is selected, not row 0.
        let saved = store.task(ids["Work earlier"]).unwrap();
        store.set_deleted(saved.id, saved.version, true).unwrap();
        let preview = store.preview_list_deletion(later.id).unwrap();
        store.delete_list(&preview).unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(app.view, View::Planned);
        assert!(app.selection > 0);
        assert_eq!(app.selection, app.first_row_from_today());
        assert_eq!(app.selected_task().unwrap().due, day(0));

        // Enter that finds the current list deleted keeps the saved task of All tasks.
        select(&mut app, "Someday");
        app.set_view(View::List(work.id), &store).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        let preview = store.preview_list_deletion(work.id).unwrap();
        store.delete_list(&preview).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert_eq!(title(&app), "Someday", "Enter after the list is deleted");
    }

    #[test]
    fn first_skips_tasks_under_earlier_and_down_stops_on_the_last_row() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        // Marking a task done stamps the real date, so the held-row check needs it as today.
        let today = Local::now().date_naive();
        let day = |offset: i64| Some(today + chrono::Duration::days(offset));
        for (list_id, title, due) in [
            (1, "Two days ago", day(-2)),
            (1, "Yesterday", day(-1)),
            (1, "Pay rent", day(0)),
            (1, "Call the bank", day(1)),
            (1, "Someday", None),
            (work.id, "Work earlier", day(-3)),
            (work.id, "Work later", day(-1)),
            (work.id, "Work sometime", None),
        ] {
            let mut value = input(list_id, title);
            value.due = due;
            store.create_task(&value).unwrap();
        }
        let mut app = App::new(&store, today).unwrap();
        let title = |app: &App| app.selected_task().unwrap().title.clone();
        let titles = app
            .visible
            .iter()
            .map(|task| task.title.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            titles,
            [
                "Work earlier",
                "Two days ago",
                "Yesterday",
                "Work later",
                "Pay rent",
                "Call the bank",
                "Someday",
                "Work sometime",
            ]
        );
        assert_eq!(title(&app), "Pay rent", "startup selects the start row");
        for code in [KeyCode::Left, KeyCode::Home, KeyCode::Char('g')] {
            app.selection = 1;
            app.handle_key(key(code), &mut store, &config);
            assert_eq!(title(&app), "Pay rent", "{code:?}");
        }
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Work later", "Up still reaches Earlier");
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(title(&app), "Work sometime");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work sometime", "Down stops on the last row");
        app.selection = 0;
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Work earlier", "Up stops on the first row");
        app.handle_key(key(KeyCode::Char('j')), &mut store, &config);
        assert_eq!(title(&app), "Two days ago");
        let first = help_lines(&config, HelpOrigin::Tasks)
            .iter()
            .map(|line| line.to_string())
            .find(|line| line.ends_with(" Select first item, skipping Earlier"))
            .unwrap();
        assert!(first.starts_with("Home / g / "), "{first}");

        // With nothing planned today, the first row after Earlier starts the view.
        app.set_view(View::List(work.id), &store).unwrap();
        assert_eq!(title(&app), "Work sometime");
        app.selection = 0;
        app.handle_key(key(KeyCode::Home), &mut store, &config);
        assert_eq!(title(&app), "Work sometime");
        // The start row is also the last row, and Down keeps it.
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work sometime");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Work later");

        // When every row is under Earlier, the first row starts the view.
        app.set_view(View::Planned, &store).unwrap();
        app.filter = "due:overdue".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(app.visible.len(), 4);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work later", "Down stops on the last row");
        app.handle_key(key(KeyCode::Char('g')), &mut store, &config);
        assert_eq!(title(&app), "Work earlier");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Work earlier", "Up stops on the first row");

        // A held row keeps the heading it showed, so a just-closed Earlier task is skipped.
        app.filter.clear();
        app.query = Query::parse("").unwrap();
        app.refresh(&store).unwrap();
        app.selection = 3;
        assert_eq!(title(&app), "Work later");
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        if Local::now().date_naive() != today {
            // Midnight passed, so the done task left Done today and is no longer held.
            return;
        }
        let held = app
            .visible
            .iter()
            .position(|task| task.title == "Work later")
            .unwrap();
        assert_eq!(held, 3);
        assert_eq!(app.visible[held].status, Status::Done);
        assert!(app.is_held(app.visible[held].id));
        app.handle_key(key(KeyCode::Left), &mut store, &config);
        assert_eq!(title(&app), "Pay rent");

        // With closed tasks shown, a status group after Earlier holds the start row.
        app.set_view(View::List(work.id), &store).unwrap();
        app.filter = "s:all due:overdue".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        let titles = app
            .visible
            .iter()
            .map(|task| task.title.as_str())
            .collect::<Vec<_>>();
        assert_eq!(titles, ["Work earlier", "Work later"]);
        app.handle_key(key(KeyCode::Char('g')), &mut store, &config);
        assert_eq!(title(&app), "Work later");

        // History and Trash have no Earlier heading and start at the first row.
        app.set_view(View::Planned, &store).unwrap();
        app.open_history(&store).unwrap();
        assert_eq!(app.visible.len(), 1);
        app.handle_key(key(KeyCode::Left), &mut store, &config);
        assert_eq!(app.selection, 0);
        app.set_view(View::Planned, &store).unwrap();
        for task in store.tasks().unwrap() {
            if task.due.is_some_and(|due| due < today) || task.title == "Call the bank" {
                store.set_deleted(task.id, task.version, true).unwrap();
            }
        }
        app.set_view(View::Trash, &store).unwrap();
        assert_eq!(app.visible.len(), 5);
        // The rule of All tasks would skip the first row here, so this checks the view.
        assert!(app.visible[0].due.is_some_and(|due| due < today));
        assert!(app.visible.iter().any(|task| task.title == "Call the bank"));
        app.selection = 2;
        app.handle_key(key(KeyCode::Home), &mut store, &config);
        assert_eq!(app.selection, 0);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(app.selection, 4);
    }

    #[test]
    fn last_skips_done_and_cancelled_tasks_and_up_stops_on_the_first_row() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        // Marking a task done stamps the real date, so the held-row check needs it as today.
        let today = Local::now().date_naive();
        let day = |offset: i64| Some(today + chrono::Duration::days(offset));
        // Fixed closing times keep the order within Done today: the latest first.
        let closed_at = Utc::now() - chrono::Duration::minutes(1);
        for (seconds, (list_id, title, due, status)) in [
            (1, "Old report", day(-1), Status::Open),
            (1, "Pay rent", day(0), Status::Open),
            (1, "Call the bank", day(1), Status::Open),
            (1, "Filed taxes", day(0), Status::Done),
            (1, "Skipped gym", day(0), Status::Cancelled),
            (work.id, "Work today", day(0), Status::Open),
            (work.id, "Work done", day(0), Status::Done),
        ]
        .into_iter()
        .enumerate()
        {
            let mut value = input(list_id, title);
            value.due = due;
            let task = store.create_task(&value).unwrap();
            if status != Status::Open {
                let at = closed_at + chrono::Duration::seconds(seconds as i64);
                store
                    .set_status_at(task.id, task.version, status, today, at)
                    .unwrap();
            }
        }
        let mut app = App::new(&store, today).unwrap();
        let title = |app: &App| app.selected_task().unwrap().title.clone();
        let titles = |app: &App| {
            app.visible
                .iter()
                .map(|task| task.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            titles(&app),
            [
                "Old report",
                "Pay rent",
                "Work today",
                "Call the bank",
                "Work done",
                "Filed taxes",
                "Skipped gym",
            ]
        );
        for code in [KeyCode::Right, KeyCode::End, KeyCode::Char('G')] {
            app.selection = 0;
            app.handle_key(key(code), &mut store, &config);
            assert_eq!(title(&app), "Call the bank", "{code:?}");
        }
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work done", "Down still reaches Done today");
        app.selection = 0;
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Old report", "Up stops on the first row");
        app.selection = 6;
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Skipped gym", "Down stops on the last row");
        app.handle_key(key(KeyCode::Char('k')), &mut store, &config);
        assert_eq!(title(&app), "Filed taxes");
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        assert_eq!(title(&app), "Call the bank");
        let last = help_lines(&config, HelpOrigin::Tasks)
            .iter()
            .map(|line| line.to_string())
            .find(|line| line.ends_with(" Select last item, skipping done and cancelled"))
            .unwrap();
        assert!(last.starts_with("End / G / "), "{last}");

        // A held row is a closed task, so Last skips it although it shows under Tomorrow.
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        if Local::now().date_naive() != today {
            // Midnight passed, so the done task left Done today and is no longer held.
            return;
        }
        assert_eq!(app.visible[3].title, "Call the bank");
        assert_eq!(app.visible[3].status, Status::Done);
        assert!(app.is_held(app.visible[3].id));
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(title(&app), "Work today");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Call the bank", "Down reaches the held row");

        // The only open task of the Work list is first, and Up keeps it.
        app.set_view(View::List(work.id), &store).unwrap();
        assert_eq!(titles(&app), ["Work today", "Work done"]);
        assert_eq!(title(&app), "Work today");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Work today");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work done");
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        assert_eq!(title(&app), "Work today");

        // Without an open task, Last selects the last row.
        app.set_view(View::Planned, &store).unwrap();
        app.filter = "s:done".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        assert!(app.visible.iter().all(|task| task.status == Status::Done));
        assert_eq!(app.visible.len(), 3);
        app.selection = 0;
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(app.selection, 0);
        app.handle_key(key(KeyCode::Char('G')), &mut store, &config);
        assert_eq!(app.selection, 2);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(app.selection, 2);

        // History and Trash end at their last row, whatever its status.
        app.filter.clear();
        app.query = Query::parse("").unwrap();
        app.refresh(&store).unwrap();
        app.open_history(&store).unwrap();
        assert_eq!(app.visible.len(), 4);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(app.selection, 3);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(app.selection, 3);
        app.selection = 0;
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(app.selection, 0);
        app.set_view(View::Planned, &store).unwrap();
        for task in store.tasks().unwrap() {
            if ["Pay rent", "Filed taxes"].contains(&task.title.as_str()) {
                store.set_deleted(task.id, task.version, true).unwrap();
            }
        }
        app.set_view(View::Trash, &store).unwrap();
        assert_eq!(titles(&app), ["Pay rent", "Filed taxes"]);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(title(&app), "Filed taxes");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Filed taxes");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Pay rent");
    }

    #[test]
    fn up_and_down_stop_at_the_ends_without_earlier_and_with_only_earlier() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let day = |offset: i64| Some(today() + chrono::Duration::days(offset));
        let closed_at = Utc::now() - chrono::Duration::minutes(1);
        for (seconds, (list_id, title, due, status)) in [
            (1, "Pay rent", day(0), Status::Open),
            (1, "Call the bank", day(1), Status::Open),
            (1, "Filed taxes", day(0), Status::Done),
            (work.id, "Older report", day(-2), Status::Open),
            (work.id, "Old report", day(-1), Status::Open),
            (work.id, "Work done", day(0), Status::Done),
            (work.id, "Work skipped", day(0), Status::Cancelled),
        ]
        .into_iter()
        .enumerate()
        {
            let mut value = input(list_id, title);
            value.due = due;
            let task = store.create_task(&value).unwrap();
            if status != Status::Open {
                let at = closed_at + chrono::Duration::seconds(seconds as i64);
                store
                    .set_status_at(task.id, task.version, status, today(), at)
                    .unwrap();
            }
        }
        let mut app = App::new(&store, today()).unwrap();
        let title = |app: &App| app.selected_task().unwrap().title.clone();
        let titles = |app: &App| {
            app.visible
                .iter()
                .map(|task| task.title.clone())
                .collect::<Vec<_>>()
        };

        // Without Earlier, the start task is first, and Up keeps it.
        app.set_view(View::List(1), &store).unwrap();
        assert_eq!(titles(&app), ["Pay rent", "Call the bank", "Filed taxes"]);
        assert_eq!(title(&app), "Pay rent");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Pay rent");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Filed taxes");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Filed taxes");
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        assert_eq!(title(&app), "Call the bank");

        // When only tasks under Earlier are open, the start task is the first closed task
        // and the end task is above it. Up and Down still reach every task.
        app.set_view(View::List(work.id), &store).unwrap();
        assert_eq!(
            titles(&app),
            ["Older report", "Old report", "Work done", "Work skipped"]
        );
        app.handle_key(key(KeyCode::Home), &mut store, &config);
        assert_eq!(title(&app), "Work done");
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(title(&app), "Old report");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(title(&app), "Older report", "Up stops on the first task");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work skipped");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Work skipped", "Down stops on the last task");
    }

    #[test]
    fn up_stops_on_the_first_of_six_tasks_under_earlier() {
        let (_directory, mut store, config) = fixture();
        let day = |offset: i64| Some(today() + chrono::Duration::days(offset));
        for (title, due) in [
            ("Earlier 1", day(-6)),
            ("Earlier 2", day(-5)),
            ("Earlier 3", day(-4)),
            ("Earlier 4", day(-3)),
            ("Earlier 5", day(-2)),
            ("Earlier 6", day(-1)),
            ("Pay rent", day(0)),
            ("Someday", None),
        ] {
            let mut value = input(1, title);
            value.due = due;
            store.create_task(&value).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        let title = |app: &App| app.selected_task().unwrap().title.clone();
        assert_eq!(title(&app), "Pay rent");
        for _ in 0..6 {
            app.handle_key(key(KeyCode::Up), &mut store, &config);
        }
        assert_eq!(title(&app), "Earlier 1");
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(
            title(&app),
            "Earlier 1",
            "a seventh Up keeps the first task"
        );
        app.handle_key(key(KeyCode::Left), &mut store, &config);
        assert_eq!(title(&app), "Pay rent");
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        assert_eq!(title(&app), "Someday");
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        assert_eq!(title(&app), "Someday", "Down keeps the last task");
    }

    #[test]
    fn navigation_picker_stops_at_virtual_endpoints_and_cancel_preserves_task_state() {
        let (_directory, mut store, config) = fixture();
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
            store
                .create_task(&input(1, &format!("Keep task {index}")))
                .unwrap();
        }
        let baseline = store.tasks().unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.filter = "keep".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.selection = 22;
        rendered(&mut app, &config, 90, 12);
        let task = app.selected_task().unwrap().id;
        let scroll = app.list_state;
        app.open_picker();
        for (code, identity) in [
            (KeyCode::Up, RowIdentity::AllTasks),
            (KeyCode::End, RowIdentity::Trash),
            (KeyCode::Down, RowIdentity::Trash),
            (KeyCode::Home, RowIdentity::AllTasks),
            (KeyCode::End, RowIdentity::Trash),
            (KeyCode::Home, RowIdentity::AllTasks),
            (KeyCode::Right, RowIdentity::Trash),
            (KeyCode::Left, RowIdentity::AllTasks),
        ] {
            app.handle_key(key(code), &mut store, &config);
            assert_eq!(app.picker_identity(app.picker.selection), Some(identity));
            rendered(&mut app, &config, 90, 12);
            assert!(app.mouse_targets.iter().any(|(_, target)| matches!(target, MouseTarget::PickerRow(index) if *index == app.picker.selection)));
            assert_eq!(app.list_state, scroll);
        }
        let area = app.picker.area.unwrap();
        app.handle_mouse(
            mouse(MouseEventKind::ScrollUp, area.x, area.y),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(app.picker.selection, 0);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        app.handle_mouse(
            mouse(MouseEventKind::ScrollDown, area.x, area.y),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::Trash)
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, task);
        assert_eq!(app.filter, "keep");
        assert_eq!(app.list_state, scroll);
        assert_eq!(store.tasks().unwrap(), baseline);
    }

    #[test]
    fn editor_picker_stops_at_ordinary_rows_and_handles_singleton_and_empty_choices() {
        let (directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = LIST;
        }
        app.open_editor_list_picker(&store).unwrap();
        for code in [KeyCode::Up, KeyCode::Down, KeyCode::Home, KeyCode::End] {
            app.handle_key(key(code), &mut store, &config);
            assert_eq!(app.screen.editor_picker().unwrap().selection, 0);
        }
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let Screen::Editor(editor) = &mut app.screen else {
            panic!()
        };
        editor.fields[DESCRIPTION].insert("Unsaved text");
        let draft = editor.clone();
        app.open_editor_list_picker(&store).unwrap();
        let last = app.lists.len() - 1;
        for (code, expected) in [
            (KeyCode::Up, 0),
            (KeyCode::Down, 1),
            (KeyCode::End, last),
            (KeyCode::Down, last),
            (KeyCode::Home, 0),
            (KeyCode::Right, last),
            (KeyCode::Left, 0),
        ] {
            app.handle_key(key(code), &mut store, &config);
            assert_eq!(app.screen.editor_picker().unwrap().selection, expected);
            rendered(&mut app, &config, 90, 18);
            assert!(app.mouse_targets.iter().any(|(_, target)| matches!(target, MouseTarget::EditorListRow(index) if *index == expected)));
            assert!(
                matches!(&app.screen, Screen::EditorListPicker { editor, .. } if editor.fields == draft.fields && editor.original == draft.original)
            );
        }
        // A `lists` key that is not printable still cancels the picker.
        let lists = Config::from_toml("[keys]\nlists = ['ctrl+l']").unwrap();
        app.handle_key(ctrl('l'), &mut store, &lists);
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.fields == draft.fields));
        assert_eq!(store.task(task.id).unwrap(), task);

        let work = store.create_list("Removed scope").unwrap();
        let scoped_task = store.create_task(&input(work.id, "Scoped task")).unwrap();
        let mut scoped = Store::open_for_mcp(
            &directory.path().join("tasks.db"),
            Some("Removed scope"),
            false,
        )
        .unwrap();
        let mut empty = App::new(&scoped, today()).unwrap();
        empty.open_selection(&scoped).unwrap();
        if let Screen::Editor(editor) = &mut empty.screen {
            editor.active = LIST;
        }
        let preview = store.preview_list_deletion(work.id).unwrap();
        store.delete_list(&preview).unwrap();
        empty.open_editor_list_picker(&scoped).unwrap();
        for code in [KeyCode::Up, KeyCode::Down, KeyCode::Home, KeyCode::End] {
            empty.handle_key(key(code), &mut scoped, &config);
            let picker = empty.screen.editor_picker().unwrap();
            assert_eq!(picker.selection, 0);
            assert!(picker.state.selected().is_none());
        }
        assert!(rendered(&mut empty, &config, 90, 18).contains(tr(config.language, "no_lists")));
        empty.handle_key(key(KeyCode::Esc), &mut scoped, &config);
        assert!(
            matches!(&empty.screen, Screen::Editor(editor) if editor.original.as_ref().unwrap() == &scoped_task && editor.selected_list_id() == Some(work.id))
        );
    }

    #[test]
    fn language_steps_and_jumps_do_not_apply_until_confirmed() {
        let (directory, mut store, mut config) = fixture();
        let task = store.create_task(&input(1, "Original")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_selection(&store).unwrap();
        app.paste("Unsaved description");
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        let draft = editor.clone();
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        for (code, expected) in [
            (KeyCode::Up, Language::En),
            (KeyCode::Down, Language::Da),
            (KeyCode::Down, Language::Da),
            (KeyCode::Up, Language::En),
            (KeyCode::Char('j'), Language::Da),
            (KeyCode::Char('j'), Language::Da),
            (KeyCode::Char('k'), Language::En),
            (KeyCode::Char('k'), Language::En),
            (KeyCode::End, Language::Da),
            (KeyCode::Home, Language::En),
            (KeyCode::Char('G'), Language::Da),
            (KeyCode::Char('g'), Language::En),
            (KeyCode::Right, Language::Da),
            (KeyCode::Left, Language::En),
        ] {
            app.handle_key(key(code), &mut store, &config);
            assert!(
                matches!(&app.screen, Screen::Language { selected, .. } if *selected == expected)
            );
            assert!(app.pending_language.is_none());
            assert_eq!(config.language, Language::En);
        }
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.apply_language_change(&mut config, &directory.path().join("config.toml"))
            .unwrap();
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields == draft.fields && editor.original == draft.original)
        );
        assert!(!directory.path().join("config.toml").exists());
        assert_eq!(store.task(task.id).unwrap(), task);
    }

    #[test]
    fn jumps_respect_configured_keys_and_leave_text_and_scrolling_controls_bounded() {
        let (_directory, mut store, _) = fixture();
        let config =
            Config::from_toml("[keys]\nfirst = ['ctrl+home']\nlast = ['ctrl+end']").unwrap();
        let first = store.create_task(&input(1, "First")).unwrap();
        let last = store.create_task(&input(1, "Last")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, first.id);
        app.handle_key(
            KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(app.selected_task().unwrap().id, last.id);
        app.handle_key(
            KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(app.selected_task().unwrap().id, first.id);
        let unchanged = store.tasks().unwrap();
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(app.selection, 0);
        assert_eq!(store.tasks().unwrap(), unchanged);
        app.open_selection(&store).unwrap();
        app.paste("gG\nsecond line");
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = TITLE;
        }
        let defaults = Config::default();
        app.handle_key(key(KeyCode::Char('g')), &mut store, &defaults);
        app.handle_key(key(KeyCode::Char('G')), &mut store, &defaults);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "FirstgG")
        );
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = DESCRIPTION;
        }
        app.handle_key(
            KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == 0 && editor.fields[DESCRIPTION].text == "gG\nsecond line")
        );
        app.handle_key(key(KeyCode::End), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].cursor == 2)
        );
        app.open_copy_text();
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert!(matches!(app.screen, Screen::CopyText { row: 0, .. }));
        for _ in 0..10 {
            app.handle_key(key(KeyCode::Down), &mut store, &config);
        }
        let Screen::CopyText { row, .. } = app.screen else {
            panic!()
        };
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::CopyText { row: actual, .. } if actual == row));
        app.screen = Screen::Help {
            previous: Box::new(Screen::Navigation),
        };
        app.help_scroll = 0;
        rendered(&mut app, &config, 80, 12);
        app.handle_key(key(KeyCode::Up), &mut store, &config);
        assert_eq!(app.help_scroll, 0);
        for _ in 0..app.help_rows + 2 {
            app.handle_key(key(KeyCode::Down), &mut store, &config);
        }
        assert_eq!(app.help_scroll, app.help_rows - app.help_page);
        app.handle_key(key(KeyCode::Home), &mut store, &config);
        assert_eq!(app.help_scroll, app.help_rows - app.help_page);
        app.handle_key(
            KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert_eq!(app.help_scroll, 0);
        for screen in [
            Screen::Filter(TextBuffer::default()),
            Screen::ListName {
                id: None,
                buffer: TextBuffer::default(),
            },
        ] {
            app.screen = screen;
            app.handle_key(key(KeyCode::Char('g')), &mut store, &config);
            app.handle_key(key(KeyCode::Char('G')), &mut store, &config);
            app.handle_key(key(KeyCode::Home), &mut store, &config);
            assert!(
                matches!(&app.screen, Screen::Filter(buffer) | Screen::ListName { buffer, .. } if buffer.text == "gG" && buffer.cursor == 0)
            );
        }
        assert_eq!(store.tasks().unwrap(), unchanged);
    }

    #[test]
    fn history_hides_planned_date_suffixes_but_preserves_titles_filters_and_editor_values() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let mut value = input(work.id, "Known closure");
        value.due = Some(parse_date("2035-11-09").unwrap());
        let known = store.create_task(&value).unwrap();
        store
            .set_status_on(known.id, known.version, Status::Done, today())
            .unwrap();
        value.title = "Remember 1999-01-01".into();
        value.due = Some(parse_date("2036-01-02").unwrap());
        let unknown = store.create_task(&value).unwrap();
        store
            .set_status_on(unknown.id, unknown.version, Status::Cancelled, today())
            .unwrap();
        rusqlite::Connection::open(directory.path().join("tasks.db"))
            .unwrap()
            .execute(
                "UPDATE tasks SET status_changed_on = NULL, status_changed_at = NULL WHERE id = ?1",
                [unknown.id],
            )
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        for scope in [None, Some(work.id)] {
            app.set_view(scope.map_or(View::Planned, View::List), &store)
                .unwrap();
            app.open_history(&store).unwrap();
            let display = rendered(&mut app, &config, 100, 24);
            assert!(!display.contains("2035-11-09"));
            assert!(!display.contains("2036-01-02"));
            assert!(display.contains("Remember 1999-01-01"));
            assert!(display.contains("Unknown date"));
            assert!(display.contains(&format!("Today - {}", date_label(today(), Language::En))));
            app.filter = "due:2035-11-09".into();
            app.query = Query::parse(&app.filter).unwrap();
            app.refresh(&store).unwrap();
            assert_eq!(app.visible.len(), 1);
            assert_eq!(app.selected_task().unwrap().id, known.id);
            app.open_selection(&store).unwrap();
            let display = rendered(&mut app, &config, 100, 24);
            assert!(display.contains("Planned date"));
            assert!(display.contains("2035-11-09"));
            app.handle_key(key(KeyCode::Esc), &mut store, &config);
        }
        for view in [View::Planned, View::List(work.id)] {
            app.set_view(view, &store).unwrap();
            app.filter = "s:all".into();
            app.query = Query::parse(&app.filter).unwrap();
            app.refresh(&store).unwrap();
            let display = rendered(&mut app, &config, 100, 24);
            assert!(display.contains("2035-11-09"));
            assert!(display.contains("2036-01-02"));
        }
        let known = store.task(known.id).unwrap();
        store.set_deleted(known.id, known.version, true).unwrap();
        app.set_view(View::Trash, &store).unwrap();
        assert!(rendered(&mut app, &config, 100, 24).contains("2035-11-09"));
    }

    #[test]
    fn editor_discard_confirmation_remains_above_the_selected_list() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(work.id, "Child task")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Unsaved description");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == "Unsaved description")
        );
        assert_eq!(app.view, View::List(work.id));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.view, View::List(work.id));
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
    }

    fn visible_ids(app: &App) -> Vec<i64> {
        app.visible.iter().map(|task| task.id).collect()
    }

    /// The first screen row containing `needle`. Rows are `width` cells of single-width symbols.
    fn row_text(screen: &str, width: usize, needle: &str) -> Option<String> {
        screen
            .chars()
            .collect::<Vec<_>>()
            .chunks(width)
            .map(|row| row.iter().collect::<String>())
            .find(|row| row.contains(needle))
    }

    #[test]
    fn closed_tasks_hold_their_row_until_the_view_changes() {
        let (directory, mut store, config) = fixture();
        let today = Local::now().date_naive();
        let work = store.create_list("Work").unwrap();
        let mut ids = Vec::new();
        for title in ["First", "Second", "Third"] {
            let mut fields = input(1, title);
            fields.due = Some(today);
            ids.push(store.create_task(&fields).unwrap().id);
        }
        let mut app = App::new(&store, today).unwrap();
        app.selection = 1;
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(visible_ids(&app), ids);
        assert_eq!(app.selected_task().unwrap().id, ids[2]);
        assert_eq!(store.task(ids[1]).unwrap().status, Status::Done);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(!screen.contains(tr(Language::En, "done_today")));
        assert!(screen.contains("[x] [Inbox] Second"));
        assert!(screen.contains(tr(Language::En, "marked_done")));
        let cli = visible_tasks(
            &store.tasks().unwrap(),
            &store.lists().unwrap(),
            &Query::default(),
            None,
            false,
            today,
        );
        assert_eq!(cli.last().unwrap().id, ids[1]);
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Char('?')), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(visible_ids(&app), ids);
        app.set_view(View::List(work.id), &store).unwrap();
        app.set_view(View::Planned, &store).unwrap();
        assert_eq!(visible_ids(&app), vec![ids[0], ids[2], ids[1]]);
        assert!(rendered(&mut app, &config, 80, 24).contains(tr(Language::En, "done_today")));
        app.selection = 0;
        app.handle_key(key(KeyCode::Char('c')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![ids[0], ids[2], ids[1]]);
        assert_eq!(app.selected_task().unwrap().id, ids[2]);
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let held = external.task(ids[0]).unwrap();
        external
            .set_due(
                held.id,
                held.version,
                today.checked_add_days(chrono::Days::new(12)),
            )
            .unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(visible_ids(&app), vec![ids[2], ids[1], ids[0]]);
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(visible_ids(&app)[0], ids[2]);
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(store.task(ids[2]).unwrap().status, Status::Open);
        assert!(app.held.is_empty());
        app.filter = "s:open".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        assert_eq!(visible_ids(&app), vec![ids[2]]);
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert!(app.visible.is_empty());
        assert!(app.held.is_empty());
        app.clear_filter(&store).unwrap();
        let mut fields = input(1, "Old task");
        let old_date = today.checked_sub_days(chrono::Days::new(7)).unwrap();
        fields.due = Some(old_date);
        let earlier = store.create_task(&fields).unwrap();
        app.refresh(&store).unwrap();
        app.select_task_id(Some(earlier.id));
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(visible_ids(&app)[0], earlier.id);
        let screen = rendered(&mut app, &config, 80, 24);
        let row = row_text(&screen, 80, "[x] [Inbox] Old task").unwrap();
        assert!(row.contains(&old_date.to_string()));
        assert!(screen.contains(tr(Language::En, "overdue")));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(app.held.is_empty());
    }

    #[test]
    fn undo_reverses_the_last_task_action_once() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let mut fields = input(1, "First");
        fields.due = Some(parse_date("2026-11-10").unwrap());
        let first = store.create_task(&fields).unwrap();
        let second = store.create_task(&input(1, "Second")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(
            app.message.as_ref().unwrap().text,
            tr(Language::En, "nothing_to_undo")
        );
        app.select_task_id(Some(first.id));
        app.handle_key(key(KeyCode::Char('x')), &mut store, &config);
        assert_eq!(store.task(first.id).unwrap().due, None);
        assert_eq!(
            app.message.as_ref().unwrap().text,
            "Planned date cleared (was 2026-11-10 Tue W46)"
        );
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(store.task(first.id).unwrap().due, first.due);
        assert_eq!(app.message.as_ref().unwrap().text, "Undone");
        assert_eq!(app.selected_task().unwrap().id, first.id);
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(
            app.message.as_ref().unwrap().text,
            tr(Language::En, "nothing_to_undo")
        );
        app.handle_key(key(KeyCode::Char('T')), &mut store, &config);
        assert_eq!(
            app.message.as_ref().unwrap().text,
            "Planned for 2026-11-09 Mon W46"
        );
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(store.task(first.id).unwrap().due, first.due);
        app.select_task_id(Some(second.id));
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        assert!(store.task(second.id).unwrap().deleted);
        assert_eq!(app.message.as_ref().unwrap().text, "Moved to Trash");
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert!(!store.task(second.id).unwrap().deleted);
        assert_eq!(app.selected_task().unwrap().id, second.id);
        let closed_on = parse_date("2026-11-01").unwrap();
        let closed_at = DateTime::parse_from_rfc3339("2026-11-01T08:15:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let current = store.task(second.id).unwrap();
        store
            .set_status_at(
                current.id,
                current.version,
                Status::Done,
                closed_on,
                closed_at,
            )
            .unwrap();
        app.open_history(&store).unwrap();
        app.select_task_id(Some(second.id));
        app.handle_key(key(KeyCode::Char('r')), &mut store, &config);
        assert_eq!(store.task(second.id).unwrap().status, Status::Open);
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        let restored = store.task(second.id).unwrap();
        assert_eq!(restored.status, Status::Done);
        assert_eq!(restored.status_changed_on, Some(closed_on));
        assert_eq!(restored.status_changed_at, Some(closed_at));
        app.set_view(View::Planned, &store).unwrap();
        app.filter = "s:all".into();
        app.query = Query::parse(&app.filter).unwrap();
        app.refresh(&store).unwrap();
        app.select_task_id(Some(second.id));
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(store.task(second.id).unwrap().status, Status::Open);
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(store.task(second.id).unwrap(), {
            let mut expected = restored.clone();
            expected.version += 2;
            expected
        });
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let changed = external.task(second.id).unwrap();
        let mut edited = TaskInput::from(&changed);
        edited.title = "Edited elsewhere".into();
        external
            .update_task(changed.id, changed.version, &edited)
            .unwrap();
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert!(
            app.message
                .as_ref()
                .unwrap()
                .text
                .contains("changed since the last action")
        );
        assert!(app.undo.is_none());
        assert_eq!(store.task(second.id).unwrap().title, "Edited elsewhere");
        app.clear_filter(&store).unwrap();
        let third = store.create_task(&input(1, "Third")).unwrap();
        let fourth = store.create_task(&input(1, "Fourth")).unwrap();
        app.refresh(&store).unwrap();
        app.select_task_id(Some(third.id));
        app.handle_key(
            KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        let order = |app: &App| {
            visible_ids(app)
                .into_iter()
                .filter(|id| [third.id, fourth.id].contains(id))
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&app), vec![fourth.id, third.id]);
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(order(&app), vec![third.id, fourth.id]);
        assert_eq!(app.selected_task().unwrap().id, third.id);
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        app.select_picker_identity(RowIdentity::List(work.id));
        if let Screen::MoveTaskPicker { picker, .. } = &mut app.screen {
            picker.selection = app.lists.iter().position(|l| l.id == work.id).unwrap();
        }
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(store.task(third.id).unwrap().list_id, work.id);
        assert_eq!(app.message.as_ref().unwrap().text, "Moved to Work");
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(store.task(third.id).unwrap().list_id, 1);
        let danish = Config::from_toml("language = 'da'").unwrap();
        app.handle_key(key(KeyCode::Char('u')), &mut store, &danish);
        assert_eq!(app.message.as_ref().unwrap().text, "Intet at fortryde");
        let before_edit = store.task(third.id).unwrap();
        app.select_task_id(Some(third.id));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Edited description");
        app.handle_key(
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        app.paste("1112");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let edited = store.task(third.id).unwrap();
        assert_eq!(edited.description, "Edited description");
        assert_eq!(edited.due, Some(parse_date("2026-11-12").unwrap()));
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        let reverted = store.task(third.id).unwrap();
        assert_eq!(reverted.description, before_edit.description);
        assert_eq!(reverted.due, before_edit.due);
        assert_eq!(reverted.title, before_edit.title);
        assert_eq!(reverted.version, edited.version + 1);
        assert_eq!(app.message.as_ref().unwrap().text, "Undone");
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Mistake");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let created = store
            .tasks()
            .unwrap()
            .into_iter()
            .max_by_key(|t| t.id)
            .unwrap();
        assert_eq!(created.title, "Mistake");
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert!(store.task(created.id).unwrap().deleted);
        assert!(app.undo.is_none());
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert!(app.undo.is_some());
        app.open_picker();
        let errands = store.create_list("Errands").unwrap();
        app.refresh(&store).unwrap();
        app.select_picker_identity(RowIdentity::List(errands.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        app.handle_key(key(KeyCode::Char('y')), &mut store, &config);
        assert!(app.undo.is_none());
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.set_view(View::Trash, &store).unwrap();
        let trash_before = store.tasks().unwrap();
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(store.tasks().unwrap(), trash_before);
    }

    #[test]
    fn held_rows_keep_their_order_and_reorders_skip_them() {
        let (_directory, mut store, config) = fixture();
        let today = Local::now().date_naive();
        let mut ids = Vec::new();
        for title in ["T0", "T1", "T2"] {
            let mut fields = input(1, title);
            fields.due = Some(today);
            ids.push(store.create_task(&fields).unwrap().id);
        }
        let mut app = App::new(&store, today).unwrap();
        app.selection = 1;
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(app.selected_task().unwrap().id, ids[2]);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert_eq!(visible_ids(&app), vec![ids[2], ids[0], ids[1]]);
        assert_eq!(app.message.as_ref().unwrap().text, "Updated");
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(visible_ids(&app), ids);
        app.selection = 0;
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(visible_ids(&app), ids);
        assert_eq!(app.selected_task().unwrap().id, ids[2]);
        app.handle_key(key(KeyCode::Char('c')), &mut store, &config);
        assert_eq!(visible_ids(&app), ids);
        assert_eq!(app.held.len(), 3);
        let tomorrow = today.checked_add_days(chrono::Days::new(1)).unwrap();
        let quit = app.handle_key_on_date(key(KeyCode::Down), &mut store, &config, tomorrow);
        assert!(!quit);
        assert!(app.held.is_empty());
        assert_eq!(app.today, tomorrow);
    }

    #[test]
    fn help_lists_enter_saving_only_while_enter_is_free_in_the_editor() {
        let (_directory, mut store, _) = fixture();
        let default = Config::default();
        let rebound = Config::from_toml("[keys]\nnext_field = ['enter']\nopen = ['f6']").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('?')), &mut store, &default);
        assert!(
            rendered(&mut app, &default, 80, 120).contains(tr(Language::En, "help_enter_saves"))
        );
        assert!(
            !rendered(&mut app, &rebound, 80, 120).contains(tr(Language::En, "help_enter_saves"))
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &default);
        app.handle_key(key(KeyCode::Char('n')), &mut store, &rebound);
        app.paste("Title");
        app.handle_key(key(KeyCode::Enter), &mut store, &rebound);
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.active == LIST));
        assert!(store.tasks().unwrap().is_empty());
    }

    #[test]
    fn move_task_picker_moves_or_cancels_without_touching_other_fields() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let home = store.create_list("Home").unwrap();
        let mut fields = input(work.id, "Movable");
        fields.description = "Keep me".into();
        fields.due = Some(today());
        let task = store.create_task(&fields).unwrap();
        let other = store.create_task(&input(work.id, "Other")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.select_task_id(Some(task.id));
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        assert_eq!(app.mode(), Mode::EditorListPicker);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(screen.contains(tr(Language::En, "move_task_picker")));
        assert!(!screen.contains(tr(Language::En, "trash")));
        let Screen::MoveTaskPicker { picker, .. } = &app.screen else {
            panic!()
        };
        assert_eq!(app.lists[picker.selection].id, work.id);
        app.handle_key(key(KeyCode::Down), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.task(task.id).unwrap(), task);
        // Typing filters the move-task picker. Esc clears the filter, then cancels.
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('o')), &mut store, &config);
        let Screen::MoveTaskPicker { picker, .. } = &app.screen else {
            panic!()
        };
        assert_eq!(picker.entries, vec![RowIdentity::List(home.id)]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::MoveTaskPicker { .. }));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(store.task(task.id).unwrap(), task);
        assert!(app.message.is_none());
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let moved = store.task(task.id).unwrap();
        assert_eq!(moved.list_id, home.id);
        assert_eq!(moved.version, task.version + 1);
        assert_eq!(moved.description, "Keep me");
        assert_eq!(moved.due, task.due);
        assert_eq!(visible_ids(&app), vec![other.id]);
        assert_eq!(app.message.as_ref().unwrap().text, "Moved to Home");
        app.set_view(View::Planned, &store).unwrap();
        app.select_task_id(Some(task.id));
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        let screen = rendered(&mut app, &config, 80, 24);
        let (rect, _) = app
            .mouse_targets
            .iter()
            .find(|(_, target)| matches!(target, MouseTarget::EditorListRow(0)))
            .copied()
            .unwrap();
        assert!(row_text(&screen, 80, "Inbox").is_some());
        let now = Instant::now();
        for _ in 0..2 {
            app.handle_mouse(
                mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
                now,
                &mut store,
                &config,
            )
            .unwrap();
        }
        assert_eq!(store.task(task.id).unwrap().list_id, 1);
        assert!(rendered(&mut app, &config, 80, 24).contains("[Inbox] Movable"));
        store
            .set_deleted(other.id, store.task(other.id).unwrap().version, true)
            .unwrap();
        app.set_view(View::Trash, &store).unwrap();
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
    }

    #[test]
    fn enter_saves_from_title_and_planned_date_but_not_description() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Buy milk");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.message.as_ref().unwrap().text, "Created");
        let task = store.tasks().unwrap().remove(0);
        assert_eq!(task.title, "Buy milk");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Line one");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste("Line two");
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == "Line one\nLine two")
        );
        app.handle_key(
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        app.paste("1112");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.message.as_ref().unwrap().text, "Saved");
        let saved = store.task(task.id).unwrap();
        assert_eq!(saved.description, "Line one\nLine two");
        assert_eq!(saved.due, Some(parse_date("2026-11-12").unwrap()));
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(app.message.as_ref().unwrap().is_error);
        app.handle_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(store.tasks().unwrap().len(), 1);
    }

    #[test]
    fn back_clears_an_active_filter_before_leaving_the_view() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let milk = store.create_task(&input(work.id, "Milk")).unwrap();
        let bread = store.create_task(&input(work.id, "Bread")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("bread");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![bread.id]);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(screen.contains("Esc Clear filter"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::List(work.id));
        assert!(app.filter.is_empty());
        assert_eq!(visible_ids(&app), vec![milk.id, bread.id]);
        assert_eq!(app.selected_task().unwrap().id, bread.id);
        assert!(rendered(&mut app, &config, 80, 24).contains("Esc Back"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("milk");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![milk.id]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        assert!(app.filter.is_empty());
        assert_eq!(visible_ids(&app), vec![milk.id, bread.id]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
    }

    #[test]
    fn picker_preselects_the_last_visited_list_from_all_tasks() {
        let (directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::AllTasks)
        );
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(app.view, View::Planned);
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(work.id))
        );
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::List(work.id));
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(work.id))
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.set_view(View::Planned, &store).unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let preview = external.preview_list_deletion(work.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.refresh(&store).unwrap();
        app.open_picker();
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::AllTasks)
        );
    }

    #[test]
    fn row_date_suffixes_appear_only_where_headings_do_not_show_the_date() {
        let (_directory, mut store, config) = fixture();
        let dates = [
            ("Earlier task", Some("2026-11-01")),
            ("Today task", Some("2026-11-08")),
            ("Tomorrow task", Some("2026-11-09")),
            ("Later task", Some("2026-11-20")),
            ("Sometime task", None),
            ("Done task", Some("2026-11-20")),
            ("Trashed task", Some("2026-11-20")),
        ];
        let mut ids = Vec::new();
        for (title, due) in dates {
            let mut fields = input(1, title);
            fields.due = due.map(|value| parse_date(value).unwrap());
            ids.push(store.create_task(&fields).unwrap().id);
        }
        let done = store.task(ids[5]).unwrap();
        store
            .set_status_on(done.id, done.version, Status::Done, today())
            .unwrap();
        let trashed = store.task(ids[6]).unwrap();
        store
            .set_deleted(trashed.id, trashed.version, true)
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let screen = rendered(&mut app, &config, 100, 30);
        let row = |needle: &str| row_text(&screen, 100, needle).unwrap();
        assert!(row("Earlier task").contains("2026-11-01"));
        assert!(!row("Today task").contains("2026-11-08"));
        assert!(!row("Tomorrow task").contains("2026-11-09"));
        assert!(!row("Later task").contains("2026-11-20"));
        assert!(!row("Sometime task").contains("2026"));
        assert!(row("Done task").contains("2026-11-20"));
        assert!(screen.contains("2026-11-20 Fri W47"));
        app.set_view(View::Trash, &store).unwrap();
        let trash = rendered(&mut app, &config, 100, 30);
        assert!(
            row_text(&trash, 100, "Trashed task")
                .unwrap()
                .contains("2026-11-20")
        );
    }

    #[test]
    fn confirmations_accept_y_and_n_letters() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(work.id, "Draft")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste(" changed");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ConfirmDiscard { .. }));
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[DESCRIPTION].text == " changed")
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(store.task(task.id).unwrap(), task);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste(" again");
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::ConfirmDiscard { .. }));
        app.handle_key(key(KeyCode::Char('y')), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(work.id));
        app.handle_key(key(KeyCode::Delete), &mut store, &config);
        assert!(matches!(app.screen, Screen::DeleteListConfirm { .. }));
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(screen.contains("y Yes"));
        assert!(screen.contains("n No"));
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(store.lists().unwrap().len(), 2);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        app.handle_key(key(KeyCode::Char('y')), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(store.lists().unwrap().len(), 1);
        assert_eq!(store.task(task.id).unwrap().list_id, 1);
    }

    #[test]
    fn paging_moves_by_displayed_rows_without_wrapping() {
        let (_directory, mut store, config) = fixture();
        for index in 0..30 {
            store
                .create_task(&input(1, &format!("Task {index}")))
                .unwrap();
        }
        for index in 0..30 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let mut app = App::new(&store, today()).unwrap();
        rendered(&mut app, &config, 80, 16);
        let page = app.page_rows;
        assert!(page > 1 && page < 30);
        app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        assert_eq!(app.selection, page);
        for _ in 0..10 {
            app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        }
        assert_eq!(app.selection, 29);
        app.handle_key(key(KeyCode::PageUp), &mut store, &config);
        assert_eq!(app.selection, 29 - page);
        for _ in 0..10 {
            app.handle_key(key(KeyCode::PageUp), &mut store, &config);
        }
        assert_eq!(app.selection, 0);
        app.open_picker();
        rendered(&mut app, &config, 80, 16);
        let popup_rows = usize::from(app.picker.area.unwrap().height);
        app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        assert_eq!(app.picker.selection, popup_rows);
        for _ in 0..10 {
            app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        }
        assert_eq!(app.picker.selection, app.lists.len() + 1);
        app.handle_key(key(KeyCode::PageUp), &mut store, &config);
        assert_eq!(app.picker.selection, app.lists.len() + 1 - popup_rows);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::EditorListPicker { .. }));
        rendered(&mut app, &config, 80, 24);
        app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        let Screen::EditorListPicker { picker, .. } = &app.screen else {
            panic!()
        };
        assert_eq!(picker.selection, usize::from(picker.area.unwrap().height));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        if let Screen::Editor(editor) = &mut app.screen {
            editor.active = DESCRIPTION;
        }
        app.paste(&"line\n".repeat(40));
        app.open_copy_text();
        rendered(&mut app, &config, 80, 16);
        let copy_page = app.copy_page as u16;
        assert!(copy_page > 1);
        app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        assert!(matches!(app.screen, Screen::CopyText { row, .. } if row == copy_page));
        for _ in 0..10 {
            app.handle_key(key(KeyCode::PageDown), &mut store, &config);
        }
        assert!(matches!(app.screen, Screen::CopyText { row: 41, .. }));
        app.handle_key(key(KeyCode::PageUp), &mut store, &config);
        assert!(matches!(app.screen, Screen::CopyText { row, .. } if row == 41 - copy_page));
    }

    #[test]
    fn ctrl_c_quits_from_navigation_and_shift_letters_reorder_tasks_but_type_in_the_picker() {
        let (_directory, mut store, config) = fixture();
        let first = store.create_task(&input(1, "First")).unwrap();
        let second = store.create_task(&input(1, "Second")).unwrap();
        let alpha = store.create_list("Alpha").unwrap();
        let beta = store.create_list("Beta").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let control_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert_eq!(visible_ids(&app), vec![second.id, first.id]);
        app.handle_key(
            KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert_eq!(visible_ids(&app), vec![first.id, second.id]);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.handle_key(control_c, &mut store, &config);
        assert!(matches!(app.screen, Screen::Editor(_)));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.open_picker();
        app.select_picker_identity(RowIdentity::List(beta.id));
        let list_ids = |store: &Store| {
            store
                .lists()
                .unwrap()
                .iter()
                .map(|l| l.id)
                .collect::<Vec<_>>()
        };
        // In the picker, K types into the filter and Alt+Up reorders.
        app.handle_key(
            KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT),
            &mut store,
            &config,
        );
        assert_eq!(app.picker.filter, "K");
        assert_eq!(list_ids(&store), vec![1, alpha.id, beta.id]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(app.picker.filter, "");
        app.select_picker_identity(RowIdentity::List(beta.id));
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(list_ids(&store), vec![1, beta.id, alpha.id]);
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(beta.id))
        );
        assert!(app.handle_key(control_c, &mut store, &config));
        app.screen = Screen::Navigation;
        assert!(app.handle_key(control_c, &mut store, &config));
        assert_eq!(store.task(first.id).unwrap().title, "First");
    }

    #[test]
    fn picker_creates_and_renames_lists_with_control_keys() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.open_picker();
        let control = |letter| KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);
        app.handle_key(control('n'), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListName { id: None, .. }));
        app.paste("Errands");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let errands = store.lists().unwrap().pop().unwrap();
        assert_eq!(errands.name, "Errands");
        assert_eq!(
            app.picker_identity(app.picker.selection),
            Some(RowIdentity::List(errands.id))
        );
        app.handle_key(control('r'), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListName { id: Some(id), .. } if id == errands.id));
        app.handle_key(control('a'), &mut store, &config);
        app.paste("Shopping");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(store.lists().unwrap().pop().unwrap().name, "Shopping");
        let screen = rendered(&mut app, &config, 80, 24);
        for text in [
            "Type to filter",
            "Ctrl+N New list",
            "Ctrl+R Rename list",
            "Ctrl+D Delete list",
            "Alt+Up/Alt+Down Reorder",
            "F1 Help",
            "Ctrl+C Quit",
        ] {
            assert!(screen.contains(text), "{text}\n{screen}");
        }
        for text in ["n New list", "r Rename list", "? Help", "q Quit"] {
            assert!(!screen.contains(&format!(" {text}")), "{text}\n{screen}");
        }
        // Letters, including shortcut letters, type into the filter.
        for letter in ['n', 'r', 'd', 'q', '?', 'j', 'k', 'l'] {
            app.handle_key(key(KeyCode::Char(letter)), &mut store, &config);
            assert!(matches!(app.screen, Screen::ListPicker), "{letter}");
        }
        assert_eq!(app.picker.filter, "nrdq?jkl");
        assert_eq!(store.lists().unwrap().len(), 2);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
    }

    #[test]
    fn footer_shows_the_most_used_keys_and_packs_by_width() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let task = store.create_task(&input(work.id, "Task")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let screen = rendered(&mut app, &config, 80, 24);
        for text in [
            "Enter Edit",
            "Space Done",
            "c Cancel",
            "d Trash",
            "t/T/w/x Date",
            "u Undo",
            "/ Filter",
            "l Lists",
            "n New task",
            "m Move",
            "h History",
            "? Help",
            "q Quit",
        ] {
            assert!(screen.contains(text), "Missing {text}");
        }
        assert!(!screen.contains("Esc Back"));
        let hints = pack_hints(&app.footer_hints(&config), 80, 2);
        assert_eq!(hints.len(), 2);
        assert!(hints.iter().all(|line| line.width() <= 80));
        let one_line = pack_hints(&app.footer_hints(&config), 200, 2);
        assert_eq!(one_line.len(), 1);
        let narrow = pack_hints(&app.footer_hints(&config), 30, 2);
        assert_eq!(narrow.len(), 2);
        assert!(narrow.iter().all(|line| line.width() <= 30));
        assert!(narrow.concat().contains("Enter Edit"));
        app.set_view(View::List(work.id), &store).unwrap();
        assert!(rendered(&mut app, &config, 80, 24).contains("Esc Back"));
        app.open_history(&store).unwrap();
        let history = rendered(&mut app, &config, 100, 24);
        assert!(history.contains("r Reopen"));
        assert!(!history.contains("n New task"));
        store.set_deleted(task.id, task.version, true).unwrap();
        app.set_view(View::Trash, &store).unwrap();
        let trash = rendered(&mut app, &config, 80, 24);
        for text in ["r Restore", "d Delete forever", "D Empty Trash", "F4 Copy"] {
            assert!(trash.contains(text), "Missing {text}");
        }
        assert!(!trash.contains("Space Done"));
        assert!(!trash.contains("m Move"));
        let danish_trash = rendered(
            &mut app,
            &Config::from_toml("language = 'da'").unwrap(),
            80,
            24,
        );
        assert!(danish_trash.contains("d Slet permanent"));
        assert!(danish_trash.contains("D Tøm papirkurven"));
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        let filter = rendered(&mut app, &config, 80, 24);
        assert!(filter.contains(tr(Language::En, "filter_hint")));
        assert!(filter.contains("Enter Apply"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.set_view(View::Planned, &store).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        let editor = rendered(&mut app, &config, 80, 24);
        assert!(editor.contains("Ctrl+S Save and close"));
        assert!(editor.contains("Esc Discard edits"));
        assert!(editor.contains("Tab Next field"));
        let danish = Config::from_toml("language = 'da'").unwrap();
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        let danish_screen = rendered(&mut app, &danish, 80, 24);
        assert!(danish_screen.contains("Space Udført"));
        assert!(danish_screen.contains("q Afslut"));
        let danish_hints = pack_hints(&app.footer_hints(&danish), 80, 2);
        assert!(danish_hints.iter().all(|line| line.width() <= 80));
    }

    #[test]
    fn group_headings_show_their_row_counts() {
        let (_directory, mut store, config) = fixture();
        let today = Local::now().date_naive();
        let mut ids = Vec::new();
        for (title, offset) in [("A", 0), ("B", 0), ("C", 1), ("D", 1), ("E", 1)] {
            let mut fields = input(1, title);
            fields.due = today.checked_add_days(chrono::Days::new(offset));
            ids.push(store.create_task(&fields).unwrap().id);
        }
        store.create_task(&input(1, "Undated")).unwrap();
        let mut app = App::new(&store, today).unwrap();
        let screen = rendered(&mut app, &config, 100, 30);
        assert!(row_text(&screen, 100, "Today -").unwrap().contains("(2)"));
        assert!(
            row_text(&screen, 100, "Tomorrow -")
                .unwrap()
                .contains("(3)")
        );
        assert!(
            row_text(&screen, 100, "Sometime")
                .unwrap()
                .contains("Sometime (1)")
        );
        app.select_task_id(Some(ids[2]));
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        let held = rendered(&mut app, &config, 100, 30);
        assert!(row_text(&held, 100, "Tomorrow -").unwrap().contains("(3)"));
        assert!(!held.contains("Done today"));
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("s:open");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let filtered = rendered(&mut app, &config, 100, 30);
        assert!(
            row_text(&filtered, 100, "Tomorrow -")
                .unwrap()
                .contains("(2)")
        );
        assert!(!filtered.contains("Done today"));
        app.clear_filter(&store).unwrap();
        let released = rendered(&mut app, &config, 100, 30);
        assert!(
            row_text(&released, 100, "Tomorrow -")
                .unwrap()
                .contains("(2)")
        );
        assert!(
            row_text(&released, 100, "Done today -")
                .unwrap()
                .contains("(1)")
        );
        app.open_history(&store).unwrap();
        let history = rendered(&mut app, &config, 100, 30);
        assert!(row_text(&history, 100, "Today -").unwrap().contains("(1)"));
        store
            .set_deleted(ids[0], store.task(ids[0]).unwrap().version, true)
            .unwrap();
        app.set_view(View::Trash, &store).unwrap();
        let trash = rendered(&mut app, &config, 100, 30);
        assert!(trash.contains("[ ] A"));
        assert!(!trash.contains("(1)"));
        let danish = Config::from_toml("language = 'da'").unwrap();
        app.set_view(View::Planned, &store).unwrap();
        let danish_screen = rendered(&mut app, &danish, 100, 30);
        assert!(
            row_text(&danish_screen, 100, "I dag -")
                .unwrap()
                .contains("(1)")
        );
        assert!(
            row_text(&danish_screen, 100, "I morgen -")
                .unwrap()
                .contains("(2)")
        );
        assert!(
            row_text(&danish_screen, 100, "Engang")
                .unwrap()
                .contains("Engang (1)")
        );
    }

    fn newest_task(store: &Store) -> Task {
        store
            .tasks()
            .unwrap()
            .into_iter()
            .max_by_key(|task| task.id)
            .unwrap()
    }

    fn editor_target(app: &App, field: usize) -> Rect {
        app.mouse_targets
            .iter()
            .find(|(_, target)| matches!(target, MouseTarget::EditorField { index, .. } if *index == field))
            .map(|(rect, _)| *rect)
            .unwrap()
    }

    fn screen_row(screen: &str, width: u16, row: u16) -> String {
        screen
            .chars()
            .skip(usize::from(row) * usize::from(width))
            .take(usize::from(width))
            .collect()
    }

    #[test]
    fn new_tasks_from_all_tasks_start_in_the_newest_task_list() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        let private = store.create_list("Private").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(1))
        );
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        for list_id in [private.id, private.id, private.id, work.id] {
            store.create_task(&input(list_id, "Task")).unwrap();
        }
        // Private holds more tasks, but the newest task outside Trash is in Work.
        for _ in 0..2 {
            let trashed = store.create_task(&input(private.id, "Mistake")).unwrap();
            store
                .set_deleted(trashed.id, trashed.version, true)
                .unwrap();
        }
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.selected_list_id(), Some(work.id));
        assert_eq!(editor.active, TITLE);
        assert!(editor.fields[TITLE].text.is_empty());
        assert!(editor.fields[DESCRIPTION].text.is_empty());
        assert!(editor.fields[DUE].text.is_empty());
        assert!(!editor.is_dirty());
        let screen = rendered(&mut app, &config, 80, 24);
        assert_eq!(
            screen_row(&screen, 80, editor_target(&app, LIST).y).trim(),
            "Work"
        );
        app.paste("Suggested");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let created = newest_task(&store);
        assert_eq!(created.title, "Suggested");
        assert_eq!(created.list_id, work.id);
        assert_eq!(created.due, None);

        app.set_view(View::List(private.id), &store).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.selected_list_id() == Some(private.id))
        );
    }

    #[test]
    fn editor_fields_follow_title_list_date_description_order() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        let active = |app: &App| match &app.screen {
            Screen::Editor(editor) => editor.active,
            _ => panic!(),
        };
        assert_eq!(active(&app), TITLE);
        for expected in [LIST, DUE, DESCRIPTION, TITLE] {
            app.handle_key(key(KeyCode::Tab), &mut store, &config);
            assert_eq!(active(&app), expected);
        }
        for expected in [DESCRIPTION, DUE, LIST, TITLE] {
            app.handle_key(
                KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
                &mut store,
                &config,
            );
            assert_eq!(active(&app), expected);
        }
        let screen = rendered(&mut app, &config, 80, 24);
        let rects = FIELD_ORDER.map(|field| editor_target(&app, field));
        assert!(rects.windows(2).all(|pair| pair[0].y < pair[1].y));
        assert_eq!(rects[0].height, 1);
        assert!(rects[3].height > 1, "Description fills the remaining rows");
        for (rect, label) in rects
            .iter()
            .zip(["Title", "List", "Planned date", "Description"])
        {
            assert!(screen_row(&screen, 80, rect.y - 1).contains(label));
        }
        // A click on Planned date focuses it in its new position.
        app.handle_mouse(
            mouse(
                MouseEventKind::Down(MouseButton::Left),
                rects[2].x,
                rects[2].y,
            ),
            Instant::now(),
            &mut store,
            &config,
        )
        .unwrap();
        assert_eq!(active(&app), DUE);
    }

    #[test]
    fn two_tabs_plan_a_new_task_for_today() {
        let (_directory, mut store, config) = fixture();
        let work = store.create_list("Work").unwrap();
        store.create_task(&input(work.id, "Earlier")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.paste("Pay rent");
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        assert_eq!(app.mode(), Mode::ListField);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        assert_eq!(app.mode(), Mode::DueField);
        app.handle_key(key(KeyCode::Char('t')), &mut store, &config);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.message.as_ref().unwrap().text, "Created");
        let created = newest_task(&store);
        assert_eq!(created.title, "Pay rent");
        assert_eq!(created.list_id, work.id);
        assert_eq!(created.due, Some(today()));
    }

    #[test]
    fn empty_planned_date_shows_a_localized_sometime_placeholder() {
        let (_directory, mut store, config) = fixture();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        let screen = rendered(&mut app, &config, 80, 24);
        let due = editor_target(&app, DUE);
        assert_eq!(screen_row(&screen, 80, due.y).trim(), "Sometime");
        assert!(
            screen_row(&screen, 80, due.y - 1).contains("YYYY-MM-DD / YYYYMMDD / YYMMDD / MMDD")
        );

        let danish = Config::from_toml("language = 'da'").unwrap();
        let screen = rendered(&mut app, &danish, 80, 24);
        assert_eq!(screen_row(&screen, 80, due.y).trim(), "Engang");
        let title = screen_row(&screen, 80, due.y - 1);
        assert!(title.contains("Planlagt dato"));
        assert!(title.contains("YYYY-MM-DD / YYYYMMDD / YYMMDD / MMDD"));

        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        app.paste("1109");
        let screen = rendered(&mut app, &config, 80, 24);
        assert_eq!(screen_row(&screen, 80, due.y).trim(), "1109");
        assert!(matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text == "1109"));
    }

    /// The connection a sync worker would use, plus a second device and their shared sync file.
    struct SyncFixture {
        worker: Store,
        other: Store,
        remote: Arc<MemoryRemote>,
        _other_directory: TempDir,
    }

    fn sync_fixture(directory: &TempDir) -> SyncFixture {
        let remote = MemoryRemote::shared();
        let mut worker = Store::open(&directory.path().join("tasks.db")).unwrap();
        sync_once(&mut worker, &remote).unwrap();
        let other_directory = tempfile::tempdir().unwrap();
        let mut other = Store::open(&other_directory.path().join("tasks.db")).unwrap();
        sync_once(&mut other, &remote).unwrap();
        SyncFixture {
            worker,
            other,
            remote,
            _other_directory: other_directory,
        }
    }

    #[test]
    fn sync_commits_show_a_message_instead_of_the_external_notice() {
        let (directory, mut store, mut config) = fixture();
        let mut sync = sync_fixture(&directory);
        let mut app = App::new(&store, today()).unwrap();

        // A task from another device arrives through the worker's connection.
        sync.other
            .create_task(&input(1, "From another device"))
            .unwrap();
        sync_once(&mut sync.other, &sync.remote).unwrap();
        sync_once(&mut sync.worker, &sync.remote).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(!app.external_update);
        app.report_sync(None, &config, Instant::now());
        assert_eq!(message(&app), "Synced changes from another device.");
        let screen = rendered(&mut app, &config, 120, 24);
        assert!(screen.contains("From another device"));
        assert!(!screen.contains(tr(config.language, "external_update")));

        // Uploading a local change commits sync state only: no notice and no message.
        app.message = None;
        store.create_task(&input(1, "Created here")).unwrap();
        app.refresh(&store).unwrap();
        let report = sync_once(&mut sync.worker, &sync.remote).unwrap();
        assert_eq!((report.received, report.sent), (0, 1));
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        app.report_sync(None, &config, Instant::now());
        assert!(!app.external_update);
        assert!(app.message.is_none());

        // A script that adds a task and syncs within one refresh interval commits twice:
        // the task, and the sync state. The task still raises the notice.
        sync.worker
            .create_task(&input(1, "Added and synced by a script"))
            .unwrap();
        sync_once(&mut sync.worker, &sync.remote).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(app.external_update);
        app.report_sync(None, &config, Instant::now());
        assert!(app.message.is_none());
        app.handle_key(key(KeyCode::F(5)), &mut store, &config);
        assert!(!app.external_update);
        app.sync_requested = false;
        app.message = None;

        // A sync that changes nothing commits nothing.
        let version = store.data_version().unwrap();
        sync_once(&mut sync.worker, &sync.remote).unwrap();
        assert_eq!(store.data_version().unwrap(), version);

        // A change by another program still raises the notice that stays until F5.
        sync.worker
            .create_task(&input(1, "Added by a script"))
            .unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(app.external_update);
        app.report_sync(None, &config, Instant::now());
        assert!(app.message.is_none());

        // F5 during a sync commit acknowledges the notice and shows the Danish sync message.
        config.language = Language::Da;
        sync.other.create_task(&input(1, "Endnu en")).unwrap();
        sync_once(&mut sync.other, &sync.remote).unwrap();
        sync_once(&mut sync.worker, &sync.remote).unwrap();
        app.handle_key(key(KeyCode::F(5)), &mut store, &config);
        assert!(!app.external_update);
        app.report_sync(None, &config, Instant::now());
        assert_eq!(
            message(&app),
            "Synkroniserede ændringer fra en anden enhed."
        );
    }

    #[test]
    fn a_conflict_copy_is_announced_and_an_open_draft_is_kept() {
        let (directory, mut store, config) = fixture();
        let task = store.create_task(&input(1, "Buy milk")).unwrap();
        let mut sync = sync_fixture(&directory);
        sync_once(&mut sync.other, &sync.remote).unwrap();
        let theirs = sync.other.tasks().unwrap().remove(0);
        sync.other
            .update_task(theirs.id, theirs.version, &input(1, "Buy oat milk"))
            .unwrap();
        sync_once(&mut sync.other, &sync.remote).unwrap();
        store
            .update_task(task.id, task.version, &input(1, "Buy whole milk"))
            .unwrap();

        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.paste(" tomorrow");
        let report = sync_once(&mut sync.worker, &sync.remote).unwrap();
        assert_eq!(report.conflicts, 1);
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        app.report_sync(None, &config, Instant::now());
        assert!(!app.external_update);
        assert_eq!(
            message(&app),
            "Sync kept both versions of a task. Search for #conflict."
        );
        // The draft and the version it was read at survive, so the save reports the change.
        assert!(
            matches!(&app.screen, Screen::Editor(editor) if editor.fields[TITLE].text == "Buy whole milk" && editor.fields[DESCRIPTION].text == " tomorrow")
        );
        app.handle_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            &mut store,
            &config,
        );
        assert!(matches!(app.screen, Screen::Editor(_)));
        assert!(app.message.as_ref().unwrap().is_error);
        let mut titles: Vec<String> = store
            .tasks()
            .unwrap()
            .into_iter()
            .map(|task| task.title)
            .collect();
        titles.sort();
        assert_eq!(titles, ["Buy oat milk", "Buy whole milk #conflict"]);
    }

    #[test]
    fn refresh_asks_the_worker_to_sync_and_a_failure_is_shown_once() {
        let (directory, mut store, mut config) = fixture();
        let remote = MemoryRemote::shared();
        let worker = SyncWorker::spawn(
            directory.path().join("tasks.db"),
            Box::new(Arc::clone(&remote)),
            Cadence {
                debounce: Duration::from_secs(3600),
                poll: Duration::from_secs(3600),
                wake_after: None,
                tick: Duration::from_millis(20),
            },
            true,
            false,
        );
        let wait = |condition: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !condition() {
                assert!(Instant::now() < deadline, "condition not met in time");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait(&|| remote.snapshot().is_some());
        let mut app = App::new(&store, today()).unwrap();
        app.report_sync(Some(&worker), &config, Instant::now());
        assert!(app.message.is_none());

        // F5 starts a sync without waiting for it.
        let downloads = remote.counts().0;
        app.handle_key(key(KeyCode::F(5)), &mut store, &config);
        assert!(app.sync_requested);
        app.report_sync(Some(&worker), &config, Instant::now());
        assert!(!app.sync_requested);
        wait(&|| remote.counts().0 > downloads);

        // A failure appears once, as an error, in the interface language.
        remote.fail(FailureKind::Offline);
        config.language = Language::Da;
        app.handle_key(key(KeyCode::F(5)), &mut store, &config);
        app.message = None;
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.message.is_none() {
            assert!(Instant::now() < deadline, "no failure message");
            std::thread::sleep(Duration::from_millis(20));
            app.report_sync(Some(&worker), &config, Instant::now());
        }
        assert!(app.message.as_ref().unwrap().is_error);
        assert_eq!(
            message(&app),
            "Synkronisering mislykkedes: Ingen forbindelse til synkroniseringslageret. Dine ændringer bliver på denne computer."
        );
        app.message = None;
        app.handle_key(key(KeyCode::F(5)), &mut store, &config);
        app.report_sync(Some(&worker), &config, Instant::now());
        std::thread::sleep(Duration::from_millis(300));
        app.report_sync(Some(&worker), &config, Instant::now());
        assert!(
            app.message.as_ref().is_none_or(|message| !message.is_error),
            "the same failure streak is reported once"
        );
        assert_eq!(
            sync_failure_message(Language::En, FailureKind::Denied),
            "Sync failed: The sync storage refused access. Your changes stay on this computer."
        );
    }

    #[test]
    fn r_refreshes_task_views_and_keeps_restore_and_reopen() {
        let (directory, mut store, config) = fixture();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let deleted = store.create_task(&input(1, "Deleted")).unwrap();
        store
            .set_deleted(deleted.id, deleted.version, true)
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        external.create_task(&input(1, "From elsewhere")).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(app.external_update);
        assert!(rendered(&mut app, &config, 100, 24).contains("r / F5 Refresh data"));
        app.handle_key(key(KeyCode::Char('r')), &mut store, &config);
        assert!(!app.external_update);
        assert_eq!(message(&app), tr(Language::En, "refreshed"));
        // In Trash, r restores the selected task and does not refresh.
        app.message = None;
        app.set_view(View::Trash, &store).unwrap();
        assert_eq!(app.mode(), Mode::Trash);
        app.handle_key(key(KeyCode::Char('r')), &mut store, &config);
        assert!(!store.task(deleted.id).unwrap().deleted);
        assert_ne!(message(&app), tr(Language::En, "refreshed"));
        // In the editor, r is text and the notice names only F5.
        app.set_view(View::Planned, &store).unwrap();
        external.create_task(&input(1, "Second change")).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        app.handle_key(key(KeyCode::Char('r')), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert!(editor.fields[DESCRIPTION].text.ends_with('r'));
        let screen = rendered(&mut app, &config, 100, 24);
        assert!(screen.contains("F5 Refresh data"));
        assert!(!screen.contains("r / F5"));
    }

    #[test]
    fn filter_applies_while_typing_and_esc_restores_the_previous_filter() {
        let (_directory, mut store, config) = fixture();
        let milk = store.create_task(&input(1, "Buy milk")).unwrap();
        let mom = store.create_task(&input(1, "Call mom")).unwrap();
        let mint = store.create_task(&input(1, "Plant mint")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.select_task_id(Some(mom.id));
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![milk.id, mom.id, mint.id]);
        app.handle_key(key(KeyCode::Char('i')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![milk.id, mint.id]);
        assert_eq!(app.selection, 0);
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![milk.id]);
        assert!(matches!(app.screen, Screen::Filter(_)));
        assert_eq!(app.filter, "");
        // Text that does not parse keeps the last valid rows and turns the border red.
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('"')), &mut store, &config);
        assert!(app.filter_invalid);
        assert_eq!(visible_ids(&app), vec![milk.id]);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        assert_eq!(terminal.backend().buffer()[(0, 2)].fg, Color::Red);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Filter(_)));
        assert!(app.message.as_ref().is_some_and(|message| message.is_error));
        app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        assert!(!app.filter_invalid);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.filter, "mil ");
        assert_eq!(visible_ids(&app), vec![milk.id]);
        // Esc restores the applied filter, its rows, and the selected task.
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("x");
        assert!(app.visible.is_empty());
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        assert_eq!(app.filter, "mil ");
        assert_eq!(visible_ids(&app), vec![milk.id]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.select_task_id(Some(mint.id));
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("mom");
        assert_eq!(visible_ids(&app), vec![mom.id]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![milk.id, mom.id, mint.id]);
        assert_eq!(app.selected_task().unwrap().id, mint.id);
    }

    #[test]
    fn planning_groups_color_today_and_dim_past_and_closed_tasks() {
        let (_directory, mut store, config) = fixture();
        let mut add = |title: &str, days: Option<i64>, status: Option<Status>| {
            let mut value = input(1, title);
            value.due = days.map(|days| today() + chrono::Duration::days(days));
            let task = store.create_task(&value).unwrap();
            if let Some(status) = status {
                store
                    .set_status_on(task.id, task.version, status, today())
                    .unwrap();
            }
        };
        add("Past task", Some(-1), None);
        add("Today task", Some(0), None);
        add("Tomorrow task", Some(1), None);
        add("Done task", None, Some(Status::Done));
        add("Cancelled task", None, Some(Status::Cancelled));
        let mut app = App::new(&store, today()).unwrap();
        app.selection = 2;
        let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let buffer = terminal.backend().buffer();
        let row_of = |text: &str| {
            (0..30)
                .find(|row| {
                    (0..80)
                        .map(|column| buffer[(column, *row)].symbol())
                        .collect::<String>()
                        .contains(text)
                })
                .unwrap_or_else(|| panic!("{text} is not drawn"))
        };
        // The style of the first character of the row's text, after the selection marker.
        let style = |text: &str| {
            let cell = &buffer[(2, row_of(text))];
            (cell.fg, cell.bg, cell.modifier.contains(Modifier::BOLD))
        };
        let dark = (Color::DarkGray, Color::Reset, false);
        assert_eq!(style("Earlier"), dark);
        assert_eq!(style("Past task"), dark);
        assert_eq!(style("Today -"), (Color::Black, Color::Yellow, true));
        assert_eq!(style("Today task"), (Color::Reset, Color::Reset, true));
        assert_eq!(style("Tomorrow -"), (Color::Yellow, Color::Reset, false));
        assert_eq!(style("Tomorrow task"), (Color::Cyan, Color::Reset, true));
        assert_eq!(style("Done today"), (Color::Green, Color::Reset, false));
        assert_eq!(style("Done task"), dark);
        assert_eq!(style("Cancelled today"), dark);
        assert_eq!(style("Cancelled task"), dark);
        // The selected row keeps the selection style on a dimmed row.
        app.selection = 0;
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let buffer = terminal.backend().buffer();
        let past = (0..30)
            .find(|row| {
                (0..80)
                    .map(|column| buffer[(column, *row)].symbol())
                    .collect::<String>()
                    .contains("Past task")
            })
            .unwrap();
        assert_eq!(buffer[(0, past)].symbol(), ">");
        assert_eq!(buffer[(2, past)].fg, Color::Cyan);
        // History keeps yellow headings and plain rows.
        app.open_history(&store).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let buffer = terminal.backend().buffer();
        let heading = (0..30)
            .find(|row| {
                (0..80)
                    .map(|column| buffer[(column, *row)].symbol())
                    .collect::<String>()
                    .contains("Today -")
            })
            .unwrap();
        assert_eq!(buffer[(2, heading)].fg, Color::Yellow);
        assert_eq!(buffer[(2, heading)].bg, Color::Reset);
    }

    #[test]
    fn picker_filter_survives_round_trips_and_resets_a_stale_scroll() {
        let (directory, mut store, mut config) = fixture();
        for index in 0..25 {
            store.create_list(&format!("List {index}")).unwrap();
        }
        let shopping = store.create_list("Shopping").unwrap();
        let home = store.create_list("Home").unwrap();
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        app.handle_key(key(KeyCode::End), &mut store, &config);
        rendered(&mut app, &config, 80, 14);
        assert!(app.picker.state.offset() > 0);
        // Typing after scrolling shows every match from the top, also when the
        // selected match is not the first one.
        for character in "ho".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert_eq!(
            app.picker.entries,
            vec![RowIdentity::List(shopping.id), RowIdentity::List(home.id)]
        );
        assert_eq!(app.picker.selected(), Some(RowIdentity::List(home.id)));
        rendered(&mut app, &config, 80, 14);
        assert_eq!(app.picker.state.offset(), 0);
        assert_eq!(app.mouse_targets.len(), 2);
        // Backspace to an empty filter keeps the selected entry.
        app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        assert_eq!(app.picker.filter, "");
        assert_eq!(app.picker.selected(), Some(RowIdentity::List(home.id)));
        // Help, the language picker, and an external refresh keep the filter text.
        for character in "ho".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        app.handle_key(key(KeyCode::F(1)), &mut store, &config);
        assert!(matches!(app.screen, Screen::Help { .. }));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::F(3)), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.apply_language_change(&mut config, &directory.path().join("config.toml"))
            .unwrap();
        external.create_list("Hobby").unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert!(matches!(app.screen, Screen::ListPicker));
        assert_eq!(app.picker.filter, "ho");
        assert_eq!(app.picker.selected(), Some(RowIdentity::List(home.id)));
        assert_eq!(app.picker.entries.len(), 3);
        // A selected list deleted elsewhere leaves a valid selection among the matches.
        let preview = external.preview_list_deletion(home.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.refresh_changes(&store, &config, today(), false)
            .unwrap();
        assert_eq!(app.picker.entries.len(), 2);
        assert!(app.picker.selected().is_some());
    }

    #[test]
    fn filter_input_esc_restores_held_rows_and_follows_a_deleted_list() {
        let (directory, mut store, config) = fixture();
        let local_today = Local::now().date_naive();
        let work = store.create_list("Work").unwrap();
        for title in ["Held milk", "Open bread"] {
            let mut value = input(work.id, title);
            value.due = Some(local_today);
            store.create_task(&value).unwrap();
        }
        let mut app = App::new(&store, local_today).unwrap();
        app.set_view(View::List(work.id), &store).unwrap();
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        let held = app.visible[0].id;
        assert!(app.is_held(held));
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("bread");
        assert!(!app.visible.iter().any(|task| task.id == held));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(app.is_held(held));
        assert_eq!(app.visible[0].id, held);
        // The current list is deleted elsewhere while the input is open.
        app.filter = "bread".into();
        app.query = Query::parse("bread").unwrap();
        app.refresh(&store).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste(" x");
        let mut external = Store::open(&directory.path().join("tasks.db")).unwrap();
        let preview = external.preview_list_deletion(work.id).unwrap();
        external.delete_list(&preview).unwrap();
        app.refresh_changes(&store, &config, local_today, false)
            .unwrap();
        assert_eq!(app.view, View::Planned);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        // All tasks shows its own filter, and the rows match it.
        assert_eq!(app.filter, "");
        assert_eq!(app.visible.len(), 2);
    }

    #[test]
    fn a_held_row_stays_dark_gray_under_the_today_heading() {
        let (_directory, mut store, config) = fixture();
        // Store::set_status stamps the real local date, so the app uses it too.
        let local_today = Local::now().date_naive();
        for title in ["Held task", "Open task"] {
            let mut value = input(1, title);
            value.due = Some(local_today);
            store.create_task(&value).unwrap();
        }
        let mut app = App::new(&store, local_today).unwrap();
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        app.selection = 1;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame, &config)).unwrap();
        let buffer = terminal.backend().buffer();
        let row_of = |text: &str| {
            (0..24)
                .find(|row| {
                    (0..80)
                        .map(|column| buffer[(column, *row)].symbol())
                        .collect::<String>()
                        .contains(text)
                })
                .unwrap()
        };
        let heading = row_of("Today -");
        assert_eq!(buffer[(2, heading)].bg, Color::Yellow);
        assert!(buffer[(2, heading)].modifier.contains(Modifier::BOLD));
        let held = row_of("Held task");
        assert_eq!(buffer[(2, held)].symbol(), "[");
        assert_eq!(buffer[(2, held)].fg, Color::DarkGray);
        assert!(!buffer[(2, held)].modifier.contains(Modifier::BOLD));
        assert!(heading < held && held < row_of("Open task"));
    }

    #[test]
    fn list_pickers_filter_by_typed_text() {
        let (_directory, mut store, config) = fixture();
        let husker = store.create_list("Husker").unwrap();
        let labs = store.create_list("Labs").unwrap();
        let shopping = store.create_list("Shopping").unwrap();
        let home = store.create_list("Home").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        let screen = rendered(&mut app, &config, 80, 24);
        // Only the footer shows the hint. The popup border stays empty until the user types.
        assert_eq!(screen.matches("Type to filter").count(), 1, "{screen}");
        let border = row_text(&screen, 80, "└").unwrap();
        assert!(
            border
                .trim()
                .chars()
                .all(|cell| matches!(cell, '└' | '─' | '┘')),
            "{border}"
        );
        app.handle_key(key(KeyCode::Char('h')), &mut store, &config);
        // `h` matches Husker, Shopping, Home, and Trash, but not All tasks, Inbox, or Labs.
        assert_eq!(
            app.picker.entries,
            vec![
                RowIdentity::List(husker.id),
                RowIdentity::List(shopping.id),
                RowIdentity::List(home.id),
                RowIdentity::Trash,
            ]
        );
        assert_eq!(app.picker.selected(), Some(RowIdentity::List(husker.id)));
        app.handle_key(key(KeyCode::Char('u')), &mut store, &config);
        assert_eq!(app.picker.entries, vec![RowIdentity::List(husker.id)]);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(screen.contains("Filter: hu"));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(app.view, View::List(husker.id));
        // A name that starts with the text wins over an earlier name that contains it.
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        for character in ['H', 'O'] {
            app.handle_key(shift(character), &mut store, &config);
        }
        assert_eq!(
            app.picker.entries,
            vec![RowIdentity::List(shopping.id), RowIdentity::List(home.id)]
        );
        assert_eq!(app.picker.selected(), Some(RowIdentity::List(home.id)));
        // Reordering is blocked while filtering.
        let order = store.lists().unwrap();
        app.handle_key(
            KeyEvent::new(KeyCode::Up, KeyModifiers::ALT),
            &mut store,
            &config,
        );
        assert_eq!(store.lists().unwrap(), order);
        assert_eq!(message(&app), "Clear the filter to reorder lists.");
        // A click picks the displayed row, not the unfiltered row at that position.
        rendered(&mut app, &config, 80, 24);
        let (rect, _) = app.mouse_targets[0];
        let now = Instant::now();
        for _ in 0..2 {
            app.handle_mouse(
                mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y),
                now,
                &mut store,
                &config,
            )
            .unwrap();
        }
        assert_eq!(app.view, View::List(shopping.id));
        // Backspace widens the filter. Nothing matching keeps the picker open on Enter.
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        for character in ['z', 'z', 'z'] {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert!(app.picker.entries.is_empty());
        assert!(rendered(&mut app, &config, 80, 24).contains("No matching lists"));
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert!(matches!(app.screen, Screen::ListPicker));
        for _ in 0..3 {
            app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        }
        app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        assert_eq!(app.picker.filter, "");
        assert_eq!(app.picker.entries.len(), store.lists().unwrap().len() + 2);
        // The virtual entries match by their localized names.
        for character in "trash".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert_eq!(app.picker.entries, vec![RowIdentity::Trash]);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        assert!(matches!(app.screen, Screen::Navigation));
        // The editor list picker filters too, and Enter chooses the displayed list.
        app.set_view(View::Planned, &store).unwrap();
        app.handle_key(key(KeyCode::Char('n')), &mut store, &config);
        app.handle_key(key(KeyCode::Tab), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.active, LIST);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        for character in "la".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let Screen::Editor(editor) = &app.screen else {
            panic!()
        };
        assert_eq!(editor.selected_list_id(), Some(labs.id));
    }

    #[test]
    fn picker_filter_matches_danish_letters_ignoring_case() {
        let (_directory, mut store, mut config) = fixture();
        config.language = Language::Da;
        let errands = store.create_list("Ærinder").unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('l')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('æ')), &mut store, &config);
        assert_eq!(app.picker.entries, vec![RowIdentity::List(errands.id)]);
        app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        for character in "papir".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert_eq!(app.picker.entries, vec![RowIdentity::Trash]);
        assert!(rendered(&mut app, &config, 80, 24).contains("Filter: papir"));
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(!screen.contains("Filter: papir"));
        assert_eq!(
            screen.matches("Skriv for at filtrere").count(),
            1,
            "{screen}"
        );
        app.handle_key(key(KeyCode::Char('z')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('z')), &mut store, &config);
        assert!(rendered(&mut app, &config, 80, 24).contains("Ingen lister passer"));
    }

    #[test]
    fn filter_words_match_date_group_names_and_keep_a_held_row() {
        let (_directory, mut store, config) = fixture();
        // Store::set_status stamps the real local date, so the app uses it too.
        let local_today = Local::now().date_naive();
        let mut add = |title: &str, days: Option<i64>| {
            let mut value = input(1, title);
            value.due = days.map(|days| local_today + chrono::Duration::days(days));
            store.create_task(&value).unwrap().id
        };
        let mom = add("Call mom", Some(0));
        let rent = add("Pay rent", Some(1));
        add("Book tickets", Some(2));
        let toaster = add("Fix the toaster", None);
        let mut app = App::new(&store, local_today).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        for character in "to".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        assert_eq!(visible_ids(&app), vec![mom, rent, toaster]);
        app.handle_key(key(KeyCode::Char('d')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![mom]);
        app.handle_key(key(KeyCode::Backspace), &mut store, &config);
        app.handle_key(key(KeyCode::Char('m')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![rent]);
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        // Completing the task keeps its planned date, so it still matches `tom`.
        app.handle_key(key(KeyCode::Char(' ')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![rent]);
        assert!(app.is_held(rent));
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(row_text(&screen, 80, "Tomorrow -").is_some(), "{screen}");
        // A quoted term matches only task text.
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("\"to\"");
        assert_eq!(visible_ids(&app), vec![toaster]);
    }

    #[test]
    fn a_language_change_applies_date_group_names_to_the_applied_filter() {
        let (_directory, mut store, mut config) = fixture();
        let mut add = |title: &str, days: Option<i64>| {
            let mut value = input(1, title);
            value.due = days.map(|days| today() + chrono::Duration::days(days));
            store.create_task(&value).unwrap().id
        };
        let mom = add("Call mom", Some(0));
        let rent = add("Pay rent", Some(1));
        let run = add("Morning run", None);
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("mo");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![mom, run]);
        app.select_task_id(Some(run));
        // In Danish, `mo` also starts I morgen, so Pay rent joins and Morning run stays selected.
        config.language = Language::Da;
        rendered(&mut app, &config, 80, 24);
        assert_eq!(visible_ids(&app), vec![mom, rent, run]);
        assert_eq!(app.selected_task().unwrap().id, run);
        app.handle_key(key(KeyCode::Esc), &mut store, &config);
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.paste("dag");
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![mom]);
        config.language = Language::En;
        rendered(&mut app, &config, 80, 24);
        assert!(app.visible.is_empty());
    }

    #[test]
    fn typing_a_danish_day_name_in_two_words_matches_it_as_one_phrase() {
        let (_directory, mut store, mut config) = fixture();
        config.language = Language::Da;
        let mut add = |title: &str, days: i64| {
            let mut value = input(1, title);
            value.due = Some(today() + chrono::Duration::days(days));
            store.create_task(&value).unwrap().id
        };
        let rent = add("Pay rent", 1);
        let model = add("Configure model source", 0);
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Char('/')), &mut store, &config);
        app.handle_key(key(KeyCode::Char('i')), &mut store, &config);
        assert_eq!(visible_ids(&app), vec![model, rent]);
        for character in " mo".chars() {
            app.handle_key(key(KeyCode::Char(character)), &mut store, &config);
        }
        // `i` and `mo` alone would also match the title of the task planned today.
        assert_eq!(visible_ids(&app), vec![rent]);
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(row_text(&screen, 80, "I morgen -").is_some(), "{screen}");
    }

    fn drawn(app: &mut App, config: &Config, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame, config)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// The hyperlink target and the glyph of a cell.
    fn cell_link(symbol: &str) -> (Option<&str>, &str) {
        let Some(rest) = symbol.strip_prefix("\x1b]8;") else {
            return (None, symbol);
        };
        let (parameters, rest) = rest.split_once("\x1b\\").unwrap();
        let glyph = rest.strip_suffix("\x1b]8;;\x1b\\").unwrap();
        (Some(parameters.split_once(';').unwrap().1), glyph)
    }

    /// The text a row shows, without hyperlink sequences.
    fn visible_row(buffer: &Buffer, y: u16) -> String {
        (0..buffer.area.width)
            .map(|x| cell_link(buffer[(x, y)].symbol()).1)
            .collect()
    }

    fn row_with(buffer: &Buffer, needle: &str) -> u16 {
        (0..buffer.area.height)
            .find(|y| visible_row(buffer, *y).contains(needle))
            .unwrap_or_else(|| panic!("no row shows {needle}"))
    }

    /// The glyphs that link to `target`, in screen order, from rows `rows`.
    fn linked_text(buffer: &Buffer, rows: std::ops::Range<u16>, target: &str) -> String {
        let mut text = String::new();
        for y in rows {
            for x in 0..buffer.area.width {
                let cell = &buffer[(x, y)];
                if let (Some(link), glyph) = cell_link(cell.symbol())
                    && link == target
                {
                    assert!(cell.modifier.contains(Modifier::UNDERLINED));
                    text.push_str(glyph);
                }
            }
        }
        text
    }

    fn links_on_row(buffer: &Buffer, y: u16) -> usize {
        (0..buffer.area.width)
            .filter(|x| cell_link(buffer[(*x, y)].symbol()).0.is_some())
            .count()
    }

    #[test]
    fn task_rows_link_addresses_in_titles_and_keep_their_text() {
        let (_directory, mut store, config) = fixture();
        store
            .create_task(&input(1, "Call Anna about https://example.com"))
            .unwrap();
        store
            .create_task(&input(
                1,
                "Book https://example.com/reservations/2026/table-for-four",
            ))
            .unwrap();
        store.create_task(&input(1, "No link here")).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        let buffer = drawn(&mut app, &config, 50, 24);

        let anna = row_with(&buffer, "Call Anna about");
        assert!(
            visible_row(&buffer, anna).contains("[ ] [Inbox] Call Anna about https://example.com")
        );
        assert_eq!(
            linked_text(&buffer, anna..anna + 1, "https://example.com"),
            "https://example.com"
        );
        assert_eq!(links_on_row(&buffer, anna), "https://example.com".len());

        // The window cuts the title off, and every visible cell links to the whole address.
        let book = row_with(&buffer, "Book https://");
        let visible = visible_row(&buffer, book);
        let shown = &visible[visible.find("https://").unwrap()..];
        assert!(shown.len() < "https://example.com/reservations/2026/table-for-four".len());
        assert_eq!(
            linked_text(
                &buffer,
                book..book + 1,
                "https://example.com/reservations/2026/table-for-four"
            ),
            shown
        );
        assert_eq!(links_on_row(&buffer, row_with(&buffer, "No link here")), 0);
    }

    #[test]
    fn editor_links_a_wrapped_description_address_and_the_title_address() {
        let (_directory, mut store, config) = fixture();
        let address = "https://example.com/a/very/long/path/that/wraps";
        let mut value = input(1, "Plan https://example.com/plan");
        value.description = format!("Read {address} today");
        store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        let buffer = drawn(&mut app, &config, 38, 24);

        // `Read` stays alone on its row, and the address breaks across the next two rows.
        let first = row_with(&buffer, "https://example.com/a/");
        assert_eq!(visible_row(&buffer, first - 1).trim_end(), "Read");
        assert!(!visible_row(&buffer, first).contains("wraps"));
        assert!(visible_row(&buffer, first + 1).contains("wraps today"));
        assert_eq!(linked_text(&buffer, first..first + 2, address), address);
        assert_eq!(links_on_row(&buffer, first - 1), 0);
        let title = row_with(&buffer, "Plan https://");
        assert_eq!(
            linked_text(&buffer, title..title + 1, "https://example.com/plan"),
            "https://example.com/plan"
        );
        // Unsaved draft text is linked as typed.
        if let Screen::Editor(editor) = &mut app.screen {
            editor.fields[DESCRIPTION].cursor = 0;
        }
        app.paste("See http://draft.dk ");
        let buffer = drawn(&mut app, &config, 38, 24);
        let draft = row_with(&buffer, "See http://");
        assert_eq!(
            linked_text(&buffer, draft..draft + 1, "http://draft.dk"),
            "http://draft.dk"
        );
    }

    #[test]
    fn copy_view_links_addresses_after_scrolling() {
        let (_directory, mut store, config) = fixture();
        let mut value = input(1, "Plan https://example.com/plan");
        value.description = "First\nhttps://da.wikipedia.org/wiki/Æble.".to_owned();
        store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        let buffer = drawn(&mut app, &config, 60, 24);
        let wiki = row_with(&buffer, "https://da.");
        assert_eq!(
            linked_text(
                &buffer,
                wiki..wiki + 1,
                "https://da.wikipedia.org/wiki/%C3%86ble"
            ),
            "https://da.wikipedia.org/wiki/Æble"
        );
        assert!(visible_row(&buffer, wiki).starts_with("https://da.wikipedia.org/wiki/Æble."));
        for _ in 0..6 {
            app.handle_key(key(KeyCode::Right), &mut store, &config);
        }
        let buffer = drawn(&mut app, &config, 60, 24);
        let title = row_with(&buffer, "ttps://example.com/plan");
        assert_eq!(
            linked_text(&buffer, title..title + 1, "https://example.com/plan"),
            "ttps://example.com/plan"
        );
    }

    #[test]
    fn scrolled_title_and_description_keep_their_addresses_linked() {
        let (_directory, mut store, config) = fixture();
        let address = "https://example.com/abcdefghij";
        // The wide glyphs before the address make some scroll offsets cut a glyph.
        let mut value = input(1, &format!("{} {address}", "日本".repeat(5)));
        value.description = format!("{}{address}", "line\n".repeat(20));
        store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::Enter), &mut store, &config);
        // The Description cursor starts at the end, so the field scrolls down to the address.
        let buffer = drawn(&mut app, &config, 38, 24);
        let description = (0..buffer.area.height)
            .find(|y| visible_row(&buffer, *y).trim_end() == address)
            .unwrap();
        assert_eq!(visible_row(&buffer, description - 1).trim_end(), "line");
        assert_eq!(
            linked_text(&buffer, description..description + 1, address),
            address
        );
        if let Screen::Editor(editor) = &mut app.screen {
            editor.focus_field(TITLE, today());
            editor.fields[TITLE].cursor = editor.fields[TITLE].text.len();
        }
        for width in 38..=46 {
            let buffer = drawn(&mut app, &config, width, 24);
            let title = row_with(&buffer, "abcdefghij");
            assert!(
                !visible_row(&buffer, title).contains("日本日本日本日本日本"),
                "width {width}"
            );
            assert_eq!(
                linked_text(&buffer, title..title + 1, address),
                address,
                "width {width}"
            );
        }
    }

    #[test]
    fn copy_view_links_follow_vertical_scroll_and_a_cut_wide_glyph() {
        let (_directory, mut store, config) = fixture();
        let address = "https://example.com/x";
        let mut value = input(1, "Title");
        value.description = format!("{}日本 {address}", "line\n".repeat(30));
        store.create_task(&value).unwrap();
        let mut app = App::new(&store, today()).unwrap();
        app.handle_key(key(KeyCode::F(4)), &mut store, &config);
        for _ in 0..20 {
            app.handle_key(key(KeyCode::Down), &mut store, &config);
        }
        // One column of scroll cuts `日`, which the copy view then draws in full.
        app.handle_key(key(KeyCode::Right), &mut store, &config);
        let buffer = drawn(&mut app, &config, 60, 24);
        let row = row_with(&buffer, address);
        assert_eq!(row, 2 + 32 - 20);
        assert_eq!(linked_text(&buffer, row..row + 1, address), address);
        assert_eq!(links_on_row(&buffer, row), address.len());
    }

    #[test]
    fn every_hyperlink_written_to_the_terminal_is_closed() {
        use ratatui::backend::CrosstermBackend;
        use ratatui::{TerminalOptions, Viewport};
        use std::cell::RefCell;
        use std::rc::Rc;
        let (_directory, mut store, config) = fixture();
        store
            .create_task(&input(1, "Read https://example.com/a"))
            .unwrap();
        store
            .create_task(&input(1, "Then https://例.dk/b and https://example.com/c"))
            .unwrap();
        let mut app = App::new(&store, today()).unwrap();
        /// Keeps the bytes the terminal backend writes.
        struct Output(Rc<RefCell<Vec<u8>>>);
        impl io::Write for Output {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.borrow_mut().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let written = Rc::new(RefCell::new(Vec::new()));
        let mut terminal = Terminal::with_options(
            CrosstermBackend::new(Output(Rc::clone(&written))),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, 60, 20)),
            },
        )
        .unwrap();
        // Moving the selection restyles both rows, so each frame rewrites linked cells.
        for code in [None, Some(KeyCode::Down), Some(KeyCode::Up)] {
            if let Some(code) = code {
                app.handle_key(key(code), &mut store, &config);
            }
            terminal.draw(|frame| app.draw(frame, &config)).unwrap();
            let output = String::from_utf8(std::mem::take(&mut *written.borrow_mut())).unwrap();
            let sequences: Vec<&str> = output
                .match_indices("\x1b]8;")
                .map(|(start, _)| &output[start..])
                .collect();
            assert!(!sequences.is_empty());
            // An open with a target and a close always alternate.
            for (index, sequence) in sequences.iter().enumerate() {
                assert_eq!(sequence.starts_with("\x1b]8;;\x1b\\"), index % 2 == 1);
            }
            assert_eq!(sequences.len() % 2, 0);
        }
    }
}
