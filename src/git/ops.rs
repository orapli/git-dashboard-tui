use super::exec::{
    GIT_NETWORK_TIMEOUT, check_safe_ref, git_command_for, run_git_cmd, run_with_timeout,
    strip_control_sequences,
};
use super::types::StashEntry;
use crate::config::Language;
use std::path::Path;

pub fn pull_repository(repo_path: &Path, lang: Language) -> Result<String, String> {
    // 1. Check whether a remote is configured
    let remote_output = run_git_cmd(repo_path, &["remote"]).unwrap_or_default();
    if remote_output.trim().is_empty() {
        return Err(crate::i18n::t(lang, "git_no_remote_pull").to_string());
    }

    // 2. Check that an upstream tracking branch is configured
    if run_git_cmd(repo_path, &["rev-parse", "--abbrev-ref", "@{u}"]).is_err() {
        return Err(crate::i18n::t(lang, "git_no_upstream").to_string());
    }

    let stdout = run_change(repo_path, &["pull"])?;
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
fn run_change(repo_path: &Path, args: &[&str]) -> Result<String, String> {
    let output = run_with_timeout(git_command_for(repo_path, args), GIT_NETWORK_TIMEOUT)
        .map_err(|e| format!("git {}: {e}", args[0]))?;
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
    // 1. Check whether a remote is configured
    let remote_output = run_git_cmd(repo_path, &["remote"]).unwrap_or_default();
    if remote_output.trim().is_empty() {
        return Err(crate::i18n::t(lang, "git_no_remote_fetch").to_string());
    }

    run_change(repo_path, &["fetch"])?;
    Ok(crate::i18n::t(lang, "git_fetch_success").to_string())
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
    run_change(repo_path, &["stash", "apply", ref_name])
}

pub fn drop_stash(repo_path: &Path, ref_name: &str) -> Result<String, String> {
    check_safe_ref(ref_name)?;
    run_change(repo_path, &["stash", "drop", ref_name])
}
