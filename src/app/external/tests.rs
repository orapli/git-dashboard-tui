use super::*;
use crate::app::tools::tests::{app_on_repo, repo, temp_repo_dir};
use crate::git::{StashEntry, WorktreeInfo};

fn press(app: &mut App, c: char) {
    app.handle_key(KeyEvent::from(KeyCode::Char(c)));
}

fn enter(app: &mut App) {
    app.handle_key(KeyEvent::from(KeyCode::Enter));
}

/// An installed program of the given name, as an absolute path in quotes.
fn installed(dir: &Path, name: &str) -> String {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join(name);
    std::fs::write(&program, "").unwrap();
    format!("'{}'", program.display())
}

fn hunk_args(request: &DiffRequest) -> Vec<String> {
    resolve_diff_command("hunk", Path::new("/tmp/repo"), request)
        .unwrap()
        .args
}

#[test]
fn hunk_is_asked_for_what_the_builtin_viewer_would_show() {
    let renamed = DiffRequest::working_tree(vec!["old.rs".into(), "app/[id].ts".into()]);
    assert_eq!(
        hunk_args(&renamed),
        ["diff", "--", ":(literal)old.rs", ":(literal)app/[id].ts"]
    );
    assert_eq!(
        hunk_args(&DiffRequest::range("main", "feat")),
        ["diff", "main...feat"]
    );
    // `hunk show` of a stash would show a merge commit.
    assert_eq!(
        hunk_args(&DiffRequest::revision("stash@{1}")),
        ["stash", "show", "stash@{1}"]
    );
}

#[test]
fn hunk_options_are_kept_and_a_configured_subcommand_is_replaced() {
    for command in ["hunk --mode split", "hunk diff --mode split"] {
        let ext = resolve_diff_command(
            command,
            Path::new("/tmp/repo"),
            &DiffRequest::revision("abc"),
        )
        .unwrap();
        assert_eq!(ext.args, ["show", "abc", "--mode", "split"], "{command}");
    }
}

#[test]
fn hunk_gets_jujutsu_syntax_in_a_jujutsu_checkout() {
    let dir = temp_repo_dir("jj");
    std::fs::create_dir_all(dir.join(".jj")).unwrap();
    let args = |r: &DiffRequest| resolve_diff_command("hunk", &dir, r).unwrap().args;
    assert_eq!(args(&DiffRequest::range("a", "b")), ["diff", "a..b"]);
    assert_eq!(
        args(&DiffRequest::working_tree(vec!["f.rs".into()])),
        ["diff", "--", "f.rs"]
    );
}

#[test]
fn a_diff_template_receives_the_selected_file() {
    let args = |file: &str| {
        resolve_diff_command(
            "tool {file} --end",
            Path::new("/tmp/repo"),
            &DiffRequest::working_tree(vec![file.into()]),
        )
        .unwrap()
        .args
    };
    assert_eq!(args("a b.rs"), ["a b.rs", "--end"]);
    assert_eq!(args("-rf"), ["./-rf", "--end"], "never an option");
}

#[test]
fn enter_on_a_changed_file_opens_that_file_and_i_the_builtin_viewer() {
    let dir = temp_repo_dir("ext-enter");
    let mut app = app_on_repo(&dir);
    app.prefs.diff_command = installed(&dir, "hunk");
    app.repo_tab = RepoTab::Status;

    enter(&mut app);
    let ext = app.take_external().expect("viewer queued");
    assert_eq!(ext.args, ["diff", "--", ":(literal)src/main.rs"]);
    assert_eq!(app.screen, Screen::Repo, "the list is there on return");

    press(&mut app, 'i');
    assert!(app.take_external().is_none());
    assert_eq!(app.screen, Screen::Diff);
}

#[test]
fn a_missing_viewer_falls_back_to_the_builtin_one_and_says_so() {
    let mut app = app_on_repo(&temp_repo_dir("ext-missing"));
    app.prefs.diff_command = "definitely-not-installed-9f3c".into();
    enter(&mut app);
    assert!(app.take_external().is_none());
    assert_eq!(app.screen, Screen::Diff);
    let error = app.error.clone().unwrap();
    assert!(error.contains("definitely-not-installed-9f3c"), "{error}");
}

#[test]
fn a_remote_repository_always_uses_the_builtin_viewer() {
    let dir = temp_repo_dir("ext-ssh");
    let mut app = app_on_repo(&dir);
    app.prefs.diff_command = installed(&dir, "hunk");
    app.repos = vec![repo("remote", "ssh://host/work/repo")];
    enter(&mut app);
    assert!(app.take_external().is_none());
    assert_eq!(app.screen, Screen::Diff);
}

#[test]
fn the_menu_opens_the_whole_change_in_view() {
    let dir = temp_repo_dir("ext-menu");
    let mut app = app_on_repo(&dir);
    app.prefs.diff_command = installed(&dir, "hunk");

    app.commit_base = Some("aaa".into());
    app.commit_target = Some("bbb".into());
    press(&mut app, 'O');
    let menu = app.tool_menu_lines().join("\n");
    assert!(menu.contains("aaa...bbb"), "{menu}");
    press(&mut app, 'd');
    assert_eq!(app.take_external().unwrap().args, ["diff", "aaa...bbb"]);
    assert!(app.tool_menu.is_none());

    // From Home there is only the working tree to show.
    app.screen = Screen::Home;
    app.open_tool_menu(dir);
    press(&mut app, 'd');
    assert_eq!(app.take_external().unwrap().args, ["diff"]);
}

#[test]
fn e_opens_the_selected_file_and_reports_it() {
    let dir = temp_repo_dir("ext-edit");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.rs"), "").unwrap();
    let mut app = app_on_repo(&dir);
    app.prefs.editor_command = installed(&dir, "code");
    app.repo_tab = RepoTab::Status;
    press(&mut app, 'e');

    let tool = app.take_work_tool().expect("editor queued");
    assert!(!tool.wait);
    let root = dir.display().to_string();
    let file = dir.join("src/main.rs").display().to_string();
    assert_eq!(tool.command.args, [root.clone(), "--goto".into(), file]);
    assert!(app.status.contains("main.rs"), "{}", app.status);

    // Deleted since the list was read: open the folder, not a new file.
    std::fs::remove_file(dir.join("src/main.rs")).unwrap();
    press(&mut app, 'e');
    assert_eq!(app.take_work_tool().unwrap().command.args, [root]);
}

#[test]
fn a_terminal_editor_is_waited_for_without_being_told() {
    let dir = temp_repo_dir("ext-vim");
    let mut app = app_on_repo(&dir);
    app.prefs.editor_wait = false;
    app.prefs.editor_command = installed(&dir, "nvim");
    press(&mut app, 'e');
    assert!(app.take_work_tool().unwrap().wait);
}

#[test]
fn lazygit_opens_on_the_panel_of_the_current_view() {
    let dir = temp_repo_dir("ext-lazygit");
    let mut app = app_on_repo(&dir);
    for (tab, panel) in [
        (RepoTab::Status, Some("status")),
        (RepoTab::Commits, Some("log")),
        (RepoTab::Branches, Some("branch")),
        (RepoTab::Stash, Some("stash")),
        (RepoTab::Tags, None),
    ] {
        app.repo_tab = tab;
        assert_eq!(app.lazygit_panel(&dir), panel, "{tab:?}");
    }
    app.screen = Screen::Home;
    assert_eq!(app.lazygit_panel(&dir), None);
}

#[test]
fn tools_on_the_worktrees_tab_work_in_the_selected_worktree() {
    let dir = temp_repo_dir("ext-worktree");
    let worktree = dir.join("wt");
    std::fs::create_dir_all(&worktree).unwrap();
    let mut app = app_on_repo(&dir);
    app.repo_data.as_mut().unwrap().worktrees = vec![WorktreeInfo {
        path: worktree.display().to_string(),
        head: "abc".into(),
        branch: Some("topic".into()),
        is_bare: false,
        is_detached: false,
        is_locked: false,
        is_prunable: false,
    }];
    app.repo_tab = RepoTab::Worktrees;
    press(&mut app, 'O');
    assert_eq!(app.tool_menu.as_deref(), Some(worktree.as_path()));
    assert_eq!(app.tool_context(&worktree).branch.as_deref(), Some("topic"));

    // Its commits and branches are the open repository's too.
    app.repo_loading = false;
    app.after_external_work(&worktree);
    assert!(app.repo_loading);
}

#[test]
fn coming_back_from_a_window_tool_refreshes_the_repository_once() {
    let dir = temp_repo_dir("ext-focus");
    let mut app = app_on_repo(&dir);
    app.repo_loading = false;
    app.handle_focus_gained();
    assert!(!app.repo_loading, "nothing was opened yet");

    let long_ago = Instant::now().checked_sub(FOCUS_REFRESH_INTERVAL * 2);
    app.window_tool = Some((dir, long_ago.expect("uptime over four seconds")));
    app.handle_focus_gained();
    assert!(app.repo_loading);

    app.repo_loading = false;
    app.handle_focus_gained();
    assert!(!app.repo_loading, "repeated focus reports are ignored");
}

#[test]
fn the_stash_tab_diffs_the_stash_and_branches_the_working_tree() {
    let dir = temp_repo_dir("ext-stash");
    let mut app = app_on_repo(&dir);
    app.repo_data.as_mut().unwrap().stashes = vec![StashEntry {
        ref_name: "stash@{0}".into(),
        hash: "f".repeat(40),
        date_relative: String::new(),
        author: String::new(),
        message: "wip".into(),
    }];
    app.repo_tab = RepoTab::Stash;
    assert_eq!(app.diff_request(&dir), DiffRequest::revision("stash@{0}"));
    app.repo_tab = RepoTab::Branches;
    assert!(app.diff_request(&dir).is_working_tree());
}
