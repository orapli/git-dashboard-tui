//! Launching the external diff viewer, and coming back from other programs.
//!
//! The viewer is asked for the same thing the built-in one would show. When it
//! cannot be used — not installed, or the repository is remote — the built-in
//! viewer opens instead, so `Enter` always leads to a diff.

use super::*;
use std::path::Path;
use std::time::{Duration, Instant};

/// `DiffRequest::target` for "the working tree"; see `DiffView::target`.
pub(super) const WORKING_TREE: &str = "WORKING_TREE";

/// Offered in the `O` menu when no diff command is configured but it exists.
const DEFAULT_DIFF_TOOL: &str = "hunk";

/// Returning to the terminal can report focus several times in a row.
const FOCUS_REFRESH_INTERVAL: Duration = Duration::from_secs(2);

/// What a diff viewer is asked to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRequest {
    pub base: Option<String>,
    pub target: String,
    /// Restrict a working-tree diff to these repository-relative paths: the
    /// selected file, preceded by its old name if it was renamed.
    pub files: Vec<String>,
}

impl DiffRequest {
    pub fn working_tree(files: Vec<String>) -> Self {
        Self {
            base: None,
            target: WORKING_TREE.into(),
            files,
        }
    }

    pub fn revision(target: impl Into<String>) -> Self {
        Self {
            base: None,
            target: target.into(),
            files: Vec::new(),
        }
    }

    pub fn range(base: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            base: Some(base.into()),
            ..Self::revision(target)
        }
    }

    pub fn is_working_tree(&self) -> bool {
        self.target == WORKING_TREE
    }
}

impl App {
    /// Open `request` in the configured viewer. `false` means the caller
    /// should show the built-in one.
    pub(super) fn launch_external(&mut self, repo_idx: usize, request: &DiffRequest) -> bool {
        let command = self.prefs.diff_command.trim().to_string();
        if command.is_empty() {
            return false;
        }
        let Some(path) = self.repos.get(repo_idx).map(|r| r.path.clone()) else {
            return false;
        };
        if git::parse_ssh_repo(&path).is_some() {
            return false;
        }
        match self.queue_diff_tool(&command, &path, request) {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(format!(
                    "{} {e}",
                    self.tt("Showing the built-in diff.", "内蔵の差分表示で開きました。")
                ));
                false
            }
        }
    }

    /// Vetted before the terminal is handed over: a missing program would
    /// otherwise blank the screen only to come back with an error.
    fn queue_diff_tool(
        &mut self,
        command: &str,
        path: &Path,
        request: &DiffRequest,
    ) -> Result<(), String> {
        let mut ext = resolve_diff_command(command, path, request)?;
        ext.program = crate::resolve_program(&ext.program)?
            .to_string_lossy()
            .into_owned();
        self.pending_external = Some(ext);
        Ok(())
    }

    /// The viewer the `O` menu offers, if any.
    pub(super) fn menu_diff_tool(&self) -> Option<String> {
        let configured = self.prefs.diff_command.trim();
        if !configured.is_empty() {
            return Some(configured.to_string());
        }
        crate::resolve_program(DEFAULT_DIFF_TOOL)
            .is_ok()
            .then(|| DEFAULT_DIFF_TOOL.to_string())
    }

    /// The whole change the user is looking at in the repository at `path`.
    pub(super) fn diff_request(&self, path: &Path) -> DiffRequest {
        let whole_tree = DiffRequest::working_tree(Vec::new());
        let open_here = self
            .repo_index
            .and_then(|i| self.repos.get(i))
            .is_some_and(|r| r.path == path);
        if !open_here {
            return whole_tree;
        }
        match self.screen {
            Screen::Diff => self.diff.as_ref().map(|d| DiffRequest {
                base: d.base.clone(),
                target: d.target.clone(),
                files: Vec::new(),
            }),
            Screen::Repo => match self.repo_tab {
                RepoTab::Commits => match (&self.commit_base, &self.commit_target) {
                    (Some(base), Some(target)) => Some(DiffRequest::range(base, target)),
                    _ => self
                        .selected_item_index()
                        .and_then(|i| self.repo_data.as_ref()?.commits.get(i))
                        .map(|c| DiffRequest::revision(&c.hash)),
                },
                RepoTab::Tags => match (&self.tag_base, &self.tag_target) {
                    (Some(base), Some(target)) => Some(DiffRequest::range(base, target)),
                    _ => None,
                },
                RepoTab::Stash => self
                    .selected_item_index()
                    .and_then(|i| self.repo_data.as_ref()?.stashes.get(i))
                    .map(|s| DiffRequest::revision(&s.ref_name)),
                _ => None,
            },
            _ => None,
        }
        .unwrap_or(whole_tree)
    }

    pub(super) fn diff_request_label(&self, request: &DiffRequest) -> String {
        if request.is_working_tree() {
            return self.tt("uncommitted changes", "未コミットの変更");
        }
        // Full hashes would push the rest of the menu line out of the popup.
        let short = |s: &str| {
            if s.len() >= 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
                s[..8].to_string()
            } else {
                s.to_string()
            }
        };
        match &request.base {
            Some(base) => format!("{}...{}", short(base), short(&request.target)),
            None => short(&request.target),
        }
    }

    pub(super) fn launch_menu_diff(&mut self, path: &Path) {
        let Some(command) = self.menu_diff_tool() else {
            return;
        };
        if !self.local_tool_ready(path) {
            return;
        }
        let request = self.diff_request(path);
        match self.queue_diff_tool(&command, path, &request) {
            Ok(()) => self.tool_menu = None,
            Err(e) => self.error = Some(e),
        }
    }

    /// Remember that a program is working on `path` in its own window. There
    /// is no exit to wait for, so its changes are picked up when the user
    /// comes back to this terminal.
    pub(super) fn note_window_tool(&mut self, path: PathBuf) {
        self.window_tool = Some((path, Instant::now()));
    }

    /// The terminal regained focus (reported only by terminals that support
    /// it; inside tmux it needs `focus-events on`).
    pub fn handle_focus_gained(&mut self) {
        let Some((path, last)) = self.window_tool.as_mut() else {
            return;
        };
        if last.elapsed() < FOCUS_REFRESH_INTERVAL {
            return;
        }
        *last = Instant::now();
        let path = path.clone();
        self.after_external_work(&path);
    }
}

#[cfg(test)]
mod tests;
