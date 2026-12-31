use super::*;
use crate::config::{Language, Repository};
use crate::git::ChangedFile;
use std::path::PathBuf;

fn app(names: &[&str]) -> App {
    let mut app = App::new();
    app.prefs.language = Language::English;
    app.repos = names
        .iter()
        .map(|name| Repository {
            name: (*name).into(),
            path: PathBuf::from(format!("/nonexistent/gdt-nav-{name}")),
            group: None,
        })
        .collect();
    app.busy.clear();
    app.error = None;
    app.status.clear();
    app
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::from(code));
}

fn ctrl(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::CONTROL));
}

fn typed(app: &mut App, text: &str) {
    text.chars().for_each(|c| press(app, KeyCode::Char(c)));
}

fn file(path: &str) -> ChangedFile {
    ChangedFile {
        status: "M".into(),
        path: path.into(),
        old_path: None,
        additions: 0,
        deletions: 0,
    }
}

#[test]
fn a_line_is_edited_at_the_cursor() {
    let mut buf = String::from("/srv/日本/app");
    let mut cursor = 0;
    let mut key = |code, modifiers| {
        let changed = edit_line(&mut buf, &mut cursor, &KeyEvent::new(code, modifiers));
        (changed, with_cursor(&buf, cursor))
    };
    let (none, ctrl) = (KeyModifiers::NONE, KeyModifiers::CONTROL);
    assert_eq!(key(KeyCode::Left, ctrl).1, "/srv/日本/█app");
    assert_eq!(key(KeyCode::Left, none).1, "/srv/日本█/app");
    assert_eq!(key(KeyCode::Backspace, none).1, "/srv/日█/app");
    assert_eq!(key(KeyCode::Char('語'), none).1, "/srv/日語█/app");
    assert_eq!(key(KeyCode::Delete, none).1, "/srv/日語█app");
    assert_eq!(key(KeyCode::Char('w'), ctrl).1, "/srv/█app");
    assert_eq!(key(KeyCode::Right, ctrl).1, "/srv/app█");
    assert_eq!(key(KeyCode::Right, none), (Some(false), "/srv/app█".into()));
    assert_eq!(key(KeyCode::Delete, none).0, Some(false));
    assert_eq!(key(KeyCode::Home, none).1, "█/srv/app");
    assert_eq!(key(KeyCode::Backspace, none).0, Some(false));
    assert_eq!(key(KeyCode::Right, ctrl).1, "/srv█/app");
    assert_eq!(key(KeyCode::Char('k'), ctrl).1, "/srv█");
    assert_eq!(key(KeyCode::Char('u'), ctrl).1, "█");
    assert_eq!(key(KeyCode::Enter, none).0, None);
}

#[test]
fn a_new_prompt_starts_with_the_cursor_at_the_end() {
    let mut app = app(&["alpha"]);
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "lpha");
    press(&mut app, KeyCode::Home);
    typed(&mut app, "a");
    assert_eq!(app.home_filter, "alpha");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('e'));
    typed(&mut app, "2");
    assert_eq!(app.input_buf, "alpha2");
}

#[test]
fn an_absolute_path_replaces_the_prefilled_one() {
    for path in ["/srv/app", "~/app", "../app"] {
        let mut app = app(&["alpha"]);
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.input_buf, "./");
        typed(&mut app, path);
        let expected = if path.starts_with('.') {
            "./../app"
        } else {
            path
        };
        assert_eq!(app.input_buf, expected);
    }
}

#[test]
fn the_arrows_choose_a_match_and_enter_and_escape_keep_it() {
    let mut app = app(&["other", "api-one", "api-two", "api-three"]);
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, "api");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let chosen = app.filtered_home()[app.home_selected];
    assert_eq!(app.home_selected, 1);
    assert_eq!(app.home_filter, "api");
    press(&mut app, KeyCode::Esc);
    assert!(app.home_filter.is_empty());
    assert_eq!(app.filtered_home()[app.home_selected], chosen);
}

#[test]
fn pages_follow_the_visible_rows_and_stop_at_the_ends() {
    let names: Vec<String> = (0..60).map(|i| format!("r{i:02}")).collect();
    let mut app = app(&names.iter().map(String::as_str).collect::<Vec<_>>());
    app.home_table_bounds.set((3, 14));
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.home_selected, 9);
    ctrl(&mut app, KeyCode::Char('d'));
    assert_eq!(app.home_selected, 13);
    ctrl(&mut app, KeyCode::Char('u'));
    press(&mut app, KeyCode::PageUp);
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.home_selected, 0);
    press(&mut app, KeyCode::End);
    assert_eq!(app.home_selected, 59);
    press(&mut app, KeyCode::Home);
    assert_eq!(app.home_selected, 0);

    // Behind a question nothing moves.
    press(&mut app, KeyCode::Char('d'));
    ctrl(&mut app, KeyCode::Char('d'));
    assert_eq!((app.home_selected, app.repos.len()), (0, 60));
    assert!(app.confirm.is_some());
}

#[test]
fn a_list_keeps_its_place_when_moving_back_up() {
    let mut app = app(&["r"]);
    app.open_repo(0);
    app.repo_data = Some(crate::app::tools::tests::snapshot());
    app.repo_data.as_mut().unwrap().working_files =
        (0..100).map(|i| file(&format!("f{i:03}"))).collect();
    app.switch_tab(RepoTab::Status);
    press(&mut app, KeyCode::End);
    crate::ui::tests::render(&app, 100, 30);
    let bottom = app.list_viewport.get().offset;
    assert!(bottom > 0);
    press(&mut app, KeyCode::Up);
    crate::ui::tests::render(&app, 100, 30);
    assert_eq!(app.list_viewport.get().offset, bottom);
    // A taller terminal is filled rather than left with blank rows.
    crate::ui::tests::render(&app, 100, 50);
    let taller = app.list_viewport.get();
    assert_eq!(taller.offset + taller.height as usize, 100);
}

#[test]
fn a_tab_and_a_diff_return_to_where_they_were_left() {
    let mut app = app(&["r"]);
    app.open_repo(0);
    app.repo_data = Some(crate::app::tools::tests::snapshot());
    app.repo_data.as_mut().unwrap().working_files = vec![file("a"), file("b"), file("c")];
    app.switch_tab(RepoTab::Status);
    app.move_list(1);
    app.switch_tab(RepoTab::Tags);
    assert_eq!(app.list_selected, 0);
    app.switch_tab(RepoTab::Status);
    assert_eq!(app.list_selected, 1);

    press(&mut app, KeyCode::Enter);
    let diff = app.diff.as_mut().expect("a diff opened");
    diff.files = vec![file("a"), file("b"), file("c")];
    diff.file_idx = 2;
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.screen, app.list_selected), (Screen::Repo, 2));

    app.open_repo(0);
    assert!(app.tab_rows.is_empty());
}

#[test]
fn a_message_expires_but_an_error_stays() {
    let mut app = app(&["r"]);
    let start = Instant::now();
    app.status = "Copied".into();
    app.error = Some("broken".into());
    assert!(!app.expire_status(start));
    assert!(!app.expire_status(start + Duration::from_secs(5)));
    // A new message gets its own time.
    app.status = "Saved".into();
    assert!(!app.expire_status(start + Duration::from_secs(7)));
    assert!(!app.expire_status(start + Duration::from_secs(12)));
    assert!(app.expire_status(start + Duration::from_secs(14)));
    assert!(app.status.is_empty());
    assert_eq!(app.error.as_deref(), Some("broken"));
}

#[test]
fn a_reload_keeps_the_selected_entry_on_every_tab() {
    let branch = |name: &str| crate::git::BranchInfo {
        name: name.into(),
        ..crate::app::tools::tests::snapshot().branches[0].clone()
    };
    let mut app = app(&["r"]);
    app.open_repo(0);
    let mut data = crate::app::tools::tests::snapshot();
    data.branches = vec![branch("main"), branch("m2"), branch("m3")];
    data.working_files = vec![file("a"), file("b")];
    app.repo_data = Some(data.clone());
    app.switch_tab(RepoTab::Status);
    app.move_list(1);
    app.switch_tab(RepoTab::Branches);
    app.move_list(1);

    let load = |app: &mut App, data: &RepoSnapshot| {
        app.apply_msg_for_test(Msg::RepoLoaded {
            index: 0,
            data: Box::new(Ok(data.clone())),
        });
    };
    data.branches.insert(0, branch("aaa"));
    data.working_files.insert(0, file("0"));
    load(&mut app, &data);
    assert_eq!(app.list_selected, 2);
    // Also on the tab that is not open.
    app.switch_tab(RepoTab::Status);
    assert_eq!(app.list_selected, 2);
    app.switch_tab(RepoTab::Branches);

    // Gone: stay at the same height, within the list.
    data.branches.truncate(2);
    load(&mut app, &data);
    assert_eq!(app.list_selected, 1);
}
