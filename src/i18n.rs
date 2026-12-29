use std::{fmt, str::FromStr};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::sync::FailureKind;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Da,
}

impl FromStr for Language {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "en" => Ok(Self::En),
            "da" => Ok(Self::Da),
            _ => bail!("Unsupported language '{value}'. Use 'en' or 'da'."),
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::En => "en",
            Self::Da => "da",
        })
    }
}

pub(crate) fn month_name(language: Language, month: u32) -> &'static str {
    let names = match language {
        Language::En => [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
        Language::Da => [
            "januar",
            "februar",
            "marts",
            "april",
            "maj",
            "juni",
            "juli",
            "august",
            "september",
            "oktober",
            "november",
            "december",
        ],
    };
    names[month as usize - 1]
}

pub fn tr(language: Language, key: &str) -> &'static str {
    let (english, danish) = match key {
        "lists" => ("Lists", "Lister"),
        "key_up" => ("Up", "Op"),
        "key_down" => ("Down", "Ned"),
        "key_left" => ("Left", "Venstre"),
        "key_right" => ("Right", "Højre"),
        "all_tasks" => ("All tasks", "Alle opgaver"),
        "list_picker" => ("Choose a list", "Vælg en liste"),
        "history" => ("History", "Historik"),
        "language_picker" => ("Choose a language", "Vælg et sprog"),
        "language_saved" => ("Language saved.", "Sproget er gemt."),
        "action_language" => ("Language", "Sprog"),
        "done_today" => ("Done today", "Udført i dag"),
        "cancelled_today" => ("Cancelled today", "Annulleret i dag"),
        "yesterday" => ("Yesterday", "I går"),
        "unknown_date" => ("Unknown date", "Ukendt dato"),
        "no_history" => (
            "No completed or cancelled tasks",
            "Ingen udførte eller annullerede opgaver",
        ),
        "default_list" => ("default", "standard"),
        "delete_list_confirm" => ("Delete this list?", "Slet denne liste?"),
        "list_delete_hint" => (
            "Tasks keep their status and dates. Only the list is removed.",
            "Opgaverne beholder status og datoer. Kun listen fjernes.",
        ),
        "move_tasks_to" => ("Move all tasks to", "Flyt alle opgaver til"),
        "unfinished" => ("Unfinished", "Uafsluttede"),
        "trashed" => ("In Trash", "I papirkurven"),
        "list_deleted" => (
            "List deleted. Tasks kept in the default list.",
            "Listen er slettet. Opgaverne er bevaret i standardlisten.",
        ),
        "list_delete_changed" => (
            "The list changed. Review the counts and confirm again.",
            "Listen er ændret. Kontrollér antallene, og bekræft igen.",
        ),
        "list_delete_missing" => (
            "This list was deleted elsewhere.",
            "Listen blev slettet et andet sted.",
        ),
        "default_list_cannot_delete" => (
            "The default list cannot be deleted.",
            "Standardlisten kan ikke slettes.",
        ),
        "delete_forever_confirm" => ("Delete this task forever?", "Slet denne opgave permanent?"),
        "empty_trash_confirm" => ("Empty Trash?", "Tøm papirkurven?"),
        "cannot_undo" => ("This cannot be undone.", "Det kan ikke fortrydes."),
        "empty_trash_hint" => (
            "Every task in Trash is deleted, including tasks the filter hides.",
            "Alle opgaver i papirkurven slettes, også dem, som filteret skjuler.",
        ),
        "task_purge_changed" => (
            "The task changed. Review it and confirm again.",
            "Opgaven er ændret. Kontrollér den, og bekræft igen.",
        ),
        "trash_changed" => (
            "Trash changed. Review the count and confirm again.",
            "Papirkurven er ændret. Kontrollér antallet, og bekræft igen.",
        ),
        "task_left_trash" => (
            "This task is no longer in Trash.",
            "Opgaven er ikke længere i papirkurven.",
        ),
        "deleted_forever" => ("Deleted forever", "Slettet permanent"),
        "trash_emptied" => ("Trash emptied", "Papirkurven er tømt"),
        "trash_empty" => ("Trash is empty", "Papirkurven er tom"),
        "delete_forever_short" => ("Delete forever", "Slet permanent"),
        "trash" => ("Trash", "Papirkurv"),
        "no_tasks" => ("No tasks", "Ingen opgaver"),
        "no_lists" => ("No lists", "Ingen lister"),
        "no_matching_lists" => ("No matching lists", "Ingen lister passer"),
        "picker_filter_hint" => ("Type to filter", "Skriv for at filtrere"),
        "help_typed_text" => ("Typed characters", "Indtastede tegn"),
        "help_picker_filter" => (
            "Show only lists whose name contains the text",
            "Vis kun lister, hvis navn indeholder teksten",
        ),
        "help_picker_backspace" => (
            "Remove the last filter character",
            "Fjern filterets sidste tegn",
        ),
        "clear_filter_to_reorder" => (
            "Clear the filter to reorder lists.",
            "Ryd filteret for at ændre listernes rækkefølge.",
        ),
        "filter" => ("Filter", "Filter"),
        "editor" => ("Edit task", "Rediger opgave"),
        "new_task" => ("New task", "Ny opgave"),
        "new_list" => ("New list", "Ny liste"),
        "rename_list" => ("Rename list", "Omdøb liste"),
        "title" => ("Title", "Titel"),
        "description" => ("Description", "Beskrivelse"),
        "due" => ("Planned date", "Planlagt dato"),
        "due_format_hint" => (
            "YYYY-MM-DD / YYYYMMDD / YYMMDD / MMDD",
            "YYYY-MM-DD / YYYYMMDD / YYMMDD / MMDD",
        ),
        "list" => ("List", "Liste"),
        "list_keys_hint" => (
            "Ctrl+Z undo | Ctrl+Y redo",
            "Ctrl+Z fortryd | Ctrl+Y gentag",
        ),
        "list_unavailable" => (
            "List unavailable. Choose another list.",
            "Listen findes ikke. Vælg en anden liste.",
        ),
        "overdue" => ("Earlier", "Tidligere"),
        "today" => ("Today", "I dag"),
        "tomorrow" => ("Tomorrow", "I morgen"),
        "soon" => ("Soon", "Snart"),
        "next" => ("Next", "Senere"),
        "undated" => ("Sometime", "Engang"),
        "open" => ("Open", "Åben"),
        "done" => ("Done", "Udført"),
        "cancelled" => ("Cancelled", "Annulleret"),
        "saved" => ("Saved", "Gemt"),
        "copied" => ("Copied selection", "Markering kopieret"),
        "copy_failed" => (
            "Could not copy selected text",
            "Kunne ikke kopiere markeret tekst",
        ),
        "copy_short" => ("Copy", "Kopiér"),
        "action_copy_selection" => ("Copy selected text", "Kopiér markeret tekst"),
        "created" => ("Created", "Oprettet"),
        "restored" => ("Restored", "Gendannet"),
        "reopened" => ("Reopened", "Genåbnet"),
        "deleted" => ("Moved to Trash", "Flyttet til papirkurven"),
        "updated" => ("Updated", "Opdateret"),
        "marked_done" => ("Marked done", "Markeret som udført"),
        "marked_cancelled" => ("Marked cancelled", "Markeret som annulleret"),
        "planned_for" => ("Planned for", "Planlagt til"),
        "due_cleared" => ("Planned date cleared", "Planlagt dato fjernet"),
        "previous_value" => ("was", "var"),
        "moved_to" => ("Moved to", "Flyttet til"),
        "move_task_picker" => ("Move the task to", "Flyt opgaven til"),
        "undone" => ("Undone", "Fortrudt"),
        "nothing_to_undo" => ("Nothing to undo", "Intet at fortryde"),
        "invalid_date" => ("Invalid date", "Ugyldig dato"),
        "unknown_list" => ("List not found", "Listen findes ikke"),
        "error" => ("Error", "Fejl"),
        "refreshed" => (
            "Refreshed. Unsaved text is kept.",
            "Opdateret. Ugemt tekst er bevaret.",
        ),
        "external_update" => (
            "Database updated elsewhere. Unsaved text is kept.",
            "Databasen er opdateret et andet sted. Ugemt tekst er bevaret.",
        ),
        "sync_received" => (
            "Synced changes from another device.",
            "Synkroniserede ændringer fra en anden enhed.",
        ),
        "sync_conflict" => (
            "Sync kept both versions of a task. Search for #conflict.",
            "Synkronisering beholdt begge versioner af en opgave. Søg efter #conflict.",
        ),
        "sync_exit" => ("Syncing...", "Synkroniserer..."),
        "sync_failed" => ("Sync failed:", "Synkronisering mislykkedes:"),
        "sync_kept_local" => (
            "Your changes stay on this computer.",
            "Dine ændringer bliver på denne computer.",
        ),
        "sync_offline" => (
            "No connection to the sync storage.",
            "Ingen forbindelse til synkroniseringslageret.",
        ),
        "sync_denied" => (
            "The sync storage refused access.",
            "Synkroniseringslageret afviste adgangen.",
        ),
        "sync_rejected" => (
            "The sync storage gave an unexpected answer.",
            "Synkroniseringslageret gav et uventet svar.",
        ),
        "sync_incompatible" => (
            "The sync file needs a newer Husker.",
            "Synkroniseringsfilen kræver en nyere Husker.",
        ),
        "sync_invalid" => (
            "The sync file is not valid.",
            "Synkroniseringsfilen er ikke gyldig.",
        ),
        "sync_busy" => (
            "The sync file kept changing.",
            "Synkroniseringsfilen blev ved med at ændre sig.",
        ),
        "sync_local" => (
            "The database could not be updated.",
            "Databasen kunne ikke opdateres.",
        ),
        "online_missing" => (
            "The sync file does not exist. Sync a computer first.",
            "Synkroniseringsfilen findes ikke. Synkronisér en computer først.",
        ),
        "online_unknown" => (
            "The change may not have been saved. Read the task again before you repeat it.",
            "Ændringen er måske ikke gemt. Læs opgaven igen, før du gentager den.",
        ),
        "online_wrong_date" => (
            "The date on this device is not today's date. Check its date and time.",
            "Datoen på denne enhed er ikke dags dato. Kontrollér dato og klokkeslæt.",
        ),
        // The phone page. `online::assets::WEB_KEYS` lists the keys the page receives.
        "web_mark_done" => ("Mark done", "Markér som udført"),
        "web_cancel_task" => ("Cancel task", "Annullér opgave"),
        "web_save" => ("Save", "Gem"),
        "web_close" => ("Close", "Luk"),
        "web_add" => ("Add", "Tilføj"),
        "web_add_list" => ("List for the new task", "Liste til den nye opgave"),
        "web_filter" => ("Show the tasks of a list", "Vis opgaverne på en liste"),
        "web_menu" => ("Menu", "Menu"),
        "web_show_more" => ("Show more", "Vis flere"),
        "web_links" => ("Links", "Links"),
        "web_read_only" => ("Read only", "Kun læsning"),
        "web_offline" => (
            "No connection to the server.",
            "Ingen forbindelse til serveren.",
        ),
        "web_saved_view" => ("Showing saved tasks.", "Viser gemte opgaver."),
        "web_loading" => ("Loading tasks...", "Henter opgaver..."),
        "web_not_saved" => (
            "No answer from the server. The change may not be saved.",
            "Intet svar fra serveren. Ændringen er måske ikke gemt.",
        ),
        "web_not_sent" => (
            "Not sent. Tap to send again.",
            "Ikke sendt. Tryk for at sende igen.",
        ),
        "web_server_error" => (
            "The server answered with an error ({status}). Try again in a moment.",
            "Serveren svarede med en fejl ({status}). Prøv igen om lidt.",
        ),
        "web_stale" => (
            "This task changed elsewhere. Save again to use your changes, or discard them.",
            "Opgaven er ændret et andet sted. Gem igen for at bruge dine ændringer, eller kassér dem.",
        ),
        "web_discard" => ("Discard changes", "Kassér ændringer"),
        "web_task_missing" => (
            "This task was deleted elsewhere.",
            "Opgaven blev slettet et andet sted.",
        ),
        "web_task_left" => (
            "This task is no longer in this view. Your changes may not be saved.",
            "Opgaven er ikke længere i denne visning. Dine ændringer er måske ikke gemt.",
        ),
        "web_pair_title" => ("Pair this phone", "Tilknyt denne telefon"),
        "web_pair_hint" => (
            "Run husker pair on your computer. Scan the QR code, or type the code here.",
            "Kør husker pair på din computer. Scan QR-koden, eller skriv koden her.",
        ),
        "web_pair_code" => ("Pairing code", "Tilknytningskode"),
        "web_pair_button" => ("Pair", "Tilknyt"),
        "web_pair_failed" => (
            "The code is wrong, used, or expired. Run husker pair again.",
            "Koden er forkert, brugt eller udløbet. Kør husker pair igen.",
        ),
        "web_unauthorized" => (
            "This phone is no longer paired.",
            "Telefonen er ikke længere tilknyttet.",
        ),
        "web_sign_out" => ("Sign out", "Log ud"),
        "web_lang_en" => ("English", "English"),
        "web_lang_da" => ("Dansk", "Dansk"),
        "web_sign_out_later" => (
            "No connection to the server. The sign-out finishes when this phone reaches the server again.",
            "Ingen forbindelse til serveren. Du bliver logget helt ud, når telefonen får forbindelse til serveren igen.",
        ),
        "web_pair_replace" => (
            "This phone is paired already. Pair it again with this code?",
            "Telefonen er allerede tilknyttet. Vil du tilknytte den igen med denne kode?",
        ),
        "web_paired_as" => (
            "Paired as {name} until {date} (token {id})",
            "Tilknyttet som {name} indtil {date} (token {id})",
        ),
        "mouse_on" => ("Mouse navigation on", "Musenavigation til"),
        "mouse_off" => (
            "Mouse navigation off. Select text with your terminal.",
            "Musenavigation fra. Markér tekst i terminalen.",
        ),
        "copy_hint" => (
            "Select text with your terminal. Arrow keys scroll.",
            "Markér tekst i terminalen. Piletasterne ruller.",
        ),
        "terminal_required" => (
            "The interactive interface requires a terminal",
            "Den interaktive visning kræver en terminal",
        ),
        "terminal_too_small" => (
            "Enlarge the terminal to see all fields",
            "Gør terminalen større for at se alle felter",
        ),
        "help" => ("Help", "Hjælp"),
        "unbound" => ("unbound", "ingen genvej"),
        "editor_keys_hint" => (
            "Ctrl+Left/Right word | Shift select | Ctrl+Z/Y undo/redo",
            "Ctrl+Venstre/Højre ord | Shift markér | Ctrl+Z/Y fortryd/gentag",
        ),
        "discard_confirm" => ("Discard unsaved changes?", "Kassér ugemte ændringer?"),
        "keep_editing" => ("Keep editing", "Fortsæt redigering"),
        "no" => ("No", "Nej"),
        "yes" => ("Yes", "Ja"),
        "filter_hint" => (
            "Combine text, l:list, due:today, and s:done. #words are text.",
            "Kombiner tekst, l:liste, due:today og s:done. #ord er tekst.",
        ),
        "list_hint" => ("Enter a list name", "Skriv et listenavn"),
        "edit_short" => ("Edit", "Rediger"),
        "done_short" => ("Done", "Udført"),
        "cancel_short" => ("Cancel", "Annullér"),
        "trash_short" => ("Trash", "Slet"),
        "date_short" => ("Date", "Dato"),
        "undo_short" => ("Undo", "Fortryd"),
        "move_short" => ("Move", "Flyt"),
        "reorder_short" => ("Reorder", "Rækkefølge"),
        "scroll_short" => ("Scroll", "Rul"),
        "page_short" => ("Page", "Side"),
        "choose_short" => ("Choose", "Vælg"),
        "confirm_short" => ("Confirm", "Bekræft"),
        "clear_filter_short" => ("Clear filter", "Ryd filter"),
        "help_arrows" => ("Arrows", "Pile"),
        "help_tasks" => ("Task views", "Opgavevisninger"),
        "help_lists" => ("List picker", "Listevælger"),
        "help_editor" => ("Task editor", "Opgaveredigering"),
        "help_text" => ("Text editing", "Tekstredigering"),
        "help_forms" => ("Filter and list name", "Filter og listenavn"),
        "help_confirm" => ("Confirmations", "Bekræftelser"),
        "help_everywhere" => ("Everywhere", "Overalt"),
        "help_enter_saves" => (
            "Save from Title or Planned date",
            "Gem fra Titel eller Planlagt dato",
        ),
        "help_list_field" => ("Choose the draft's list", "Vælg kladdens liste"),
        "help_word_move" => ("Move by word", "Flyt et ord ad gangen"),
        "help_word_delete" => ("Delete a word", "Slet et ord"),
        "help_line_edges" => ("Start or end of the line", "Linjens start eller slutning"),
        "help_field_edges" => ("Start or end of the field", "Feltets start eller slutning"),
        "help_select" => ("Select text", "Markér tekst"),
        "help_select_all" => ("Select the whole field", "Markér hele feltet"),
        "help_undo_text" => ("Undo", "Fortryd"),
        "help_redo_text" => ("Redo", "Gentag"),
        "help_newline" => ("New line in Description", "Ny linje i Beskrivelse"),
        "help_choose_option" => ("Choose No or Yes", "Vælg Nej eller Ja"),
        "help_confirm_choice" => ("Confirm the choice", "Bekræft valget"),
        "help_yes_no" => ("Yes or No", "Ja eller Nej"),
        "help_cancel" => ("Cancel", "Annullér"),
        "help_delete_forever" => ("Delete forever in Trash", "Slet permanent i papirkurven"),
        "help_empty_trash_entry" => (
            "Empty Trash from the Trash entry",
            "Tøm papirkurven fra punktet Papirkurv",
        ),
        "calendar_weekdays" => ("Mo  Tu  We  Th  Fr  Sa  Su", "Ma  Ti  On  To  Fr  Lø  Sø"),
        "calendar_help" => ("Day / week in calendar", "Dag / uge i kalenderen"),
        "calendar_dates" => ("Days, weeks or weekday", "Dage, uger eller ugedag"),
        "action_plan" => ("Plan a task", "Planlæg en opgave"),
        "action_edit_title" => ("Edit title", "Rediger titel"),
        "action_new_related" => (
            "New task with same list and date",
            "Ny opgave med samme liste og dato",
        ),
        "action_mark" => ("Mark or unmark a task", "Markér eller fjern markering"),
        "action_repeat" => ("Repeat date or move", "Gentag dato eller flytning"),
        "action_fold" => ("Collapse or expand group", "Skjul eller vis gruppen"),
        "action_commands" => ("Search commands", "Søg i kommandoer"),
        "action_pick_date" => ("Open calendar", "Åbn kalender"),
        "action_pick_list" => ("Choose draft list", "Vælg liste til kladde"),
        "plan_short" => ("Plan", "Planlæg"),
        "mark_short" => ("Mark", "Markér"),
        "commands_short" => ("Commands", "Kommandoer"),
        "hidden_marks" => (
            "Some marked tasks are hidden. Clear the marks and select again.",
            "Nogle markerede opgaver er skjult. Fjern markeringerne og vælg igen.",
        ),
        "review_date" => (
            "The day changed. Check the date before applying.",
            "Dagen er skiftet. Kontrollér datoen, før du vælger.",
        ),
        "selection_changed" => (
            "Selection changed. Choose the command again.",
            "Valget er ændret. Vælg kommandoen igen.",
        ),
        "no_commands" => ("No matching commands", "Ingen matchende kommandoer"),
        "marked" => ("Marked", "Markeret"),
        "clear_marks" => ("Clear marks", "Fjern markeringer"),
        "finish_marks" => ("Clear the marks first.", "Fjern markeringerne først."),
        "tasks_changed" => ("Tasks changed", "Ændrede opgaver"),
        "no_repeat" => (
            "No date or move to repeat.",
            "Ingen dato eller flytning at gentage.",
        ),
        "date_examples" => (
            "Type +3, +2w, fri or a date",
            "Skriv +3, +2w, fri eller en dato",
        ),
        "calendar_moves" => ("h/l Day  j/k Week", "h/l Dag  j/k Uge"),
        "calendar_presets" => (
            "t Today  T Tomorrow  w Monday  x Clear",
            "t I dag  T I morgen  w Mandag  x Ryd",
        ),
        "in_days" => ("in {} days", "om {} dage"),
        "days_ago" => ("{} days ago", "for {} dage siden"),
        "action_up" => ("Move up", "Gå op"),
        "action_down" => ("Move down", "Gå ned"),
        "action_first" => (
            "Select first item, skipping Earlier",
            "Vælg første punkt, spring Tidligere over",
        ),
        "action_last" => (
            "Select last item, skipping done and cancelled",
            "Vælg sidste punkt, spring udførte og annullerede over",
        ),
        "action_page_up" => ("Page up", "Side op"),
        "action_page_down" => ("Page down", "Side ned"),
        "action_open" => ("Open", "Åbn"),
        "action_new_task" => ("New task", "Ny opgave"),
        "action_new_list" => ("New list", "Ny liste"),
        "action_rename_list" => ("Rename list", "Omdøb liste"),
        "action_lists" => ("Choose a list", "Vælg en liste"),
        "action_all_tasks" => ("Show all tasks", "Vis alle opgaver"),
        "action_history" => ("Show history", "Vis historik"),
        "action_reopen" => ("Reopen task", "Genåbn opgave"),
        "action_delete_list" => ("Delete list", "Slet liste"),
        "action_filter" => ("Filter tasks", "Filtrer opgaver"),
        "action_due_today" => ("Plan for today", "Planlæg til i dag"),
        "action_due_tomorrow" => ("Plan for tomorrow", "Planlæg til i morgen"),
        "action_due_next_week" => ("Plan for next Monday", "Planlæg til næste mandag"),
        "action_clear_due" => ("Clear planned date", "Fjern planlagt dato"),
        "next_monday" => ("Next Monday", "Næste mandag"),
        "clear_due" => ("Clear date", "Fjern dato"),
        "action_toggle_done" => ("Toggle done", "Skift udført"),
        "action_toggle_cancelled" => ("Toggle cancelled", "Skift annulleret"),
        "action_trash" => ("Move to Trash", "Flyt til papirkurv"),
        "action_restore" => ("Restore", "Gendan"),
        "action_empty_trash" => ("Empty Trash", "Tøm papirkurven"),
        "action_move_up" => ("Reorder up", "Flyt op i rækkefølgen"),
        "action_move_down" => ("Reorder down", "Flyt ned i rækkefølgen"),
        "action_move_task" => ("Move to another list", "Flyt til en anden liste"),
        "action_undo" => ("Undo the last task action", "Fortryd seneste handling"),
        "action_help" => ("Show help", "Vis hjælp"),
        "action_quit" => ("Quit", "Afslut"),
        "action_back" => ("Back", "Tilbage"),
        "action_save" => ("Save and close", "Gem og luk"),
        "action_discard" => ("Discard edits", "Kassér ændringer"),
        "action_next_field" => ("Next field", "Næste felt"),
        "action_previous_field" => ("Previous field", "Forrige felt"),
        "action_apply" => ("Apply", "Anvend"),
        "action_close" => ("Close view", "Luk visning"),
        "action_refresh" => ("Refresh data", "Opdater data"),
        "action_toggle_mouse" => (
            "Toggle mouse navigation",
            "Slå musenavigation til eller fra",
        ),
        "action_copy_text" => ("Show text for copying", "Vis tekst til kopiering"),
        "action_scroll_left" => ("Scroll text left", "Rul tekst til venstre"),
        "action_scroll_right" => ("Scroll text right", "Rul tekst til højre"),
        _ => ("Unknown label", "Ukendt tekst"),
    };
    match language {
        Language::En => english,
        Language::Da => danish,
    }
}

/// Localizes Husker diagnostics while retaining unknown library and OS details.
/// The message for a failed sync: what failed, and that local changes are safe.
pub fn sync_failure_message(language: Language, kind: FailureKind) -> String {
    let reason = match kind {
        FailureKind::Offline => "sync_offline",
        FailureKind::Denied => "sync_denied",
        FailureKind::Rejected => "sync_rejected",
        FailureKind::Incompatible => "sync_incompatible",
        FailureKind::Invalid => "sync_invalid",
        FailureKind::Busy => "sync_busy",
        FailureKind::Local => "sync_local",
    };
    format!(
        "{} {} {}",
        tr(language, "sync_failed"),
        tr(language, reason),
        tr(language, "sync_kept_local")
    )
}

pub fn error_message(language: Language, error: &anyhow::Error) -> String {
    if language == Language::En {
        return format!("{error:#}");
    }
    error
        .chain()
        .map(|cause| danish_error(&cause.to_string()))
        .collect::<Vec<_>>()
        .join(": ")
}

fn danish_error(message: &str) -> String {
    let translated = match message {
        "A list name cannot be empty." => "Et listenavn må ikke være tomt.",
        "The default list cannot be deleted." => "Standardlisten kan ikke slettes.",
        "Only open tasks can be reordered." => "Kun åbne opgaver kan ændre rækkefølge.",
        "The due date is outside the supported calendar range." => {
            "Den planlagte dato ligger uden for det understøttede datointerval."
        }
        "The configuration file is read-only." => "Konfigurationsfilen er skrivebeskyttet.",
        "The configuration changed while saving. Try again." => {
            "Konfigurationen blev ændret under lagring. Prøv igen."
        }
        "A list-scoped store cannot create, rename, reorder, or delete lists." => {
            "Et lager begrænset til én liste kan ikke oprette, omdøbe, flytte eller slette lister."
        }
        "A list-scoped store cannot delete tasks permanently." => {
            "Et lager begrænset til én liste kan ikke slette opgaver permanent."
        }
        "A task title cannot be empty." => "En opgavetitel må ikke være tom.",
        "Selected text contains a null character." => "Den markerede tekst indeholder et nultegn.",
        "A list with that name already exists." => "Der findes allerede en liste med det navn.",
        "Trash and Papirkurv are reserved list names." => {
            "Trash og Papirkurv er reserverede listenavne."
        }
        "Select two different tasks to reorder." => {
            "Vælg to forskellige opgaver for at ændre rækkefølgen."
        }
        "Tasks in Trash cannot be changed together." => {
            "Opgaver i papirkurven kan ikke ændres samlet."
        }
        "Tasks in Trash cannot be reordered." => "Opgaver i papirkurven kan ikke ændre rækkefølge.",
        "Reorder tasks within the same date or undated group." => {
            "Flyt opgaver inden for samme dato eller gruppen Engang."
        }
        "Reorder tasks within the same open or closed category." => {
            "Flyt opgaver inden for samme åbne eller afsluttede kategori."
        }
        "Unclosed quoted filter value." => "Filterværdien mangler et afsluttende anførselstegn.",
        "A filter term cannot be empty." => "Et filterudtryk må ikke være tomt.",
        "The database contains unversioned tables. No changes were made." => {
            "Databasen indeholder tabeller uden versionsnummer. Ingen ændringer blev gemt."
        }
        _ => "",
    };
    if !translated.is_empty() {
        return translated.into();
    }
    if let Some(id) = between(
        message,
        "Task ",
        " changed in another process. Reload it before saving.",
    ) {
        return format!("Opgave {id} er ændret i en anden proces. Indlæs den igen, før du gemmer.");
    }
    if let Some(id) = between(
        message,
        "Task ",
        " changed since the last action. Nothing was undone.",
    ) {
        return format!("Opgave {id} er ændret siden den seneste handling. Intet blev fortrudt.");
    }
    if let Some(path) = between(message, "Could not save language to configuration '", "'.") {
        return format!("Kunne ikke gemme sproget i konfigurationen '{path}'.");
    }
    if let Some(id) = between(message, "Task ", " does not exist.") {
        return format!("Opgave {id} findes ikke.");
    }
    if let Some(id) = between(message, "List ", " does not exist.") {
        return format!("Liste {id} findes ikke.");
    }
    if let Some(value) = between(
        message,
        "Invalid date '",
        "'. Use YYYY-MM-DD, YYYYMMDD, YYMMDD, or MMDD.",
    ) {
        return format!("Ugyldig dato '{value}'. Brug YYYY-MM-DD, YYYYMMDD, YYMMDD eller MMDD.");
    }
    if let Some(value) = between(
        message,
        "Invalid date '",
        "'. Use a valid date in YYYY-MM-DD format.",
    ) {
        return format!("Ugyldig dato '{value}'. Brug en gyldig dato i formatet YYYY-MM-DD.");
    }
    if let Some(value) = between(
        message,
        "Unknown status '",
        "'. Use open, done, cancelled, or all.",
    ) {
        return format!("Ukendt status '{value}'. Brug open, done, cancelled eller all.");
    }
    if let Some(value) = between(message, "Unknown filter '", "'. Use l:, due:, or s:.") {
        return format!("Ukendt filter '{value}'. Brug l:, due: eller s:.");
    }
    if let Some(value) = between(message, "The '", "' filter needs a value.") {
        return format!("Filteret '{value}' kræver en værdi.");
    }
    if let Some(value) = between(message, "The '", "' filter may appear only once.") {
        return format!("Filteret '{value}' må kun bruges én gang.");
    }
    if let Some(value) = between(
        message,
        "Unsupported escape '",
        "'. Escape only quotes and backslashes.",
    ) {
        return format!(
            "Ukendt escape-sekvens '{value}'. Brug kun escape til anførselstegn og omvendte skråstreger."
        );
    }
    if let Some(value) = message.strip_prefix("Cannot open database ") {
        return format!("Kan ikke åbne databasen {value}");
    }
    if let Some(value) = between(
        message,
        "Unsupported database schema version ",
        ". This Husker supports version 5.",
    ) {
        return format!(
            "Databaseversion {value} understøttes ikke. Denne Husker understøtter version 5."
        );
    }
    if let Some(version) = between(
        message,
        "Database schema version ",
        " needs an upgrade. Open this profile with writable Husker before connecting read-only.",
    ) {
        return format!(
            "Databaseversion {version} skal opgraderes. Åbn profilen med skriveadgang i Husker, før du forbinder med læseadgang."
        );
    }
    message.into()
}

fn between<'a>(text: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    text.strip_prefix(prefix)?.strip_suffix(suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_values_are_stable() {
        assert_eq!("da".parse::<Language>().unwrap(), Language::Da);
        assert_eq!(Language::En.to_string(), "en");
        assert!("dk".parse::<Language>().is_err());
        assert_eq!(tr(Language::Da, "undated"), "Engang");
        assert_eq!(tr(Language::En, "undated"), "Sometime");
    }

    #[test]
    fn application_errors_keep_values_and_unknown_causes() {
        let conflict =
            anyhow::anyhow!("Task 42 changed in another process. Reload it before saving.");
        assert_eq!(
            error_message(Language::Da, &conflict),
            "Opgave 42 er ændret i en anden proces. Indlæs den igen, før du gemmer."
        );
        let date = crate::query::Query::parse("due:2026-02-30").unwrap_err();
        assert!(error_message(Language::Da, &date).contains("Ugyldig dato '2026-02-30'"));
        let duplicate = crate::query::Query::parse("l:one l:two").unwrap_err();
        assert!(error_message(Language::Da, &duplicate).contains("'l:'"));
        assert!(!error_message(Language::Da, &duplicate).contains("filter may"));
        let external = anyhow::anyhow!("OS error 123");
        assert_eq!(error_message(Language::Da, &external), "OS error 123");
        let null_text = anyhow::anyhow!("Selected text contains a null character.");
        assert_eq!(
            error_message(Language::Da, &null_text),
            "Den markerede tekst indeholder et nultegn."
        );
    }

    #[test]
    fn editor_date_errors_explain_compact_formats_without_changing_query_errors() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 8).unwrap();
        let error = crate::editor_date::parse_editor_date("0230", today).unwrap_err();
        assert_eq!(
            error_message(Language::En, &error),
            "Invalid date '0230'. Use YYYY-MM-DD, YYYYMMDD, YYMMDD, or MMDD."
        );
        assert_eq!(
            error_message(Language::Da, &error),
            "Ugyldig dato '0230'. Brug YYYY-MM-DD, YYYYMMDD, YYMMDD eller MMDD."
        );
        let query_error = crate::query::parse_date("0230").unwrap_err();
        assert_eq!(
            error_message(Language::Da, &query_error),
            "Ugyldig dato '0230'. Brug en gyldig dato i formatet YYYY-MM-DD."
        );
    }
}
