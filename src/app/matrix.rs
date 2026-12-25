//! The people × repositories table on the Members screen (`x`).

use super::*;

/// One repository of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixColumn {
    pub label: String,
    pub repo_index: usize,
    pub path: PathBuf,
    /// Sum over the listed people; `None` when the repository was unreadable.
    pub total: Option<usize>,
    /// The history is longer than the count goes: these are lower bounds.
    pub capped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixRow {
    pub name: String,
    pub is_active: bool,
    /// One per column; `None` when the repository was unreadable.
    pub cells: Vec<Option<usize>>,
    pub total: usize,
}

/// Commit counts of the listed people (rows) in every repository any of them
/// committed to (columns).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matrix {
    pub columns: Vec<MatrixColumn>,
    pub rows: Vec<MatrixRow>,
    pub total: usize,
    /// Registrations left out because their folder does not exist.
    pub missing: usize,
}

impl MatrixColumn {
    pub fn total_text(&self) -> String {
        match self.total {
            Some(n) if self.capped => format!("{n}+"),
            Some(n) => n.to_string(),
            None => "?".into(),
        }
    }
}

/// A cell as text; `zero` is what stands for no commits.
pub fn count_text(count: Option<usize>, zero: &str) -> String {
    match count {
        Some(0) => zero.to_string(),
        Some(n) => n.to_string(),
        None => "?".into(),
    }
}

impl App {
    pub fn time_span_label(&self) -> String {
        match self.prefs.language {
            Language::English => self.contributor_time_span.label_en(),
            Language::Japanese => self.contributor_time_span.label_ja(),
        }
    }

    pub fn member_matrix(&self) -> Matrix {
        let people: Vec<&GlobalMember> = self
            .filtered_global_members()
            .into_iter()
            .map(|i| &self.global_members[i])
            .collect();
        let mut totals: HashMap<usize, usize> = HashMap::new();
        for c in people.iter().flat_map(|m| &m.contributions) {
            *totals.entry(c.repo_index).or_default() += c.commit_count;
        }
        let mut repos: Vec<(&ScannedRepo, Option<usize>)> = self
            .global_repos
            .iter()
            .filter_map(|r| match r.scan {
                RepoScan::Counted { .. } => totals.get(&r.index).map(|n| (r, Some(*n))),
                RepoScan::Failed => Some((r, None)),
                RepoScan::Missing => None,
            })
            .collect();
        // Busiest first, the unreadable ones (`None`) last.
        repos.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.index.cmp(&b.0.index)));

        let columns: Vec<MatrixColumn> = repos
            .iter()
            .map(|(r, total)| {
                // Two checkouts of the same name are told apart by folder.
                let shared = repos.iter().filter(|(o, _)| o.name == r.name).count() > 1;
                let parent = r.path.parent().and_then(|p| p.file_name());
                MatrixColumn {
                    label: match parent {
                        Some(p) if shared => format!("{} ({})", r.name, p.to_string_lossy()),
                        _ => r.name.clone(),
                    },
                    repo_index: r.index,
                    path: r.path.clone(),
                    total: *total,
                    capped: r.scan == RepoScan::Counted { capped: true },
                }
            })
            .collect();
        let rows: Vec<MatrixRow> = people
            .iter()
            .map(|m| MatrixRow {
                name: m.canonical_name.clone(),
                is_active: m.is_active,
                cells: columns
                    .iter()
                    .map(|col| {
                        col.total.map(|_| {
                            m.contributions
                                .iter()
                                .filter(|c| c.repo_index == col.repo_index)
                                .map(|c| c.commit_count)
                                .sum()
                        })
                    })
                    .collect(),
                total: m.total_commits,
            })
            .collect();
        Matrix {
            total: rows.iter().map(|r| r.total).sum(),
            columns,
            rows,
            missing: self
                .global_repos
                .iter()
                .filter(|r| r.scan == RepoScan::Missing)
                .count(),
        }
    }

    /// Header, one line per person, and the totals, as plain cells.
    fn matrix_cells(&self, matrix: &Matrix) -> Vec<Vec<String>> {
        let person = self.tt("Member", "メンバー");
        let mut header = vec![format!("{person} ({})", self.time_span_label())];
        header.extend(matrix.columns.iter().map(|c| c.label.clone()));
        header.push(self.tt("Total", "合計"));
        let mut out = vec![header];
        for row in &matrix.rows {
            let mut line = vec![row.name.clone()];
            line.extend(row.cells.iter().map(|c| count_text(*c, "0")));
            line.push(row.total.to_string());
            out.push(line);
        }
        let mut last = vec![self.tt("Total", "合計")];
        last.extend(matrix.columns.iter().map(MatrixColumn::total_text));
        last.push(matrix.total.to_string());
        out.push(last);
        out
    }

    /// The table in aligned columns, for text selection.
    pub(super) fn matrix_lines(&self, matrix: &Matrix) -> Vec<String> {
        use unicode_width::UnicodeWidthStr;
        let cells = self.matrix_cells(matrix);
        let widths: Vec<usize> = (0..cells[0].len())
            .map(|i| cells.iter().map(|row| row[i].width()).max().unwrap_or(0))
            .collect();
        let line = |row: &Vec<String>| {
            let mut out = String::new();
            for (i, (cell, width)) in row.iter().zip(&widths).enumerate() {
                let pad = " ".repeat(width - cell.width());
                match i {
                    0 => out.push_str(&format!("{cell}{pad}")),
                    _ => out.push_str(&format!("  {pad}{cell}")),
                }
            }
            out
        };
        cells.iter().map(line).collect()
    }

    /// Tab-separated, which spreadsheets split into cells when pasted.
    pub(super) fn matrix_tsv(&self, matrix: &Matrix) -> String {
        // Names come from commits. A spreadsheet runs a cell that starts like
        // a formula, so those get the apostrophe that marks them as text.
        let field = |s: &String| {
            let s = s.replace(['\t', '\n'], " ");
            if s.starts_with(['=', '+', '-', '@']) {
                format!("'{s}")
            } else {
                s
            }
        };
        let cells = self.matrix_cells(matrix);
        let lines: Vec<String> = cells
            .iter()
            .map(|row| row.iter().map(field).collect::<Vec<_>>().join("\t"))
            .collect();
        lines.join("\n")
    }

    pub(super) fn matrix_markdown(&self, matrix: &Matrix) -> String {
        let cells = self.matrix_cells(matrix);
        let line = |row: &Vec<String>| {
            let fields: Vec<String> = row
                .iter()
                .map(|s| s.replace('\\', "\\\\").replace('|', "\\|"))
                .collect();
            format!("| {} |", fields.join(" | "))
        };
        let mut lines: Vec<String> = cells.iter().map(line).collect();
        lines.insert(1, format!("|---{}|", "|---:".repeat(cells[0].len() - 1)));
        lines.join("\n")
    }

    /// Keys that mean something else in the table than in the member list.
    /// `false` when `key` is not one of them.
    pub(super) fn handle_matrix_key(&mut self, key: KeyEvent) -> bool {
        let last = self.member_matrix().columns.len().saturating_sub(1);
        let col = self.global_matrix_col.min(last);
        self.global_matrix_col = match key.code {
            KeyCode::Char('h') | KeyCode::Left => col.saturating_sub(1),
            KeyCode::Char('l') | KeyCode::Right => (col + 1).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Enter => {
                self.open_matrix_repo();
                return true;
            }
            KeyCode::Backspace => {
                self.global_matrix = false;
                return true;
            }
            KeyCode::Esc if self.global_member_filter.is_empty() => {
                self.global_matrix = false;
                return true;
            }
            KeyCode::Tab | KeyCode::BackTab => return true,
            _ => return false,
        };
        true
    }

    /// The column under the cursor, which may point past the end after a
    /// filter or a period change took columns away.
    pub(super) fn selected_matrix_column(&self) -> Option<MatrixColumn> {
        let mut columns = self.member_matrix().columns;
        let last = columns.len().checked_sub(1)?;
        Some(columns.swap_remove(self.global_matrix_col.min(last)))
    }

    pub(super) fn open_matrix_repo(&mut self) {
        if let Some(column) = self.selected_matrix_column() {
            self.open_repo(column.repo_index);
        }
    }

    /// Select the clicked cell; a click on the selected one opens its
    /// repository, as in the lists.
    pub(super) fn click_matrix(&mut self, col: u16, row: u16) {
        let Some(line) = self
            .global_members_viewport
            .get()
            .index_at_position(col, row)
            .filter(|i| *i < self.filtered_global_members().len())
        else {
            return;
        };
        let hit = self
            .global_matrix_bounds
            .borrow()
            .iter()
            .find(|(start, end, _)| (*start..*end).contains(&col))
            .map(|b| b.2);
        let same_row = self.global_member_selected == line;
        self.global_member_selected = line;
        self.global_member_repo_selected = 0;
        if let Some(hit) = hit {
            if same_row && self.global_matrix_col == hit {
                self.open_matrix_repo();
            }
            self.global_matrix_col = hit;
        }
    }

    pub(super) fn begin_time_range(&mut self) {
        self.input = Some(InputKind::TimeRange);
        self.input_buf = self.contributor_time_span.range_text();
    }

    pub(super) fn finish_time_range(&mut self, text: String) {
        match TimeSpan::parse_range(&text) {
            Some(span) => {
                self.error = None;
                self.set_time_span(span);
            }
            None => {
                self.error = Some(self.tt(
                    "Not a period. Examples: 2026-10-01..2026-12-31, 2026-12, 2026-10-01..",
                    "期間として読めません。例: 2026-10-01..2026-12-31、2026-12、2026-10-01..",
                ));
                // Left open, so a typo does not cost the whole line.
                self.input = Some(InputKind::TimeRange);
                self.input_buf = text;
            }
        }
    }

    pub(super) fn set_time_span(&mut self, span: TimeSpan) {
        self.contributor_time_span = span;
        if self.screen == Screen::GlobalMembers {
            self.request_global_members();
            return;
        }
        self.status = format!(
            "{}: {}",
            self.tt("Time span", "集計期間"),
            self.time_span_label()
        );
        if let Some(idx) = self.repo_index {
            self.reload_repo(idx);
        }
    }

    /// Registered folders that no longer exist. Only rows already reported as
    /// missing are looked at, and one on a disk that is merely not mounted is
    /// left alone.
    pub fn missing_repos(&self) -> Vec<PathBuf> {
        self.repos
            .iter()
            .enumerate()
            .filter(|(i, r)| self.row_is_missing(*i) && is_gone(&r.path))
            .map(|(_, r)| r.path.clone())
            .collect()
    }

    fn row_is_missing(&self, i: usize) -> bool {
        self.home_rows
            .get(&i)
            .and_then(|row| row.error.as_deref())
            .is_some_and(|e| classify_home_error(e) == HomeFailure::MissingPath)
    }

    /// From the rows alone, without touching the disk: asked on every draw.
    pub(super) fn has_missing_rows(&self) -> bool {
        (0..self.repos.len()).any(|i| self.row_is_missing(i))
    }

    /// The folders the open confirmation would unregister.
    pub fn confirming_forget(&self) -> Option<&[PathBuf]> {
        match &self.confirm {
            Some(Confirm::ForgetMissing(paths)) => Some(paths),
            _ => None,
        }
    }

    pub(super) fn begin_forget_missing(&mut self) {
        let missing = self.missing_repos();
        if missing.is_empty() {
            self.status = self.tt(
                "No registered folder is missing",
                "存在しないフォルダの登録はありません",
            );
            return;
        }
        self.confirm = Some(Confirm::ForgetMissing(missing));
    }

    pub(super) fn forget_missing(&mut self, paths: &[PathBuf]) {
        let gone: Vec<usize> = (0..self.repos.len())
            .filter(|&i| paths.contains(&self.repos[i].path) && is_gone(&self.repos[i].path))
            .collect();
        if self.remove_registrations(&gone) {
            self.status = format!(
                "{}: {}",
                self.tt("Registrations removed", "登録を外しました"),
                gone.len()
            );
        }
    }
}

/// Whether a local folder definitely does not exist, as opposed to being
/// unreadable or on a volume that is not mounted right now.
fn is_gone(path: &std::path::Path) -> bool {
    if git::parse_ssh_repo(path).is_some() || !matches!(path.try_exists(), Ok(false)) {
        return false;
    }
    let mut parts = path.components();
    let volume = match (parts.next(), parts.next(), parts.next()) {
        // macOS mounts at /Volumes/<name>.
        (Some(root), Some(dir), Some(name)) if dir.as_os_str() == "Volumes" => {
            Some(PathBuf::from(root.as_os_str()).join(dir).join(name))
        }
        // Linux mounts below /mnt/<name> and /media/<user>/<name>.
        (Some(root), Some(dir), Some(name)) if dir.as_os_str() == "mnt" => {
            Some(PathBuf::from(root.as_os_str()).join(dir).join(name))
        }
        (Some(root), Some(dir), Some(user)) if dir.as_os_str() == "media" => {
            let user = PathBuf::from(root.as_os_str()).join(dir).join(user);
            Some(parts.next().map_or(user.clone(), |name| user.join(name)))
        }
        // A Windows drive or share.
        (Some(prefix @ std::path::Component::Prefix(_)), Some(root), _) => {
            Some(PathBuf::from(prefix.as_os_str()).join(root))
        }
        _ => None,
    };
    volume.is_none_or(|v| matches!(v.read_dir().map(|mut d| d.next().is_some()), Ok(true)))
}

#[cfg(test)]
mod tests;
