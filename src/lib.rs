rust_i18n::i18n!("locales", fallback = "en");

pub mod app;
pub mod cli;
pub mod clipboard;
pub mod colors;
pub mod config;
pub mod git;
pub mod handoff;
pub mod i18n;
mod merge;
mod signals;
pub mod syntax;
pub mod ui;

use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, KeyEventKind, MouseEventKind,
};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use app::{App, RepoTab, Screen, SettingsTab};
pub use colors::Palette;
pub use git::TimeSpan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExternalLaunchMode {
    /// Hunk is a terminal UI. It needs the blocking handoff, but suppressing
    /// our command banner avoids an extra screen before Hunk draws.
    HunkInteractive,
    /// Other external diff clients may be terminal UIs and must keep the
    /// existing blocking handoff and terminal reinitialisation.
    Terminal,
}

fn external_launch_mode(program: &str) -> ExternalLaunchMode {
    if handoff::is_hunk_program(program) {
        ExternalLaunchMode::HunkInteractive
    } else {
        ExternalLaunchMode::Terminal
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    run_with_focus(None)
}

/// As [`run`], but starting with the repository at `focus` shown and selected.
/// It is an *ephemeral* view: see [`cli::focus_repository`], which is the only
/// thing this adds — the path is never written to `config.json`.
pub fn run_with_focus(focus: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let orig_hook = std::panic::take_hook();
    // The hook is process-wide, but only this thread owns the terminal: it is
    // the one that entered raw mode and the alternate screen, and the one
    // that keeps drawing. Record its id now so the hook can tell its own
    // panic from a worker's.
    std::panic::set_hook(terminal_panic_hook(
        std::thread::current().id(),
        Arc::new(restore_terminal),
        orig_hook,
    ));

    // Without the handlers a signal still ends the app, only untidily.
    let _ = signals::install();
    let mut terminal = match init_terminal() {
        Ok(terminal) => terminal,
        Err(e) => {
            restore_terminal();
            return Err(e.into());
        }
    };
    let mut app = App::new();
    if let Some(path) = focus {
        cli::focus_repository(&mut app, path);
    }
    let result = event_loop(&mut terminal, &mut app);
    leave_tui();
    ratatui::restore();
    signals::finish();
    result?;
    Ok(())
}

/// Take over the terminal: raw mode, alternate screen, mouse reporting.
///
/// Deliberately not `ratatui::init()`. That also installs a panic hook of its
/// own — one more on every call — which restores the terminal for a panic on
/// *any* thread, so a contained worker panic still dropped the live UI out of
/// raw mode and defeated [`terminal_panic_hook`].
fn init_terminal() -> io::Result<ratatui::DefaultTerminal> {
    signals::owns_terminal(true);
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
    // On its own: legacy Windows consoles report it as unsupported.
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let _ = execute!(io::stdout(), EnableFocusChange);
    ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))
}

/// Hand the terminal back to the shell: leave mouse reporting, raw mode and
/// the alternate screen.
fn restore_terminal() {
    let _ = execute!(io::stdout(), DisableMouseCapture);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    let _ = execute!(io::stdout(), DisableFocusChange);
    ratatui::restore();
}

type PanicHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>;

/// A panic hook that restores the terminal *only* for a panic on the thread
/// that owns it (`ui_thread`), then defers to `orig`.
///
/// Restoring unconditionally was wrong once worker jobs became survivable: a
/// panicking job is caught by `catch_unwind` in the worker pool and reported
/// as that repository's failure, so the event loop keeps running and keeps
/// drawing — into a terminal this hook had already dropped out of raw mode
/// and the alternate screen. A worker panic must leave the display alone.
///
/// `restore` is injected so the decision can be tested without a real
/// terminal.
fn terminal_panic_hook(
    ui_thread: std::thread::ThreadId,
    restore: Arc<dyn Fn() + Sync + Send + 'static>,
    orig: PanicHook,
) -> PanicHook {
    Box::new(move |info| {
        if std::thread::current().id() == ui_thread {
            restore();
        }
        orig(info);
    })
}

/// Longest stretch of queued input handled before the screen is drawn again, so
/// that a held key keeps showing progress.
const INPUT_BATCH: Duration = Duration::from_millis(30);

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> io::Result<()> {
    let mut mouse_capture_enabled = true;
    let mut selection_frame_drawn = false;
    let mut dirty = true;
    let mut last_draw = Instant::now();
    let mut last_input = Instant::now();
    while !app.should_quit && !signals::requested() {
        dirty |= app.drain_messages();
        app.maybe_auto_refresh();
        dirty |= app.expire_status(Instant::now());
        // Taking over from another program needs a full repaint.
        dirty |= app.handoff_pending();
        if let Some(tool) = app.take_work_tool() {
            let result = if tool.wait {
                leave_tui();
                let result = run_work_tool(&tool);
                *terminal = init_terminal()?;
                drain_pending_keys();
                result
            } else {
                run_work_tool(&tool)
            };
            if let Err(error) = result {
                app.error = Some(error);
            }
            // A program in its own window has only just started; the app looks
            // again when the terminal regains focus.
            if tool.wait {
                app.after_external_work(&tool.command.cwd);
            }
            continue;
        }
        if let Some(ext) = app.take_external() {
            let mode = external_launch_mode(&ext.program);
            leave_tui();
            let msg = run_external(&ext, mode == ExternalLaunchMode::Terminal);
            *terminal = init_terminal()?;
            drain_pending_keys();
            if let Err(e) = msg {
                app.error = Some(e);
            }
            // Files can be edited from a diff viewer too.
            app.after_external_work(&ext.cwd);
            continue;
        }
        if let Some(dir) = app.take_terminal() {
            leave_tui();
            let msg = run_terminal(&dir);
            *terminal = init_terminal()?;
            drain_pending_keys();
            app.after_external_work(&dir);
            if let Err(e) = msg {
                app.error = Some(e);
            }
            continue;
        }
        // Draw the selection-mode pane once, then freeze the frame.
        // Redrawing while the user drags would clear the terminal's native
        // selection. Background results may still arrive and are shown as
        // soon as normal mouse mode resumes.
        if std::mem::take(&mut app.selection_redraw) {
            selection_frame_drawn = false;
        }
        // Nothing changes on an idle screen, so it is drawn only for a result
        // or a key press, for the spinner, and once a second for ages and the
        // like that move with the clock.
        let since_draw = last_draw.elapsed();
        let due = dirty
            || since_draw >= Duration::from_secs(1)
            || app.is_busy() && since_draw >= Duration::from_millis(100);
        if !app.text_selection_mode && due || app.text_selection_mode && !selection_frame_drawn {
            dirty = false;
            last_draw = Instant::now();
            terminal.draw(|frame| ui::draw(frame, app))?;
            selection_frame_drawn = app.text_selection_mode;
        }
        if app.text_selection_mode && mouse_capture_enabled {
            execute!(io::stdout(), DisableMouseCapture)?;
            mouse_capture_enabled = false;
        } else if !app.text_selection_mode && !mouse_capture_enabled {
            execute!(io::stdout(), EnableMouseCapture)?;
            mouse_capture_enabled = true;
            selection_frame_drawn = false;
        }

        // Results are looked for often while one may be on its way: the answer
        // to a key press should not wait for the next tenth of a second.
        let wait = if app.is_busy() || last_input.elapsed() < Duration::from_secs(1) {
            Duration::from_millis(15)
        } else {
            Duration::from_millis(100)
        };
        if !event::poll(wait)? {
            continue;
        }
        // Take everything that is queued before drawing. One frame per key made
        // a held key run on after it was released.
        let batch = Instant::now();
        loop {
            let mut clicked = false;
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    app.handle_key(key);
                }
                Event::FocusGained => app.handle_focus_gained(),
                Event::Paste(text) => app.handle_paste(&text),
                // Reports already queued when `v` released the mouse must not
                // move the selection underneath the frozen frame.
                Event::Mouse(mouse) if !app.text_selection_mode => {
                    app.handle_mouse(mouse);
                    clicked = matches!(mouse.kind, MouseEventKind::Down(_));
                }
                // The frozen frame no longer fits, and the terminal dropped
                // its selection anyway: draw once at the new size.
                Event::Resize(..) => selection_frame_drawn = false,
                _ => {}
            }
            // What follows is meant for a screen that has not been shown yet,
            // or for the program about to start. The next click also needs the
            // rows as they are drawn after this one.
            if app.should_quit
                || clicked
                || app.handoff_pending()
                || app.confirm_view().is_some()
                || app.text_selection_mode == mouse_capture_enabled
                || batch.elapsed() >= INPUT_BATCH
                || !event::poll(Duration::ZERO)?
            {
                break;
            }
        }
        dirty = true;
        last_input = Instant::now();
    }
    Ok(())
}

fn run_terminal(cwd: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    #[cfg(not(windows))]
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());

    let mut cmd = Command::new(&shell);
    cmd.current_dir(cwd)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    eprintln!(
        "\n--- git-dashboard-tui: Shell opened at {} (type 'exit' to return) ---\n",
        cwd.display()
    );
    let _ = io::stderr().flush();

    let _ = cmd
        .status()
        .map_err(|e| format!("Failed to spawn shell '{shell}': {e}"))?;
    Ok(())
}

fn leave_tui() {
    let _ = terminal::disable_raw_mode();
    let mut out = io::stdout();
    let _ = execute!(out, LeaveAlternateScreen, DisableMouseCapture, cursor::Show);
    let _ = execute!(out, DisableBracketedPaste);
    let _ = execute!(out, DisableFocusChange);
    let _ = out.flush();
    signals::owns_terminal(false);
}

fn drain_pending_keys() {
    while event::poll(Duration::from_millis(0)).unwrap_or(false) {
        let _ = event::read();
    }
}

fn run_external(ext: &app::ExternalDiff, announce: bool) -> Result<(), String> {
    let program = resolve_program(&ext.program)?;
    let cmdline = format!(
        "{} {}  (cwd {})",
        program.display(),
        ext.args.join(" "),
        ext.cwd.display()
    );
    if announce {
        // Branch and file names come from the repository.
        let shown: String = cmdline.chars().filter(|c| !c.is_control()).collect();
        eprintln!("\n--- git-dashboard-tui: {shown}\n");
        let _ = io::stderr().flush();
    }
    run_in_terminal(&program, ext, &cmdline)
}

/// Run a program that takes over the terminal. After a failure its output
/// stays on screen until Enter: redrawing at once would hide the reason.
fn run_in_terminal(
    program: &std::path::Path,
    command: &app::ExternalDiff,
    cmdline: &str,
) -> Result<(), String> {
    let status = Command::new(program)
        .args(&command.args)
        .current_dir(&command.cwd)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("{cmdline}: {e}"))?;

    if status.success() {
        Ok(())
    } else {
        let cmdline: String = cmdline.chars().filter(|c| !c.is_control()).collect();
        eprintln!("\n{cmdline}\nexited {status}");
        eprint!("Enter で git-dashboard-tui に戻る / press Enter to return: ");
        let _ = io::stderr().flush();
        let _ = io::stdin().read_line(&mut String::new());
        Err(format!("{cmdline}  →  {status}"))
    }
}

fn run_work_tool(tool: &app::WorkTool) -> Result<(), String> {
    let program = resolve_program(&tool.command.program)?;
    if tool.wait {
        run_in_terminal(&program, &tool.command, &tool.command.program)
    } else {
        let mut child = Command::new(program)
            .args(&tool.command.args)
            .current_dir(&tool.command.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

fn resolve_program(name: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(name);
    if p.is_absolute() {
        return if let Some(found) = executable_candidate(&p, cfg!(windows)) {
            Ok(found)
        } else {
            Err(format!("command not found: {name}"))
        };
    }
    // A relative program name would be resolved against the *repository* being
    // viewed, because the child runs with cwd set to it — `./tool` in a diff
    // command would execute a binary shipped by that repository.
    if name.contains('/') || name.contains('\\') {
        return Err(format!(
            "コマンドには絶対パスか PATH 上のコマンド名を指定してください: {name}"
        ));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if !dir.is_absolute() {
                continue;
            }
            let cand = dir.join(name);
            if let Some(found) = executable_candidate(&cand, cfg!(windows)) {
                return Ok(found);
            }
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let extras = [
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/homebrew/opt/hunk/bin"),
    ];
    for dir in extras {
        let cand = dir.join(name);
        if let Some(found) = executable_candidate(&cand, cfg!(windows)) {
            return Ok(found);
        }
    }
    if let Some(home) = home {
        for dir in [
            home.join(".hunk"),
            home.join(".hunk/bin"),
            home.join(".local/bin"),
        ] {
            let cand = dir.join(name);
            if let Some(found) = executable_candidate(&cand, cfg!(windows)) {
                return Ok(found);
            }
        }
    }
    Err(format!(
        "command not found: {name} (install it on PATH / PATH上に導入してください)"
    ))
}

// Only native executable suffixes are inferred. Do not turn PATH script entries
// into implicit shell execution; command arguments must remain literal.
fn executable_candidate(path: &std::path::Path, windows: bool) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if windows && path.extension().is_none() {
        for extension in ["exe", "com"] {
            let candidate = path.with_extension(extension);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {

    #[test]
    fn external_diff_launch_mode_routes_hunk_to_interactive_handoff() {
        assert_eq!(
            external_launch_mode("hunk"),
            ExternalLaunchMode::HunkInteractive
        );
        assert_eq!(
            external_launch_mode("/opt/hunk/bin/hunkdiff"),
            ExternalLaunchMode::HunkInteractive
        );
        assert_eq!(
            external_launch_mode(r"C:\\Hunk\\hunk.exe"),
            ExternalLaunchMode::HunkInteractive
        );
        assert_eq!(
            external_launch_mode("git-difftool"),
            ExternalLaunchMode::Terminal
        );
    }

    #[test]
    fn windows_native_executables_are_found_without_enabling_scripts() {
        let root = std::env::temp_dir().join(format!("gdt-native-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for name in ["lazygit", "gitui", "editor with spaces"] {
            let exe = root.join(format!("{name}.exe"));
            std::fs::write(&exe, "fixture").unwrap();
            assert_eq!(
                executable_candidate(&root.join(name), true),
                Some(exe.clone())
            );
            assert_eq!(executable_candidate(&root.join(name), false), None);
            assert_eq!(executable_candidate(&exe, true), Some(exe));
        }
        std::fs::write(root.join("script.cmd"), "fixture").unwrap();
        assert_eq!(executable_candidate(&root.join("script"), true), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    use super::*;

    /// A worker-thread panic must not drag the display out of raw mode and
    /// the alternate screen: the worker pool catches the unwind and reports
    /// it as that repository's failure, so the event loop keeps running and
    /// keeps drawing.
    ///
    /// The hook is process-wide, so this installs one for the duration of the
    /// test. It cannot pick up another test's panic — the injected action
    /// only runs for a panic on *this* thread — and `orig` is a no-op so the
    /// two deliberate panics below stay out of the test log (a panic on a
    /// spawned thread escapes libtest's per-test output capture).
    #[test]
    fn only_a_panic_on_the_ui_thread_restores_the_terminal() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let restores = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&restores);
        let previous = std::panic::take_hook();
        std::panic::set_hook(terminal_panic_hook(
            std::thread::current().id(),
            Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
            Box::new(|_| {}),
        ));

        let worker = std::thread::spawn(|| {
            panic!("a worker job blew up");
        });
        let worker_panicked = worker.join().is_err();
        let after_worker = restores.load(Ordering::SeqCst);

        let own = std::panic::catch_unwind(|| {
            panic!("the UI thread blew up");
        });
        let after_ui = restores.load(Ordering::SeqCst);

        // Put the real hook back before asserting, so a failure here does not
        // leave every later panic in this process silenced.
        std::panic::set_hook(previous);

        assert!(worker_panicked);
        assert_eq!(
            after_worker, 0,
            "a worker panic must leave the terminal alone"
        );
        assert!(own.is_err());
        assert_eq!(
            after_ui, 1,
            "a panic on the thread that owns the terminal must restore it"
        );
    }

    /// `run_external` spawns the resolved program with its working directory
    /// set to the repository being viewed, so a *relative* program name would
    /// be resolved against that repository — letting a repository you merely
    /// opened supply the binary that runs. Rejecting relative paths is the
    /// only thing preventing that, so it needs a test of its own.
    #[test]
    fn resolve_program_rejects_relative_paths() {
        for name in ["./tool", "../tool", "scripts/diff", "a/b/c"] {
            let err = resolve_program(name).expect_err(&format!("{name} must be rejected"));
            assert!(
                err.contains(name),
                "error should name the offending program: {err}"
            );
        }
        // Windows-style separators are rejected on every platform, since the
        // same cwd-relative resolution applies there.
        assert!(resolve_program(r"scripts\diff").is_err());
    }

    #[test]
    fn resolve_program_accepts_a_bare_name_found_on_path() {
        // Put a known file on PATH rather than assuming some system binary
        // exists: `sh` isn't on Windows, and naming any real program makes
        // the test depend on the runner's image instead of on the lookup.
        let dir = std::env::temp_dir().join(format!("gdt-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("gdt-fake-difftool");
        std::fs::write(&tool, b"#!/bin/sh\n").unwrap();

        let old_path = std::env::var_os("PATH");
        let mut entries = vec![dir.clone()];
        if let Some(ref p) = old_path {
            entries.extend(std::env::split_paths(p));
        }
        let joined = std::env::join_paths(entries).unwrap();
        // SAFETY: single-threaded within this test; PATH is restored below.
        unsafe { std::env::set_var("PATH", &joined) };

        let resolved = resolve_program("gdt-fake-difftool");

        match old_path {
            Some(p) => unsafe { std::env::set_var("PATH", p) },
            None => unsafe { std::env::remove_var("PATH") },
        }
        std::fs::remove_dir_all(&dir).ok();

        let resolved = resolved.expect("a bare name on PATH should resolve");
        assert!(resolved.is_absolute(), "PATH lookup must yield a full path");
        assert!(resolved.ends_with("gdt-fake-difftool"));
    }

    #[test]
    fn resolve_program_reports_a_missing_command_instead_of_guessing() {
        let err = resolve_program("definitely-not-a-real-program-9f3c")
            .expect_err("a nonexistent command must not resolve");
        assert!(err.contains("definitely-not-a-real-program-9f3c"));
    }

    #[test]
    fn resolve_program_accepts_an_absolute_path_only_when_it_exists() {
        let dir = std::env::temp_dir().join(format!("gdt-resolve-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let real = dir.join("mytool");
        std::fs::write(&real, b"#!/bin/sh\n").unwrap();

        assert_eq!(resolve_program(real.to_str().unwrap()).unwrap(), real);

        // An absolute path that doesn't exist is an error, not something
        // handed to Command::new to fail cryptically later.
        let missing = dir.join("nope");
        assert!(resolve_program(missing.to_str().unwrap()).is_err());

        // A directory is not a program.
        assert!(resolve_program(dir.to_str().unwrap()).is_err());

        std::fs::remove_dir_all(&dir).ok();
    }
}
