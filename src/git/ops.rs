use super::exec::{
    CANCELLED, GIT_NETWORK_TIMEOUT, check_safe_ref, git_command_for, run_git_cmd, run_unless,
    strip_control_sequences,
};
use super::types::StashEntry;
use crate::config::Language;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

pub fn pull_repository(repo_path: &Path, lang: Language) -> Result<String, String> {
    pull_unless(repo_path, lang, &AtomicBool::new(false))
}

/// Pull, unless `cancel` is set first. Only waiting for the remote is given up
/// on: `git pull` is started once there is something to merge, and then runs
/// to its end, because stopping it halfway would leave half the files updated.
pub(crate) fn pull_unless(
    repo_path: &Path,
    lang: Language,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _lock = lock_repository(repo_path, cancel)?;
    // 1. Check whether a remote is configured
    let remote_output = run_git_cmd(repo_path, &["remote"]).unwrap_or_default();
    if remote_output.trim().is_empty() {
        return Err(crate::i18n::t(lang, "git_no_remote_pull").to_string());
    }

    // 2. Check that an upstream tracking branch is configured
    if run_git_cmd(repo_path, &["rev-parse", "--abbrev-ref", "@{u}"]).is_err() {
        return Err(crate::i18n::t(lang, "git_no_upstream").to_string());
    }

    run_change(repo_path, &["fetch"], cancel)?;
    let behind = run_git_cmd(repo_path, &["rev-list", "--count", "HEAD..@{u}"]);
    if behind.is_ok_and(|n| n.trim() == "0") {
        return Ok(crate::i18n::t(lang, "git_already_up_to_date").to_string());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.to_string());
    }

    let stdout = run_change(repo_path, &["pull"], &AtomicBool::new(false))?;
    Ok(if stdout.is_empty() {
        crate::i18n::t(lang, "git_already_up_to_date").to_string()
    } else {
        stdout
    })
}

/// Run a command that changes the repository. On failure the error holds both
/// streams: git reports a merge conflict on stdout, while stderr holds only
/// the fetch summary of a pull and nothing at all for a stash. The output can
/// quote the remote, so it is made safe to display like any other.
fn run_change(repo_path: &Path, args: &[&str], cancel: &AtomicBool) -> Result<String, String> {
    let output = run_unless(
        git_command_for(repo_path, args),
        GIT_NETWORK_TIMEOUT,
        cancel,
    )
    .map_err(|e| {
        if e == CANCELLED {
            e
        } else {
            format!("git {}: {e}", args[0])
        }
    })?;
    let clean = |bytes: &[u8]| {
        strip_control_sequences(&String::from_utf8_lossy(bytes), false)
            .trim()
            .to_string()
    };
    let (stdout, stderr) = (clean(&output.stdout), clean(&output.stderr));
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(format!("{stdout}\n{stderr}").trim().to_string())
    }
}

pub fn fetch_repository(repo_path: &Path, lang: Language) -> Result<String, String> {
    fetch_unless(repo_path, lang, &AtomicBool::new(false))
}

/// Fetch, unless `cancel` is set first.
pub(crate) fn fetch_unless(
    repo_path: &Path,
    lang: Language,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _lock = lock_repository(repo_path, cancel)?;
    // 1. Check whether a remote is configured
    let remote_output = run_git_cmd(repo_path, &["remote"]).unwrap_or_default();
    if remote_output.trim().is_empty() {
        return Err(crate::i18n::t(lang, "git_no_remote_fetch").to_string());
    }

    run_change(repo_path, &["fetch"], cancel)?;
    Ok(crate::i18n::t(lang, "git_fetch_success").to_string())
}

/// Repositories a pull or fetch is running in.
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static RELEASED: Condvar = Condvar::new();

struct RepositoryLock(PathBuf);

impl Drop for RepositoryLock {
    fn drop(&mut self) {
        IN_USE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
        RELEASED.notify_all();
    }
}

/// Wait for any other pull or fetch in the same repository. Worktrees can be
/// registered one by one but share their refs, and two fetches at once make
/// one of them fail with "cannot lock ref".
fn lock_repository(repo_path: &Path, cancel: &AtomicBool) -> Result<RepositoryLock, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.to_string());
    }
    let shared = run_git_cmd(repo_path, &["rev-parse", "--git-common-dir"])
        .map_or_else(|_| repo_path.into(), |dir| repo_path.join(dir.trim()));
    let shared = shared.canonicalize().unwrap_or(shared);
    let mut in_use = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
    while !in_use.insert(shared.clone()) {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        in_use = RELEASED
            .wait_timeout(in_use, Duration::from_millis(100))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
    Ok(RepositoryLock(shared))
}

// Helper to format file sizes

pub fn get_stash_list(repo_path: &Path) -> Result<Vec<StashEntry>, String> {
    let output = run_git_cmd(repo_path, &["stash", "list", "--format=%gd|%H|%cr|%an|%s"])?;
    let mut stashes = Vec::new();
    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.splitn(5, '|').collect();
        if parts.len() == 5 {
            stashes.push(StashEntry {
                ref_name: parts[0].trim().to_string(),
                hash: parts[1].trim().to_string(),
                date_relative: parts[2].trim().to_string(),
                author: parts[3].trim().to_string(),
                message: parts[4].trim().to_string(),
            });
        }
    }
    Ok(stashes)
}

/// Refuse to act on `ref_name` unless it still names the stash the user was
/// looking at. The list on screen goes stale the moment a stash is pushed or
/// dropped (a second `d` before the reload lands is enough), and dropping
/// whatever now sits at that position would destroy the wrong work.
pub fn verify_stash(
    repo_path: &Path,
    ref_name: &str,
    expected_hash: &str,
    lang: Language,
) -> Result<(), String> {
    check_safe_ref(ref_name)?;
    let current = run_git_cmd(repo_path, &["rev-parse", "--verify", ref_name]);
    if !expected_hash.is_empty() && current.is_ok_and(|h| h.trim() == expected_hash) {
        Ok(())
    } else {
        Err(crate::i18n::t(lang, "stash_changed").to_string())
    }
}

pub fn apply_stash(repo_path: &Path, ref_name: &str) -> Result<String, String> {
    check_safe_ref(ref_name)?;
    run_change(
        repo_path,
        &["stash", "apply", ref_name],
        &AtomicBool::new(false),
    )
}

pub fn drop_stash(repo_path: &Path, ref_name: &str) -> Result<String, String> {
    check_safe_ref(ref_name)?;
    run_change(
        repo_path,
        &["stash", "drop", ref_name],
        &AtomicBool::new(false),
    )
}
