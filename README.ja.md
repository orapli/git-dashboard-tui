<p><a href="https://orapli.github.io/git-dashboard-tui/index.ja.html"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/readme-hero-dark.ja.png">
  <img src="docs/img/readme-hero.ja.png" alt="git-dashboard-tui: 散らばったリポジトリから、次の作業が見つかる。ターミナルに5つのリポジトリが並び、1つはコンフリクトのあるマージの途中" width="100%">
</picture></a></p>

<div align="center">

[サイト](https://orapli.github.io/git-dashboard-tui/index.ja.html) · [利用マニュアル](https://orapli.github.io/git-dashboard-tui/manual.ja.html) · [キーと設定の一覧](docs/reference.ja.md) · [English](README.md)

[![CI](https://github.com/orapli/git-dashboard-tui/actions/workflows/ci.yml/badge.svg)](https://github.com/orapli/git-dashboard-tui/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/orapli/git-dashboard-tui?color=0b6b57)](https://github.com/orapli/git-dashboard-tui/releases/latest)
[![License](https://img.shields.io/badge/license-MIT-0b6b57)](LICENSE)

</div>

未コミットの変更、途中のマージ、同期の差、CIの失敗を、ひとつのターミナルで一覧します。
そこから差分も、いつものツールも開けます。

![フォルダを登録し、要対応に絞り、差分を開き、シェルで作業するまで](docs/img/quick-tour.ja.svg)

## クイックスタート

```bash
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | sh
git-dashboard-tui
```

LinuxとmacOSで使えます。Windowsは[インストール](#インストール)をご覧ください。

1. `A` を押し、リポジトリをまとめているフォルダを入力します。`Space` で選び、`Enter` で登録します。
2. `n` を押すと、対応が要るものだけが残ります。
3. `Enter` で詳細を開き、変更ファイルの上で `Enter` を押すと差分が出ます。
4. `O` でエディタ、lazygit、GitUIを開きます。`t` ならそのリポジトリでシェルが開きます。

`?` でその画面のキー一覧、`Esc` で戻る、`q` で終了です。

## できること

| したいこと | キー |
|---|---|
| コンフリクト、途中のマージ、CIの失敗、レビュー依頼を見つける | `n` |
| 差分をhunk単位で読む。blameも見る | ファイルやコミットで `Enter` |
| エディタ、lazygit、GitUI、自分のコマンドを開く | `O` |
| 全リポジトリからコミットを探す（メッセージ、作者、パス、日付） | `S` |
| 期間を決めて、人とリポジトリごとのコミット数を見る | `M` に続けて `x` |
| Worktreeの作業を再開する。メモとお気に入りも付ける | `W` |
| 一覧にある全リポジトリをpull / fetchする | `P` / `F` |
| 画面、hunk、コミットハッシュをコピーする | `Y` |

スクリプトやステータスラインには `git-dashboard-tui --json` が使えます。全リポジトリの状態を、
[ネットワークに接続せずに](https://orapli.github.io/git-dashboard-tui/manual.ja.html#command-line)出力します。
画面は日本語と英語に対応しています。

## 見るだけでは、リポジトリは変わらない

- **書き込みは、キーを押したときだけです。** リポジトリを変更するのは `pull`、`fetch`、`stash apply`、`stash drop` だけで、
  そのキーを押したときに実行します。`pull` はGitの設定によってマージまたはリベースします。
  ステージング、コミット、pushは普段のツールで行います。
- **他人のコードにも注意しています。** 読み取り中は、コマンドの実行につながるリポジトリ側の設定を無効にします。
  表示する文字からはエスケープシーケンスを取り除きます。詳しくは[セキュリティ方針](SECURITY.md)をご覧ください。
- **手元で完結します。** 利用状況の送信はありません。

## どのツールが合うか

| したいこと | 合うツール |
|---|---|
| 手元のどのリポジトリに対応が要るかを見つけ、いつものツールに移る | **git-dashboard-tui** |
| ひとつのリポジトリでステージング、コミット、リベース、pushをする | [lazygit](https://github.com/jesseduffield/lazygit)、[GitUI](https://github.com/gitui-org/gitui) |
| GitHubのプルリクエストやissueを順に処理する | [gh-dash](https://github.com/dlvhdr/gh-dash) |
| 多数のリポジトリで同じコマンドを実行する | [mani](https://github.com/alajmo/mani)、[gita](https://github.com/nosarthur/gita) |

## インストール

クイックスタートのインストーラは、環境に合う最新リリースを取得し、SHA-256を照合して `~/.local/bin` に置きます。
`/usr/local/bin` が書き込み可能で `PATH` にあれば、そちらに置きます。`sudo` は使いません。
先に[スクリプトの中身](install.sh)を確認できます。置き場所やバージョンを指定する場合:

```bash
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | INSTALL_DIR=~/bin sh
curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | VERSION=v0.7.0 sh
```

**Windows（x64）:** [Releases](https://github.com/orapli/git-dashboard-tui/releases/latest) の
`git-dashboard-tui-x86_64-pc-windows-msvc.zip` を展開し、実行ファイルを `PATH` の通った場所に置きます。
Linux（x86_64、ARM64）とmacOS（Intel、Apple Silicon）のアーカイブも同じページにあります。

**ソースから導入する場合**は、Rust 1.88以上が必要です。開発版がビルドされます。

```bash
cargo install --git https://github.com/orapli/git-dashboard-tui --branch main --locked
```

`PATH` 上の `git` が必要です。プルリクエストとCIの表示には、サインイン済みの[GitHub CLI](https://cli.github.com/)も
使います。SSH経由のリポジトリには、鍵認証で接続できる `ssh` が必要です。
[対応環境](https://orapli.github.io/git-dashboard-tui/manual.ja.html#platforms)

## 関連資料

- [利用マニュアル](https://orapli.github.io/git-dashboard-tui/manual.ja.html): 全画面の図入り解説
- [エディタの設定例](https://orapli.github.io/git-dashboard-tui/manual.ja.html#editor-examples): VS Code、Neovimなど
- [トラブルシューティング](https://orapli.github.io/git-dashboard-tui/manual.ja.html#troubleshooting): 認証、更新、起動の問題
- [キーと設定の一覧](docs/reference.ja.md): すべてのキーと設定項目
- [変更履歴](CHANGELOG.md) · [Issues](https://github.com/orapli/git-dashboard-tui/issues) · [開発者ガイド](CLAUDE.md) · [ドキュメントの生成元](docs/README.md)

このREADMEはv0.7.0の説明です。まだリリースしていない変更は、変更履歴の
[Unreleased](CHANGELOG.md#unreleased)にあります。

ライセンスは[MIT](LICENSE)です。
