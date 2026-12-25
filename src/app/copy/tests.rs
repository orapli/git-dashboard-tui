use super::*;
use crate::clipboard::{osc52_sequence, take_emitted};
use crate::git::{ChangedFile, CommitSummary, DiffRowKind};

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::from(code));
}

fn render(app: &App, width: u16, height: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    terminal.backend().to_string()
}

fn item(app: &App, label: &str) -> String {
    let items = &app.copy_menu.as_ref().expect("menu is open").items;
    let found = items.iter().find(|i| i.label.starts_with(label));
    let labels: Vec<_> = items.iter().map(|i| &i.label).collect();
    found
        .unwrap_or_else(|| panic!("{label} not in {labels:?}"))
        .text
        .clone()
}

/// A diff taller and wider than the test screens, with a box in its content.
fn diff_app() -> App {
    let mut app = App::new();
    app.prefs.language = crate::config::Language::English;
    app.repos = vec![Repository {
        name: "demo".into(),
        path: "/tmp/demo".into(),
        group: None,
    }];
    app.repo_index = Some(0);
    app.screen = Screen::Diff;
    app.focus = FocusPane::Content;
    let line = |kind, text: String, no| DiffLine {
        kind,
        text,
        old_no: None,
        new_no: Some(no),
    };
    let mut lines = vec![
        line(DiffRowKind::Context, "     indented".into(), 1),
        line(DiffRowKind::Added, "+├── tree │ 日本語".into(), 2),
    ];
    lines.extend((3..60).map(|n| line(DiffRowKind::Context, format!(" line {n}"), n)));
    lines.push(line(
        DiffRowKind::Added,
        format!("+{}end", "x".repeat(200)),
        60,
    ));
    app.diff = Some(DiffView {
        title: "t".into(),
        target: git::WORKING_TREE.into(),
        base: None,
        three_dot: false,
        files: vec![ChangedFile {
            status: "M".into(),
            path: "src/main.rs".into(),
            old_path: None,
            additions: 2,
            deletions: 0,
        }],
        file_idx: 0,
        hunks: vec![Hunk {
            start: 0,
            end: 2,
            label: "h".into(),
        }],
        hunk_idx: 0,
        scroll: 0,
        lines,
        loading: false,
        header: None,
        error: None,
        blame: None,
        blame_loading: false,
        pending_scroll_restore: None,
    });
    app
}

#[test]
fn the_menu_offers_the_whole_diff_the_hunk_and_the_place_in_it() {
    let mut app = diff_app();
    render(&app, 100, 20);
    press(&mut app, KeyCode::Char('Y'));
    let whole = item(&app, "Diff src/main.rs");
    assert_eq!(whole.lines().count(), 60);
    assert!(whole.ends_with("xend"), "long lines are not clipped");
    assert_eq!(
        item(&app, "Current hunk"),
        "     indented\n+├── tree │ 日本語"
    );
    assert_eq!(item(&app, "Path and line"), "src/main.rs:1");
    assert_eq!(item(&app, "Relative path"), "src/main.rs");

    // Copying keeps the first line's indentation, and closes the menu.
    let items = &app.copy_menu.as_ref().unwrap().items;
    let n = items
        .iter()
        .position(|i| i.label == "Current hunk")
        .unwrap();
    take_emitted();
    press(&mut app, KeyCode::Char((b'1' + n as u8) as char));
    assert_eq!(
        take_emitted(),
        Some(osc52_sequence("     indented\n+├── tree │ 日本語"))
    );
    assert!(app.copy_menu.is_none());
    assert!(app.status.contains("2 lines"), "{}", app.status);
}

#[test]
fn the_screen_is_copied_as_shown_without_pane_borders() {
    let mut app = diff_app();
    let shown = render(&app, 100, 20);
    assert!(shown.contains('┌'));
    press(&mut app, KeyCode::Char('Y'));
    let text = item(&app, "Screen as shown");
    for border in ['┌', '┐', '└', '┘', '─'] {
        assert!(
            !text.replace("├──", "").contains(border),
            "{border}\n{text}"
        );
    }
    // Content keeps its own line drawing, and wide characters no gaps.
    assert!(text.contains("+├── tree │ 日本語"), "{text}");
    assert!(text.contains("src/main.rs"), "{text}");
    assert!(!text.contains("line 40"), "only what is in view\n{text}");
    assert!(!text.contains("ignore ws"), "no key hints\n{text}");
    assert!(text.lines().all(|l| l == l.trim_end()));
    assert!(!text.contains("[Home]"), "no title-bar buttons\n{text}");
    press(&mut app, KeyCode::Esc);

    // The confirmation of the last copy is not content; an error is.
    app.status = "Copied something".into();
    press(&mut app, KeyCode::Char('Y'));
    assert!(!item(&app, "Screen as shown").contains("Copied"));
    press(&mut app, KeyCode::Esc);
    app.error = Some("fatal: broken".into());
    press(&mut app, KeyCode::Char('Y'));
    assert!(item(&app, "Screen as shown").ends_with("fatal: broken"));
}

#[test]
fn commit_details_and_hashes_are_in_the_menu() {
    let mut app = diff_app();
    app.screen = Screen::Repo;
    app.repo_tab = RepoTab::Commits;
    let mut data = super::super::tools::tests::snapshot();
    data.commits = vec![CommitSummary {
        hash: "abc1234".into(),
        author: "A".into(),
        date: "2026-01-02".into(),
        message: "subject".into(),
        graph: "* ".into(),
        refs: vec![],
    }];
    app.repo_data = Some(data);
    let full = "abc1234def0123456789abc1234def0123456789";
    app.commit_preview = Some(CommitPreview {
        hash: "other00".into(),
        header: "commit other00".into(),
        files: vec![],
    });
    // Another commit's details are never offered under this one.
    press(&mut app, KeyCode::Char('Y'));
    let labels = |app: &App| -> Vec<String> {
        let items = &app.copy_menu.as_ref().unwrap().items;
        items.iter().map(|i| i.label.clone()).collect()
    };
    assert!(!labels(&app).iter().any(|l| l.starts_with("Commit details")));
    press(&mut app, KeyCode::Esc);
    assert!(app.copy_menu.is_none());

    app.commit_preview = Some(CommitPreview {
        hash: "abc1234".into(),
        header: format!("commit {full}\nAuthor: A\n\n    subject\n\n    body"),
        files: vec![ChangedFile {
            status: "R".into(),
            path: "new.rs".into(),
            old_path: Some("old.rs".into()),
            additions: 3,
            deletions: 1,
        }],
    });
    press(&mut app, KeyCode::Char('Y'));
    assert_eq!(
        item(&app, "Commit details"),
        format!(
            "commit {full}\nAuthor: A\n\n    subject\n\n    body\n\n[R] +3/-1  new.rs (from old.rs)"
        )
    );
    assert_eq!(item(&app, "Commit hash"), "abc1234");
    assert_eq!(item(&app, "Hash and subject"), "abc1234 subject");
    assert_eq!(item(&app, "Full hash"), full);
    // A single row is the same text as its list, so it is listed only once.
    assert_eq!(item(&app, "Commits"), "abc1234  2026-01-02  A  subject");
}

#[test]
fn text_selection_shows_one_pane_across_the_full_width() {
    let mut app = diff_app();
    press(&mut app, KeyCode::Char('v'));
    assert!(std::mem::take(&mut app.selection_redraw));
    let shown = render(&app, 60, 20);
    assert!(!shown.contains('┌'), "{shown}");
    assert!(shown.contains("line 10"), "{shown}");
    assert!(!shown.contains("[M]"), "no neighbouring pane\n{shown}");

    // Long rows wrap instead of being cut, and the end is reachable.
    press(&mut app, KeyCode::Char('G'));
    assert!(std::mem::take(&mut app.selection_redraw));
    assert!(render(&app, 60, 20).contains("xend"));
    // A key that changes nothing must not redraw: it would drop the drag.
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('c'));
    assert!(!app.selection_redraw);

    press(&mut app, KeyCode::Tab);
    assert!(render(&app, 60, 20).contains("[M] +2/-0  src/main.rs"));
    press(&mut app, KeyCode::Esc);
    assert!(!app.text_selection_mode && app.selection_view.is_none());
    assert!(render(&app, 60, 20).contains('┌'));
}

/// Every screen must survive both keys, with and without content.
#[test]
fn copying_works_on_every_screen_and_size() {
    let mut app = diff_app();
    app.repo_data = Some(super::super::tools::tests::snapshot());
    app.log = Some(LogView {
        title: "log".into(),
        body: "* abc1234 (main) subject\n* def5678 next".into(),
        scroll: 1,
        filter: String::new(),
    });
    app.commit_search = Some(CommitSearchState {
        hits: vec![CommitSearchHit {
            repo_index: 0,
            repo_name: "demo".into(),
            hash: "fee1234".into(),
            author: "A".into(),
            date: "d".into(),
            message: "found".into(),
        }],
        ..Default::default()
    });
    use Screen::*;
    for screen in [
        Home,
        Workspace,
        Repo,
        Diff,
        Settings,
        GlobalMembers,
        RepoFinder,
        CommitSearch,
        Help,
        Log,
    ] {
        for tab in RepoTab::all() {
            app.screen = screen;
            app.repo_tab = tab;
            for (w, h) in [(100, 30), (20, 5), (1, 1)] {
                for key in ['Y', 'v'] {
                    render(&app, w, h);
                    press(&mut app, KeyCode::Char(key));
                    render(&app, w, h);
                    press(&mut app, KeyCode::Esc);
                    assert!(app.copy_menu.is_none() && !app.text_selection_mode);
                    assert_eq!(app.screen, screen);
                }
            }
        }
    }
    app.screen = Log;
    press(&mut app, KeyCode::Char('Y'));
    assert_eq!(item(&app, "Commit hash"), "def5678");
    press(&mut app, KeyCode::Esc);
    app.screen = CommitSearch;
    press(&mut app, KeyCode::Char('Y'));
    assert_eq!(item(&app, "Hash and subject"), "fee1234 found");
}

#[test]
fn dropping_a_stash_names_it() {
    let mut app = diff_app();
    app.screen = Screen::Repo;
    app.repo_tab = RepoTab::Stash;
    let mut data = super::super::tools::tests::snapshot();
    data.stashes = vec![git::StashEntry {
        ref_name: "stash@{0}".into(),
        hash: "abc".into(),
        date_relative: "now".into(),
        author: "A".into(),
        message: "WIP login fix".into(),
    }];
    app.repo_data = Some(data);
    press(&mut app, KeyCode::Char('d'));
    let shown = render(&app, 80, 24);
    assert!(shown.contains("stash@{0}: WIP login fix"), "{shown}");
    press(&mut app, KeyCode::Char('n'));
    assert!(app.confirm_message().is_none());
}

/// Text left in the terminal's own foreground is black on our dark surface
/// when the terminal uses a light theme.
#[test]
fn screens_and_menus_never_use_the_terminal_default_colors() {
    use ratatui::style::Color;
    let assert_colored = |app: &App, what: &str| {
        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
        for (i, cell) in terminal.backend().buffer().content.iter().enumerate() {
            assert!(
                cell.symbol().trim().is_empty()
                    || (cell.fg != Color::Reset && cell.bg != Color::Reset),
                "{what}: {:?} at {},{} has no color",
                cell.symbol(),
                i % 100,
                i / 100
            );
        }
    };
    let mut app = diff_app();
    assert_colored(&app, "diff");
    press(&mut app, KeyCode::Char('Y'));
    assert!(app.copy_menu.is_some());
    assert_colored(&app, "copy menu");
    press(&mut app, KeyCode::Esc);
    app.nav_popup = true;
    assert_colored(&app, "navigation");
    app.nav_popup = false;
    app.confirm = Some(Confirm::DeleteRepo(0));
    assert_colored(&app, "confirmation");
    app.confirm = Some(Confirm::ForgetMissing(vec!["/gone".into()]));
    assert_colored(&app, "missing folders");
    app.confirm = None;
    app.input = Some(InputKind::TimeRange);
    assert_colored(&app, "period prompt");
    app.input = None;
    app.screen = Screen::GlobalMembers;
    app.global_matrix = true;
    assert_colored(&app, "empty table");
    app.global_repos = vec![ScannedRepo {
        index: 0,
        name: "demo".into(),
        path: "/tmp/demo".into(),
        scan: RepoScan::Failed,
    }];
    app.global_members = vec![GlobalMember {
        canonical_name: "Ann".into(),
        aliases: vec![],
        is_active: true,
        total_commits: 0,
        repo_count: 0,
        latest_commit_date: String::new(),
        contributions: vec![],
    }];
    assert_colored(&app, "table");
}

/// The terminal paints the selection and keeps each cell's foreground, so only
/// its own text color is sure to be readable there.
#[test]
fn text_selection_uses_the_terminal_default_colors() {
    use ratatui::style::Color;
    let mut app = diff_app();
    press(&mut app, KeyCode::Char('v'));
    assert!(app.selection_view.is_some());
    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    // Row 0 is the title; the last rows are the footer.
    for y in 1..25 {
        for x in 0..100 {
            let cell = &buffer[(x, y)];
            assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset), "{x},{y}");
        }
    }
}

/// Terminals extend the last row's background into the window padding, so it
/// has to match the screen, not the hint bar, or the bar looks notched.
#[test]
fn the_message_row_has_the_screen_background() {
    let mut app = diff_app();
    app.error = Some("boom".into());
    let mut check = |what: &str| {
        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 29)].symbol(), "b", "{what}");
        for x in 0..100 {
            assert_eq!(buffer[(x, 29)].bg, buffer[(99, 0)].bg, "{what} {x}");
            assert_ne!(buffer[(x, 28)].bg, buffer[(x, 29)].bg, "{what} {x}");
        }
        press(&mut app, KeyCode::Char('v'));
        app.error = Some("boom".into());
    };
    check("normal");
    check("text selection");
}
