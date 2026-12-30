<p><a href="https://orapli.github.io/git-dashboard-tui/index.html"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/readme-hero-dark.png">
  <img src="docs/img/readme-hero.png" alt="git-dashboard-tui: find your next task across repositories. The terminal lists five repositories, one of them left in a merge with a conflict" width="100%">
</picture></a></p>

<div align="center">

[Website](https://orapli.github.io/git-dashboard-tui/index.html) · [User manual](https://orapli.github.io/git-dashboard-tui/manual.html) · [Keys and configuration](docs/reference.md) · [日本語](README.ja.md)

[![CI](https://github.com/orapli/git-dashboard-tui/actions/workflows/ci.yml/badge.svg)](https://github.com/orapli/git-dashboard-tui/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/orapli/git-dashboard-tui?color=0b6b57)](https://github.com/orapli/git-dashboard-tui/releases/latest)
[![License](https://img.shields.io/badge/license-MIT-0b6b57)](LICENSE)

</div>

See uncommitted changes, unfinished merges, sync differences and failing CI from all your checkouts in one
terminal. Then open the diff, or the tool you already use.

![Import a folder, filter to what needs attention, open the diff, work in a shell](docs/img/quick-tour.svg)

## Quick start

```bash
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | sh
git-dashboard-tui
```

This works on Linux and macOS. For Windows, see [Installation](#installation).

1. Press `A` and enter the folder that holds your repositories. Select with `Space`, register with `Enter`.
2. Press `n` to see only what needs attention.
3. Press `Enter` for the details, and `Enter` on a changed file for its diff.
4. Press `O` to open your editor, lazygit or GitUI, or `t` for a shell in that repository.

`?` shows the keys of the current screen, `Esc` goes back, and `q` quits.

## What you can do

| You want to | Press |
|---|---|
| See conflicts, unfinished merges, failing CI and review requests | `n` |
| Read a diff by hunk, with blame | `Enter` on a file or commit |
| Open an editor, lazygit, GitUI or your own command | `O` |
| Find a commit in every repository, by message, author, path or date | `S` |
| Count commits by person and repository for a period | `M`, then `x` |
| Pick up work in a worktree, with notes and favorites | `W` |
| Pull or fetch every repository in the list | `P` / `F` |
| Copy the screen, a hunk or a commit hash | `Y` |

For scripts and status lines, `git-dashboard-tui --json` prints the status of every repository without
[network calls](https://orapli.github.io/git-dashboard-tui/manual.html#command-line). The screens are in English
and Japanese.

## Looking never changes a repository

- **You decide when Git writes.** Only `pull`, `fetch`, `stash apply` and `stash drop` change a repository, and they
  run when you press their key. `pull` may merge or rebase, depending on your Git configuration.
  Staging, commits and pushes stay in your own tools.
- **It is careful with code you didn't write.** Repository settings that could run a command are switched off while
  it reads, and escape sequences are removed from the text it shows. See the [security policy](SECURITY.md).
- **It stays on your machine.** There is no telemetry.

## Is it the right tool?

| You want to | Good fit |
|---|---|
| See which of your local repositories needs you, then move to your own tools | **git-dashboard-tui** |
| Stage, commit, rebase and push in one repository | [lazygit](https://github.com/jesseduffield/lazygit), [GitUI](https://github.com/gitui-org/gitui) |
| Work through pull requests and issues on GitHub | [gh-dash](https://github.com/dlvhdr/gh-dash) |
| Run the same command in many repositories | [mani](https://github.com/alajmo/mani), [gita](https://github.com/nosarthur/gita) |

## Installation

The installer in the quick start downloads the latest release for your platform, checks its SHA-256, and puts it in
`~/.local/bin`, or in `/usr/local/bin` if that is writable and on your `PATH`. It never uses `sudo`.
You can [read the script](install.sh) first. To choose the folder or the version:

```bash
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | INSTALL_DIR=~/bin sh
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | VERSION=v0.7.0 sh
```

**Windows (x64):** extract `git-dashboard-tui-x86_64-pc-windows-msvc.zip` from
[Releases](https://github.com/orapli/git-dashboard-tui/releases/latest) and put the executable on your `PATH`.
Archives for Linux (x86_64, ARM64) and macOS (Intel, Apple Silicon) are there too.

**From source**, with Rust 1.88 or later. This builds the development version:

```bash
cargo install --git https://github.com/orapli/git-dashboard-tui --branch main --locked
```

You need `git` on your `PATH`. Pull request and CI status also need the [GitHub CLI](https://cli.github.com/), signed
in. Repositories over SSH need `ssh` with key authentication.
[Supported platforms](https://orapli.github.io/git-dashboard-tui/manual.html#platforms)

## More

- [User manual](https://orapli.github.io/git-dashboard-tui/manual.html): every screen, with pictures
- [Editor examples](https://orapli.github.io/git-dashboard-tui/manual.html#editor-examples): VS Code, Neovim and others
- [Troubleshooting](https://orapli.github.io/git-dashboard-tui/manual.html#troubleshooting): sign-in, refresh and launch problems
- [Keys and configuration](docs/reference.md): the complete tables
- [Changelog](CHANGELOG.md) · [Issues](https://github.com/orapli/git-dashboard-tui/issues) · [Developer guide](CLAUDE.md) · [Documentation sources](docs/README.md)

This README describes v0.7.0. Changes that are not released yet are under
[Unreleased](CHANGELOG.md#unreleased) in the changelog.

[MIT](LICENSE) licensed.
