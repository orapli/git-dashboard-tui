use super::external::WORKING_TREE;
use super::*;
use crate::clipboard;
use crate::config::CustomCommand;
use crate::handoff::{
    self, EditStage, MAX_CUSTOM_COMMANDS, PLACEHOLDERS, TemplateError, ToolContext, ToolEditor,
};
use std::path::Path;

/// Build an `ExternalDiff` from a command template and the context the user
/// is looking at. The program name is returned unresolved — `resolve_program`
/// is what vets it, and it must keep doing so.
pub fn build_command(template: &str, ctx: &ToolContext) -> Result<ExternalDiff, TemplateError> {
    let (program, args) = handoff::expand(template, ctx)?;
    Ok(ExternalDiff {
        program,
        args,
        cwd: ctx.repo.clone(),
    })
}

/// The editor command with only a repository root for context, as every
/// caller outside the tool menu wants it.
pub fn editor_command(template: &str, path: &Path) -> Result<ExternalDiff, TemplateError> {
    build_command(template, &ToolContext::for_repo(path))
}

/// First token of a template, i.e. the program it would run. `None` when the
/// template is empty or cannot be split.
fn template_program(template: &str) -> Option<String> {
    shell_words::split(template)
        .ok()?
        .into_iter()
        .next()
        .filter(|s| !s.is_empty())
}

/// The line the diff view is currently on, as a file line number.
///
/// The topmost visible row may be a hunk header, which has no number, so the
/// first numbered row at or below it is the honest answer to "which line am I
/// looking at".
pub(super) fn current_diff_line(diff: &DiffView) -> Option<usize> {
    diff.lines
        .iter()
        .skip(diff.scroll)
        .find_map(|l| l.new_no.or(l.old_no))
}

/// `src/main.rs:42`, or the repository's folder name without a file.
fn editor_place(ctx: &ToolContext) -> String {
    let Some(file) = &ctx.file else {
        return ctx.repo.file_name().map_or_else(
            || ctx.repo.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
    };
    let file = file.strip_prefix(&ctx.repo).unwrap_or(file).display();
    match ctx.line {
        Some(line) => format!("{file}:{line}"),
        None => file.to_string(),
    }
}

impl App {
    pub fn take_work_tool(&mut self) -> Option<WorkTool> {
        self.pending_work_tool.take()
    }

    pub fn open_tool_menu(&mut self, path: PathBuf) {
        self.tool_menu = Some(path);
    }

    pub(super) fn queue_shell(&mut self, path: PathBuf) {
        if git::parse_ssh_repo(&path).is_some() {
            self.error = Some(self.tt(
                "Local tools are unavailable for SSH repositories",
                "SSHリポジトリではローカルツールを起動できません",
            ));
        } else if !path.is_dir() {
            self.error = Some(self.tt(
                "Repository path does not exist",
                "リポジトリのパスが存在しません",
            ));
        } else {
            self.pending_terminal = Some(path);
        }
    }

    /// What the placeholders in a command template mean *right now*.
    ///
    /// Only the repository that is actually open can supply a file or a
    /// commit: on Home or the worktree list the highlighted row is often a
    /// different repository from the one the diff view last showed, and
    /// handing that repository's file path to a tool launched in another one
    /// would be worse than having no value at all.
    pub(super) fn tool_context(&self, path: &Path) -> ToolContext {
        let mut ctx = ToolContext::for_repo(path);
        let current = self
            .repo_index
            .filter(|&i| self.repos.get(i).is_some_and(|r| r.path == path));
        let Some(current) = current else {
            if self.screen == Screen::Repo
                && let Some(worktree) = self
                    .repo_data
                    .iter()
                    .flat_map(|d| &d.worktrees)
                    .find(|w| Path::new(&w.path) == path)
            {
                ctx.branch.clone_from(&worktree.branch);
                return ctx;
            }
            ctx.branch = self
                .repos
                .iter()
                .position(|r| r.path == path)
                .and_then(|i| self.home_rows.get(&i))
                .map(|row| row.branch.clone())
                .filter(|b| !b.is_empty());
            return ctx;
        };
        ctx.branch = self
            .repo_data
            .as_ref()
            .map(|d| d.summary.current_branch.clone())
            .or_else(|| self.home_rows.get(&current).map(|row| row.branch.clone()))
            .filter(|b| !b.is_empty());

        match self.screen {
            Screen::Diff => {
                if let Some(diff) = self.diff.as_ref() {
                    if let Some(file) = diff.files.get(diff.file_idx) {
                        ctx.file = Some(handoff::absolute_file(path, &file.path));
                    }
                    ctx.line = current_diff_line(diff);
                    if diff.target != WORKING_TREE {
                        ctx.hash = Some(diff.target.clone());
                    }
                }
            }
            Screen::Repo => {
                let item = self.selected_item_index();
                if let (Some(item), Some(data)) = (item, self.repo_data.as_ref()) {
                    match self.repo_tab {
                        RepoTab::Status => {
                            ctx.file = data
                                .working_files
                                .get(item)
                                .map(|f| handoff::absolute_file(path, &f.path));
                        }
                        RepoTab::Commits => {
                            ctx.hash = data.commits.get(item).map(|c| c.hash.clone());
                        }
                        RepoTab::Branches => {
                            if let Some(b) = data.branches.get(item) {
                                ctx.branch = Some(b.name.clone());
                            }
                        }
                        RepoTab::Tags => {
                            ctx.hash = data.tags.get(item).map(|t| t.hash.clone());
                        }
                        RepoTab::Stash => {
                            ctx.hash = data.stashes.get(item).map(|s| s.ref_name.clone());
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        ctx
    }

    /// Why a template could not be turned into a command, in the user's
    /// language, naming the placeholder and where its value would come from.
    fn template_error_message(&self, err: &TemplateError) -> String {
        let placeholder = err.placeholder().unwrap_or_default();
        match err {
            TemplateError::Empty => self.tt("Command is empty", "コマンドが空です"),
            TemplateError::Split(e) => format!(
                "{}: {e}",
                self.tt("Cannot parse command", "コマンドを解析できません")
            ),
            TemplateError::ProgramPlaceholder => self.tt(
                "A placeholder cannot choose which program runs",
                "実行するプログラム名にプレースホルダは使えません",
            ),
            TemplateError::Missing(_) => format!(
                "{placeholder} {} {}",
                self.tt("has no value here.", "はこの画面では値がありません。"),
                self.placeholder_source(placeholder)
            ),
            TemplateError::ControlChar(_) => format!(
                "{placeholder} {}",
                self.tt(
                    "contains a control character and was refused",
                    "に制御文字が含まれるため実行しませんでした"
                )
            ),
            TemplateError::OptionLike(_) => format!(
                "{placeholder} {}",
                self.tt(
                    "starts with '-' and would be read as an option — refused",
                    "が '-' で始まりオプションとして解釈されるため実行しませんでした"
                )
            ),
        }
    }

    /// Where the value for a placeholder comes from, so a refusal says what
    /// to do instead of only what went wrong.
    fn placeholder_source(&self, placeholder: &str) -> String {
        match placeholder {
            "{file}" | "{line}" => self.tt(
                "Open a file in the diff view first.",
                "先に diff でファイルを開いてください。",
            ),
            "{branch}" => self.tt(
                "Open the repository first.",
                "先にリポジトリを開いてください。",
            ),
            "{hash}" => self.tt(
                "Select a commit, tag or stash first.",
                "先にコミット・タグ・stash を選んでください。",
            ),
            _ => String::new(),
        }
    }

    /// `false` (with the error already set) when local tools cannot run
    /// against this path at all.
    pub(super) fn local_tool_ready(&mut self, path: &Path) -> bool {
        if git::parse_ssh_repo(path).is_some() || !path.is_dir() {
            self.error = Some(self.tt(
                "Local tools require an existing local directory",
                "ローカルツールには存在するローカルディレクトリが必要です",
            ));
            return false;
        }
        true
    }

    /// Expand a template against the current context, vet the program, and
    /// queue it. Closes the menu only on success, so a refusal leaves the
    /// user where they can fix it.
    fn launch_template(&mut self, path: &Path, template: &str, wait: bool) {
        if !self.local_tool_ready(path) {
            return;
        }
        let built = build_command(template, &self.tool_context(path));
        self.queue_work_tool(path, built, wait);
    }

    /// Open the configured editor on what is being looked at.
    pub(super) fn launch_editor(&mut self, path: &Path) {
        if !self.local_tool_ready(path) {
            return;
        }
        let template = self.prefs.editor_command.clone();
        let ctx = self.editor_context(path);
        let built = handoff::expand_editor(&template, &ctx).map(|(program, args)| ExternalDiff {
            program,
            args,
            cwd: path.to_path_buf(),
        });
        let wait = self.editor_waits();
        let place = editor_place(&ctx);
        if self.queue_work_tool(path, built, wait) && !wait {
            // The window may come up behind this one; say what happened.
            let program = template_program(&template).unwrap_or_default();
            self.post_status(match self.lang() {
                crate::config::Language::English => format!("Opened {place} in {program}"),
                crate::config::Language::Japanese => format!("{program} で {place} を開きました"),
            });
        }
    }

    /// A deleted file is dropped: an editor would offer to create it.
    fn editor_context(&self, path: &Path) -> ToolContext {
        let mut ctx = self.tool_context(path);
        if ctx.file.as_ref().is_some_and(|f| !f.is_file()) {
            ctx.file = None;
            ctx.line = None;
        }
        ctx
    }

    fn editor_waits(&self) -> bool {
        self.prefs.editor_wait
            || template_program(&self.prefs.editor_command)
                .is_some_and(|p| handoff::is_terminal_editor(&p))
    }

    /// Vet the program and queue the command. `false`, with the error set,
    /// when nothing was queued.
    fn queue_work_tool(
        &mut self,
        path: &Path,
        built: Result<ExternalDiff, TemplateError>,
        wait: bool,
    ) -> bool {
        let built = built.map_err(|e| self.template_error_message(&e));
        match built.and_then(|mut c| {
            c.program = crate::resolve_program(&c.program)?
                .to_string_lossy()
                .into_owned();
            Ok(c)
        }) {
            Ok(command) => {
                self.pending_work_tool = Some(WorkTool { command, wait });
                self.tool_menu = None;
                if !wait {
                    self.note_window_tool(path.to_path_buf());
                }
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// The lazygit panel matching the current view, as its start argument.
    pub(super) fn lazygit_panel(&self, path: &Path) -> Option<&'static str> {
        let open_here = self
            .repo_index
            .and_then(|i| self.repos.get(i))
            .is_some_and(|r| r.path == path);
        match (open_here, self.screen) {
            (true, Screen::Repo) => match self.repo_tab {
                RepoTab::Status => Some("status"),
                RepoTab::Commits => Some("log"),
                RepoTab::Branches => Some("branch"),
                RepoTab::Stash => Some("stash"),
                _ => None,
            },
            (true, Screen::Diff) => self.diff.as_ref().map(|d| {
                if d.target == WORKING_TREE {
                    "status"
                } else if d.target.starts_with("stash@{") {
                    "stash"
                } else {
                    "log"
                }
            }),
            _ => None,
        }
    }

    /// The custom entries the `O` menu shows, capped so the popup stays a
    /// glanceable list. A hand-edited prefs.json with more is not an error;
    /// the extras are simply not offered, and the menu says so.
    pub fn menu_custom_commands(&self) -> &[CustomCommand] {
        let n = self.prefs.custom_commands.len().min(MAX_CUSTOM_COMMANDS);
        &self.prefs.custom_commands[..n]
    }

    pub fn custom_commands(&self) -> &[CustomCommand] {
        &self.prefs.custom_commands
    }

    pub fn tool_menu_lines(&self) -> Vec<String> {
        let Some(path) = &self.tool_menu else {
            return vec![];
        };
        if git::parse_ssh_repo(path).is_some() {
            return vec![
                path.display().to_string(),
                self.tt(
                    "Local shell/editor/clients are unsupported over SSH.",
                    "SSHのシェル・エディタ・Gitクライアント起動は非対応です。",
                ),
                self.tt("Esc: close", "Esc: 閉じる"),
            ];
        }
        let availability = |program: &str| {
            if crate::resolve_program(program).is_ok() {
                String::new()
            } else {
                self.tt(" [not installed / not on PATH]", " [未導入・PATHなし]")
            }
        };
        let template_availability = |template: &str| match template_program(template) {
            Some(program) => availability(&program),
            None => self.tt(" [invalid command]", " [コマンドが不正]"),
        };
        let mut lines = vec![
            path.display().to_string(),
            self.tt("t  Shell", "t  シェル"),
            format!(
                "e  {}: {}{}{}",
                self.tt("Editor", "エディタ"),
                self.prefs.editor_command,
                self.editor_destination(path),
                template_availability(&self.prefs.editor_command)
            ),
        ];
        if let Some(tool) = self.menu_diff_tool() {
            lines.push(format!(
                "d  {}: {tool}  → {}{}",
                self.tt("Diff", "差分"),
                self.diff_request_label(&self.diff_request(path)),
                template_availability(&tool)
            ));
        }
        lines.push(format!("l  lazygit{}", availability("lazygit")));
        lines.push(format!("g  GitUI{}", availability("gitui")));
        for (i, cmd) in self.menu_custom_commands().iter().enumerate() {
            lines.push(format!(
                "{}  {}: {}{}",
                i + 1,
                cmd.label,
                cmd.command,
                template_availability(&cmd.command)
            ));
        }
        let hidden = self
            .prefs
            .custom_commands
            .len()
            .saturating_sub(MAX_CUSTOM_COMMANDS);
        if hidden > 0 {
            lines.push(match self.lang() {
                crate::config::Language::English => {
                    format!("   {hidden} further custom commands are not shown")
                }
                crate::config::Language::Japanese => {
                    format!("   他 {hidden} 件の追加コマンドは表示されません")
                }
            });
        }
        lines.push(String::new());
        lines.push(self.tt("y  Copy path", "y  パスをコピー"));
        lines.push(format!(
            "{}   {}: {}   {} ({}/{})",
            self.tt("c  Set editor", "c  エディタ設定"),
            self.tt("w  Wait for editor", "w  エディタ終了待機"),
            if self.editor_waits() {
                self.tt("on", "オン")
            } else {
                self.tt("off", "オフ")
            },
            self.tt("x  Custom commands", "x  追加コマンド"),
            self.prefs.custom_commands.len(),
            MAX_CUSTOM_COMMANDS
        ));
        lines
    }

    /// `  → src/main.rs:42` when the editor will be pointed at a file.
    fn editor_destination(&self, path: &Path) -> String {
        let ctx = self.editor_context(path);
        let template = &self.prefs.editor_command;
        // Unchanged by the file means that the editor is not told about it.
        let root_only = ToolContext::for_repo(path);
        if ctx.file.is_none()
            || handoff::expand_editor(template, &ctx).ok()
                == handoff::expand_editor(template, &root_only).ok()
        {
            return String::new();
        }
        format!("  → {}", editor_place(&ctx))
    }

    pub(super) fn handle_tool_menu(&mut self, key: KeyEvent) {
        let Some(path) = self.tool_menu.clone() else {
            return;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.tool_menu = None;
            }
            KeyCode::Char('c') => {
                self.input = Some(InputKind::EditorCommand);
                self.input_buf = self.prefs.editor_command.clone();
            }
            KeyCode::Char('w') => {
                self.prefs.editor_wait = !self.prefs.editor_wait;
                self.persist_prefs();
                if self.editor_waits() && !self.prefs.editor_wait {
                    let message = self.tt(
                        "An editor inside the terminal is always waited for",
                        "端末内で動くエディタは常に終了を待ちます",
                    );
                    self.post_status(message);
                }
            }
            KeyCode::Char('x') => {
                self.tool_menu = None;
                self.open_tool_editor();
            }
            KeyCode::Char('y') => {
                let label = self.tt("path", "パス");
                let value = path.display().to_string();
                self.yank(&label, &value);
            }
            KeyCode::Char('t') => {
                self.tool_menu = None;
                self.queue_shell(path);
            }
            KeyCode::Char('e') => {
                self.launch_editor(&path);
            }
            KeyCode::Char('d') => self.launch_menu_diff(&path),
            KeyCode::Char(c @ ('l' | 'g')) => {
                if !self.local_tool_ready(&path) {
                    return;
                }
                let (program, panel) = if c == 'l' {
                    ("lazygit", self.lazygit_panel(&path))
                } else {
                    ("gitui", None)
                };
                let command = ExternalDiff {
                    program: program.into(),
                    args: panel.map(str::to_string).into_iter().collect(),
                    cwd: path.clone(),
                };
                // Both are full-screen terminal clients: the TUI has to stand
                // down while they own the terminal.
                self.queue_work_tool(&path, Ok(command), true);
            }
            KeyCode::Char(d @ '1'..='9') => {
                let idx = d as usize - '1' as usize;
                let Some(cmd) = self.menu_custom_commands().get(idx).cloned() else {
                    return;
                };
                self.launch_template(&path, &cmd.command, cmd.wait);
            }
            _ => {}
        }
    }

    // ---- custom command editor -------------------------------------------

    /// Open the editor for `prefs.custom_commands` (`x` in Settings or in the
    /// `O` menu). Config is written through `config::write_atomic`, like every
    /// other preference change, via `persist_prefs`.
    pub fn open_tool_editor(&mut self) {
        let selected = self
            .prefs
            .custom_commands
            .len()
            .saturating_sub(1)
            .min(self.tool_editor.as_ref().map_or(0, |e| e.selected));
        self.tool_editor = Some(ToolEditor {
            selected,
            ..ToolEditor::default()
        });
    }

    pub fn tool_editor_lines(&self) -> Vec<String> {
        let Some(editor) = self.tool_editor.as_ref() else {
            return vec![];
        };
        match editor.stage {
            EditStage::Label => {
                return vec![
                    self.tt("Label shown in the O menu:", "O メニューに表示する名前:"),
                    format!("{}█", editor.buf),
                    self.tt("Enter: next   Esc: cancel", "Enter: 次へ   Esc: 取消"),
                ];
            }
            EditStage::Command => {
                return vec![
                    format!(
                        "{} {}",
                        self.tt("Command for", "コマンド:"),
                        editor.draft_label
                    ),
                    format!("{}█", editor.buf),
                    format!(
                        "{} {}",
                        self.tt("Placeholders:", "プレースホルダ:"),
                        PLACEHOLDERS.join(" ")
                    ),
                    self.tt("Enter: save   Esc: cancel", "Enter: 保存   Esc: 取消"),
                ];
            }
            EditStage::List => {}
        }
        let mut lines = Vec::new();
        if self.prefs.custom_commands.is_empty() {
            lines.push(self.tt("No custom commands yet.", "追加コマンドはまだありません。"));
        }
        for (i, cmd) in self.prefs.custom_commands.iter().enumerate() {
            lines.push(format!(
                "{}{} {} [{}]  {}{}",
                if i == editor.selected { "▸ " } else { "  " },
                if i < MAX_CUSTOM_COMMANDS {
                    (i + 1).to_string()
                } else {
                    "-".to_string()
                },
                if cmd.wait {
                    self.tt("wait", "待機")
                } else {
                    self.tt("no wait", "非待機")
                },
                cmd.label,
                cmd.command,
                if i < MAX_CUSTOM_COMMANDS {
                    String::new()
                } else {
                    self.tt(" (not in the menu)", "（メニュー対象外）")
                }
            ));
        }
        lines.push(String::new());
        lines.push(self.tt(
            "a: add   e: edit   d: delete   w: wait on/off   Esc: close",
            "a: 追加   e: 編集   d: 削除   w: 待機切替   Esc: 閉じる",
        ));
        lines
    }

    pub(super) fn handle_tool_editor(&mut self, key: KeyEvent) {
        let Some((stage, selected)) = self.tool_editor.as_ref().map(|e| (e.stage, e.selected))
        else {
            return;
        };
        if stage != EditStage::List {
            match key.code {
                KeyCode::Esc => self.cancel_tool_edit(),
                KeyCode::Enter => self.commit_tool_edit(),
                KeyCode::Backspace => {
                    if let Some(editor) = self.tool_editor.as_mut() {
                        editor.buf.pop();
                    }
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    if let Some(editor) = self.tool_editor.as_mut() {
                        editor.buf.push(c);
                    }
                }
                _ => {}
            }
            return;
        }
        let len = self.prefs.custom_commands.len();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.tool_editor = None,
            KeyCode::Down | KeyCode::Char('j') => {
                self.set_tool_edit_selection(move_index(selected, len, 1))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.set_tool_edit_selection(move_index(selected, len, -1))
            }
            KeyCode::Char('a') => {
                if len >= MAX_CUSTOM_COMMANDS {
                    self.error = Some(self.tt(
                        "The O menu holds six custom commands; delete one first",
                        "追加コマンドは6件までです。先に削除してください",
                    ));
                    return;
                }
                self.begin_tool_edit(None, String::new());
            }
            KeyCode::Char('e') => {
                let Some(label) = self
                    .prefs
                    .custom_commands
                    .get(selected)
                    .map(|c| c.label.clone())
                else {
                    return;
                };
                self.begin_tool_edit(Some(selected), label);
            }
            KeyCode::Char('d') => {
                if selected < len {
                    self.confirm = Some(Confirm::DeleteCommand(selected));
                }
            }
            KeyCode::Char('w') => {
                let Some(cmd) = self.prefs.custom_commands.get_mut(selected) else {
                    return;
                };
                cmd.wait = !cmd.wait;
                self.persist_prefs();
            }
            _ => {}
        }
    }

    pub(super) fn delete_custom_command(&mut self, index: usize) {
        let len = self.prefs.custom_commands.len();
        if index < len {
            self.prefs.custom_commands.remove(index);
            self.set_tool_edit_selection(index.min(len.saturating_sub(2)));
            self.persist_prefs();
        }
    }

    fn set_tool_edit_selection(&mut self, index: usize) {
        if let Some(editor) = self.tool_editor.as_mut() {
            editor.selected = index;
        }
    }

    /// Start typing an entry: `target` is the index being replaced, or `None`
    /// to append a new one.
    fn begin_tool_edit(&mut self, target: Option<usize>, label: String) {
        if let Some(editor) = self.tool_editor.as_mut() {
            editor.target = target;
            editor.buf = label;
            editor.draft_label.clear();
            editor.stage = EditStage::Label;
        }
    }

    fn cancel_tool_edit(&mut self) {
        if let Some(editor) = self.tool_editor.as_mut() {
            editor.stage = EditStage::List;
            editor.buf.clear();
            editor.draft_label.clear();
            editor.target = None;
        }
    }

    /// Enter in the label step moves to the command step; in the command step
    /// it validates and saves.
    fn commit_tool_edit(&mut self) {
        let Some((stage, text, target, draft_label)) = self.tool_editor.as_ref().map(|e| {
            (
                e.stage,
                e.buf.trim().to_string(),
                e.target,
                e.draft_label.clone(),
            )
        }) else {
            return;
        };
        match stage {
            EditStage::Label => {
                if text.is_empty() {
                    self.error = Some(self.tt("A label is required", "名前を入力してください"));
                    return;
                }
                let existing = target
                    .and_then(|i| self.prefs.custom_commands.get(i))
                    .map(|c| c.command.clone())
                    .unwrap_or_default();
                if let Some(editor) = self.tool_editor.as_mut() {
                    editor.draft_label = text;
                    editor.buf = existing;
                    editor.stage = EditStage::Command;
                }
            }
            EditStage::Command => {
                // Validated against a bare context: this catches what is wrong
                // in *every* view (no program, a placeholder as the program,
                // an unbalanced quote) without rejecting a template whose
                // `{file}` merely has no value while it is being typed.
                if let Err(e) = handoff::expand(&text, &ToolContext::for_repo("/"))
                    && !matches!(e, TemplateError::Missing(_))
                {
                    self.error = Some(self.template_error_message(&e));
                    return;
                }
                let wait = target
                    .and_then(|i| self.prefs.custom_commands.get(i))
                    .is_some_and(|c| c.wait);
                let entry = CustomCommand {
                    label: draft_label,
                    command: text,
                    wait,
                };
                let index = match target {
                    Some(i) if i < self.prefs.custom_commands.len() => {
                        self.prefs.custom_commands[i] = entry;
                        i
                    }
                    _ => {
                        if self.prefs.custom_commands.len() >= MAX_CUSTOM_COMMANDS {
                            return;
                        }
                        self.prefs.custom_commands.push(entry);
                        self.prefs.custom_commands.len() - 1
                    }
                };
                self.set_tool_edit_selection(index);
                self.cancel_tool_edit();
                self.persist_prefs();
            }
            EditStage::List => {}
        }
    }

    // ---- yank ------------------------------------------------------------

    /// Copy the identifier that matters for the current selection.
    ///
    /// The dashboard's whole premise is that the real work happens elsewhere,
    /// and retyping a hash into that shell by hand is the tax on every
    /// hand-off.
    pub(super) fn yank_current(&mut self) {
        let Some((label, value)) = self.yank_target() else {
            let message = self.tt(
                "Nothing to copy here",
                "ここにはコピーできる項目がありません",
            );
            self.post_status(message);
            return;
        };
        self.yank(&label, &value);
    }

    pub(super) fn yank(&mut self, label: &str, value: &str) {
        let result = clipboard::copy(value).map(|c| (c.via, c.text));
        self.report_copy(label, result);
    }

    /// What `y` copies on the current screen: the identifier a user would
    /// otherwise retype into the shell they just jumped to.
    pub(super) fn yank_target(&self) -> Option<(String, String)> {
        let repo_path = self.current_work_path();
        match self.screen {
            Screen::Diff => {
                let diff = self.diff.as_ref()?;
                let path = repo_path?;
                if let Some(file) = diff.files.get(diff.file_idx) {
                    return Some((
                        self.tt("file", "ファイル"),
                        handoff::absolute_file(&path, &file.path)
                            .display()
                            .to_string(),
                    ));
                }
                if diff.target != WORKING_TREE {
                    return Some((self.tt("commit", "コミット"), diff.target.clone()));
                }
                Some((self.tt("path", "パス"), path.display().to_string()))
            }
            Screen::Repo => {
                let path = repo_path?;
                let fallback = || Some((self.tt("path", "パス"), path.display().to_string()));
                let (Some(item), Some(data)) =
                    (self.selected_item_index(), self.repo_data.as_ref())
                else {
                    return fallback();
                };
                match self.repo_tab {
                    RepoTab::Status => data.working_files.get(item).map(|f| {
                        (
                            self.tt("file", "ファイル"),
                            handoff::absolute_file(&path, &f.path).display().to_string(),
                        )
                    }),
                    RepoTab::Commits => data
                        .commits
                        .get(item)
                        .map(|c| (self.tt("commit", "コミット"), c.hash.clone())),
                    RepoTab::Branches => data
                        .branches
                        .get(item)
                        .map(|b| (self.tt("branch", "ブランチ"), b.name.clone())),
                    RepoTab::Tags => data
                        .tags
                        .get(item)
                        .map(|t| (self.tt("tag", "タグ"), t.name.clone())),
                    RepoTab::Stash => data
                        .stashes
                        .get(item)
                        .map(|s| (self.tt("stash", "stash"), s.ref_name.clone())),
                    // The email, not the display name: it is what
                    // `git log --author=` wants.
                    RepoTab::Contributors => data.contributors.get(item).map(|c| {
                        (
                            self.tt("author", "作者"),
                            if c.email.is_empty() {
                                c.name.clone()
                            } else {
                                c.email.clone()
                            },
                        )
                    }),
                    RepoTab::Worktrees => data
                        .worktrees
                        .get(item)
                        .map(|w| (self.tt("worktree", "worktree"), w.path.clone())),
                }
                .or_else(fallback)
            }
            _ => repo_path.map(|p| (self.tt("path", "パス"), p.display().to_string())),
        }
    }

    pub fn after_external_work(&mut self, path: &Path) {
        if self.screen == Screen::Workspace {
            self.reload_workspace();
        }
        let canonical = path.canonicalize().ok();
        let indices: Vec<_> = self
            .repos
            .iter()
            .enumerate()
            .filter_map(|(i, repo)| {
                let matches = repo.path == path
                    || canonical
                        .as_ref()
                        .is_some_and(|p| repo.path.canonicalize().ok().as_ref() == Some(p));
                matches.then_some(i)
            })
            .collect();
        // A worktree shares its commits, branches and stashes with the
        // repository it was opened from.
        let of_open_repo = self
            .repo_data
            .as_ref()
            .is_some_and(|d| d.worktrees.iter().any(|w| Path::new(&w.path) == path));
        if let Some(open) = self.repo_index
            && of_open_repo
            && !indices.contains(&open)
        {
            self.reload_repo_quietly(open);
        }
        for i in indices {
            self.refresh_home_row(i);
            if self.repo_index == Some(i) {
                self.reload_repo_quietly(i);
                if self.screen == Screen::Diff {
                    self.reload_diff_files();
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
