use super::*;
use crate::clipboard::take_emitted;
use std::path::Path;
use std::process::Command;

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::from(code));
}

fn type_line(app: &mut App, text: &str) {
    text.chars().for_each(|c| press(app, KeyCode::Char(c)));
    press(app, KeyCode::Enter);
}

fn render(app: &App, width: u16, height: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    terminal.backend().to_string()
}

fn repo(name: &str, path: &str) -> Repository {
    Repository {
        name: name.into(),
        path: path.into(),
        group: None,
    }
}

fn scanned(index: usize, name: &str, path: &str, scan: RepoScan) -> ScannedRepo {
    ScannedRepo {
        index,
        name: name.into(),
        path: path.into(),
        scan,
    }
}

fn person(name: &str, is_active: bool, counts: &[(usize, usize)]) -> GlobalMember {
    GlobalMember {
        canonical_name: name.into(),
        aliases: vec![],
        is_active,
        total_commits: counts.iter().map(|c| c.1).sum(),
        repo_count: counts.len(),
        latest_commit_date: String::new(),
        contributions: counts
            .iter()
            .map(|(repo, n)| MemberRepoContribution {
                repo_name: format!("r{repo}"),
                repo_path: format!("/tmp/r{repo}").into(),
                repo_index: *repo,
                commit_count: *n,
                first_commit: String::new(),
                last_commit: String::new(),
            })
            .collect(),
    }
}

const COUNTED: RepoScan = RepoScan::Counted { capped: false };

fn table_app() -> App {
    let mut app = App::new();
    app.prefs.language = Language::English;
    app.repos = (0..6)
        .map(|i| repo(&format!("r{i}"), &format!("/tmp/r{i}")))
        .collect();
    app.screen = Screen::GlobalMembers;
    app.global_matrix = true;
    app.global_repos = vec![
        scanned(0, "quiet", "/w/quiet", COUNTED),
        scanned(1, "app", "/w/one/app", COUNTED),
        scanned(2, "app", "/w/two/app", RepoScan::Counted { capped: true }),
        scanned(3, "gone", "/w/gone", RepoScan::Missing),
        scanned(4, "broken", "/w/broken", RepoScan::Failed),
    ];
    app.global_members = vec![
        person("Alice", true, &[(1, 3), (2, 40)]),
        person("=Bob|x", false, &[(1, 5)]),
    ];
    app
}

#[test]
fn the_table_lists_people_by_repository() {
    let mut app = table_app();
    let m = app.member_matrix();
    // Busiest first, unreadable last; no commits and no folder are left out.
    let labels: Vec<_> = m.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["app (two)", "app (one)", "broken"]);
    assert_eq!(m.rows[0].cells, [Some(40), Some(3), None]);
    assert_eq!(m.rows[1].cells, [Some(0), Some(5), None]);
    let totals: Vec<_> = m.columns.iter().map(MatrixColumn::total_text).collect();
    assert_eq!(totals, ["40+", "8", "?"]);
    assert_eq!((m.total, m.missing), (48, 1));

    // Totals follow the people listed.
    app.active_only = true;
    assert_eq!(app.member_matrix().total, 43);
}

#[test]
fn tables_paste_into_a_spreadsheet_and_markdown() {
    let app = table_app();
    let m = app.member_matrix();
    assert_eq!(
        app.matrix_tsv(&m),
        "Member (All time)\tapp (two)\tapp (one)\tbroken\tTotal\n\
         Alice\t40\t3\t?\t43\n\
         '=Bob|x\t0\t5\t?\t5\n\
         Total\t40+\t8\t?\t48"
    );
    assert_eq!(
        app.matrix_markdown(&m),
        "| Member (All time) | app (two) | app (one) | broken | Total |\n\
         |---|---:|---:|---:|---:|\n\
         | Alice | 40 | 3 | ? | 43 |\n\
         | =Bob\\|x | 0 | 5 | ? | 5 |\n\
         | Total | 40+ | 8 | ? | 48 |"
    );
    let widths: Vec<_> = app.matrix_lines(&m).iter().map(|l| l.len()).collect();
    assert!(widths.windows(2).all(|w| w[0] == w[1]), "{widths:?}");
}

#[test]
fn the_copy_menu_keeps_the_tabs_of_the_table() {
    let mut app = table_app();
    let tsv = app.matrix_tsv(&app.member_matrix());
    take_emitted();
    press(&mut app, KeyCode::Char('Y'));
    assert!(!render(&app, 100, 30).contains('\t'));
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(take_emitted(), Some(crate::clipboard::osc52_sequence(&tsv)));
}

#[test]
fn keys_move_through_the_table_and_back_to_the_lists() {
    let mut app = table_app();
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!((app.global_matrix_col, app.global_member_selected), (1, 1));
    assert_eq!(app.current_work_path(), Some("/w/one/app".into()));
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.global_matrix_col, 2);
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.screen, app.repo_index), (Screen::Repo, Some(1)));

    let mut app = table_app();
    app.global_member_filter = "alice".into();
    press(&mut app, KeyCode::Esc);
    assert!(app.global_matrix && app.global_member_filter.is_empty());
    press(&mut app, KeyCode::Esc);
    assert!(!app.global_matrix);
    assert_eq!(app.screen, Screen::GlobalMembers);
    press(&mut app, KeyCode::Char('x'));
    assert!(app.global_matrix);
}

#[test]
fn the_selected_column_stays_visible_at_every_size() {
    let mut app = table_app();
    app.global_repos = (0..30)
        .map(|i| scanned(i, &format!("repo-{i:02}"), &format!("/w/{i}"), COUNTED))
        .collect();
    let counts: Vec<(usize, usize)> = (0..30).map(|i| (i, 100 - i)).collect();
    app.global_members = vec![person("Alice", true, &counts)];
    for width in [15, 40, 80, 200] {
        for col in (0..30).chain((0..30).rev()) {
            app.global_matrix_col = col;
            render(&app, width, 12);
            let bounds = app.global_matrix_bounds.borrow();
            assert!(bounds.iter().any(|b| b.2 == col), "{width} {col}");
        }
    }
    app.global_matrix_col = 29;
    let text = render(&app, 80, 12);
    assert!(text.contains("repo-29") && text.contains("Alice"), "{text}");
    assert!(text.contains(" 71 ") && text.contains("2565"), "{text}");
}

#[test]
fn a_click_selects_the_cell_and_a_second_one_opens_it() {
    let mut app = table_app();
    render(&app, 100, 12);
    let (x, _, col) = app.global_matrix_bounds.borrow()[1];
    let y = app.global_members_viewport.get().y + 1;
    app.handle_mouse_click(x, y);
    assert_eq!(
        (app.global_matrix_col, app.global_member_selected),
        (col, 1)
    );
    assert_eq!(app.screen, Screen::GlobalMembers);
    app.handle_mouse_click(x, y);
    assert_eq!((app.screen, app.repo_index), (Screen::Repo, Some(1)));
}

#[test]
fn a_typed_period_applies_to_both_member_screens() {
    let mut app = table_app();
    press(&mut app, KeyCode::Char('W'));
    type_line(&mut app, "2026-13");
    assert!(app.error.is_some());
    assert_eq!(app.input, Some(InputKind::TimeRange));
    assert_eq!(app.input_buf, "2026-13");
    app.input_buf.clear();
    type_line(&mut app, "2026-10..2026-12-15");
    assert!(app.error.is_none() && app.input.is_none());
    assert_eq!(app.time_span_label(), "2026-10-01..2026-12-15");
    // Counts of the previous period are gone rather than relabelled.
    assert!(app.global_members.is_empty() && app.global_members_loading);
    press(&mut app, KeyCode::Char('w'));
    assert_eq!(app.contributor_time_span, TimeSpan::All);
}

#[test]
fn periods_are_read_as_whole_days() {
    let parse = |s: &str| TimeSpan::parse_range(s).map(|t| t.log_args().join(" "));
    let range = |a: &str, b: &str| Some(format!("--since={a} 00:00:00 --until={b} 23:59:59"));
    assert_eq!(parse(" "), Some(String::new()));
    assert_eq!(parse("2026-12-05"), range("2026-12-05", "2026-12-05"));
    assert_eq!(parse("2028/2"), range("2028-02-01", "2028-02-29"));
    assert_eq!(parse("2026"), range("2026-01-01", "2026-12-31"));
    assert_eq!(
        parse("2026-11 .. 2026-12"),
        range("2026-11-01", "2026-12-31")
    );
    assert_eq!(
        parse("2026-10-01.."),
        Some("--since=2026-10-01 00:00:00".into())
    );
    assert_eq!(
        parse("..2026-10"),
        Some("--until=2026-10-31 23:59:59".into())
    );
    for bad in [
        "..",
        "x",
        "2026-13",
        "2026-02-30",
        "2026-12..2026-10",
        "1",
        "2026-1-1-1",
        "-2026",
    ] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("gdt_matrix_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn git(&self, repo: &str, date: &str, args: &[&str]) {
        let dir = self.0.join(repo);
        std::fs::create_dir_all(&dir).unwrap();
        let out = Command::new("git")
            .args(["-c", "user.name=Ann", "-c", "user.email=ann@example.com"])
            .args(["-c", "commit.gpgSign=false"])
            .args(args)
            .current_dir(&dir)
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    }

    fn commit(&self, repo: &str, date: &str) {
        self.git(repo, date, &["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    fn stats(&self, repos: &[&str], span: TimeSpan) -> MemberStats {
        let repos: Vec<_> = repos
            .iter()
            .enumerate()
            .map(|(i, r)| (i, r.to_string(), self.0.join(r)))
            .collect();
        compute_global_members(&repos, &[], span, || false).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const DAY: &str = "2026-10-01T12:00:00";

#[test]
fn counting_a_period_includes_both_of_its_days_completely() {
    let s = Sandbox::new("period");
    s.git("a", DAY, &["init", "-q", "-b", "main"]);
    for date in [
        "2026-09-30T23:59:59",
        "2026-10-01T00:00:00",
        "2026-10-31T23:59:59",
        "2026-11-01T00:00:00",
    ] {
        s.commit("a", date);
    }
    let count = |text: &str| {
        let stats = s.stats(&["a"], TimeSpan::parse_range(text).unwrap());
        stats.members.first().map_or(0, |m| m.total_commits)
    };
    assert_eq!(count(""), 4);
    assert_eq!(count("2026-10"), 2);
    assert_eq!(count("..2026-10-01"), 2);
    assert_eq!(count("2026-10-31.."), 2);
    assert_eq!(count("2025"), 0);
}

#[test]
fn worktrees_of_one_repository_are_counted_once() {
    let s = Sandbox::new("worktree");
    s.git("main", DAY, &["init", "-q", "-b", "main"]);
    s.commit("main", DAY);
    s.commit("main", DAY);
    s.git(
        "main",
        DAY,
        &["worktree", "add", "-q", "-b", "side", "../side"],
    );
    // Another time, or both branches would get the very same commit.
    s.commit("side", "2026-10-02T12:00:00");
    s.commit("main", DAY);
    // Registered worktree first: the main checkout still stands for both.
    let stats = s.stats(&["side", "main", "main"], TimeSpan::All);
    assert_eq!(stats.repos.len(), 1, "{:?}", stats.repos);
    assert_eq!(stats.repos[0].name, "main");
    // Two shared commits and one on each branch.
    assert_eq!(stats.members[0].total_commits, 4);
    assert_eq!(stats.members[0].contributions.len(), 1);
}

#[test]
fn unreadable_missing_and_empty_repositories_are_told_apart() {
    let s = Sandbox::new("states");
    s.git("empty", DAY, &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(s.0.join("broken")).unwrap();
    // A broken `.git` file stops git from looking in the parent folders.
    std::fs::write(s.0.join("broken/.git"), "not a gitfile").unwrap();
    let stats = s.stats(&["empty", "broken", "nowhere"], TimeSpan::All);
    let states: Vec<_> = stats.repos.iter().map(|r| r.scan.clone()).collect();
    assert_eq!(states, [COUNTED, RepoScan::Failed, RepoScan::Missing]);
    assert!(stats.members.is_empty());
}

#[test]
fn a_superseded_count_stops() {
    let repos = [(0, "a".to_string(), PathBuf::from("/nowhere"))];
    assert!(compute_global_members(&repos, &[], TimeSpan::All, || true).is_none());
}

fn missing_app(s: &Sandbox) -> App {
    let mut app = App::new();
    app.prefs.language = Language::English;
    std::fs::create_dir_all(s.0.join("back")).unwrap();
    let path = |n: &str| s.0.join(n).display().to_string();
    app.repos = vec![
        repo("gone-1", &path("gone-1")),
        repo("kept", &path("kept")),
        repo("back", &path("back")),
        repo("unmounted", "/Volumes/gdt-no-such-disk/r"),
        repo("gone-2", &path("gone-2")),
    ];
    let row = |error: Option<&str>| HomeRow {
        error: error.map(str::to_string),
        branch: "b".into(),
        ..Default::default()
    };
    app.home_rows.clear();
    let gone = Some("No such file or directory (os error 2)");
    for i in [0, 2, 3, 4] {
        app.home_rows.insert(i, row(gone));
    }
    // Not reported as missing, so not offered even though it does not exist.
    app.home_rows.insert(1, row(None));
    app.screen = Screen::Home;
    app
}

#[test]
fn only_folders_that_are_really_gone_are_unregistered() {
    let s = Sandbox::new("forget");
    let _config = config::OwnConfigDir::new(s.0.clone());
    let mut app = missing_app(&s);
    assert!(render(&app, 200, 30).contains("drop missing"));
    press(&mut app, KeyCode::Char('D'));
    let text = render(&app, 100, 30);
    assert!(text.contains("Unregister 2 missing folders?"), "{text}");
    assert!(text.contains("gone-1") && text.contains("No file is deleted"));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.repos.len(), 5);

    press(&mut app, KeyCode::Char('D'));
    // Reappeared while the question was open.
    std::fs::create_dir_all(s.0.join("gone-1")).unwrap();
    press(&mut app, KeyCode::Char('y'));
    let names: Vec<_> = app.repos.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["gone-1", "kept", "back", "unmounted"]);
    assert!(app.home_rows[&3].error.is_some());

    std::fs::remove_dir_all(s.0.join("gone-1")).unwrap();
    press(&mut app, KeyCode::Char('D'));
    press(&mut app, KeyCode::Char('y'));
    let names: Vec<_> = app.repos.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["kept", "back", "unmounted"]);
    let saved = config::load_repositories().unwrap();
    assert_eq!(saved.len(), 3, "{saved:?}");
    // Rows moved along with their repositories.
    assert!(app.home_rows[&0].error.is_none());
    assert!(app.home_rows[&2].error.is_some());
    press(&mut app, KeyCode::Char('D'));
    assert!(app.confirm.is_none());
}

#[test]
fn a_long_list_of_missing_folders_says_how_many_it_leaves_out() {
    let mut app = App::new();
    app.prefs.language = Language::English;
    let paths: Vec<PathBuf> = (0..43).map(|i| format!("/gone/r{i:02}").into()).collect();
    app.confirm = Some(Confirm::ForgetMissing(paths));
    let text = render(&app, 80, 24);
    assert!(text.contains("/gone/r00"), "{text}");
    assert!(text.contains("more"), "{text}");
    for (w, h) in [(10, 3), (15, 4), (200, 60)] {
        render(&app, w, h);
    }
}

#[test]
fn a_volume_that_is_not_there_does_not_count_as_a_deleted_folder() {
    assert!(!is_gone(Path::new("/Volumes/gdt-no-such-disk/repo")));
    assert!(!is_gone(Path::new("ssh://host/repo")));
    assert!(!is_gone(&std::env::temp_dir()));
}
