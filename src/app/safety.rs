//! Guards against acting on something the user did not mean, and the record
//! of what the operations they did start actually did.

use super::App;
use super::types::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Longest text accepted from one paste. Every field is a single line, and an
/// accidental paste of a whole log must not freeze the prompt.
const MAX_PASTE_CHARS: usize = 4096;

/// How one operation the user started ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpResult {
    pub name: String,
    pub ok: bool,
    pub cancelled: bool,
    pub text: String,
}

/// Everything the confirmation dialog shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmView {
    pub question: String,
    /// What the action does, and what it leaves alone.
    pub note: String,
    /// Whether and how it can be undone.
    pub undo: String,
    /// The things it would act on.
    pub targets: Vec<String>,
    /// Label of the `y` key: the action itself rather than "yes".
    pub action: String,
    /// The action destroys something that cannot be brought back from here.
    pub danger: bool,
}

/// The one line of a command's output worth showing where only one fits. Git
/// leads with progress and hints, so the first line of a failed pull is
/// usually `From github.com:…` and the reason comes later.
pub fn headline(text: &str) -> &str {
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    let starts = |prefixes: &[&str]| lines().find(|l| prefixes.iter().any(|p| l.starts_with(p)));
    starts(&["CONFLICT", "Automatic merge failed"])
        .or_else(|| starts(&["fatal:", "error:"]))
        .or_else(|| lines().find(|l| l.contains(" changed, ") && l.contains("file")))
        .or_else(|| lines().next())
        .unwrap_or("")
}

impl App {
    /// Translate a raw key press into the one the handlers should see, or
    /// `None` to drop it.
    ///
    /// The handlers match on the character alone, so without this `Ctrl+D`
    /// asked to unregister a repository, `Ctrl+P` pulled one, and `Ctrl+Y`
    /// answered "yes" to a confirmation.
    pub(super) fn filter_modifiers(&self, key: KeyEvent) -> Option<KeyEvent> {
        let KeyCode::Char(c) = key.code else {
            return Some(key);
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        // Both together is how Windows reports AltGr, which types `[`, `@` and
        // others on many European layouts.
        if ctrl && alt {
            return Some(KeyEvent::new(key.code, KeyModifiers::NONE));
        }
        match c {
            'c' if ctrl => Some(key),
            // What Backspace sends on terminals that use ^H for it.
            'h' if ctrl => Some(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)),
            // Line editing in a text field, half pages elsewhere.
            'a' | 'e' | 'k' | 'u' | 'w' if ctrl && self.is_typing() => Some(key),
            'd' | 'u' if ctrl && !self.is_typing() => Some(key),
            _ if ctrl || alt => None,
            _ => Some(key),
        }
    }

    pub(super) fn popup_open(&self) -> bool {
        self.confirm.is_some()
            || self.input.is_some()
            || self.tool_editor.is_some()
            || self.tool_menu.is_some()
            || self.copy_menu.is_some()
            || self.nav_popup
            || self.op_details
    }

    /// `Ctrl+C`: close whatever is open on top, otherwise quit.
    pub(super) fn handle_ctrl_c(&mut self) {
        if self.text_selection_mode {
            // Usually meant for the terminal's own copy.
        } else if matches!(self.confirm, Some(Confirm::Quit)) {
            self.should_quit = true;
        } else if self.popup_open() {
            self.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        } else {
            self.request_quit();
        }
    }

    /// Text pasted into the terminal. It goes into the open text field; with
    /// none open it is dropped, because read as key presses it would pull,
    /// unregister or quit depending on which letters it contains.
    pub fn handle_paste(&mut self, text: &str) {
        if self.text_selection_mode {
            return;
        }
        let typing = self.is_typing();
        if !typing {
            self.post_status(self.tt(
                "Paste ignored: no text field is open",
                "入力欄が開いていないため、貼り付けを無視しました",
            ));
            return;
        }
        let text = text.trim();
        // These prompts open with a starting folder filled in. A full path
        // replaces it; appended, it would name a folder that does not exist.
        if matches!(
            self.input,
            Some(InputKind::AddRepo | InputKind::FinderScanPath)
        ) && (text.starts_with(['/', '~'])
            || text.starts_with("ssh://")
            || std::path::Path::new(text).is_absolute())
        {
            self.input_buf.clear();
            self.input_cursor = 0;
        }
        let mut chars = text.chars();
        for c in chars.by_ref().take(MAX_PASTE_CHARS) {
            let c = if c.is_whitespace() { ' ' } else { c };
            if !c.is_control() {
                self.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
        }
        if chars.next().is_some() {
            self.post_status(self.tt(
                "The pasted text was too long and has been cut off",
                "貼り付けた文字列が長すぎるため、途中で切りました",
            ));
        }
    }

    /// Pulls, fetches and stash operations that have not reported back yet.
    pub fn running_ops(&self) -> usize {
        self.running_syncs() + usize::from(self.stash_running.is_some())
    }

    fn running_syncs(&self) -> usize {
        self.busy
            .values()
            .filter(|a| matches!(a, Activity::Pull | Activity::Fetch))
            .count()
    }

    /// Whether a pull or fetch of this row is queued or running.
    pub(super) fn is_syncing(&self, index: usize) -> bool {
        matches!(
            self.busy.get(&index),
            Some(Activity::Pull | Activity::Fetch)
        )
    }

    pub(super) fn request_quit(&mut self) {
        if self.running_ops() > 0 {
            self.confirm = Some(Confirm::Quit);
        } else {
            self.should_quit = true;
        }
    }

    /// A running pull or fetch reports back by row position, so removing a
    /// row meanwhile would credit its result to a different repository.
    pub(super) fn refuse_removal_while_syncing(&mut self) -> bool {
        let running = self.running_syncs() > 0;
        if running {
            self.error = Some(self.tt(
                "Wait for the running pull/fetch before unregistering",
                "pull / fetch の実行中は登録を外せません。完了後にもう一度実行してください",
            ));
        }
        running
    }

    pub(super) fn ask_delete_repo(&mut self, index: usize) {
        if index < self.repos.len() && !self.refuse_removal_while_syncing() {
            self.confirm = Some(Confirm::DeleteRepo(index));
        }
    }

    /// Start one pull or fetch per row that does not already have one, and
    /// say how many. Rows already in progress are skipped: a second `p` used
    /// to queue a second pull of the same repository.
    pub(super) fn start_sync(&mut self, rows: &[usize], activity: Activity) {
        let rows: Vec<usize> = rows
            .iter()
            .copied()
            .filter(|&i| i < self.repos.len() && !self.is_syncing(i))
            .collect();
        if rows.is_empty() {
            self.post_status(self.tt(
                "Already running for this selection",
                "すでに実行中です。完了をお待ちください",
            ));
            return;
        }
        if self.running_ops() == 0 {
            self.op_results.clear();
        }
        if self.sync_cancel.load(Ordering::Relaxed) {
            self.sync_cancel = Arc::default();
        }
        let verb = activity.label();
        self.post_status(match rows.as_slice() {
            [one] => format!("{verb}: {}  {}", self.repos[*one].name, self.cancel_hint()),
            _ => self.tt(
                &format!(
                    "{verb}: {} repositories  {}",
                    rows.len(),
                    self.cancel_hint()
                ),
                &format!("{verb}: {} 件を実行中  {}", rows.len(), self.cancel_hint()),
            ),
        });
        let lang = self.lang();
        for index in rows {
            let path = self.repos[index].path.clone();
            self.send_job(match activity {
                Activity::Pull => Job::Pull {
                    index,
                    path,
                    lang,
                    cancel: Arc::clone(&self.sync_cancel),
                },
                _ => Job::Fetch {
                    index,
                    path,
                    lang,
                    cancel: Arc::clone(&self.sync_cancel),
                },
            });
        }
    }

    fn cancel_hint(&self) -> String {
        self.tt("(X to cancel)", "(X で中止)")
    }

    /// `X`: give up on the pulls and fetches that are queued or waiting for a
    /// remote. A pull that is already changing files is left to finish.
    pub(super) fn cancel_syncs(&mut self) {
        if self.running_syncs() == 0 {
            self.post_status(self.tt(
                "No pull or fetch is running",
                "実行中の pull / fetch はありません",
            ));
            return;
        }
        self.sync_cancel.store(true, Ordering::Relaxed);
        self.post_status(self.tt(
            "Cancelling. A pull already changing files will finish first",
            "中止しています（ファイルの変更に入った pull は完了まで待ちます）",
        ));
    }

    pub(super) fn ask_bulk_pull(&mut self) {
        let rows: Vec<usize> = self
            .filtered_home()
            .into_iter()
            .filter(|&i| !self.is_syncing(i))
            .collect();
        if rows.is_empty() {
            self.start_sync(&rows, Activity::Pull);
        } else {
            self.confirm = Some(Confirm::BulkPull(rows));
        }
    }

    /// Mark a stash operation as started, unless one still runs: a second `a`
    /// would apply the same stash on top of itself.
    pub(super) fn begin_stash_op(&mut self, repo_idx: usize) -> bool {
        if self.stash_running.is_some() {
            self.post_status(self.tt(
                "A stash operation is still running",
                "stash の処理中です。完了をお待ちください",
            ));
            return false;
        }
        if self.running_ops() == 0 {
            self.op_results.clear();
        }
        let name = self.repos.get(repo_idx).map(|r| r.name.clone());
        self.stash_running = Some(name.unwrap_or_default());
        true
    }

    /// Record how an operation ended and report it. One operation shows its
    /// own outcome. Several share a line that counts them, because each used
    /// to overwrite the one before and a failure early in a bulk pull was
    /// gone by the end of it.
    pub(super) fn record_op(&mut self, ok: bool, text: String, repo_index: Option<usize>) {
        let name = match repo_index {
            Some(i) => self.repos.get(i).map(|r| r.name.clone()),
            None => self.stash_running.take(),
        }
        .unwrap_or_default();
        let cancelled = !ok && text == crate::git::CANCELLED;
        let text = if cancelled {
            self.tt("Cancelled.", "中止しました。")
        } else if text.trim().is_empty() {
            if ok {
                self.tt("Done.", "完了しました。")
            } else {
                self.tt("Failed without a message.", "失敗しました（詳細なし）。")
            }
        } else {
            text
        };
        self.op_results.push(OpResult {
            name,
            ok,
            cancelled,
            text,
        });

        let running = self.running_ops();
        if running == 0 && matches!(self.confirm, Some(Confirm::Quit)) {
            self.confirm = None;
            self.confirm_focus_action = false;
        }
        let done = self.op_results.len();
        let failed: Vec<&str> = self
            .op_results
            .iter()
            .filter(|r| !r.ok && !r.cancelled)
            .map(|r| r.name.as_str())
            .collect();
        let n_failed = failed.len();
        let n_cancelled = self.op_results.iter().filter(|r| r.cancelled).count();
        if done + running == 1 {
            let result = self.op_results[0].clone();
            if ok || cancelled {
                self.post_status(result.text);
            } else {
                self.status.clear();
                self.error = Some(result.text);
            }
        } else if running > 0 {
            let total = done + running;
            self.post_status(self.tt(
                &format!(
                    "{done}/{total} finished, {n_failed} failed  {}",
                    self.cancel_hint()
                ),
                &format!(
                    "{total} 件中 {done} 件完了（失敗 {n_failed} 件）  {}",
                    self.cancel_hint()
                ),
            ));
        } else if n_cancelled > 0 {
            let succeeded = done - n_failed - n_cancelled;
            let message = self.tt(
                &format!("{succeeded} succeeded, {n_failed} failed, {n_cancelled} cancelled"),
                &format!("成功 {succeeded} 件、失敗 {n_failed} 件、中止 {n_cancelled} 件"),
            );
            if n_failed == 0 {
                self.post_status(message);
            } else {
                self.status.clear();
                self.error = Some(message);
            }
        } else if n_failed == 0 {
            self.post_status(self.tt(
                &format!("All {done} succeeded"),
                &format!("{done} 件すべて成功しました"),
            ));
        } else {
            let names = failed.join(", ");
            let message = self.tt(
                &format!("{} succeeded, {n_failed} failed: {names}", done - n_failed),
                &format!("成功 {} 件、失敗 {n_failed} 件: {names}", done - n_failed),
            );
            self.status.clear();
            self.error = Some(message);
        }
    }

    /// The footer line, naming the key for the rest when it cannot show all.
    pub fn footer_message(&self, text: &str) -> String {
        let line = headline(text);
        let from_op = self.op_results.iter().any(|r| r.text == text);
        let summary = self.op_results.len() > 1 && self.op_results.iter().any(|r| !r.ok);
        if (from_op && text.trim() != line) || (summary && self.error.as_deref() == Some(text)) {
            format!("[!: {}] {line}", self.tt("details", "詳細"))
        } else {
            line.to_string()
        }
    }

    pub(super) fn open_op_details(&mut self) {
        if self.op_results.is_empty() {
            self.post_status(self.tt(
                "No pull, fetch or stash result yet",
                "pull / fetch / stash の実行結果はまだありません",
            ));
            return;
        }
        self.op_scroll.set(0);
        self.op_details = true;
    }

    pub(super) fn handle_op_details(&mut self, key: KeyEvent) {
        let scroll = self.op_scroll.get();
        // The renderer clamps to what there is.
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '!') => self.op_details = false,
            KeyCode::Down | KeyCode::Char('j') => self.op_scroll.set(scroll.saturating_add(1)),
            KeyCode::Up | KeyCode::Char('k') => self.op_scroll.set(scroll.saturating_sub(1)),
            KeyCode::PageDown | KeyCode::Char(' ') => {
                self.op_scroll.set(scroll.saturating_add(10));
            }
            KeyCode::PageUp => self.op_scroll.set(scroll.saturating_sub(10)),
            KeyCode::Char('g') => self.op_scroll.set(0),
            KeyCode::Char('G') => self.op_scroll.set(usize::MAX),
            _ => {}
        }
    }

    pub fn confirm_view(&self) -> Option<ConfirmView> {
        let unregister = self.tt("Unregister", "登録を外す");
        let files_kept = self.tt(
            "Only the registration is removed. No file is deleted.",
            "登録だけを外します。ファイルは削除しません。",
        );
        Some(match self.confirm.as_ref()? {
            Confirm::DeleteRepo(i) => {
                let repo = self.repos.get(*i);
                let name = repo.map_or("?", |r| r.name.as_str());
                ConfirmView {
                    question: self.tt(
                        &format!("Unregister {name}?"),
                        &format!("{name} の登録を外しますか？"),
                    ),
                    note: files_kept,
                    undo: self.tt(
                        "To undo, add the folder again; its name and group are set anew.",
                        "同じフォルダを追加すれば戻せます（表示名とグループは再設定）。",
                    ),
                    targets: repo
                        .map(|r| r.path.display().to_string())
                        .into_iter()
                        .collect(),
                    action: unregister,
                    danger: false,
                }
            }
            Confirm::ForgetMissing(paths) => ConfirmView {
                question: self.tt(
                    &format!("Unregister {} missing folders?", paths.len()),
                    &format!("存在しない {} 件の登録を外しますか？", paths.len()),
                ),
                note: files_kept,
                undo: self.tt(
                    "To undo, add the folders again once they exist.",
                    "フォルダが復活したら、追加し直せば戻せます。",
                ),
                targets: paths.iter().map(|p| p.display().to_string()).collect(),
                action: unregister,
                danger: false,
            },
            Confirm::DeleteMember(i) => {
                let member = self.members.get(*i);
                let name = member.map_or("?", |m| m.canonical_name.as_str());
                ConfirmView {
                    question: self.tt(
                        &format!("Delete member {name}?"),
                        &format!("メンバー {name} を削除しますか？"),
                    ),
                    note: self.tt(
                        "The aliases above are lost. Commits are not affected.",
                        "上の別名の設定も消えます。コミットには影響しません。",
                    ),
                    undo: self.tt("This cannot be undone.", "元に戻せません。"),
                    targets: member.map(|m| m.aliases.clone()).unwrap_or_default(),
                    action: self.tt("Delete", "削除する"),
                    danger: true,
                }
            }
            Confirm::DeleteCommand(i) => {
                let command = self.prefs.custom_commands.get(*i);
                let label = command.map_or("?", |c| c.label.as_str());
                ConfirmView {
                    question: self.tt(
                        &format!("Delete the command {label}?"),
                        &format!("コマンド {label} を削除しますか？"),
                    ),
                    note: self.tt("It disappears from the O menu.", "O メニューから消えます。"),
                    undo: self.tt("This cannot be undone.", "元に戻せません。"),
                    targets: command.map(|c| c.command.clone()).into_iter().collect(),
                    action: self.tt("Delete", "削除する"),
                    danger: true,
                }
            }
            Confirm::ApplyStash { label, .. } => ConfirmView {
                question: self.tt("Apply this stash?", "この stash を適用しますか？"),
                note: self.tt(
                    "Changes files in the working tree. The stash itself is kept.",
                    "作業ツリーのファイルが変わります。stash は残ります。",
                ),
                undo: self.tt(
                    "To undo, revert the changed files with Git.",
                    "戻すには、変わったファイルを Git で元に戻します。",
                ),
                targets: vec![label.clone()],
                action: self.tt("Apply", "適用する"),
                danger: false,
            },
            Confirm::DropStash { label, .. } => ConfirmView {
                question: self.tt("Drop this stash?", "この stash を削除しますか？"),
                note: self.tt(
                    "The changes saved in it are lost.",
                    "退避してある変更が失われます。",
                ),
                undo: self.tt(
                    "This cannot be undone from here.",
                    "この画面からは元に戻せません。",
                ),
                targets: vec![label.clone()],
                action: self.tt("Drop", "削除する"),
                danger: true,
            },
            Confirm::BulkPull(rows) => ConfirmView {
                question: self.tt(
                    &format!("Pull {} repositories?", rows.len()),
                    &format!("{} 件のリポジトリを pull しますか？", rows.len()),
                ),
                note: self.tt(
                    "Updates files, and may merge or rebase as Git is configured.",
                    "ファイルを更新します。Git の設定により merge / rebase されます。",
                ),
                undo: self.tt(
                    "There is no bulk undo; each repository is reverted with Git.",
                    "まとめて戻す機能はありません。戻すには個別に Git で操作します。",
                ),
                targets: rows.iter().map(|&i| self.pull_target_label(i)).collect(),
                action: self.tt("Pull", "pull する"),
                danger: false,
            },
            Confirm::Quit => {
                let n = self.running_ops();
                let mut targets: Vec<String> = (0..self.repos.len())
                    .filter(|&i| self.is_syncing(i))
                    .map(|i| format!("{}: {}", self.busy[&i].label(), self.repos[i].name))
                    .collect();
                targets.extend(
                    self.stash_running
                        .iter()
                        .map(|name| format!("stash: {name}")),
                );
                ConfirmView {
                    question: self.tt(
                        &format!("Quit with {n} Git operations unfinished?"),
                        &format!("Git の処理が {n} 件残っています。終了しますか？"),
                    ),
                    note: self.tt(
                        "Waiting ones will not run, and a running one may stop halfway.",
                        "未実行の分は行われず、実行中の処理は途中で止まることがあります。",
                    ),
                    undo: self.tt(
                        "To be safe, cancel and wait for them to finish.",
                        "安全に終えるには、やめて完了を待ってください。",
                    ),
                    targets,
                    action: self.tt("Quit", "終了する"),
                    danger: true,
                }
            }
        })
    }

    fn pull_target_label(&self, index: usize) -> String {
        let name = self.repos.get(index).map_or("?", |r| r.name.as_str());
        match self.home_rows.get(&index).map_or(0, |r| r.dirty) {
            0 => name.to_string(),
            n => self.tt(
                &format!("{name}  ({n} uncommitted)"),
                &format!("{name}  （未コミット {n} 件）"),
            ),
        }
    }
}

#[cfg(test)]
mod tests;
