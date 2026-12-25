//! Getting what is on screen out of the dashboard: the `Y` copy menu and the
//! panes that text-selection mode (`v`) shows without borders.
//!
//! Both work from the same rows, built from the data rather than from the
//! rendered cells, so a copy is neither clipped to the pane's width nor
//! limited to the lines that happen to be scrolled into view.

use super::*;
use crate::clipboard::{self, ClipboardError, Delivery};

/// One pane as plain rows, without borders, cursor or truncation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyPane {
    pub title: String,
    pub rows: Vec<String>,
    /// The row under the cursor, or the first one in view for a pane that
    /// scrolls instead of selecting.
    pub current: usize,
}

#[derive(Clone, Debug)]
pub struct CopyItem {
    pub label: String,
    pub text: String,
    /// Tab-separated cells, whose tabs have to survive the copy.
    pub is_table: bool,
}

/// The open `Y` menu. The texts are taken when it opens, so a refresh landing
/// meanwhile cannot change what an entry copies.
#[derive(Clone, Debug)]
pub struct CopyMenu {
    pub items: Vec<CopyItem>,
    pub selected: usize,
}

/// What text-selection mode shows: one pane at a time, across the full width.
#[derive(Clone, Debug, Default)]
pub struct SelectionView {
    pub panes: Vec<CopyPane>,
    pub pane: usize,
    /// First visible row.
    pub top: usize,
}

impl SelectionView {
    fn show(&mut self, pane: usize) {
        self.pane = pane;
        // A few rows of context above the cursor.
        self.top = self.panes[pane].current.saturating_sub(3);
    }
}

/// Join the non-empty fields with two spaces.
fn columns(fields: &[&str]) -> String {
    let fields: Vec<&str> = fields
        .iter()
        .map(|f| f.trim())
        .filter(|f| !f.is_empty())
        .collect();
    fields.join("  ")
}

fn file_row(f: &git::ChangedFile) -> String {
    let mut row = format!(
        "[{}] +{}/-{}  {}",
        f.status, f.additions, f.deletions, f.path
    );
    if let Some(old) = &f.old_path {
        row.push_str(&format!(" (from {old})"));
    }
    row
}

fn commit_row(c: &git::CommitSummary) -> String {
    let refs: Vec<&str> = c.refs.iter().map(|r| r.name.as_str()).collect();
    let refs = if refs.is_empty() {
        String::new()
    } else {
        format!("({})", refs.join(", "))
    };
    columns(&[&c.hash, &c.date, &c.author, &refs, &c.message])
}

/// The first thing in a log line that looks like a commit hash.
fn hash_in(line: &str) -> Option<&str> {
    line.split(|c: char| !c.is_ascii_alphanumeric())
        .find(|w| (7..=40).contains(&w.len()) && w.chars().all(|c| c.is_ascii_hexdigit()))
}

impl App {
    /// The panes of the current screen, the focused one first. Empty ones are
    /// left out; a screen that is all prose (Help) has none.
    pub fn copy_panes(&self) -> Vec<CopyPane> {
        let pane = |title: String, rows: Vec<String>, current: usize| CopyPane {
            current: current.min(rows.len().saturating_sub(1)),
            title,
            rows,
        };
        let mut panes = match self.screen {
            Screen::Home => {
                let rows = self.filtered_home().into_iter().map(|i| self.home_text(i));
                vec![pane(
                    self.tt("Repositories", "リポジトリ一覧"),
                    rows.collect(),
                    self.home_selected,
                )]
            }
            Screen::Workspace => {
                let rows = self.filtered_workspace().into_iter().map(|i| {
                    let r = &self.workspace.rows[i];
                    let dirty = r.dirty.map_or(String::new(), |n| self.dirty_text(n));
                    columns(&[
                        &r.parent,
                        &r.branch,
                        &dirty,
                        &r.last_commit,
                        &r.path.display().to_string(),
                        &self.workspace_note(&r.path).note,
                        r.error.as_deref().unwrap_or(""),
                    ])
                });
                vec![pane(
                    self.tt("Worktrees", "Worktree一覧"),
                    rows.collect(),
                    self.workspace.selected,
                )]
            }
            Screen::Repo => self.repo_copy_panes(),
            Screen::Diff => self.diff_copy_panes(),
            Screen::Settings => match self.settings_tab {
                SettingsTab::Repositories => {
                    let rows = self.repos.iter().map(|r| {
                        columns(&[
                            &r.name,
                            r.group.as_deref().unwrap_or(""),
                            &r.path.display().to_string(),
                        ])
                    });
                    vec![pane(
                        self.tt("Repositories", "リポジトリ一覧"),
                        rows.collect(),
                        self.settings_selected,
                    )]
                }
                SettingsTab::Members => {
                    let rows = self
                        .members
                        .iter()
                        .map(|m| columns(&[&m.canonical_name, &m.aliases.join(", ")]));
                    vec![pane(
                        self.tt("Members", "メンバー一覧"),
                        rows.collect(),
                        self.settings_member_selected,
                    )]
                }
            },
            Screen::GlobalMembers if self.global_matrix => {
                let matrix = self.member_matrix();
                vec![pane(
                    self.tt("Commits per member", "メンバー別コミット数"),
                    self.matrix_lines(&matrix),
                    // Below the header.
                    self.global_member_selected + 1,
                )]
            }
            Screen::GlobalMembers => {
                let visible = self.filtered_global_members();
                let rows = visible.iter().map(|&i| {
                    let m = &self.global_members[i];
                    columns(&[
                        &m.canonical_name,
                        &m.aliases.join(", "),
                        &format!("{} repos", m.repo_count),
                        &format!("{} commits", m.total_commits),
                        &m.latest_commit_date,
                    ])
                });
                let members = pane(
                    self.tt("Members", "メンバー一覧"),
                    rows.collect(),
                    self.global_member_selected,
                );
                let rows = visible
                    .get(self.global_member_selected)
                    .map(|&i| self.global_members[i].contributions.as_slice())
                    .unwrap_or_default()
                    .iter()
                    .map(|c| {
                        columns(&[
                            &c.repo_name,
                            &format!("{} commits", c.commit_count),
                            &format!("{} ~ {}", c.first_commit, c.last_commit),
                            &c.repo_path.display().to_string(),
                        ])
                    });
                let repos = pane(
                    self.tt("Involved repositories", "担当・関与リポジトリ"),
                    rows.collect(),
                    self.global_member_repo_selected,
                );
                if self.global_member_pane == FocusPane::Content {
                    vec![repos, members]
                } else {
                    vec![members, repos]
                }
            }
            Screen::RepoFinder => self.repo_finder.as_ref().map_or_else(Vec::new, |f| {
                let rows = self.filtered_finder_repos().into_iter().map(|i| {
                    let r = &f.repos[i];
                    columns(&[&r.name, &r.branch, &r.path.display().to_string()])
                });
                vec![pane(
                    self.tt("Found repositories", "検出リポジトリ"),
                    rows.collect(),
                    f.selected_idx,
                )]
            }),
            Screen::CommitSearch => self.commit_search.as_ref().map_or_else(Vec::new, |s| {
                let rows = s
                    .hits
                    .iter()
                    .map(|h| columns(&[&h.repo_name, &h.hash, &h.date, &h.author, &h.message]));
                vec![pane(
                    self.tt("Search results", "検索結果"),
                    rows.collect(),
                    s.selected,
                )]
            }),
            Screen::Log => self.log.as_ref().map_or_else(Vec::new, |l| {
                let rows = l.body.lines().map(|r| r.trim_end().to_string());
                vec![pane(l.title.clone(), rows.collect(), l.scroll)]
            }),
            Screen::Help => vec![],
        };
        panes.retain(|p| !p.rows.is_empty());
        panes
    }

    fn dirty_text(&self, n: usize) -> String {
        if n == 0 {
            self.tt("clean", "変更なし")
        } else {
            format!("{n} {}", self.tt("changed", "件変更"))
        }
    }

    fn home_text(&self, i: usize) -> String {
        let repo = &self.repos[i];
        let path = repo.path.display().to_string();
        let Some(row) = self.home_rows.get(&i) else {
            return columns(&[&repo.name, &path]);
        };
        if let Some(error) = &row.error {
            return columns(&[&repo.name, error, &path]);
        }
        let sync = match row.upstream {
            // Zero without anything to compare against is not "in sync".
            git::UpstreamState::NoRemote | git::UpstreamState::NoUpstream => String::new(),
            _ => format!("↑{} ↓{}", row.ahead, row.behind),
        };
        let conflicts = if row.conflicts > 0 {
            format!("{} {}", row.conflicts, self.tt("conflicts", "件競合"))
        } else {
            String::new()
        };
        columns(&[
            &repo.name,
            &row.branch,
            &sync,
            &self.dirty_text(row.dirty),
            &conflicts,
            &row.last_commit,
            &path,
        ])
    }

    fn repo_copy_panes(&self) -> Vec<CopyPane> {
        let Some(data) = self.repo_data.as_ref() else {
            return vec![];
        };
        let visible = self.visible_indices();
        let list = |title: String, row: &dyn Fn(usize) -> String| CopyPane {
            title,
            rows: visible.iter().map(|&i| row(i)).collect(),
            current: self.list_selected.min(visible.len().saturating_sub(1)),
        };
        match self.repo_tab {
            RepoTab::Status => {
                let s = &data.summary;
                let sync = if s.has_upstream {
                    format!("↑{} ↓{}", s.ahead, s.behind)
                } else {
                    String::new()
                };
                vec![
                    list(
                        self.tt("Uncommitted files", "未コミットのファイル"),
                        &|i| file_row(&data.working_files[i]),
                    ),
                    CopyPane {
                        title: self.tt("Overview", "概要"),
                        rows: vec![
                            s.repo_name.clone(),
                            s.repo_path.clone(),
                            columns(&[
                                &s.current_branch,
                                &sync,
                                &self.dirty_text(s.uncommitted_changes),
                            ]),
                        ],
                        ..Default::default()
                    },
                    CopyPane {
                        title: self.tt("Recent commits", "最近のコミット"),
                        rows: data.commits.iter().take(6).map(commit_row).collect(),
                        ..Default::default()
                    },
                ]
            }
            RepoTab::Commits => {
                let mut panes = vec![list(self.tt("Commits", "コミット一覧"), &|i| {
                    commit_row(&data.commits[i])
                })];
                if let Some(text) = self.commit_details_text() {
                    panes.push(CopyPane {
                        title: self.tt("Commit details", "コミット詳細"),
                        rows: text.lines().map(str::to_string).collect(),
                        ..Default::default()
                    });
                }
                panes
            }
            RepoTab::Branches => vec![list(self.tt("Branches", "ブランチ一覧"), &|i| {
                let b = &data.branches[i];
                columns(&[&b.name, &b.date, &b.author, &b.message])
            })],
            RepoTab::Tags => vec![list(self.tt("Tags", "タグ一覧"), &|i| {
                let t = &data.tags[i];
                columns(&[&t.name, &t.date, &t.hash, &t.message])
            })],
            RepoTab::Stash => vec![list(self.tt("Stashes", "stash一覧"), &|i| {
                let s = &data.stashes[i];
                columns(&[&s.ref_name, &s.date_relative, &s.author, &s.message])
            })],
            RepoTab::Contributors => {
                vec![list(self.tt("Contributors", "貢献者一覧"), &|i| {
                    let c = &data.contributors[i];
                    columns(&[
                        &c.name,
                        &c.email,
                        &format!("{} commits", c.commit_count),
                        &format!("{:.1}%", c.percentage),
                        &format!("{} ~ {}", c.first_commit, c.last_commit),
                    ])
                })]
            }
            RepoTab::Worktrees => vec![list(self.tt("Worktrees", "Worktree一覧"), &|i| {
                let w = &data.worktrees[i];
                columns(&[&w.path, w.branch.as_deref().unwrap_or(""), &w.head])
            })],
        }
    }

    fn diff_copy_panes(&self) -> Vec<CopyPane> {
        let Some(diff) = self.diff.as_ref() else {
            return vec![];
        };
        let files = CopyPane {
            title: self.tt("Changed files", "変更ファイル一覧"),
            rows: diff.files.iter().map(file_row).collect(),
            current: diff.file_idx,
        };
        let path = diff.files.get(diff.file_idx).map_or("", |f| &f.path);
        let content = CopyPane {
            title: format!("{} {path}", self.tt("Diff", "差分")),
            rows: diff.lines.iter().map(|l| l.text.clone()).collect(),
            current: diff.scroll,
        };
        if self.focus == FocusPane::List {
            vec![files, content]
        } else {
            vec![content, files]
        }
    }

    /// The Commit pane as text, or `None` while the selected commit's details
    /// are still loading.
    fn commit_details_text(&self) -> Option<String> {
        let item = self.selected_item_index()?;
        let hash = &self.repo_data.as_ref()?.commits.get(item)?.hash;
        let preview = self.commit_preview.as_ref().filter(|p| &p.hash == hash)?;
        let mut text = preview.header.trim().to_string();
        if !preview.files.is_empty() {
            let files: Vec<String> = preview.files.iter().map(file_row).collect();
            text.push_str("\n\n");
            text.push_str(&files.join("\n"));
        }
        Some(text)
    }

    /// The single values worth copying for the current selection.
    fn copy_identifiers(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let commit = |out: &mut Vec<(String, String)>, hash: &str, subject: &str| {
            out.push((self.tt("Commit hash", "ハッシュ"), hash.to_string()));
            if !subject.is_empty() {
                out.push((
                    self.tt("Hash and subject", "ハッシュ＋件名"),
                    format!("{hash} {subject}"),
                ));
            }
        };
        let item = self.selected_item_index();
        match self.screen {
            Screen::Repo => {
                if let (Some(i), Some(data)) = (item, self.repo_data.as_ref()) {
                    match self.repo_tab {
                        RepoTab::Commits => {
                            if let Some(c) = data.commits.get(i) {
                                commit(&mut out, &c.hash, &c.message);
                                let full = self
                                    .commit_preview
                                    .as_ref()
                                    .filter(|p| p.hash == c.hash)
                                    .and_then(|p| p.header.lines().next())
                                    .and_then(|l| l.strip_prefix("commit "))
                                    .and_then(hash_in);
                                if let Some(full) = full.filter(|f| *f != c.hash) {
                                    out.push((
                                        self.tt("Full hash", "完全なハッシュ"),
                                        full.to_string(),
                                    ));
                                }
                            }
                        }
                        RepoTab::Status => {
                            if let Some(f) = data.working_files.get(i) {
                                out.push((self.tt("Relative path", "相対パス"), f.path.clone()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            Screen::Diff => {
                if let Some(diff) = self.diff.as_ref()
                    && let Some(f) = diff.files.get(diff.file_idx)
                {
                    out.push((self.tt("Relative path", "相対パス"), f.path.clone()));
                    if let Some(line) = tools::current_diff_line(diff) {
                        out.push((
                            self.tt("Path and line", "パス:行番号"),
                            format!("{}:{line}", f.path),
                        ));
                    }
                    if diff.target != git::WORKING_TREE {
                        out.push((self.tt("Commit", "コミット"), diff.target.clone()));
                    }
                }
            }
            Screen::CommitSearch => {
                if let Some(h) = self
                    .commit_search
                    .as_ref()
                    .and_then(|s| s.hits.get(s.selected))
                {
                    commit(&mut out, &h.hash, &h.message);
                }
                return out;
            }
            Screen::Log => {
                if let Some(hash) = self
                    .log
                    .as_ref()
                    .and_then(|l| l.body.lines().nth(l.scroll))
                    .and_then(hash_in)
                {
                    commit(&mut out, hash, "");
                }
                return out;
            }
            Screen::GlobalMembers => {
                if let Some(&i) = self
                    .filtered_global_members()
                    .get(self.global_member_selected)
                {
                    let m = &self.global_members[i];
                    out.push((self.tt("Name", "名前"), m.canonical_name.clone()));
                    for email in m.aliases.iter().filter(|a| a.contains('@')) {
                        out.push((self.tt("Email", "メール"), email.clone()));
                    }
                }
                return out;
            }
            Screen::Settings | Screen::RepoFinder | Screen::Help => return out,
            Screen::Home | Screen::Workspace => {}
        }
        // Whatever `y` copies here belongs in the menu as well.
        if let Some((label, value)) = self.yank_target() {
            out.push((label, value));
        }
        if let Some(path) = self.current_work_path() {
            let ctx = self.tool_context(&path);
            if let Some(branch) = ctx.branch {
                out.push((self.tt("Branch", "ブランチ"), branch));
            }
            out.push((
                self.tt("Repository path", "リポジトリのパス"),
                path.display().to_string(),
            ));
        }
        out
    }

    pub(super) fn open_copy_menu(&mut self) {
        let mut items = Vec::new();
        let mut add = |label: String, text: String| {
            if !text.trim().is_empty() && !items.iter().any(|i: &CopyItem| i.text == text) {
                items.push(CopyItem {
                    label,
                    text,
                    is_table: false,
                });
            }
        };
        add(
            self.tt("Screen as shown", "表示中の画面"),
            crate::ui::screen_text(self),
        );
        let panes = self.copy_panes();
        for p in &panes {
            add(p.title.clone(), p.rows.join("\n"));
        }
        if self.screen == Screen::Diff
            && let Some(diff) = self.diff.as_ref()
            && let Some(hunk) = diff.hunks.get(diff.hunk_idx)
        {
            let end = hunk.end.min(diff.lines.len());
            let rows: Vec<&str> = diff.lines[hunk.start.min(end)..end]
                .iter()
                .map(|l| l.text.as_str())
                .collect();
            add(self.tt("Current hunk", "今の hunk"), rows.join("\n"));
        }
        if let Some(row) = panes.first().and_then(|p| p.rows.get(p.current)) {
            add(self.tt("Selected line", "選択中の1行"), row.clone());
        }
        for (label, value) in self.copy_identifiers() {
            add(label, value);
        }
        if self.screen == Screen::GlobalMembers && self.global_matrix {
            let matrix = self.member_matrix();
            let tables = [
                CopyItem {
                    label: self.tt("Table for a spreadsheet", "表計算ソフト用の表"),
                    text: self.matrix_tsv(&matrix),
                    is_table: true,
                },
                CopyItem {
                    label: self.tt("Markdown table", "Markdown の表"),
                    text: self.matrix_markdown(&matrix),
                    is_table: false,
                },
            ];
            let at = items.len().min(1);
            items.splice(at..at, tables);
        }
        self.copy_menu = Some(CopyMenu { items, selected: 0 });
    }

    pub(super) fn handle_copy_menu(&mut self, key: KeyEvent) {
        let Some(menu) = self.copy_menu.as_mut() else {
            return;
        };
        let last = menu.items.len().saturating_sub(1);
        let chosen = match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Y') => {
                self.copy_menu = None;
                return;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                menu.selected = (menu.selected + 1).min(last);
                return;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                menu.selected = menu.selected.saturating_sub(1);
                return;
            }
            KeyCode::Enter => menu.selected,
            KeyCode::Char(d @ '1'..='9') => d as usize - '1' as usize,
            _ => return,
        };
        let Some(item) = menu.items.get(chosen).cloned() else {
            return;
        };
        self.copy_menu = None;
        let lines = item.text.lines().count();
        if lines > 1 {
            let result = if item.is_table {
                clipboard::copy_table(&item.text)
            } else {
                clipboard::copy_multiline(&item.text)
            };
            let detail = format!("{lines} {}", self.tt("lines", "行"));
            self.report_copy(&item.label, result.map(|c| (c.via, detail)));
        } else {
            self.yank(&item.label, &item.text);
        }
    }

    /// Say what happened to a copy. The terminal route is one-way, and
    /// several terminals drop it silently, so only the system clipboard is
    /// reported as done. The caveat comes before the value because the footer
    /// is one line: a long path must truncate the value, never the caveat.
    pub(super) fn report_copy(
        &mut self,
        label: &str,
        result: Result<(Delivery, String), ClipboardError>,
    ) {
        match result {
            Ok((Delivery::System, detail)) => {
                let done = self.tt("Copied", "コピーしました");
                self.post_status(format!("{done} {label}: {detail}"));
            }
            Ok((Delivery::Terminal, detail)) => {
                let message = format!(
                    "{} {label} {}: {detail}",
                    self.tt("Copied", "コピー送信"),
                    self.tt(
                        "(OSC 52 — your terminal may ignore it)",
                        "（OSC 52・無視する端末もあります）"
                    )
                );
                self.post_status(message);
            }
            Err(ClipboardError::Empty) => {
                self.error = Some(self.tt("Nothing to copy", "コピーできる文字列がありません"));
            }
            Err(ClipboardError::TooLong(n)) => {
                self.error = Some(format!(
                    "{} ({n} > {})",
                    self.tt("Too long to copy", "長すぎるためコピーしません"),
                    clipboard::MAX_CLIPBOARD_BYTES
                ));
            }
        }
    }

    pub(super) fn start_text_selection(&mut self) {
        let panes = self.copy_panes();
        self.selection_view = (!panes.is_empty()).then(|| {
            let mut view = SelectionView {
                panes,
                ..Default::default()
            };
            view.show(0);
            view
        });
        self.text_selection_mode = true;
        self.selection_redraw = true;
    }

    pub(super) fn handle_text_selection(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Char('v') | KeyCode::Esc) {
            self.text_selection_mode = false;
            self.selection_view = None;
            return;
        }
        let Some(view) = self.selection_view.as_mut() else {
            return;
        };
        let before = (view.pane, view.top);
        let last = view.panes[view.pane].rows.len() - 1;
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => view.top = (view.top + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => view.top = view.top.saturating_sub(1),
            KeyCode::PageDown => view.top = (view.top + 10).min(last),
            KeyCode::PageUp => view.top = view.top.saturating_sub(10),
            KeyCode::Char('g') | KeyCode::Home => view.top = 0,
            KeyCode::Char('G') | KeyCode::End => view.top = last,
            KeyCode::Tab => view.show((view.pane + 1) % view.panes.len()),
            _ => {}
        }
        // Drawing drops the terminal's selection, so only for a real change.
        self.selection_redraw |= before != (view.pane, view.top);
    }
}

#[cfg(test)]
mod tests;
