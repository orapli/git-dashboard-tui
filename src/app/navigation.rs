//! The feel of moving around: line editing, paging, and coming back to where
//! you were.

use super::App;
use super::helpers::{clamp_index, move_index};
use super::types::*;
use crate::handoff::EditStage;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

/// How long a message stays in the footer once nothing is running.
const STATUS_TTL: Duration = Duration::from_secs(6);
/// Rows a page moves by before the first frame has been measured.
const DEFAULT_PAGE: usize = 20;
/// Far past either end of any list; every move clamps.
const TO_THE_END: isize = 1 << 30;

/// Byte offset of the character `from_end` characters before the end.
fn byte_at(buf: &str, from_end: usize) -> usize {
    buf.char_indices()
        .rev()
        .take(from_end)
        .last()
        .map_or(buf.len(), |(i, _)| i)
}

/// Start of the word before `at`, as `Ctrl+W` and `Ctrl+Left` see it. A path
/// component is a word, so a mistyped folder can be taken back on its own.
fn word_start(buf: &str, at: usize) -> usize {
    let is_break = |c: char| c.is_whitespace() || matches!(c, '/' | '\\' | ',');
    let head = buf[..at].trim_end_matches(is_break);
    head.char_indices()
        .rev()
        .find(|&(_, c)| is_break(c))
        .map_or(0, |(i, c)| i + c.len_utf8())
}

/// Apply an editing key to a single-line field. The cursor is counted from the
/// end, so that filling a field in leaves it after the text. `None` when `key`
/// is not an editing key, otherwise whether the text changed.
pub fn edit_line(buf: &mut String, from_end: &mut usize, key: &KeyEvent) -> Option<bool> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let len = buf.chars().count();
    *from_end = (*from_end).min(len);
    let at = byte_at(buf, *from_end);
    let before = buf.len();
    match key.code {
        KeyCode::Home => *from_end = len,
        KeyCode::Char('a') if ctrl => *from_end = len,
        KeyCode::End => *from_end = 0,
        KeyCode::Char('e') if ctrl => *from_end = 0,
        KeyCode::Left if ctrl => *from_end = buf[word_start(buf, at)..].chars().count(),
        KeyCode::Left => *from_end = (*from_end + 1).min(len),
        KeyCode::Right if ctrl => {
            let is_break = |c: char| c.is_whitespace() || matches!(c, '/' | '\\' | ',');
            let rest = buf[at..].trim_start_matches(is_break);
            *from_end = rest.find(is_break).map_or(0, |i| rest[i..].chars().count());
        }
        KeyCode::Right => *from_end = from_end.saturating_sub(1),
        KeyCode::Backspace => {
            if let Some(c) = buf[..at].chars().next_back() {
                buf.remove(at - c.len_utf8());
            }
        }
        KeyCode::Delete => {
            if at < buf.len() {
                buf.remove(at);
                *from_end -= 1;
            }
        }
        KeyCode::Char('w') if ctrl => {
            buf.replace_range(word_start(buf, at)..at, "");
        }
        KeyCode::Char('u') if ctrl => buf.replace_range(..at, ""),
        KeyCode::Char('k') if ctrl => {
            buf.truncate(at);
            *from_end = 0;
        }
        KeyCode::Char(c) if !ctrl => buf.insert(at, c),
        _ => return None,
    }
    Some(buf.len() != before)
}

/// `buf` with the cursor drawn into it.
pub fn with_cursor(buf: &str, from_end: usize) -> String {
    let at = byte_at(buf, from_end);
    format!("{}█{}", &buf[..at], &buf[at..])
}

impl App {
    /// Whether key presses are text for an open field.
    pub(super) fn is_typing(&self) -> bool {
        self.confirm.is_none()
            && (self.input.is_some()
                || self
                    .tool_editor
                    .as_ref()
                    .is_some_and(|e| e.stage != EditStage::List))
    }

    pub fn input_display(&self) -> String {
        with_cursor(&self.input_buf, self.input_cursor)
    }

    /// Bring the list behind an open filter prompt in line with its text.
    pub(super) fn apply_live_filter(&mut self) {
        let text = self.input_buf.clone();
        match self.input {
            Some(InputKind::Filter) => match self.screen {
                Screen::Home => {
                    self.home_filter = text;
                    self.home_selected = 0;
                }
                Screen::GlobalMembers => {
                    self.global_member_filter = text;
                    self.global_member_selected = 0;
                    self.global_member_repo_selected = 0;
                }
                _ => {
                    self.list_filter = text;
                    self.list_selected = 0;
                }
            },
            Some(InputKind::FinderFilter) => {
                if let Some(finder) = self.repo_finder.as_mut() {
                    finder.filter = text;
                    finder.selected_idx = 0;
                }
            }
            Some(InputKind::CommitFilter) => {
                self.commit_filter = text;
                self.select_first_commit_match();
            }
            Some(InputKind::WorkspaceQuery) => {
                self.workspace.filter = text;
                self.workspace.selected = 0;
            }
            Some(InputKind::LogFilter) => {
                if let Some(log) = self.log.as_mut() {
                    log.filter = text;
                }
                self.select_first_log_match();
            }
            _ => {}
        }
    }

    /// The filter an open filter prompt edits, or `None` for other prompts.
    fn live_filter(&self) -> Option<&str> {
        match self.input? {
            InputKind::Filter => Some(match self.screen {
                Screen::Home => &self.home_filter,
                Screen::GlobalMembers => &self.global_member_filter,
                _ => &self.list_filter,
            }),
            InputKind::FinderFilter => self.repo_finder.as_ref().map(|f| f.filter.as_str()),
            InputKind::CommitFilter => Some(&self.commit_filter),
            InputKind::WorkspaceQuery => Some(&self.workspace.filter),
            InputKind::LogFilter => self.log.as_ref().map(|l| l.filter.as_str()),
            _ => None,
        }
    }

    /// Editing keys of an open prompt, and the arrows that move through the
    /// list being filtered without leaving the prompt.
    pub(super) fn handle_line_key(&mut self, key: &KeyEvent) -> bool {
        let step = match key.code {
            KeyCode::Up => -1,
            KeyCode::Down => 1,
            _ => 0,
        };
        if step != 0 && self.live_filter().is_some() {
            self.move_by(step);
            return true;
        }
        // A path prompt opens with "./"; an absolute or home path replaces it.
        if self.input_buf == "./"
            && self.input_cursor == 0
            && self.live_filter().is_none()
            && matches!(key.code, KeyCode::Char('/' | '~'))
        {
            self.input_buf.clear();
        }
        match edit_line(&mut self.input_buf, &mut self.input_cursor, key) {
            Some(changed) => {
                if changed {
                    self.path_completions.clear();
                    self.apply_live_filter();
                }
                true
            }
            None => false,
        }
    }

    /// Enter in a filter prompt. The list already shows the result, so the row
    /// chosen with the arrows stays chosen.
    pub(super) fn confirm_live_filter(&mut self) -> bool {
        let Some(applied) = self.live_filter() else {
            return false;
        };
        if applied != self.input_buf {
            self.apply_live_filter();
        }
        self.input = None;
        self.input_buf.clear();
        true
    }

    pub(super) fn clear_home_filter_preserve_selection(&mut self) {
        let selected = self.filtered_home().get(self.home_selected).copied();
        self.home_filter.clear();
        self.home_selected = selected
            .and_then(|repo| self.filtered_home().iter().position(|&i| i == repo))
            .unwrap_or(0);
    }

    /// Move the selection, or the text, of the current screen.
    pub(super) fn move_by(&mut self, delta: isize) {
        match self.screen {
            Screen::Home => self.move_home(delta),
            Screen::Repo => self.move_list(delta),
            Screen::Workspace => self.move_workspace(delta),
            Screen::Diff => self.diff_move(delta),
            Screen::Help => self.scroll_help_by(delta),
            Screen::Log => {
                if let Some(log) = self.log.as_mut() {
                    log.scroll = move_index(log.scroll, log.body.lines().count(), delta);
                }
            }
            Screen::Settings => match self.settings_tab {
                SettingsTab::Repositories => {
                    self.settings_selected =
                        move_index(self.settings_selected, self.repos.len(), delta);
                }
                SettingsTab::Members => {
                    self.settings_member_selected =
                        move_index(self.settings_member_selected, self.members.len(), delta);
                }
            },
            Screen::GlobalMembers => {
                let visible = self.filtered_global_members();
                if self.global_member_pane == FocusPane::List {
                    self.global_member_selected =
                        move_index(self.global_member_selected, visible.len(), delta);
                    self.global_member_repo_selected = 0;
                } else {
                    let len = visible
                        .get(self.global_member_selected)
                        .map_or(0, |&i| self.global_members[i].contributions.len());
                    self.global_member_repo_selected =
                        move_index(self.global_member_repo_selected, len, delta);
                }
            }
            Screen::CommitSearch => {
                if let Some(search) = self.commit_search.as_mut() {
                    search.selected = move_index(search.selected, search.hits.len(), delta);
                }
            }
            Screen::RepoFinder => {
                let len = self.filtered_finder_repos().len();
                if let Some(finder) = self.repo_finder.as_mut() {
                    finder.selected_idx = move_index(finder.selected_idx, len, delta);
                }
            }
        }
    }

    /// Rows one page covers here, less one so that a line stays in view.
    pub(super) fn page(&self) -> isize {
        let measured = match self.screen {
            Screen::Home => {
                let (header, end) = self.home_table_bounds.get();
                match end {
                    u16::MAX => 0,
                    _ => end.saturating_sub(header).saturating_sub(1),
                }
            }
            Screen::Repo => self.list_viewport.get().height,
            Screen::Workspace => self.workspace_viewport.get().height,
            Screen::Settings => self.settings_viewport.get().height,
            Screen::GlobalMembers if self.global_member_pane == FocusPane::Content => {
                self.global_member_repos_viewport.get().height
            }
            Screen::GlobalMembers => self.global_members_viewport.get().height,
            Screen::CommitSearch => self.commit_search_viewport.get().height,
            Screen::RepoFinder => self.finder_viewport.get().height,
            // Title, footer and the pane's own border.
            Screen::Diff | Screen::Log | Screen::Help => self.frame_size.get().1.saturating_sub(5),
        };
        match measured {
            0 => DEFAULT_PAGE as isize,
            rows => (rows as isize - 1).max(1),
        }
    }

    pub(super) fn half_page(&mut self, direction: isize) {
        let rows = (self.page() / 2).max(1);
        self.move_by(direction * rows);
    }

    /// `PageUp`/`PageDown` and `Home`/`End`, the same on every screen.
    pub(super) fn handle_paging(&mut self, key: &KeyEvent) -> bool {
        // The table of commits moves sideways with Home/End, and the Commits
        // tab scrolls its preview with PageUp/PageDown.
        let sideways = self.screen == Screen::GlobalMembers && self.global_matrix;
        let preview = self.screen == Screen::Repo && self.repo_tab == RepoTab::Commits;
        match key.code {
            KeyCode::PageDown if !preview => self.move_by(self.page()),
            KeyCode::PageUp if !preview => self.move_by(-self.page()),
            KeyCode::Home if !sideways => self.move_by(-TO_THE_END),
            KeyCode::End if !sideways => self.move_by(TO_THE_END),
            _ => return false,
        }
        true
    }

    /// Switch tabs, coming back to the row this tab was left on.
    pub(super) fn switch_tab(&mut self, tab: RepoTab) {
        if tab == self.repo_tab {
            return;
        }
        let row = self.selected_item_index().unwrap_or(0);
        self.tab_rows.insert(self.repo_tab, row);
        self.repo_tab = tab;
        self.list_filter.clear();
        self.commit_filter.clear();
        let wanted = self.tab_rows.get(&tab).copied().unwrap_or(0);
        let visible = self.visible_indices();
        self.list_selected = visible
            .iter()
            .position(|&i| i == wanted)
            .unwrap_or_else(|| clamp_index(wanted, visible.len()));
        self.after_list_move();
    }

    /// What the selected row of each repository tab stands for, to find it
    /// again in reloaded data. The top of Commits means "the newest" and is
    /// left out.
    pub(super) fn remembered_rows(&self) -> Vec<(RepoTab, String)> {
        let Some(data) = self.repo_data.as_ref() else {
            return Vec::new();
        };
        let current = self.selected_item_index().map(|row| (self.repo_tab, row));
        self.tab_rows
            .iter()
            .map(|(&tab, &row)| (tab, row))
            .filter(|(tab, _)| *tab != self.repo_tab)
            .chain(current)
            .filter(|&(tab, row)| tab != RepoTab::Commits || row > 0)
            .filter_map(|(tab, row)| Some((tab, data.row_id(tab, row)?)))
            .collect()
    }

    /// Select those rows again after a reload. One that is gone leaves the
    /// selection at the same height.
    pub(super) fn restore_rows(&mut self, rows: Vec<(RepoTab, String)>) {
        let visible = self.visible_indices();
        self.list_selected = clamp_index(self.list_selected, visible.len());
        let Some(data) = self.repo_data.as_ref() else {
            return;
        };
        for (tab, id) in rows {
            let found = (0..)
                .map_while(|row| data.row_id(tab, row))
                .position(|other| other == id);
            let Some(row) = found else { continue };
            if tab != self.repo_tab {
                self.tab_rows.insert(tab, row);
            } else if let Some(position) = visible.iter().position(|&i| i == row) {
                self.list_selected = position;
            }
        }
    }

    /// Leave the diff. On Status the list follows the file last looked at,
    /// which `[` and `]` may have changed since it was opened.
    pub(super) fn leave_diff(&mut self) {
        let file = self
            .diff
            .take()
            .filter(|d| self.repo_tab == RepoTab::Status && d.target == crate::git::WORKING_TREE)
            .and_then(|d| d.files.get(d.file_idx).map(|f| f.path.clone()));
        self.screen = Screen::Repo;
        self.focus = FocusPane::List;
        if let Some(file) = file
            && let Some(data) = self.repo_data.as_ref()
            && let Some(row) = self
                .visible_indices()
                .iter()
                .position(|&i| data.working_files.get(i).is_some_and(|f| f.path == file))
        {
            self.list_selected = row;
        }
    }

    /// A shell or another program is waiting to take over the terminal.
    pub fn handoff_pending(&self) -> bool {
        self.pending_external.is_some()
            || self.pending_terminal.is_some()
            || self.pending_work_tool.is_some()
    }

    /// Retire a message that has been up long enough to read. Errors stay
    /// until dismissed, and so does anything while work is running or a prompt
    /// is open. Reports whether the screen changed.
    pub fn expire_status(&mut self, now: Instant) -> bool {
        if self.status.is_empty() || self.is_busy() || self.input.is_some() {
            self.status_since = None;
            return false;
        }
        match &self.status_since {
            Some((text, since)) if *text == self.status => {
                if now.duration_since(*since) < STATUS_TTL {
                    return false;
                }
                self.status.clear();
                self.status_since = None;
                true
            }
            _ => {
                self.status_since = Some((self.status.clone(), now));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
