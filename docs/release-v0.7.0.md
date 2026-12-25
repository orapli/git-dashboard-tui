# v0.7.0 — Who committed where, and when

- **Members × repositories table:** press `M` on Home and then `x` for commit counts with people
  down and repositories across. `h`/`l` move across, `Enter` opens the repository, and `Y`
  copies the table for a spreadsheet or as Markdown.
- **Choose the period:** `w` cycles all time, one week, one month and three months, and `W` takes
  dates such as `2026-10-01..2026-12-31` or `2026-12`. Both work on Global Members and on a
  repository's Contributors tab.
- **Clean up registrations:** `D` on Home unregisters every repository whose folder no longer
  exists, after listing them. No file is deleted, and folders on a disk that is not mounted
  are left alone.

**Changed behavior:** Global Members now counts worktrees of one repository, and a repository
registered twice, only once, so totals can differ from before. Commits on every branch checked
out in them are included. On Contributors, `W` asks for a period instead of doing the same as `w`.

See the [changelog](https://github.com/orapli/git-dashboard-tui/blob/v0.7.0/CHANGELOG.md).
Existing configuration and cache files remain compatible.

Pre-built binaries cover Linux x86_64/ARM64, macOS Intel/Apple Silicon and Windows x64.
Verify downloaded archives with `SHA256SUMS`. On Linux/macOS, install the latest release with:

```bash
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | sh
```

Building from source requires Rust 1.88 or later.

# 日本語

- **人 × リポジトリの表:** Homeで `M`、続けて `x` を押すと、縦に人、横にリポジトリを並べた
  コミット数の表を表示します。`h`/`l` で列を移動し、`Enter` でリポジトリを開きます。`Y` で
  表計算ソフト用またはMarkdownの表としてコピーできます。
- **期間の指定:** `w` で全期間・1週間・1か月・3か月を切り替え、`W` で `2026-10-01..2026-12-31` や
  `2026-12` のように日付を指定できます。横断メンバー画面とContributorsタブの両方で使えます。
- **登録の整理:** Homeの `D` で、フォルダが存在しない登録を一覧で確認してからまとめて外せます。
  ファイルは削除しません。接続されていないディスク上のフォルダは対象外です。

**動作の変更:** 横断メンバー画面では、同じリポジトリのworktreeや重複した登録を1つにまとめて
数えるため、以前と件数が変わることがあります。それぞれでチェックアウト中のブランチは
すべて含みます。Contributorsタブの `W` は、`w` と同じ切り替えから期間の入力に変わりました。

詳しくは[変更履歴](https://github.com/orapli/git-dashboard-tui/blob/v0.7.0/CHANGELOG.md)を
参照してください。既存の設定とキャッシュファイルはそのまま利用できます。

Linux x86_64/ARM64、macOS Intel/Apple Silicon、Windows x64向けのバイナリを提供します。
