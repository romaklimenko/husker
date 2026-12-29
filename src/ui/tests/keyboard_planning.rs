use super::*;

fn press(app: &mut App, store: &mut Store, config: &Config, keys: &str) {
    for c in keys.chars() {
        let code = match c {
            '\n' => KeyCode::Enter,
            '\x1b' => KeyCode::Esc,
            '\t' => KeyCode::Tab,
            '\x08' => KeyCode::Backspace,
            _ => KeyCode::Char(c),
        };
        assert!(!app.handle_key(key(code), store, config));
    }
}

#[test]
fn calendar_previews_then_applies_only_the_highlighted_date() {
    let (_directory, mut store, config) = fixture();
    let mut fields = input(1, "Review draft");
    fields.due = Some(parse_date("2026-12-10").unwrap());
    let task = store.create_task(&fields).unwrap();
    let day = parse_date("2026-12-29").unwrap();
    let mut app = App::new(&store, day).unwrap();
    let screen = rendered(&mut app, &config, 80, 24);
    for hint in [": Commands", "p Plan", "v Mark"] {
        assert!(screen.contains(hint), "{screen}");
    }
    press(&mut app, &mut store, &config, "pj");
    assert!(rendered(&mut app, &config, 80, 24).contains("2026-12-17"));
    press(&mut app, &mut store, &config, "\x1bp+3");
    let screen = rendered(&mut app, &config, 80, 24);
    assert!(screen.contains("January 2027") && screen.contains("[ 1]"));
    assert!(screen.contains("2027-01-01 Fri 2026-W53 · in 3 days"));
    assert_eq!(store.task(task.id).unwrap(), task);
    press(&mut app, &mut store, &config, "\nw");
    assert_eq!(
        store.task(task.id).unwrap().due,
        Some(parse_date("2027-01-04").unwrap())
    );
    press(&mut app, &mut store, &config, "u");
    assert_eq!(
        store.task(task.id).unwrap().due,
        Some(parse_date("2027-01-01").unwrap())
    );
    press(&mut app, &mut store, &config, "pwj\n");
    assert_eq!(
        store.task(task.id).unwrap().due,
        Some(parse_date("2027-01-11").unwrap())
    );
    press(&mut app, &mut store, &config, "p0230\n");
    assert!(matches!(app.screen, Screen::Calendar(_)));
    for (width, height) in [(38, 10), (80, 24), (100, 40)] {
        let screen = rendered(&mut app, &config, width, height);
        assert!(
            screen.contains("0230") && screen.contains("Invalid date"),
            "{screen}"
        );
    }
    press(&mut app, &mut store, &config, "\x08\x0828\n");
    assert_eq!(
        store.task(task.id).unwrap().due,
        Some(parse_date("2026-02-28").unwrap())
    );
    press(&mut app, &mut store, &config, "px\n");
    assert_eq!(store.task(task.id).unwrap().due, None);
}

#[test]
fn pickers_preserve_draft_focus_cursor_selection_and_undo() {
    let (_directory, mut store, config) = fixture();
    let work = store.create_list("Work").unwrap();
    let task = store.create_task(&input(1, "Original")).unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, "e");
    assert!(matches!(&app.screen, Screen::Editor(editor) if editor.active == TITLE));
    press(&mut app, &mut store, &config, "\x1b\n");
    app.paste("Unsaved text");
    app.handle_key(ctrl('a'), &mut store, &config);
    let Screen::Editor(editor) = &app.screen else {
        panic!()
    };
    let original = editor.fields.clone();
    app.handle_key(ctrl('l'), &mut store, &config);
    press(&mut app, &mut store, &config, "wo\n");
    app.handle_key(ctrl('p'), &mut store, &config);
    press(&mut app, &mut store, &config, "+2w\x1b");
    let Screen::Editor(editor) = &app.screen else {
        panic!()
    };
    assert_eq!(editor.active, DESCRIPTION);
    assert_eq!(editor.fields[DESCRIPTION], original[DESCRIPTION]);
    assert_eq!(editor.fields[DUE], original[DUE]);
    assert_eq!(editor.selected_list_id(), Some(work.id));
    app.handle_key(ctrl('p'), &mut store, &config);
    app.paste("fri");
    press(&mut app, &mut store, &config, "\n");
    let Screen::Editor(editor) = &app.screen else {
        panic!()
    };
    assert_eq!(editor.active, DESCRIPTION);
    assert_eq!(editor.fields[DESCRIPTION], original[DESCRIPTION]);
    assert_eq!(editor.fields[DUE].text, "2026-11-13");
    assert_eq!(store.task(task.id).unwrap(), task);
    app.handle_key(key(KeyCode::BackTab), &mut store, &config);
    app.handle_key(ctrl('z'), &mut store, &config);
    assert!(matches!(&app.screen, Screen::Editor(editor) if editor.fields[DUE].text.is_empty()));
    app.paste("0230");
    assert!(rendered(&mut app, &config, 80, 24).contains("Invalid date"));
    app.handle_key(ctrl('p'), &mut store, &config);
    press(&mut app, &mut store, &config, "+3\n");
    app.handle_key(ctrl('s'), &mut store, &config);
    let saved = store.task(task.id).unwrap();
    assert_eq!(saved.description, "Unsaved text");
    assert_eq!(saved.due, Some(parse_date("2026-11-11").unwrap()));
    assert_eq!(saved.list_id, work.id);
    press(&mut app, &mut store, &config, "o");
    let Screen::Editor(editor) = &app.screen else {
        panic!()
    };
    assert_eq!(editor.active, TITLE);
    assert_eq!(editor.selected_list_id(), Some(work.id));
    assert_eq!(editor.fields[DUE].text, "2026-11-11");
    assert!(editor.fields[TITLE].text.is_empty() && editor.fields[DESCRIPTION].text.is_empty());
    assert!(!editor.is_dirty());
}

#[test]
fn capture_and_repeat_use_the_confirmed_date_or_destination() {
    let (_directory, mut store, config) = fixture();
    let work = store.create_list("Work").unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, "nReview draft");
    app.handle_key(ctrl('l'), &mut store, &config);
    press(&mut app, &mut store, &config, "wo\n");
    app.handle_key(ctrl('p'), &mut store, &config);
    press(&mut app, &mut store, &config, "+3\n");
    app.handle_key(ctrl('s'), &mut store, &config);
    let first = store.tasks().unwrap().remove(0);
    assert_eq!(first.list_id, work.id);
    assert_eq!(first.due, Some(parse_date("2026-11-11").unwrap()));
    assert_eq!(app.repeat, Some(TaskEdit::Due(first.due)));
    let other = store.create_task(&input(1, "Other")).unwrap();
    app.refresh(&store).unwrap();
    app.select_task_id(Some(first.id));
    press(&mut app, &mut store, &config, "p+4\n");
    let due = store.task(first.id).unwrap().due;
    app.select_task_id(Some(other.id));
    app.handle_key_on_date(
        key(KeyCode::Char('.')),
        &mut store,
        &config,
        today().succ_opt().unwrap(),
    );
    assert_eq!(store.task(other.id).unwrap().due, due);
    press(&mut app, &mut store, &config, "u");
    assert_eq!(store.task(other.id).unwrap().due, None);
    app.select_task_id(Some(other.id));
    press(&mut app, &mut store, &config, "mwo\n");
    let third = store.create_task(&input(1, "Third")).unwrap();
    app.refresh(&store).unwrap();
    app.select_task_id(Some(third.id));
    press(&mut app, &mut store, &config, ".");
    assert_eq!(store.task(third.id).unwrap().list_id, work.id);
    press(&mut app, &mut store, &config, "u");
    assert_eq!(store.task(third.id).unwrap().list_id, 1);
}

#[test]
fn marks_apply_one_undoable_change_to_only_the_marked_rows() {
    let (_directory, mut store, config) = fixture();
    let work = store.create_list("Work").unwrap();
    let tasks = ["One", "Two", "Three"].map(|title| store.create_task(&input(1, title)).unwrap());
    let mut app = App::new(&store, today()).unwrap();
    for keys in ["T", "p+3\n", "mwo\n", " "] {
        app.select_task_id(Some(tasks[0].id));
        press(&mut app, &mut store, &config, "vjvjd");
        let text = rendered(&mut app, &config, 80, 24);
        assert!(
            text.contains("Marked 2") && text.matches("* [ ]").count() == 2,
            "{text}"
        );
        press(&mut app, &mut store, &config, keys);
        assert!(app.marks.is_empty());
        for original in &tasks[..2] {
            let task = store.task(original.id).unwrap();
            match keys {
                "T" => assert_eq!(task.due, today().succ_opt()),
                "p+3\n" => assert_eq!(task.due, Some(parse_date("2026-11-11").unwrap())),
                "mwo\n" => assert_eq!(task.list_id, work.id),
                " " => assert_eq!(task.status, Status::Done),
                _ => unreachable!(),
            }
        }
        assert_eq!(store.task(tasks[2].id).unwrap(), tasks[2]);
        press(&mut app, &mut store, &config, "u");
        for task in &tasks {
            let mut actual = store.task(task.id).unwrap();
            actual.version = task.version;
            assert_eq!(actual, *task);
        }
    }
    press(&mut app, &mut store, &config, "v\x1b");
    assert!(app.marks.is_empty());
}

#[test]
fn calendar_never_retargets_a_stale_task_after_refresh() {
    let (directory, mut store, config) = fixture();
    let first = store.create_task(&input(1, "First")).unwrap();
    let second = store.create_task(&input(1, "Second")).unwrap();
    let mut other = Store::open(&directory.path().join("tasks.db")).unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, "p+3");
    let changed = other.set_deleted(first.id, first.version, true).unwrap();
    app.refresh(&store).unwrap();
    press(&mut app, &mut store, &config, "\n");
    assert!(app.message.as_ref().unwrap().is_error);
    assert_eq!(store.task(first.id).unwrap(), changed);
    assert_eq!(store.task(second.id).unwrap(), second);
}

#[test]
fn folds_are_selectable_without_exposing_a_hidden_task_to_writes() {
    let (_directory, mut store, config) = fixture();
    let mut item = input(1, "A");
    item.due = Some(today());
    let first = store.create_task(&item).unwrap();
    item.title = "B".into();
    let second = store.create_task(&item).unwrap();
    let third = store.create_task(&input(1, "C")).unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, "jz");
    assert!(app.selected_task().is_none());
    let screen = rendered(&mut app, &config, 80, 24);
    assert!(
        screen.contains("> + Today") && !screen.contains("[Inbox] B"),
        "{screen}"
    );
    press(&mut app, &mut store, &config, "d tpm");
    assert!(matches!(app.screen, Screen::Navigation));
    assert_eq!(store.task(first.id).unwrap(), first);
    assert_eq!(store.task(second.id).unwrap(), second);
    press(&mut app, &mut store, &config, "j");
    assert_eq!(app.selected_task().unwrap().id, third.id);
    press(&mut app, &mut store, &config, "/\x1b");
    assert_eq!(app.selected_task().unwrap().id, third.id);
    press(&mut app, &mut store, &config, "kzjzkz");
    assert_eq!(app.selected_task().unwrap().id, first.id);
    press(&mut app, &mut store, &config, "/\x1b");
    assert!(app.folded.is_empty());
    assert_eq!(app.visible.len(), 3);
}

#[test]
fn palette_and_help_use_localized_commands_and_effective_keys() {
    let (_directory, mut store, _) = fixture();
    store.create_task(&input(1, "A")).unwrap();
    let mut app = App::new(&store, today()).unwrap();
    for language in ["en", "da"] {
        let config = Config::from_toml(&format!(
            "language = '{language}'\n[keys]\nplan = ['f8']\npick_list = ['ctrl+b']"
        ))
        .unwrap();
        press(&mut app, &mut store, &config, ":zzzz\n");
        assert!(rendered(&mut app, &config, 80, 24).contains(tr(config.language, "no_commands")));
        press(&mut app, &mut store, &config, "\x1b:plan");
        let text = rendered(&mut app, &config, 80, 24);
        assert!(
            text.contains(tr(config.language, "action_plan")) && text.contains("F8"),
            "{text}"
        );
        press(&mut app, &mut store, &config, "\n");
        assert!(matches!(app.screen, Screen::Calendar(_)));
        press(&mut app, &mut store, &config, "\x1be");
        let screen = rendered(&mut app, &config, 80, 24);
        assert!(
            screen.contains("Ctrl+B") && screen.contains("Ctrl+P"),
            "{screen}"
        );
        press(&mut app, &mut store, &config, "\x1b");
        let help = help_lines(&config, HelpOrigin::Tasks);
        for action in [
            Action::Plan,
            Action::Mark,
            Action::NewRelated,
            Action::Fold,
            Action::Commands,
            Action::Repeat,
            Action::EditTitle,
            Action::PickDate,
            Action::PickList,
        ] {
            let label = tr(config.language, &format!("action_{}", action.name()));
            assert!(
                help.iter().any(|line| line.to_string().contains(label)
                    && line.to_string().contains(&config.keys_for(action))),
                "{label}"
            );
        }
    }
}

#[test]
fn midnight_cannot_apply_a_different_date_without_a_new_preview() {
    let (_directory, mut store, config) = fixture();
    let task = store.create_task(&input(1, "Original")).unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, "p+3");
    assert!(rendered(&mut app, &config, 80, 24).contains("2026-11-11"));
    app.handle_key_on_date(
        key(KeyCode::Enter),
        &mut store,
        &config,
        today().succ_opt().unwrap(),
    );
    assert!(rendered(&mut app, &config, 80, 24).contains("2026-11-12"));
    assert_eq!(store.task(task.id).unwrap(), task);
    press(&mut app, &mut store, &config, "\n");
    assert_eq!(
        store.task(task.id).unwrap().due,
        Some(parse_date("2026-11-12").unwrap())
    );
}

#[test]
fn keyboard_controls_in_popups_take_priority_over_custom_global_keys() {
    let (_directory, mut store, _) = fixture();
    store.create_task(&input(1, "Draft")).unwrap();
    let config =
        Config::from_toml("russian_navigation = true\n[keys]\nrefresh = ['backspace']").unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, ":planx\x08\n+4\x083");
    assert!(rendered(&mut app, &config, 80, 24).contains("2026-11-11"));
    press(&mut app, &mut store, &config, "о");
    assert!(rendered(&mut app, &config, 80, 24).contains("2026-11-18"));
    press(&mut app, &mut store, &config, "\x1b");
    assert!(!app.sync_requested);
}

#[test]
fn hidden_marks_block_the_whole_change_even_with_a_picker_open() {
    let (_directory, mut store, config) = fixture();
    let mut item = input(1, "Hidden");
    item.due = Some(today());
    let first = store.create_task(&item).unwrap();
    let second = store.create_task(&input(1, "today")).unwrap();
    let danish = Config::from_toml("language = 'da'").unwrap();
    for (open, apply) in [("", "T"), ("p+3", "\n"), ("", " ")] {
        let mut app = App::new(&store, today()).unwrap();
        press(&mut app, &mut store, &config, "/today\nvjv");
        assert_eq!(app.marks.len(), 2);
        press(&mut app, &mut store, &config, open);
        app.set_language(Language::Da);
        assert!(app.has_hidden_marks());
        press(&mut app, &mut store, &danish, apply);
        assert!(message(&app).contains(tr(Language::Da, "hidden_marks")));
        assert_eq!(store.task(first.id).unwrap(), first);
        assert_eq!(store.task(second.id).unwrap(), second);
        press(&mut app, &mut store, &danish, "\x1b");
        assert!(app.marks.is_empty());
    }
}

#[test]
fn folded_destinations_expand_and_closing_selects_an_actual_open_task() {
    let (_directory, mut store, config) = fixture();
    let mut item = input(1, "First");
    item.due = Some(today());
    let first = store.create_task(&item).unwrap();
    item.due = today().succ_opt();
    item.title = "Tomorrow".into();
    store.create_task(&item).unwrap();
    let last = store.create_task(&input(1, "Last")).unwrap();
    let mut app = App::new(&store, today()).unwrap();
    press(&mut app, &mut store, &config, "jzk ");
    assert_eq!(app.selected_task().unwrap().id, last.id);
    press(&mut app, &mut store, &config, "T");
    assert_eq!(app.selected_task().unwrap().id, last.id);
    assert!(app.folded.is_empty());
    assert_eq!(store.task(first.id).unwrap().status, Status::Done);
}
