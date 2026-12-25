# v0.6.0 — Copy what you see

Copying from the dashboard no longer means fighting pane borders and truncated lines.

- `Y` opens a copy menu on every screen: the screen as shown, a whole pane including the
  lines out of view, the current diff hunk, the selected line, or a single hash or path.
- `v` shows the current pane across the full width without borders, in the terminal's own
  colors, so a drag-selection picks up only the text. `j`/`k` scroll, `Tab` switches pane.
- On macOS, copies go through `pbcopy`, which works in every terminal and has no size limit.
  Over SSH and on other systems OSC 52 is used as before.
- The stash drop confirmation names the stash, and apply/drop refuse when the stash list
  has changed since it was shown.
- Diffs keep lines that look like a file header, renamed files diff against their old path,
  and diffs work in a repository registered at a subdirectory.
- Results of pull, fetch and stash stay visible, and the Home and Commits cursors keep
  following their item across a refresh.

**Changed behavior:** pull and fetch no longer let ssh ask for a passphrase or a host key,
which used to break the display. They fail instead. Add the key to `ssh-agent` and connect to
a new host once from a shell first.

See the [changelog](https://github.com/orapli/git-dashboard-tui/blob/v0.6.0/CHANGELOG.md) for
every fix. Existing configuration and cache files remain compatible.

Pre-built binaries cover Linux x86_64/ARM64, macOS Intel/Apple Silicon and Windows x64.
Verify downloaded archives with `SHA256SUMS`. On Linux/macOS, install the latest release with:

```bash
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | sh
```

Building from source requires Rust 1.88 or later.

# 日本語

画面の内容を、枠線や途中で切れた行に悩まされずにコピーできるようになりました。

- `Y` で全画面共通のコピーメニューを開きます。表示中の画面、画面外の行も含むペイン全体、
  差分の今の hunk、選択中の1行、ハッシュやパスから選べます。
- `v` で今のペインを枠なしの全幅、端末自身の配色で表示します。ドラッグで本文だけを選択でき、
  `j`/`k` でスクロール、`Tab` でペインを切り替えます。
- macOSでは `pbcopy` でコピーします。どの端末でも動作し、サイズの上限もありません。
  SSH接続中とその他のOSでは、従来どおりOSC 52を使います。
- stashの削除確認に対象を表示します。表示後にstash一覧が変わっていた場合、適用と削除を中止します。
- ファイルヘッダーに似た行が差分から消える問題を修正しました。リネームしたファイルは元のパスと
  比較し、サブディレクトリで登録したリポジトリでも差分を表示できます。
- pull・fetch・stashの結果が消えずに残り、HomeとCommitsのカーソルは更新後も同じ項目を指します。

**動作の変更:** pullとfetchでは、sshがパスフレーズや接続先の確認を求めなくなりました（従来は画面が
崩れていました）。入力が必要な場合は失敗します。鍵を `ssh-agent` に登録し、初めての接続先には
先にシェルから一度接続してください。

すべての修正は[変更履歴](https://github.com/orapli/git-dashboard-tui/blob/v0.6.0/CHANGELOG.md)を
参照してください。既存の設定とキャッシュファイルはそのまま利用できます。

Linux x86_64/ARM64、macOS Intel/Apple Silicon、Windows x64向けのバイナリを提供します。
