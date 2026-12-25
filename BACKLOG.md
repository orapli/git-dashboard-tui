# Git Dashboard TUI Feature Backlog

This backlog tracks planned, upcoming, and considered features for `git-dashboard-tui`.

---

## Implemented (verified against source, 2026-09-05)

- [x] **A-1: Bulk Pull & Fetch (`Shift+P` / `Shift+F`)**
  - Pull or fetch all registered (or filtered) repositories concurrently with background progress and summary.
- [x] **A-2: Repository Grouping / Tagging (Groups)**
  - Categorize repositories by group (e.g. `Work`, `Personal`, `OSS`, `Client-A`).
  - Filter by group (`[` / `]` or group tab) and assign groups in Settings.
- [x] **B-1: Time Span Filter (Activity & Contributors)**
  - Filter commit statistics and contributors by period (`All`, `1 Week`, `1 Month`, `3 Months`).
  - `w` cycles and `W` takes dates, in the Contributors tab and Global Members.
- [x] **B-3: Global Members View (Cross-Repository Member Analytics)**
  - View member activity across all registered repositories (`M` key from Home / Settings).
  - Drill down into which products/repositories each member has contributed to, commit counts, and latest activity dates. Helps leads & managers allocate tasks effectively.

---

## 📋 Future Backlog (Under Consideration)

### Category A: Multi-Repository Monitoring
- **A-3: Repository Health Indicators & Stale Branch Alerts**
  - Highlight repositories with uncommitted changes older than X days.
  - Detect stale local/remote branches and unmerged branches.

### Category B: Contributor & Team Analytics
- **B-2: Lines Changed (Additions / Deletions) Impact Metrics**
  - Aggregate total lines added/deleted per contributor in addition to commit count.
  - Identify codebase growth and major refactoring contributors.

### Category C: Development Workflow Integration

Implemented: `O` opens the shell/editor/lazygit/GitUI menu, with editor configuration and wait mode. `W` opens the local cross-repository Worktree workspace, with deduplication, purpose notes, favorites and tool launch. Per-repository Worktree inspection and shell jump remain available.

- **C-2: Jujutsu (jj) support**
  - A colocated jj repository currently displays as branchless and clean once its user runs `jj new`, because git's HEAD is detached. Phase 1 stops that misreporting; phase 2 adds a `jj` tab shown only when `.jj` exists; phase 3 adds jj-native attention signals (`conflicts()`, `divergent()`, conflicted bookmarks).
  - Every jj invocation must pass `--ignore-working-copy`: a plain `jj log` snapshots the working copy and writes an operation, which an observation-only tool must not do.
  - See [the jj support plan](docs/jj-support-plan.ja.md) for the verified evidence, phased scope and open decisions.

### Category D: Reporting & Export
- **D-1: Markdown Report Generation for Daily/Weekly Standups**
  - Copy formatted Markdown summary of commits, contributors, or repository statuses for weekly reports, 1-on-1s, or sprint retrospectives.
  - `y` is no longer available for this: it now copies the identifier for the current selection (a hash, branch, tag, path) over OSC 52. A report generator needs a different binding.

## Product improvement sequence

See [the product improvement proposal](docs/product-improvement-proposal.ja.md) for scope and acceptance criteria.

- [x] 1–2: Updated positioning, captured walkthrough, bulk-first onboarding and dismissible guide.
- [x] 3: Attention summary and reasons.
- [x] 4: Freshness and GitHub status context.
- [x] 5: External editor and Git client launch.
- [x] 6: Cross-repository Worktree workspace.
