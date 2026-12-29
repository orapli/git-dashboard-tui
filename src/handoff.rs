//! Hand-off to external tools: what "where you are looking" means, and how a
//! command template is turned into an argument vector.
//!
//! The dashboard never edits a repository itself — it hands the work to a
//! shell, an editor or another git client. That hand-off is only useful if it
//! carries the context the user was looking at, so a template may refer to the
//! repository root, the file and line on screen, the branch and the commit.
//!
//! Every substituted value is **attacker-influenced**: a file name, a branch
//! name and a commit subject all come out of a repository the dashboard merely
//! registered, exactly like the text `git::strip_control_sequences` refuses to
//! trust. They are therefore validated (never quoted-and-hoped) before they can
//! reach `Command::args`, and a placeholder with no value in the current view
//! is an error rather than an empty string.

use std::path::{Path, PathBuf};

/// Placeholders a command template may use, in the order the menu lists them.
pub const PLACEHOLDERS: [&str; 5] = ["{path}", "{file}", "{line}", "{branch}", "{hash}"];

/// Upper bound on user-defined commands. The `O` menu is a popup on top of the
/// dashboard, not a scrolling list: past roughly this many entries it stops
/// being readable at a glance, which is the only reason the menu exists.
pub const MAX_CUSTOM_COMMANDS: usize = 6;

/// Return whether `program` names the Hunk GUI diff client.
///
/// Diff commands may be configured as a bare command (`hunk`), a Unix
/// absolute path, or a Windows path. Looking only at the full string would
/// miss the latter two, and `Path::file_name` does not treat `\\` as a
/// separator on Unix test runners, so split both kinds explicitly. Windows
/// executable suffixes are ignored case-insensitively for the same reason
/// that the platform accepts `.EXE` as well as `.exe`.
pub fn is_hunk_program(program: &str) -> bool {
    let basename = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let basename = basename.to_ascii_lowercase();
    let basename = basename.strip_suffix(".exe").unwrap_or(&basename);
    basename == "hunk" || basename == "hunkdiff"
}

/// What the user is currently looking at, as far as an external tool cares.
///
/// `None` means "this view has no such thing" — not "empty string". The
/// distinction is the whole point: `code ""` opens the wrong thing silently,
/// so a template asking for a value this view cannot supply is refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolContext {
    /// Repository (or worktree) root. The child process also runs with this
    /// as its cwd.
    pub repo: PathBuf,
    /// Absolute path of the file on screen, if one is.
    pub file: Option<PathBuf>,
    /// 1-based line the diff view is showing, if it is showing a file.
    pub line: Option<usize>,
    pub branch: Option<String>,
    /// Commit (or other revision) being viewed.
    pub hash: Option<String>,
}

impl ToolContext {
    pub fn for_repo(repo: impl Into<PathBuf>) -> Self {
        Self {
            repo: repo.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplateError {
    /// The template is empty, or is only whitespace/quotes.
    Empty,
    /// `shell_words` could not split it (an unbalanced quote).
    Split(String),
    /// A placeholder was used as the program name. Which binary runs must
    /// never be decided by repository-controlled text.
    ProgramPlaceholder,
    /// The placeholder has no value in the current view.
    Missing(&'static str),
    /// The value contains a control character (an escape sequence smuggled
    /// through a branch or file name).
    ControlChar(&'static str),
    /// The value starts an argument with `-`, so the child would read it as an
    /// option rather than as a path or a ref.
    OptionLike(&'static str),
}

impl TemplateError {
    /// The placeholder this error is about, for a message that can name it.
    pub fn placeholder(&self) -> Option<&'static str> {
        match self {
            Self::Missing(p) | Self::ControlChar(p) | Self::OptionLike(p) => Some(p),
            _ => None,
        }
    }
}

/// Split `template` and substitute the placeholders from `ctx`.
///
/// Returns the program name (unsubstituted, for `resolve_program` to vet) and
/// its arguments. Nothing is re-split after substitution, so a value
/// containing spaces or quotes stays exactly one argument.
pub fn expand(template: &str, ctx: &ToolContext) -> Result<(String, Vec<String>), TemplateError> {
    let mut parts = shell_words::split(template)
        .map_err(|e| TemplateError::Split(e.to_string()))?
        .into_iter();
    let program = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or(TemplateError::Empty)?;
    if PLACEHOLDERS.iter().any(|p| program.contains(p)) {
        return Err(TemplateError::ProgramPlaceholder);
    }
    let mut args = Vec::new();
    for part in parts {
        args.push(substitute(&part, ctx)?);
    }
    // Historical fall-back: a template that names no placeholder at all (the
    // default `code`) is handed the repository root, because that is what the
    // user obviously meant. A template that does use placeholders gets exactly
    // what it asked for — appending a stray path to `jj log` would be nonsense.
    // Checked with `dash_ok = false`, exactly as an explicit `{path}` at the
    // start of an argument is: this value *is* the whole argument, so a root
    // beginning with `-` would be read by the child as an option. No
    // repository root legitimately starts with one, so refusing costs nothing.
    if !PLACEHOLDERS.iter().any(|p| template.contains(p)) {
        args.push(checked_value("{path}", &ctx.repo.to_string_lossy(), false)?);
    }
    Ok((program, args))
}

/// How an editor is told which file and line to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorSyntax {
    /// `code ROOT --goto FILE:LINE`
    VsCode,
    /// `zed ROOT FILE:LINE`
    RootAndFile,
    /// `idea --line LINE FILE`; the IDE finds the open project by itself.
    JetBrains,
    /// `vim +LINE FILE`
    PlusLine,
    /// `hx FILE:LINE`
    FileOnly,
}

/// Lower-case program name without directories or `.exe`. Splits on both
/// separators for the reason given at [`is_hunk_program`].
fn program_stem(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = name.to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

fn editor_syntax(program: &str) -> Option<EditorSyntax> {
    let name = program_stem(program);
    Some(match name.as_str() {
        "code" | "code-insiders" | "codium" | "vscodium" | "cursor" | "windsurf" => {
            EditorSyntax::VsCode
        }
        "zed" | "zeditor" | "subl" => EditorSyntax::RootAndFile,
        "vi" | "vim" | "nvim" | "gvim" | "mvim" | "nano" | "micro" | "kak" | "emacs" => {
            EditorSyntax::PlusLine
        }
        "hx" | "helix" => EditorSyntax::FileOnly,
        _ => match name.strip_suffix("64").unwrap_or(&name) {
            "idea" | "pycharm" | "webstorm" | "phpstorm" | "rubymine" | "goland" | "clion"
            | "rustrover" | "rider" | "studio" => EditorSyntax::JetBrains,
            _ => return None,
        },
    })
}

/// Whether `program` is an editor that draws in the terminal. Started like a
/// GUI program it would run unseen with no input, so it always gets the
/// terminal.
pub fn is_terminal_editor(program: &str) -> bool {
    matches!(
        program_stem(program).as_str(),
        "vi" | "vim" | "nvim" | "nano" | "micro" | "kak" | "hx" | "helix"
    )
}

/// As [`expand`], for the editor command: a known editor whose template asks
/// for the repository only (no placeholder, or a final `{path}`) is pointed at the file and line in `ctx`.
///
/// One template cannot otherwise serve both a repository row, which has no
/// file, and a diff: `{file}` is refused in the first and its absence opens
/// only the folder in the second.
pub fn expand_editor(
    template: &str,
    ctx: &ToolContext,
) -> Result<(String, Vec<String>), TemplateError> {
    let names_only_root = shell_words::split(template).is_ok_and(|mut words| {
        words.pop_if(|w| w == "{path}");
        !words
            .iter()
            .any(|w| PLACEHOLDERS.iter().any(|p| w.contains(p)))
    });
    let (program, mut args) = expand(template, ctx)?;
    let (Some(file), Some(syntax), true) = (&ctx.file, editor_syntax(&program), names_only_root)
    else {
        return Ok((program, args));
    };
    let file = checked_value("{file}", &file.to_string_lossy(), false)?;
    let at_line = match ctx.line {
        Some(line) => format!("{file}:{line}"),
        None => file.clone(),
    };
    // The repository root is last, from the template or from `expand`.
    let root = args.pop();
    match syntax {
        EditorSyntax::VsCode => {
            args.extend(root);
            args.extend(["--goto".to_string(), at_line]);
        }
        EditorSyntax::RootAndFile => {
            args.extend(root);
            args.push(at_line);
        }
        EditorSyntax::JetBrains => {
            if let Some(line) = ctx.line {
                args.extend(["--line".to_string(), line.to_string()]);
            }
            args.push(file);
        }
        EditorSyntax::PlusLine => {
            args.extend(ctx.line.map(|line| format!("+{line}")));
            args.push(file);
        }
        EditorSyntax::FileOnly => args.push(at_line),
    }
    Ok((program, args))
}

/// Substitute every known placeholder in one argument.
///
/// Unknown `{...}` text is left alone: a template may legitimately contain
/// braces (a format string for the tool being launched), and rewriting those
/// would be surprising.
fn substitute(token: &str, ctx: &ToolContext) -> Result<String, TemplateError> {
    let mut out = String::new();
    let mut rest = token;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|i| open + i) else {
            break;
        };
        let name = &rest[open..=close];
        let Some(value) = value_of(name, ctx) else {
            out.push_str(&rest[..=close]);
            rest = &rest[close + 1..];
            continue;
        };
        // Whether this value supplies the argument's *first* character.
        // `--goto` may start with a dash because the user wrote it; a branch
        // named `-rf` may not, because the child would read it as an option.
        let at_start = out.is_empty() && open == 0;
        out.push_str(&rest[..open]);
        out.push_str(&checked_value(placeholder_name(name), &value, !at_start)?);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// `&'static str` for a placeholder we recognise, so errors can name it
/// without allocating or borrowing the template.
fn placeholder_name(found: &str) -> &'static str {
    PLACEHOLDERS
        .iter()
        .copied()
        .find(|p| *p == found)
        .unwrap_or("{?}")
}

fn value_of(name: &str, ctx: &ToolContext) -> Option<String> {
    match name {
        "{path}" => Some(ctx.repo.to_string_lossy().into_owned()),
        "{file}" => Some(
            ctx.file
                .as_ref()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
        "{line}" => Some(ctx.line.map(|l| l.to_string()).unwrap_or_default()),
        "{branch}" => Some(ctx.branch.clone().unwrap_or_default()),
        "{hash}" => Some(ctx.hash.clone().unwrap_or_default()),
        _ => None,
    }
}

/// Vet one substituted value. `dash_ok` is false when the value would begin
/// the argument, in which case a leading `-` is option injection.
fn checked_value(name: &'static str, value: &str, dash_ok: bool) -> Result<String, TemplateError> {
    if value.is_empty() {
        return Err(TemplateError::Missing(name));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err(TemplateError::ControlChar(name));
    }
    if !dash_ok && value.starts_with('-') {
        return Err(TemplateError::OptionLike(name));
    }
    Ok(value.to_string())
}

/// Absolute path of a repository-relative file, for `{file}`.
///
/// Kept absolute on purpose: the child's cwd is the repository, but a GUI
/// editor that ignores cwd (or re-uses an existing window opened elsewhere)
/// would otherwise open the wrong file, or none.
pub fn absolute_file(repo: &Path, relative: &str) -> PathBuf {
    repo.join(relative)
}

/// Which text field of a custom command is being typed, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditStage {
    #[default]
    List,
    Label,
    Command,
}

/// State of the custom-command editor popup (opened with `x` from Settings or
/// from the `O` menu). Self-contained rather than another `InputKind`, because
/// it is a list *and* a two-field form, which the single-line prompt is not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolEditor {
    pub selected: usize,
    pub stage: EditStage,
    /// Text being typed in `Label`/`Command`.
    pub buf: String,
    /// Cursor in `buf`, in characters from its end.
    pub cursor: usize,
    /// Entry being replaced; `None` while a new one is being appended.
    pub target: Option<usize>,
    /// Label captured in the first step, kept while the command is typed.
    pub draft_label: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_editors_are_pointed_at_the_file_and_line() {
        let ctx = ToolContext {
            repo: "/r".into(),
            file: Some("/r/a b.rs".into()),
            line: Some(42),
            ..ToolContext::default()
        };
        for (command, args) in [
            (
                "code --wait",
                vec!["--wait", "/r", "--goto", "/r/a b.rs:42"],
            ),
            ("zed", vec!["/r", "/r/a b.rs:42"]),
            ("idea64.exe", vec!["--line", "42", "/r/a b.rs"]),
            ("/usr/bin/nvim", vec!["+42", "/r/a b.rs"]),
            ("hx", vec!["/r/a b.rs:42"]),
            ("code '{path}'", vec!["/r", "--goto", "/r/a b.rs:42"]),
            // Not known, or told exactly what to open: as before.
            ("my-editor", vec!["/r"]),
            ("code {path}/README.md", vec!["/r/README.md"]),
        ] {
            assert_eq!(expand_editor(command, &ctx).unwrap().1, args, "{command}");
        }
        let root = ToolContext::for_repo("/r");
        assert_eq!(expand_editor("code", &root).unwrap().1, vec!["/r"]);
        let no_line = ToolContext { line: None, ..ctx };
        assert_eq!(expand_editor("vim", &no_line).unwrap().1, vec!["/r/a b.rs"]);
    }

    #[test]
    fn hunk_program_detection_accepts_bare_and_absolute_paths() {
        for program in [
            "hunk",
            "hunkdiff",
            "/opt/hunk/bin/hunk",
            "/opt/hunk/bin/hunkdiff",
            r"C:\Program Files\Hunk\hunk.exe",
            r"C:\Program Files\Hunk\hunkdiff.EXE",
        ] {
            assert!(is_hunk_program(program), "expected Hunk: {program}");
        }
        for program in ["hunks", "hunk-helper", "/tmp/not-hunk", "hunk.cmd"] {
            assert!(!is_hunk_program(program), "unexpected Hunk: {program}");
        }
    }

    fn ctx() -> ToolContext {
        ToolContext {
            repo: PathBuf::from("/w/repo"),
            file: Some(PathBuf::from("/w/repo/src/main.rs")),
            line: Some(120),
            branch: Some("feature/x".into()),
            hash: Some("abc1234".into()),
        }
    }

    #[test]
    fn every_placeholder_expands() {
        let (program, args) =
            expand("editor --goto {file}:{line} {path} {branch} {hash}", &ctx()).unwrap();
        assert_eq!(program, "editor");
        assert_eq!(
            args,
            vec![
                "--goto",
                "/w/repo/src/main.rs:120",
                "/w/repo",
                "feature/x",
                "abc1234"
            ]
        );
    }

    #[test]
    fn a_placeholder_without_a_value_is_refused_not_emptied() {
        let bare = ToolContext::for_repo("/w/repo");
        assert_eq!(
            expand("code {file}", &bare),
            Err(TemplateError::Missing("{file}"))
        );
        assert_eq!(
            expand("code --line {line}", &bare),
            Err(TemplateError::Missing("{line}"))
        );
        assert_eq!(
            expand("git log {branch}", &bare),
            Err(TemplateError::Missing("{branch}"))
        );
        assert_eq!(
            expand("git show {hash}", &bare),
            Err(TemplateError::Missing("{hash}"))
        );
        // {path} is always available, so the same template works.
        assert_eq!(
            expand("code {path}", &bare).unwrap().1,
            vec!["/w/repo".to_string()]
        );
    }

    #[test]
    fn a_value_may_not_turn_into_an_option() {
        let mut c = ctx();
        c.branch = Some("-rf".into());
        assert_eq!(
            expand("tool {branch}", &c),
            Err(TemplateError::OptionLike("{branch}"))
        );
        // A dash the *user* typed is fine, and so is a dashed value that is
        // not at the start of the argument.
        assert_eq!(
            expand("tool --branch={branch}", &c).unwrap().1,
            vec!["--branch=-rf".to_string()]
        );
    }

    #[test]
    fn control_characters_in_a_value_are_refused() {
        let mut c = ctx();
        c.branch = Some("main\u{1b}]52;c;aGk=\u{7}".into());
        assert_eq!(
            expand("tool {branch}", &c),
            Err(TemplateError::ControlChar("{branch}"))
        );
        c.file = Some(PathBuf::from("/w/repo/a\nb.rs"));
        c.branch = Some("main".into());
        assert_eq!(
            expand("tool {file}", &c),
            Err(TemplateError::ControlChar("{file}"))
        );
    }

    #[test]
    fn a_template_without_placeholders_still_gets_the_repository_path() {
        let (program, args) = expand("code --wait", &ctx()).unwrap();
        assert_eq!(program, "code");
        assert_eq!(args, vec!["--wait", "/w/repo"]);
        // ...and one that does use a placeholder does not get it twice.
        assert_eq!(
            expand("code {path}", &ctx()).unwrap().1,
            vec!["/w/repo".to_string()]
        );
    }

    /// The appended root goes through the same check an explicit `{path}` at
    /// the start of an argument does: it is the whole argument, so a leading
    /// dash would reach the child as an option rather than as a directory.
    #[test]
    fn the_appended_repository_path_may_not_turn_into_an_option_either() {
        let mut c = ctx();
        c.repo = PathBuf::from("-rf");
        assert_eq!(
            expand("code --wait", &c),
            Err(TemplateError::OptionLike("{path}"))
        );
        // Same value, same verdict, through the explicit placeholder.
        assert_eq!(
            expand("code {path}", &c),
            Err(TemplateError::OptionLike("{path}"))
        );
    }

    #[test]
    fn quoting_survives_and_unknown_braces_are_literal() {
        let (_, args) = expand("tool --fmt '{n} of {total}' '{path}'", &ctx()).unwrap();
        assert_eq!(args, vec!["--fmt", "{n} of {total}", "/w/repo"]);
        assert_eq!(
            expand("'unclosed {path}", &ctx()),
            Err(TemplateError::Split(
                shell_words::split("'unclosed {path}")
                    .unwrap_err()
                    .to_string()
            ))
        );
    }

    #[test]
    fn the_program_itself_may_not_come_from_a_placeholder() {
        assert_eq!(
            expand("{branch} --version", &ctx()),
            Err(TemplateError::ProgramPlaceholder)
        );
        assert_eq!(expand("   ", &ctx()), Err(TemplateError::Empty));
    }

    #[test]
    fn a_value_with_spaces_stays_one_argument() {
        let mut c = ctx();
        c.file = Some(PathBuf::from("/w/repo/a b/c d.rs"));
        assert_eq!(
            expand("code {file}", &c).unwrap().1,
            vec!["/w/repo/a b/c d.rs".to_string()]
        );
    }
}
