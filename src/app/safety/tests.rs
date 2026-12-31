use super::*;
use crate::config::{Language, Repository};
use std::path::PathBuf;

fn app(n: usize) -> App {
    let mut app = App::new();
    app.prefs.language = Language::English;
    app.repos = (0..n)
        .map(|i| Repository {
            name: format!("r{i}"),
            path: PathBuf::from(format!("/nonexistent/gdt-safety-{i}")),
            group: None,
        })
        .collect();
    app.busy.clear();
    app.error = None;
    app.status.clear();
    app
}

fn press(app: &mut App, c: char) {
    app.handle_key(KeyEvent::from(KeyCode::Char(c)));
}

fn with(app: &mut App, c: char, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(KeyCode::Char(c), modifiers));
}

fn finish(app: &mut App, index: usize, ok: bool, text: &str) {
    app.apply_msg_for_test(Msg::OpDone {
        ok,
        text: text.into(),
        repo_index: Some(index),
    });
}

#[test]
fn a_letter_held_with_ctrl_or_alt_is_not_the_letter() {
    let mut app = app(2);
    for modifiers in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
        for c in "dDpPfFqasStn".chars() {
            with(&mut app, c, modifiers);
        }
    }
    assert!(app.confirm.is_none() && app.input.is_none() && !app.should_quit);
    assert!(app.busy.is_empty());
    assert_eq!(app.screen, Screen::Home);

    press(&mut app, 'd');
    with(&mut app, 'y', KeyModifiers::CONTROL);
    assert_eq!(app.repos.len(), 2, "Ctrl+Y must not answer yes");
    assert!(app.confirm.is_some());
    with(&mut app, 'c', KeyModifiers::CONTROL);
    assert!(app.confirm.is_none() && !app.should_quit);
}

#[test]
fn altgr_types_and_ctrl_h_is_backspace() {
    let mut app = app(1);
    press(&mut app, '/');
    press(&mut app, 'x');
    with(&mut app, '[', KeyModifiers::CONTROL | KeyModifiers::ALT);
    assert_eq!(app.home_filter, "x[");
    with(&mut app, 'h', KeyModifiers::CONTROL);
    assert_eq!(app.home_filter, "x");
}

#[test]
fn a_paste_is_text_or_nothing() {
    let mut app = app(2);
    app.handle_paste("Pyd\nq");
    assert!(app.confirm.is_none() && !app.should_quit && app.busy.is_empty());
    assert!(app.status.contains("Paste ignored"));

    // An open question is not a text field.
    press(&mut app, 'd');
    app.handle_paste("y");
    assert_eq!(app.repos.len(), 2);
    press(&mut app, 'n');

    press(&mut app, 'a');
    app.handle_paste("  /srv/my\trepo\u{1b}\n");
    assert_eq!(app.input_buf(), "/srv/my repo");
    assert!(app.input.is_some(), "the newline must not submit");
    app.handle_paste(&"x".repeat(MAX_PASTE_CHARS + 1));
    assert!(app.status.contains("too long"));
}

#[test]
fn bulk_pull_asks_and_names_what_it_would_touch() {
    let mut app = app(3);
    app.home_filter = "r1".into();
    app.home_rows.insert(
        1,
        HomeRow {
            dirty: 4,
            ..Default::default()
        },
    );
    press(&mut app, 'P');
    let view = app.confirm_view().unwrap();
    assert_eq!(view.targets, ["r1  (4 uncommitted)"]);
    assert!(app.busy.is_empty());
    press(&mut app, 'n');
    assert!(app.busy.is_empty());

    press(&mut app, 'P');
    press(&mut app, 'y');
    assert_eq!(app.running_ops(), 1);
    assert!(app.is_syncing(1));
}

#[test]
fn a_repository_is_not_pulled_twice_at_once() {
    let mut app = app(1);
    app.busy.insert(0, Activity::Fetch);
    for c in ['p', 'P', 'F'] {
        press(&mut app, c);
        assert_eq!(app.busy[&0], Activity::Fetch);
        assert!(app.confirm.is_none());
        assert!(app.status.contains("Already running"), "{}", app.status);
    }
}

#[test]
fn quitting_asks_only_while_something_is_running() {
    let mut app = app(2);
    app.busy.insert(1, Activity::Pull);
    press(&mut app, 'q');
    assert!(!app.should_quit);
    assert_eq!(app.confirm_view().unwrap().targets, ["pull: r1"]);
    // Nothing left to ask about once it finishes.
    finish(&mut app, 1, true, "ok");
    assert!(app.confirm.is_none());

    app.busy.insert(1, Activity::Pull);
    with(&mut app, 'c', KeyModifiers::CONTROL);
    assert!(!app.should_quit);
    with(&mut app, 'c', KeyModifiers::CONTROL);
    assert!(app.should_quit, "a second Ctrl+C always gets out");

    let mut app = self::app(1);
    app.busy.insert(0, Activity::Refresh);
    press(&mut app, 'q');
    assert!(app.should_quit, "a refresh changes nothing");
}

#[test]
fn nothing_is_unregistered_while_results_are_addressed_by_row() {
    let mut app = app(2);
    app.busy.insert(1, Activity::Pull);
    press(&mut app, 'd');
    assert!(app.confirm.is_none() && app.error.is_some());
    // Also when the pull started after the question was asked.
    app.confirm = Some(Confirm::DeleteRepo(0));
    press(&mut app, 'y');
    assert_eq!(app.repos.len(), 2);
}

#[test]
fn a_bulk_result_counts_and_keeps_every_failure() {
    let mut app = app(3);
    for i in 0..3 {
        app.busy.insert(i, Activity::Pull);
    }
    finish(&mut app, 0, false, "From host:x\nfatal: no route");
    assert_eq!(app.status, "1/3 finished, 1 failed  (X to cancel)");
    finish(&mut app, 1, true, "ok");
    finish(&mut app, 2, true, "ok");
    assert_eq!(app.error.as_deref(), Some("2 succeeded, 1 failed: r0"));

    // The row reload that follows re-reports a failure already on its row.
    let row = |app: &mut App| {
        app.apply_msg_for_test(Msg::HomeLoaded {
            generation: app.home_gen.load(std::sync::atomic::Ordering::Relaxed),
            seq: u64::MAX,
            index: 0,
            row: Err("gone".into()),
        });
    };
    app.home_rows.insert(
        0,
        HomeRow {
            error: Some("gone".into()),
            ..Default::default()
        },
    );
    row(&mut app);
    assert_eq!(app.error.as_deref(), Some("2 succeeded, 1 failed: r0"));

    let text = crate::ui::tests::render_to_text(&app, 100, 24);
    assert!(text.contains("[!: details] 2 succeeded"), "{text}");
    press(&mut app, '!');
    let text = crate::ui::tests::render_to_text(&app, 100, 24);
    assert!(
        text.contains("✗ r0") && text.contains("fatal: no route"),
        "{text}"
    );
    press(&mut app, 'q');
    assert!(!app.op_details && !app.should_quit);
}

#[test]
fn stash_operations_ask_and_do_not_overlap() {
    let mut app = app(1);
    app.confirm = Some(Confirm::ApplyStash {
        repo_idx: 0,
        stash_ref: "stash@{0}".into(),
        stash_hash: "abc".into(),
        label: "stash@{0}: WIP".into(),
    });
    assert_eq!(app.confirm_view().unwrap().targets, ["stash@{0}: WIP"]);
    press(&mut app, 'y');
    assert_eq!(app.running_ops(), 1);
    assert!(!app.begin_stash_op(0));
    app.apply_msg_for_test(Msg::OpDone {
        ok: false,
        text: String::new(),
        repo_index: None,
    });
    assert_eq!(app.running_ops(), 0);
    assert_eq!(app.error.as_deref(), Some("Failed without a message."));
}

#[test]
fn the_headline_is_the_reason_not_the_preamble() {
    for (text, want) in [
        (
            "Auto-merging a\nCONFLICT (content): Merge conflict in a\nFrom x",
            "CONFLICT (content): Merge conflict in a",
        ),
        ("From host:x\n * branch\nfatal: nope", "fatal: nope"),
        (
            "Updating 1..2\nFast-forward\n a | 2 +-\n 1 file changed, 1 insertion(+)",
            "1 file changed, 1 insertion(+)",
        ),
        ("\n plain \n", "plain"),
        ("", ""),
    ] {
        assert_eq!(headline(text), want);
    }
}

#[test]
fn the_dialog_always_shows_how_to_answer() {
    for language in [Language::English, Language::Japanese] {
        let mut app = app(40);
        app.prefs.language = language;
        app.confirm = Some(Confirm::BulkPull((0..40).collect()));
        for (w, h) in [(100, 30), (80, 24), (40, 10), (30, 6)] {
            let text = crate::ui::tests::render_to_text(&app, w, h);
            assert!(
                text.contains("(n)") && text.contains("(y)"),
                "{w}x{h}\n{text}"
            );
        }
        for (w, h) in [(1, 1), (10, 3), (15, 4)] {
            crate::ui::tests::render_to_text(&app, w, h);
        }
        let keys: Vec<_> = app.footer_hints().into_iter().map(|h| h.0).collect();
        assert_eq!(keys, ["←/→ enter", "y", "n/esc"]);
    }
}

#[test]
fn enter_cancels_until_the_action_is_chosen() {
    let mut app = app(2);
    let enter = KeyEvent::from(KeyCode::Enter);
    press(&mut app, 'P');
    app.handle_key(enter);
    assert!(app.confirm.is_none() && app.busy.is_empty());

    press(&mut app, 'P');
    app.handle_key(KeyEvent::from(KeyCode::Right));
    press(&mut app, 'n');
    // The next question starts on Cancel again.
    press(&mut app, 'P');
    app.handle_key(enter);
    assert!(app.busy.is_empty());

    press(&mut app, 'P');
    app.handle_key(KeyEvent::from(KeyCode::Tab));
    app.handle_key(enter);
    assert_eq!(app.running_ops(), 2);
}

#[test]
fn the_buttons_can_be_clicked_and_nothing_else_answers() {
    let mut app = app(2);
    press(&mut app, 'P');
    crate::ui::tests::render_to_text(&app, 100, 24);
    let [cancel, action] = app.confirm_buttons.get();
    app.handle_mouse_click(cancel.x, cancel.y - 1);
    assert!(app.confirm.is_some());
    app.handle_mouse_click(cancel.x, cancel.y);
    assert!(app.confirm.is_none() && app.busy.is_empty());

    press(&mut app, 'P');
    app.handle_mouse_click(action.x, action.y);
    assert_eq!(app.running_ops(), 2);
}

#[test]
fn cancelled_operations_are_not_reported_as_failures() {
    let mut app = app(3);
    press(&mut app, 'X');
    assert!(app.status.contains("No pull or fetch"), "{}", app.status);
    for i in 0..3 {
        app.busy.insert(i, Activity::Fetch);
    }
    let token = Arc::clone(&app.sync_cancel);
    press(&mut app, 'X');
    assert!(token.load(Ordering::Relaxed));
    finish(&mut app, 0, true, "ok");
    finish(&mut app, 1, false, crate::git::CANCELLED);
    finish(&mut app, 2, false, crate::git::CANCELLED);
    assert_eq!(app.status, "1 succeeded, 0 failed, 2 cancelled");
    assert!(app.error.is_none());
    assert_eq!(app.op_results[1].text, "Cancelled.");

    // What is started next is not cancelled along with them.
    app.start_sync(&[0], Activity::Fetch);
    assert!(!app.sync_cancel.load(Ordering::Relaxed));
}
