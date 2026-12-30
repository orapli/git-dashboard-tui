#!/usr/bin/env python3
"""Generate the front page and the manual, in English and Japanese, from one source.

Both languages come out of the same structure on purpose. The README pair in
this repository has drifted twice — a keybinding corrected in one file and not
the other — and a manual is longer and easier to let rot. Here a section that
gains a paragraph in English cannot silently keep the old Japanese: the two
sit next to each other in the same tuple.

    python3 docs/gen_manual.py [--out docs]
"""

from __future__ import annotations

import argparse
import html
import re
from pathlib import Path

from front_page import INDEX_FILES, MANUAL_FILES, footer, head, header, render_index
from manual_tasks import sections as task_sections

EN, JA = 0, 1


def t(en: str, ja: str) -> tuple[str, str]:
    return (en, ja)


# --- content ---------------------------------------------------------------
# Each section: (id, title, blocks). A block is one of:
#   ("p", text)              paragraph
#   ("shot", stem, caption)  screenshot with caption
#   ("keys", [(key, desc)])  keybinding table
#   ("cols", [(name, desc)]) definition table
#   ("code", text)           preformatted block
#   ("note", text)           aside
#   ("warn", text)           warning aside

SECTIONS = [
    (
        "what",
        t("What this is", "これは何か"),
        [
            ("p", t(
                "A terminal dashboard for the repositories you already have checked out. "
                "It answers the question you ask before you start work — which of these has "
                "uncommitted changes, which is behind, which did I leave half-way through a "
                "merge — without cd-ing through a dozen directories.",
                "手元にチェックアウト済みのリポジトリを一覧するターミナルダッシュボードです。"
                "作業を始める前に知りたいこと — どれに未コミットの変更があるか、どれが遅れているか、"
                "どれを merge の途中で放置したか — を、ディレクトリを渡り歩かずに把握するためのものです。")),
            ("p", t(
                "Status viewing is observation-first. Explicit pull, fetch, stash apply and "
                "stash drop actions can change repositories. Pull follows your Git configuration "
                "and may merge or rebase. Use your usual tools for staging, committing and pushing.",
                "状態確認を中心としたツールです。明示的に実行する pull・fetch・stash apply・stash drop は"
                "リポジトリを変更します。pull は Git 設定に従って merge / rebase を行う場合があります。"
                "ステージング・コミット・push は普段のツールで行ってください。")),
            ("shot", "home", t(
                "Five repositories. api-gateway is clean, billing-service has two uncommitted "
                "changes, infra-terraform is two commits behind its upstream, and web-frontend "
                "was left in the middle of a merge with one unresolved conflict.",
                "5つのリポジトリ。api-gateway はクリーン、billing-service に未コミットが2件、"
                "infra-terraform は upstream から2コミット遅れ、web-frontend は merge 途中で"
                "未解決のコンフリクトが1件残っています。")),
        ],
    ),
    (
        "install",
        t("Installing", "インストール"),
        [
            ("p", t(
                "The installer detects your platform, downloads the matching release binary, "
                "verifies its SHA-256 against the checksum published with the release, and "
                "installs to <code>~/.local/bin</code> (or writable <code>/usr/local/bin</code> already on PATH). It never uses sudo.",
                "インストーラはプラットフォームを判定し、対応するリリースバイナリを取得し、"
                "リリースと同時に公開される SHA-256 と照合し、<code>~/.local/bin</code>（PATH上にあり書込可能なら <code>/usr/local/bin</code>）に配置します。"
                "sudo は一切使いません。")),
            ("code", t(
                "curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | sh",
                "curl -fsSL https://raw.githubusercontent.com/orapli/git-dashboard-tui/main/install.sh | sh")),
            ("p", t(
                "Piping a script into a shell means trusting it, so read it first if you "
                "prefer — it is short and has no dependencies. "
                "<code>INSTALL_DIR</code> and <code>VERSION</code> override the defaults. "
                "Pre-built binaries cover Linux (x86_64, ARM64), macOS (Apple Silicon, Intel) "
                "and Windows (x64); <code>cargo install --git</code> works too.",
                "スクリプトをシェルに流し込むのはそれを信頼するということなので、"
                "気になる場合は先に読んでください（短く、依存もありません）。"
                "<code>INSTALL_DIR</code> と <code>VERSION</code> で既定値を上書きできます。"
                "ビルド済みバイナリは Linux (x86_64, ARM64)、macOS (Apple Silicon, Intel)、"
                "Windows (x64) を用意しています。<code>cargo install --git</code> でも導入できます。")),
            ("p", t(
                "Requirements: <code>git</code> on your PATH. The GitHub columns additionally "
                "need authenticated <code>gh</code>. If unavailable, GitHub status is unverified; local Git views still work.",
                "必要なもの: PATH の通った <code>git</code>。GitHub 連携列を使う場合は認証済みの "
                "<code>gh</code> CLI が追加で必要です。利用できない場合はGitHub情報が未確認となりますが、ローカルGit表示は使えます。")),
        ],
    ),
    (
        "first-run",
        t("First run", "最初の起動"),
        [
            ("p", t(
                "Start it with no arguments. Press <kbd>A</kbd>, enter the folder to scan, "
                "then select repositories and register them with <kbd>Enter</kbd>. "
                "Discovery runs in the background and fills the list progressively. <kbd>Esc</kbd>/<kbd>q</kbd> cancels a running scan; <kbd>Enter</kbd> stops scanning and imports the repositories selected so far. An empty path cancels before scanning. Use <kbd>a</kbd> to add one repository.",
                "引数なしで起動し、<kbd>A</kbd> で走査するフォルダを入力します。"
                "検出一覧でリポジトリを選び、<kbd>Enter</kbd> でまとめて登録します。"
                "検出はバックグラウンドで進み、結果を順次表示します。走査中は <kbd>Esc</kbd>/<kbd>q</kbd> で中止、<kbd>Enter</kbd> で走査を止めて検出済みの選択分を登録します。空入力は走査開始前の取消です。1件だけなら <kbd>a</kbd> を使います。")),
            ("p", t(
                "After registration, a short guide introduces <kbd>n</kbd> (needs attention), "
                "<kbd>Enter</kbd> (details), <kbd>t</kbd> (shell), and <kbd>?</kbd> (help). "
                "Dismiss it with <kbd>Esc</kbd>; it stays dismissed on subsequent launches.",
                "登録後の案内には <kbd>n</kbd>（要対応）、<kbd>Enter</kbd>（詳細）、"
                "<kbd>t</kbd>（シェル）、<kbd>?</kbd>（ヘルプ）を表示します。"
                "<kbd>Esc</kbd> で閉じると、次回からは表示しません。")),
            ("p", t(
                "Rows fill in as each repository is analysed, and the result is cached — so the "
                "next launch shows the dashboard populated straight away rather than a screen "
                "of placeholders while it re-reads everything.",
                "各リポジトリの解析が終わるごとに行が埋まり、結果はキャッシュされます。"
                "そのため次回の起動では、読み直しを待つ間の空欄ではなく、"
                "前回の内容が即座に表示されます。")),
            ("shot", "progress", t(
                "Work in flight. The repository being refreshed shows a spinner in place of the "
                "value about to change, and the title bar counts the jobs still running — from "
                "any screen, since work started here keeps going while you look elsewhere.",
                "処理中の様子。更新中のリポジトリは、これから変わる値の位置にスピナーを表示し、"
                "タイトルバーには残りジョブ数が出ます。ここで始めた処理は別の画面に移っても続くため、"
                "この表示は全画面共通です。")),
        ],
    ),
    (
        "dashboard",
        t("The dashboard", "ダッシュボード"),
        [
            ("p", t(
                "Every row is one repository. The colours carry the meaning, so the table is "
                "readable at a glance rather than something you parse column by column.",
                "1行が1リポジトリです。意味は色が担っているので、"
                "列を順に読み解くのではなく一目で状況をつかめます。")),
            ("cols", [
                (t("Name", "名前"), t(
                    "The alias you gave it, prefixed by its group in yellow.",
                    "設定した表示名。前に黄色でグループ名が付きます。")),
                (t("Branch", "ブランチ"), t(
                    "Current branch, followed by badges: <b class='red'>⚠MERGE</b>, "
                    "<b class='red'>⚠REBASE</b>, <b class='red'>⚠CHERRY-PICK</b> or "
                    "<b class='red'>⚠REVERT</b> when an operation was left unfinished, and a "
                    "conflict count. Badges are drawn first so they survive if the column is "
                    "too narrow for everything.",
                    "現在のブランチと、その後に付くバッジ。操作が中断されたままの場合に "
                    "<b class='red'>⚠MERGE</b> / <b class='red'>⚠REBASE</b> / "
                    "<b class='red'>⚠CHERRY-PICK</b> / <b class='red'>⚠REVERT</b> と、"
                    "コンフリクト件数が出ます。列幅が足りない場合でも残るよう、バッジを先に描画しています。")),
                (t("Sync", "同期"), t(
                    "Commits ahead of and behind the upstream, <b class='yellow'>yellow</b> when "
                    "either is non-zero. A branch with nothing to compare against — no remote, or "
                    "one that was never pushed — reads <code>↑? ↓?</code> rather than posing as "
                    "<code>↑0 ↓0</code>; which of the two is spelled out in the panel below. "
                    "Replaced by a spinner while a pull or fetch runs.",
                    "upstream に対する先行・遅れのコミット数。どちらかが 0 でなければ"
                    "<b class='yellow'>黄色</b>になります。比較対象がない場合 — リモートがない、"
                    "あるいは一度も push していないブランチ — は <code>↑0 ↓0</code> を装わず "
                    "<code>↑? ↓?</code> と表示し、どちらであるかは下のパネルに出ます。"
                    "pull / fetch 実行中はスピナーに変わります。")),
                (t("Dirty", "未コミット"), t(
                    "Uncommitted changes — <b class='green'>green</b> at zero. Tracked edits and "
                    "untracked files are kept apart with the letters the Status tab uses, so "
                    "<code>2M 5?</code> is two edited files beside five stray build artefacts, "
                    "not <code>7</code>.",
                    "未コミットの変更数。0 なら<b class='green'>緑</b>。追跡対象の変更と未追跡は "
                    "Status タブと同じ記号で分けて示すため、編集2件とビルド生成物5件は "
                    "<code>7</code> ではなく <code>2M 5?</code> と表示します。")),
                (t("Last commit", "最終コミット"), t(
                    "Date of the most recent commit across all refs.",
                    "全 ref のうち最新コミットの日時。")),
                (t("Branch (pull requests and CI)", "Branch（PR と CI）"), t(
                    "The Branch cell also carries, after the branch name, open pull requests "
                    "and the latest CI conclusion <em>on the branch this "
                    "repository is on</em>, for repositories with a GitHub remote and an "
                    "authenticated <code>gh</code>. A failing, cancelled, timed-out or "
                    "action-required run counts as needing attention.",
                    "Branch 列はブランチ名の後ろに、GitHub リモートがあり <code>gh</code> が"
                    "認証済みの場合の、オープン中の PR 数と"
                    "<em>そのリポジトリが今いるブランチ</em>の最新 CI 結果も表示します。"
                    "failure / cancelled / timed_out / action_required は「要対応」として扱われます。")),
            ]),
            ("p", t(
                "A registration that could not be read is its own state, not a clean repository "
                "and not a row still loading: the cells say <b class='red'>⚠ path missing</b>, "
                "<b class='red'>⚠ not a git repo</b> or <b class='red'>⚠ unreadable</b>, the "
                "panel prints the full reason and how to fix it, and <kbd>n</kbd> surfaces the "
                "row. The panel also separates two ages that are easy to confuse: when the "
                "dashboard last read the working tree, and when git last talked to the remote "
                "(the <code>FETCH_HEAD</code> time), which is the age of the ahead/behind counts "
                "and which only a fetch can refresh.",
                "読み取れなかった登録は、正常なリポジトリでも読み込み中でもない独立した状態です。"
                "セルには <b class='red'>⚠ パスなし</b> / <b class='red'>⚠ Git管理外</b> / "
                "<b class='red'>⚠ 読取不可</b> と表示し、パネルに理由と対処を全文表示し、"
                "<kbd>n</kbd> でも抽出します。パネルは混同しやすい2つの時刻も分けて表示します。"
                "作業ツリーを最後に読んだ時刻と、git が最後にリモートと通信した時刻"
                "（<code>FETCH_HEAD</code> の時刻）です。後者が ahead/behind の鮮度であり、"
                "fetch でしか新しくなりません。")),
            ("shot", "home-attention", t(
                "<kbd>n</kbd> narrows the list to what actually needs a response: a failing CI "
                "run on this branch, an unresolved conflict, an interrupted operation, a "
                "registration that could not be read, a pull request waiting on your review, or "
                "changes requested on this branch's own pull request. Uncommitted changes and "
                "being behind are normal working state, so they are deliberately not "
                "included — behind alone would select nearly everything.",
                "<kbd>n</kbd> で「本当に対応が要るもの」だけに絞り込みます — このブランチの CI 失敗、"
                "未解決のコンフリクト、中断された操作、読み取れない登録、自分へのレビュー依頼、"
                "このブランチの PR への変更要求。未コミットや遅れは通常の作業状態なので、"
                "意図的に含めていません。遅れだけで絞るとほぼ全件が該当してしまいます。")),
            ("shot", "home-sorted", t(
                "Click a column header to sort by it; click the same one again to reverse. The "
                "sorted column carries a ▲ or ▼. <kbd>o</kbd> cycles the same orders from the "
                "keyboard. Repositories whose row has not loaded yet sort last, so the order "
                "does not churn while the dashboard fills in.",
                "列ヘッダをクリックするとその列で並び替え、同じ列を再クリックで昇降が反転します。"
                "並び替え中の列には ▲ / ▼ が付きます。<kbd>o</kbd> でも同じ順序を切り替えられます。"
                "まだ読み込まれていない行は末尾に置かれるため、"
                "ダッシュボードが埋まっていく間に並びが乱れません。")),
            ("keys", [
                (t("Enter", "Enter"), t("Open the selected repository", "選択したリポジトリを開く")),
                (t("a / A", "a / A"), t("Add by path / scan a folder and bulk-add", "パスで追加 / フォルダを走査して一括追加")),
                (t("d / e", "d / e"), t("Remove / rename the alias", "削除 / 表示名の変更")),
                (t("[ / ]", "[ / ]"), t("Cycle the group filter", "グループフィルタを切り替え")),
                (t("/", "/"), t("Filter by name, path or group", "名前・パス・グループで絞り込み")),
                (t("n", "n"), t("Toggle the needs-attention filter", "要対応フィルタの切り替え")),
                (t("C", "C"), t("Open the latest CI run for the current branch", "現在のブランチの最新CI実行を開く")),
                (t("y", "y"), t("Copy the identifier for the current selection", "選択中の項目の識別子をコピー")),
                (t("O", "O"), t("Open work tools", "作業ツールの起動メニュー")),
                (t("W", "W"), t("Browse local worktrees across repositories", "ローカルWorktreeを横断表示")),
                (t("o", "o"), t("Cycle the sort order", "並び順を切り替え")),
                (t("p / f", "p / f"), t("Pull / fetch the selected repository", "選択リポジトリを pull / fetch")),
                (t("P / F", "P / F"), t("Pull / fetch every filtered repository", "絞り込み中の全リポジトリを pull / fetch")),
                (t("S / M", "S / M"), t("Cross-repository commit search / contributors", "リポジトリ横断のコミット検索 / メンバー分析")),
                (t("t", "t"), t("Open a shell in the repository", "そのリポジトリでシェルを開く")),
                (t("r / s", "r / s"), t("Reload every row / open Settings", "全行の再読み込み / 設定画面")),
            ]),
        ],
    ),
    (
        "repository",
        t("Inside a repository", "リポジトリの中"),
        [
            ("p", t(
                "Seven tabs, reachable with <kbd>1</kbd>–<kbd>7</kbd>, <kbd>Tab</kbd>, or by "
                "clicking them. On a narrow terminal the labels shorten rather than the last "
                "tabs disappearing.",
                "7つのタブがあり、<kbd>1</kbd>〜<kbd>7</kbd>・<kbd>Tab</kbd>・クリックで移動できます。"
                "端末幅が狭い場合は、末尾のタブが消えるのではなくラベルが短縮されます。")),
            ("p", t(
                "Opening a repository lands on Status when its working tree has something to look "
                "at — uncommitted changes, an unresolved conflict, or a merge or rebase left "
                "mid-flight — and on Commits otherwise. You usually opened it <em>because</em> of "
                "what the Home row showed, and none of that is visible on Commits. The choice is "
                "made once, when the repository opens, so a load finishing later never moves the "
                "tab under you.",
                "リポジトリを開くと、作業ツリーに見るべきものがある場合 — 未コミットの変更、"
                "未解決のコンフリクト、中断された merge / rebase — は Status に、"
                "それ以外は Commits に着地します。Home 行に出ていた内容<em>が理由で</em>開くことが"
                "多く、その内容は Commits では見えないためです。判定は開いた時点の1回だけで、"
                "あとから読み込みが終わってもタブが勝手に動くことはありません。")),
            ("shot", "repo-status", t(
                "Status — the summary, the technology detected from manifest files, and the "
                "working-tree changes. <kbd>Enter</kbd> on a file opens its diff.",
                "Status — 概要、マニフェストから検出した技術スタック、作業ツリーの変更。"
                "ファイル上で <kbd>Enter</kbd> を押すと差分が開きます。")),
            ("shot", "repo-commits", t(
                "Commits — the graph keeps git's own per-lane colours, so concurrent branches "
                "stay visually distinct. Refs are shown as badges: <b class='green'>(main)</b> "
                "for the current branch, <b class='blue'>[hotfix/timeout]</b> for others. "
                "<kbd>Y</kbd> copies the complete Commit pane with line breaks; lowercase "
                "<kbd>y</kbd> copies only the hash.",
                "Commits — グラフは git 自身のレーン色をそのまま使うため、"
                "並行するブランチが視覚的に区別できます。ref はバッジ表示で、"
                "現在のブランチが <b class='green'>(main)</b>、それ以外が <b class='blue'>[hotfix/timeout]</b> です。"
                "<kbd>Y</kbd> でコミット内容ペイン全文を改行付きでコピーし、小文字の "
                "<kbd>y</kbd> ではハッシュのみをコピーします。")),
            ("shot", "repo-compare", t(
                "Pick any two commits to compare: click the <code>[ ]</code> at the start of a "
                "row, or press <kbd>space</kbd>. The first becomes the base <b class='green'>[B]</b>, "
                "the second the target <b class='yellow'>[T]</b>, and <kbd>Enter</kbd> diffs the "
                "range. Clicking a marked row again clears it.",
                "任意の2コミットを比較できます。行頭の <code>[ ]</code> をクリックするか "
                "<kbd>space</kbd> を押してください。1つ目が基準 <b class='green'>[B]</b>、"
                "2つ目が対象 <b class='yellow'>[T]</b> になり、<kbd>Enter</kbd> でその範囲の差分を開きます。"
                "選択済みの行を再クリックすると解除されます。")),
            ("shot", "repo-branches", t(
                "Branches — local and remote, with the last commit's author, date and subject. "
                "<kbd>Enter</kbd> shows that branch's log.",
                "Branches — ローカルとリモート、最終コミットの作者・日時・件名付き。"
                "<kbd>Enter</kbd> でそのブランチのログを表示します。")),
            ("shot", "repo-tags", t(
                "Tags — same marking as Commits: pick two and compare the range between them.",
                "Tags — Commits と同じ選択方法で、2つ選んでその間の差分を比較できます。")),
            ("shot", "repo-stash", t(
                "Stash — <kbd>Enter</kbd> shows the diff, <kbd>a</kbd> applies, <kbd>d</kbd> "
                "drops after a confirmation.",
                "Stash — <kbd>Enter</kbd> で差分、<kbd>a</kbd> で適用、<kbd>d</kbd> は確認のうえ削除します。")),
            ("shot", "repo-contributors", t(
                "Contributors — commit counts per person, with aliases merged into one identity "
                "using the member list you configure. <kbd>w</kbd> cycles the time span and "
                "<kbd>W</kbd> takes dates. For a table of people by repository, press "
                "<kbd>M</kbd> on Home and then <kbd>x</kbd>.",
                "Contributors — 人ごとのコミット数。設定したメンバー一覧に従って"
                "別名を1人に統合します。<kbd>w</kbd> で集計期間を切り替え、<kbd>W</kbd> で日付を指定できます。"
                "人 × リポジトリの表は、Home の <kbd>M</kbd> に続けて <kbd>x</kbd> で表示します。")),
            ("shot", "repo-worktrees", t(
                "Worktrees — every linked worktree with its branch, HEAD and lock state. "
                "<kbd>Enter</kbd> opens a shell there.",
                "Worktrees — 各ワークツリーのブランチ・HEAD・ロック状態。"
                "<kbd>Enter</kbd> でそのワークツリーでシェルを開きます。")),
        ],
    ),
    (
        "diff",
        t("Reading a diff", "差分を読む"),
        [
            ("p", t(
                "Three panes: the changed files, the hunks in the selected file, and the diff "
                "itself. <kbd>Tab</kbd> moves between them, <kbd>n</kbd> and <kbd>p</kbd> jump "
                "hunk to hunk.",
                "3つのペインで構成されます — 変更ファイル、選択ファイル内のハンク、差分本体。"
                "<kbd>Tab</kbd> でペイン移動、<kbd>n</kbd> / <kbd>p</kbd> でハンク間を移動します。")),
            ("shot", "diff", t(
                "Added lines in green, removed in red, with lightweight syntax colouring on top.",
                "追加行は緑、削除行は赤。その上に軽量なシンタックスカラーが乗ります。")),
            ("shot", "diff-blame", t(
                "<kbd>b</kbd> adds a blame gutter — short hash and author per line. Lines you "
                "have not committed are attributed to <i>Not Committed Yet</i> rather than to "
                "whoever last touched them.",
                "<kbd>b</kbd> で blame 表示を追加します（行ごとの短縮ハッシュと作者）。"
                "未コミットの行は、直前に触った人ではなく <i>Not Committed Yet</i> と表示されます。")),
            ("keys", [
                (t("w", "w"), t("Ignore whitespace changes", "空白のみの差分を無視")),
                (t("f", "f"), t("Show the whole file, not just changed context", "変更周辺だけでなくファイル全体を表示")),
                (t("b", "b"), t("Toggle the blame gutter", "blame 表示の切り替え")),
                (t("[ / ]", "[ / ]"), t("Previous / next changed file", "前 / 次の変更ファイル")),
                (t("n / p", "n / p"), t("Next / previous hunk", "次 / 前のハンク")),
            ]),
            ("note", t(
                "Prefer your own diff tool? Set an external command in Settings with <kbd>c</kbd>. "
                "It may contain <code>{path}</code>, <code>{range}</code>, <code>{base}</code>, "
                "<code>{target}</code> and <code>{file}</code>. Programs are resolved from PATH "
                "or given as an absolute path — a relative path is rejected, since the child runs "
                "with the displayed repository as its working directory and that repository may "
                "not be yours.",
                "使い慣れた diff ツールを使いたい場合は、設定画面で <kbd>c</kbd> から外部コマンドを指定できます。"
                "<code>{path}</code> <code>{range}</code> <code>{base}</code> <code>{target}</code> "
                "<code>{file}</code> のプレースホルダが使えます。プログラムは PATH から解決するか"
                "絶対パスで指定してください。相対パスは拒否されます — 子プロセスは表示中のリポジトリを"
                "作業ディレクトリとして動くため、そのリポジトリが自分のものとは限らないからです。")),
        ],
    ),
    (
        "cross-repo",
        t("Across every repository", "リポジトリ横断"),
        [
            ("shot", "commit-search", t(
                "<kbd>S</kbd> searches commit messages in every registered repository at once — "
                "a case-insensitive substring, not a regex. <kbd>Enter</kbd> jumps straight into "
                "the matching commit's diff. A repository the search could not reach is reported "
                "as failed rather than silently counted as having no matches.",
                "<kbd>S</kbd> で登録済み全リポジトリのコミットメッセージを一括検索します"
                "（正規表現ではなく大文字小文字を無視した部分一致）。<kbd>Enter</kbd> でそのコミットの"
                "差分に直接移動します。検索できなかったリポジトリは、"
                "「一致なし」と混同されないよう失敗として報告されます。")),
            ("p", t(
                "The same one-line prompt takes filters: <code>author:</code>, <code>path:</code>, "
                "<code>since:</code> and <code>until:</code>. Every other word is still message "
                "text, so <code>fix: auth</code> and <code>fix(auth):</code> keep working; quote a "
                "value that contains spaces, as in <code>author:&quot;Jane Doe&quot;</code>, and quote "
                "the whole token to search for <code>&quot;path:&quot;</code> literally. "
                "<code>author:</code> is "
                "widened through <code>members.json</code>, so a canonical name also finds that "
                "person's aliases. Results are capped at 50 commits per repository and 300 "
                "overall; when a cap is reached the heading names it and how many repositories "
                "hit it, so a trimmed result cannot pass for a complete one.",
                "同じ1行のプロンプトでフィルタを指定できます — <code>author:</code>・"
                "<code>path:</code>・<code>since:</code>・<code>until:</code>。それ以外の語は"
                "これまでどおりメッセージ本文なので、<code>fix: auth</code> や "
                "<code>fix(auth):</code> もそのまま検索できます。空白を含む値は "
                "<code>author:&quot;Jane Doe&quot;</code> のように引用符で囲み、トークン全体を囲めば "
                "<code>&quot;path:&quot;</code> という文字列自体を検索します。<code>author:</code> は "
                "<code>members.json</code> で統合した別名にも広がるため、正式名でその人の別名の"
                "コミットも見つかります。件数は1リポジトリ50件・全体300件が上限で、"
                "達した場合はどちらの上限か、何リポジトリが該当したかを見出しに表示します。"
                "打ち切られた結果が完全な結果に見えることはありません。")),
            ("shot", "global-members", t(
                "<kbd>M</kbd> aggregates contributors across all repositories, merging aliases "
                "into one person. <kbd>Enter</kbd> jumps into the repository under the cursor.",
                "<kbd>M</kbd> で全リポジトリの貢献者を集計し、別名を1人に統合します。"
                "<kbd>Enter</kbd> でカーソル位置のリポジトリに移動します。")),
        ],
    ),
    (
        "worktree-workspace",
        t("Worktrees across repositories", "リポジトリを横断するWorktree"),
        [("shot", "workspace", t("Local worktrees with personal notes and favorites.", "ローカルWorktreeと本人の用途メモ・お気に入り。")),
         ("p", t(
            "Press <kbd>W</kbd> on Home for a local worktree workspace. Each path appears once, "
            "even when both a parent and its linked worktree are registered. The table shows the first "
            "registered parent, branch, dirty count, HEAD commit date and directory name; the selected row’s full path appears below. SSH entries are skipped and counted.",
            "Homeの <kbd>W</kbd> でローカルWorktreeを横断表示します。親リポジトリとそのWorktreeを両方登録しても"
            "同じパスは1行です。最初に登録された親、ブランチ、未コミット数、HEADのコミット日時、ディレクトリ名を表示し、選択行のフルパスは詳細欄で確認できます。"
            "SSHは対象外として件数を示します。")),
         ("p", t(
            "Use <kbd>/</kbd> to search paths, branches and purpose notes. <kbd>m</kbd> edits your note; "
            "<kbd>*</kbd> toggles a favorite and <kbd>f</kbd> filters favorites. Notes and favorites are "
            "stored in preferences by canonical local path. <kbd>Enter</kbd> or <kbd>O</kbd> opens the tool menu; "
            "<kbd>t</kbd> starts a shell in that worktree. <kbd>r</kbd> refreshes in the background while "
            "navigation remains available. Rows may show previous values until refreshed. A row whose own directory could not be inspected reads <code>unknown</code> and is counted in the header's <code>unknown</code> total rather than absorbed into a healthy count; <kbd>[</kbd>/<kbd>]</kbd> steps through the repositories whose worktree list could not be read and then those individual rows, each with its reason, even when a healthy row is selected. Errors stay distinct "
            "from a clean worktree. These are Git states and personal notes, not AI agent activity.",
            "<kbd>/</kbd> でパス・ブランチ・用途メモを検索し、<kbd>m</kbd> でメモを編集します。"
            "<kbd>*</kbd> でお気に入りを切り替え、<kbd>f</kbd> で絞り込みます。メモとお気に入りは正規化した"
            "ローカルパスをキーに設定へ保存します。<kbd>Enter</kbd> または <kbd>O</kbd> でツールメニュー、"
            "<kbd>t</kbd> でそのWorktreeのシェルを開けます。<kbd>r</kbd> のバックグラウンド再取得中も操作できます。"
            "取得中は前回値が残る場合があります。ディレクトリを参照できなかった行は <code>unknown</code> と表示し、正常な件数に混ぜずヘッダーの <code>unknown</code> に数えます。正常な行を選択中も <kbd>[</kbd>/<kbd>]</kbd> で、一覧を取得できなかったリポジトリと、それらの行の理由を順に確認でき、クリーンなWorktreeと区別します。表示するのはGit状態と本人のメモであり、"
            "AIエージェントの活動状況ではありません。"))],
    ),
    (
        "work-tools",
        t("Open your work tools", "普段の作業ツールで開く"),
        [("shot", "open-tools", t("Choose a local work tool; unavailable commands are marked.", "ローカルの作業ツールを選択。未導入コマンドも明示します。")),
         ("p", t(
            "Press <kbd>O</kbd> on Home, Repo or Diff. Choose <kbd>t</kbd> for a shell, "
            "<kbd>e</kbd> for the editor, <kbd>d</kbd> for the diff tool, <kbd>l</kbd> for lazygit, or <kbd>g</kbd> for GitUI. "
            "Unavailable commands are marked; install clients on PATH. SSH repositories do not support local tool launch.",
            "Home・詳細・diffで <kbd>O</kbd> を押し、<kbd>t</kbd>（シェル）、<kbd>e</kbd>（エディタ）、"
            "<kbd>d</kbd>（差分ツール）、<kbd>l</kbd>（lazygit）、<kbd>g</kbd>（GitUI）を選びます。未導入ツールは明示されるのでPATH上に導入してください。"
            "SSHリポジトリのローカルツール起動は非対応です。")),
         ("p", t(
            "Configure the editor with <kbd>c</kbd> in that menu. Quoted arguments and <code>{path}</code> "
            "are supported; without that placeholder the repository path is appended as one argument. "
            "Known editors are also given the file and line on screen, and <kbd>e</kbd> in Repo and Diff opens them without the menu. "
            "Vim, Neovim, Helix, nano and similar are always waited for; use <kbd>w</kbd> for other terminal editors. GUI launch does not wait by default. "
            "After a terminal tool exits the dashboard restores input and reloads the selected repository. "
            "GUI edits are picked up when the terminal regains focus, if it reports focus; otherwise use <kbd>r</kbd>. Commands must be absolute paths or names on PATH.",
            "メニューの <kbd>c</kbd> でエディタを設定できます。引数の引用符と <code>{path}</code> に対応し、"
            "プレースホルダがなければリポジトリパスを1引数として追加します。"
            "主要なエディタには表示中のファイルと行も渡します。詳細とDiffではメニューを開かず <kbd>e</kbd> でも開けます。"
            "Vim・Neovim・Helix・nanoなどは常に終了を待ちます。他の端末内エディタは <kbd>w</kbd> で終了待機をオンにします。"
            "GUIは既定で待機しません。端末内ツール終了後は表示・入力を復帰し、選択リポジトリを再取得します。"
            "GUIで編集した内容は、端末に戻ったときに再取得します。フォーカスを通知しない端末では <kbd>r</kbd> を押してください。コマンドは絶対パスかPATH上の名前を指定します。")),
         ("p", t(
            "A command may refer to more than the repository root. <code>{path}</code> is the "
            "repository or worktree, <code>{file}</code> the absolute path of the file on screen, "
            "<code>{line}</code> the line the diff is showing, and <code>{branch}</code> and "
            "<code>{hash}</code> what you are looking at — so <code>code --goto "
            "&quot;{file}:{line}&quot;</code> reopens the line you were reading. A placeholder "
            "with no value in the current view cancels the launch and names the missing one "
            "rather than substituting an empty string: a dropped argument shifts the next one "
            "into its place, and an empty one makes the tool open the wrong thing quietly. "
            "Substituted values come from a repository you merely registered, so a control "
            "character or a value that would start an argument with <code>-</code> is refused, "
            "and a placeholder can never become the program name.",
            "コマンドはリポジトリルート以外も参照できます。<code>{path}</code> はリポジトリまたは "
            "Worktree、<code>{file}</code> は表示中ファイルの絶対パス、<code>{line}</code> は"
            "差分が表示している行、<code>{branch}</code> と <code>{hash}</code> は今見ている"
            "対象です。<code>code --goto &quot;{file}:{line}&quot;</code> と書けば読んでいた行が"
            "そのまま開きます。その画面で値のないプレースホルダがある場合は、空文字に置換せず、"
            "どれが欠けているかを示して起動を中止します。引数が1つ消えると後ろの引数がその位置に"
            "ずれ込み、空文字ではツールが黙って別のものを開いてしまうためです。置換する値は"
            "登録しただけのリポジトリ由来のテキストなので、制御文字を含む値や引数を "
            "<code>-</code> で始めてしまう値は拒否し、プレースホルダが実行ファイル名になることも"
            "ありません。")),
         ("p", t(
            "<kbd>x</kbd> — in this menu or in Settings — keeps up to six commands of your own "
            "beside the built-in four, each with a label, a command line and its own wait flag; "
            "they appear as <kbd>1</kbd> – <kbd>6</kbd>. <kbd>y</kbd> copies the identifier for "
            "whatever is selected — a commit hash, a branch, a tag, a stash ref, a contributor's "
            "email, a file path — so it does not have to be retyped into the shell you just "
            "jumped to. <kbd>Y</kbd> opens a copy menu on every screen: the screen as shown, a "
            "whole pane, the current hunk, the selected line, or a single value. macOS writes the "
            "clipboard with <code>pbcopy</code>. Elsewhere, and over SSH, an OSC 52 sequence is "
            "sent, which many terminals ignore by default (tmux needs "
            "<code>set-clipboard on</code>), so the confirmation then says only that it was sent.",
            "<kbd>x</kbd>（このメニューまたは設定画面）で、既定の4つに加えて独自コマンドを6件まで"
            "登録できます。それぞれ名前・コマンド行・終了待機の設定を持ち、<kbd>1</kbd> – "
            "<kbd>6</kbd> として並びます。<kbd>y</kbd> は選択中の対象の識別子 — コミットハッシュ、"
            "ブランチ名、タグ名、stash の参照名、作者のメールアドレス、ファイルパス — を"
            "コピーするので、移動先のシェルで打ち直す必要がありません。<kbd>Y</kbd> はどの画面でも"
            "コピーメニューを開き、表示中の画面、ペイン全体、今の hunk、選択中の1行、個別の値から"
            "選べます。macOS では <code>pbcopy</code> でクリップボードへ書き込みます。それ以外と "
            "SSH 接続先では OSC 52 シーケンスを送ります。既定で無視する端末も多いため（tmux では "
            "<code>set-clipboard on</code> が必要）、このときは「送信した」ことのみを伝えます。"))],
    ),
    (
        "command-line",
        t("From a script or a prompt", "スクリプト・プロンプトから使う"),
        [
            ("p", t(
                "<code>git-dashboard-tui PATH</code> starts focused on that repository. It is "
                "shown next to your registered ones, selected, and labelled "
                "<code>(not registered)</code> — nothing is written to <code>config.json</code>, "
                "so running it in a scratch clone does not quietly grow your configuration, and "
                "the cross-repository views still see everything you track. A path that is "
                "already registered selects the existing row instead of adding a second one, and "
                "a path that is not a repository fails before the terminal is touched.",
                "<code>git-dashboard-tui PATH</code> は、そのリポジトリを選択した状態で起動します。"
                "登録済みリポジトリの隣に <code>(未登録)</code> として表示・選択し、"
                "<code>config.json</code> には書き込みません。使い捨てのクローンで実行しても設定が"
                "勝手に増えず、横断機能は従来どおり登録済みの全リポジトリを対象にします。"
                "すでに登録済みのパスは行を重複させず既存の行を選択し、リポジトリでないパスは"
                "端末を初期化する前にエラーになります。")),
            ("code", t(
                "git-dashboard-tui .                    # open the dashboard on this repository\n"
                "git-dashboard-tui --json | jq .        # every registered repository\n"
                "git-dashboard-tui . --json | jq .repositories[0].conflicts",
                "git-dashboard-tui .                    # このリポジトリでダッシュボードを開く\n"
                "git-dashboard-tui --json | jq .        # 登録済みの全リポジトリ\n"
                "git-dashboard-tui . --json | jq .repositories[0].conflicts")),
            ("p", t(
                "<code>--json</code> prints a status snapshot and exits. It initialises no "
                "terminal, so it can be piped, and it makes <b>no network calls</b>: a status "
                "line shelling out every few seconds must not hammer the GitHub API. CI and "
                "pull-request fields therefore come from the cache the dashboard already wrote, "
                "and say when they are absent or stale instead of emitting a plausible zero. "
                "Local git state is read fresh, with the same commands the dashboard uses.",
                "<code>--json</code> は状態のスナップショットを出力して終了します。端末を"
                "初期化しないためパイプに流せ、<b>ネットワークアクセスを一切行いません</b>。"
                "数秒ごとにステータスラインから呼ばれる用途で GitHub API を叩き続けるわけには"
                "いかないためです。そのため CI と PR の項目はダッシュボードが書き込んだ"
                "キャッシュから読み、値がない場合や古い場合はそれらしいゼロを返さずその旨を"
                "示します。ローカルのGit状態はダッシュボードと同じコマンドでその場で取得します。")),
            ("note", t(
                "The document is an object carrying <code>schema</code> "
                "(<code>git-dashboard-tui.status-snapshot</code>) and "
                "<code>schema_version</code>, so it can gain fields without breaking a consumer; "
                "the version is bumped only for a breaking change. A repository that could not "
                "be read is reported with <code>ok: false</code> and a reason, not as zeros, and "
                "<code>ahead</code>/<code>behind</code> are <code>null</code> rather than "
                "<code>0</code> when there is no upstream. Exit status is <code>2</code> for a "
                "command line that could not be parsed and <code>1</code> when the configuration "
                "or the requested path could not be read. Every field is listed in the "
                "<a href=\"https://github.com/orapli/git-dashboard-tui/blob/main/docs/reference.md\">reference</a>.",
                "出力は <code>schema</code>（<code>git-dashboard-tui.status-snapshot</code>）と "
                "<code>schema_version</code> を持つオブジェクトで、利用側を壊さずに項目を追加"
                "できます。バージョンを上げるのは互換性を壊す変更のときだけです。読み取れなかった"
                "リポジトリはゼロではなく <code>ok: false</code> と理由で報告し、upstream が"
                "ない場合の <code>ahead</code>/<code>behind</code> は <code>0</code> ではなく "
                "<code>null</code> です。終了コードは、解釈できないコマンドラインが "
                "<code>2</code>、設定または指定パスを読めなかった場合が <code>1</code> です。"
                "項目の一覧は"
                "<a href=\"https://github.com/orapli/git-dashboard-tui/blob/main/docs/reference.ja.md\">リファレンス</a>"
                "にあります。")),
        ],
    ),
    (
        "settings",
        t("Settings and files", "設定とファイル"),
        [
            ("shot", "settings", t(
                "<kbd>s</kbd> from the dashboard. Language, theme, external diff command, and "
                "the Home auto-refresh interval.",
                "ダッシュボードで <kbd>s</kbd>。表示言語、テーマ、外部 diff コマンド、"
                "Home の自動更新間隔を設定できます。")),
            ("p", t(
                "Configuration lives in the OS config directory — "
                "<code>~/Library/Application Support/com.git-dashboard.git-dashboard/</code> on "
                "macOS, <code>~/.config/git-dashboard/</code> on Linux, "
                "<code>%APPDATA%\\git-dashboard\\git-dashboard\\config\\</code> on Windows.",
                "設定は OS の設定ディレクトリに保存されます — macOS は "
                "<code>~/Library/Application Support/com.git-dashboard.git-dashboard/</code>、"
                "Linux は <code>~/.config/git-dashboard/</code>、Windows は "
                "<code>%APPDATA%\\git-dashboard\\git-dashboard\\config\\</code>。")),
            ("cols", [
                ("config.json", t("Registered repositories: name, path, group.",
                                  "登録済みリポジトリ（名前・パス・グループ）。")),
                ("members.json", t("Team members and the commit-author aliases merged into them.",
                                   "チームメンバーと、そこへ統合するコミット作者の別名。")),
                ("prefs.json", t("Language, theme, sidebar, diff toggles, recent comparisons, sort order, refresh interval, external diff command, editor command/wait, user-defined work-tool commands, onboarding dismissal, and worktree notes/favorites.",
                                 "表示言語・テーマ・サイドバー・差分トグル・最近の比較・並び順・更新間隔・外部diffコマンド・エディタと終了待機・独自の作業ツールコマンド・初回案内の表示済み状態・Worktreeメモとお気に入り。")),
                ("tech_rules.json", t("Rules for detecting language and framework versions.",
                                      "言語・フレームワークのバージョン検出ルール。")),
                ("cache/", t("Cached dashboard rows and repository snapshots. Safe to delete; "
                             "rebuilt on the next refresh.",
                             "ダッシュボード行とリポジトリ解析結果のキャッシュ。"
                             "削除しても次回更新時に再生成されます。")),
            ]),
            ("note", t(
                "Auto-refresh is off by default. Local reload does not fetch remote Git refs. "
                "GitHub information is cached for five minutes; the next reload after expiry triggers the request. "
                "Retries are tiered by cause — one minute after a plain failure, three after a timeout, and the full five when <code>gh</code> is missing or unauthenticated, since a minute cannot fix either. A single <code>gh</code> call is given ten seconds. "
                "Home shows the selected repository's local read time, the age of the remote data, the branch its CI answer is about, "
                "authentication/fetch state and stale cache. Press <kbd>C</kbd> to open its CI run. "
                "PR counts of 100 or more are shown as <code>100+</code>.",
                "自動更新は既定でオフです。ローカルの再読み込みではリモートのGit参照をfetchしません。"
                "GitHub情報は5分間キャッシュし、経過後の再読込で再取得します。"
                "再試行の間隔は原因によって変わります — 通常の失敗は1分、タイムアウトは3分、<code>gh</code> の未導入・未認証は5分です（1分では解消しないため）。<code>gh</code> 1回あたりの上限は10秒です。"
                "Homeにはローカル読取時刻、リモート情報の古さ、CI結果が対象とするブランチ、未認証・取得失敗・"
                "古いキャッシュを表示します。<kbd>C</kbd> でCI実行ページを開けます。"
                "PRを100件取得した場合は <code>100+</code> と表示します。")),
        ],
    ),
    (
        "trust",
        t("What it does with a repository you do not trust", "信頼できないリポジトリの扱い"),
        [
            ("p", t(
                "Registering a repository means running git inside it, and git reads that "
                "repository's own configuration. Several config keys are enough to execute "
                "arbitrary commands, so every invocation neutralises them: "
                "<code>core.fsmonitor</code>, <code>core.sshCommand</code>, "
                "<code>uploadpack.packObjectsHook</code> and <code>protocol.ext.allow</code>, "
                "plus <code>--no-ext-diff --no-textconv</code> so <code>diff.external</code> and "
                "textconv drivers cannot fire. Git's own <code>safe.directory</code> does not "
                "cover this.",
                "リポジトリを登録するとその中で git を実行することになり、"
                "git はそのリポジトリ自身の設定を読みます。"
                "いくつかの設定キーは任意コマンドの実行に十分なため、毎回の実行時に無効化しています — "
                "<code>core.fsmonitor</code>、<code>core.sshCommand</code>、"
                "<code>uploadpack.packObjectsHook</code>、<code>protocol.ext.allow</code>。"
                "加えて <code>--no-ext-diff --no-textconv</code> を渡し、"
                "<code>diff.external</code> や textconv ドライバが起動しないようにしています。"
                "git の <code>safe.directory</code> はこの範囲をカバーしません。")),
            ("p", t(
                "Repository <i>content</i> is untrusted in the same way. File text, commit "
                "messages, branch names and author names all reach the screen, and a terminal "
                "executes what it is sent — so escape sequences are removed from everything git "
                "returns, at the single point where its output becomes a string. Tabs are "
                "expanded where content is displayed, so a tab-indented file cannot push text "
                "out of its pane.",
                "リポジトリの<i>内容</i>も同様に信頼していません。"
                "ファイル本文・コミットメッセージ・ブランチ名・作者名はいずれも画面に届き、"
                "端末は送られたものを実行します。そのため git の出力が文字列になる唯一の地点で"
                "エスケープシーケンスを除去しています。"
                "またファイル内容を表示する箇所ではタブを展開しており、"
                "タブでインデントされたファイルがペインの外へ文字を押し出すことはありません。")),
            ("p", t(
                "An <code>ssh://</code> locator whose host begins with <code>-</code> would be "
                "passed to <code>ssh</code> as an option, so hosts are validated against an "
                "allowlist. When several git commands share one SSH connection, the delimiter "
                "between their outputs is an unpredictable per-call nonce — a fixed one could be "
                "forged by a commit author named after it.",
                "<code>-</code> で始まるホストを持つ <code>ssh://</code> は "
                "<code>ssh</code> にオプションとして渡ってしまうため、ホストを許可リストで検証しています。"
                "複数の git コマンドが1本の SSH 接続を共有する際、出力を区切る文字列は"
                "呼び出しごとの予測不能な nonce です — 固定文字列だと、"
                "それを名前にしたコミット作者に偽装される恐れがあるためです。")),
        ],
    ),
    (
        "help",
        t("Everything else", "その他"),
        [
            ("shot", "help", t(
                "<kbd>?</kbd> from any screen lists every binding, scrollable with "
                "<kbd>j</kbd>/<kbd>k</kbd> or the wheel. The footer shows the bindings for the "
                "current screen, wrapping to a second row when they do not fit one.",
                "どの画面でも <kbd>?</kbd> で全キー操作の一覧が出ます。"
                "<kbd>j</kbd>/<kbd>k</kbd> やホイールでスクロールできます。"
                "フッターには現在の画面のキー操作が表示され、1行に収まらない場合は2行に折り返します。")),
            ("p", t(
                "The list is not flat: it leads with the keys for the screen you pressed "
                "<kbd>?</kbd> on, then the keys that work everywhere, then the remaining screens "
                "under a divider — including the worktree view, commit search, the repository "
                "finder, the branch log and the tools menu. The title names the screen the help "
                "is about, and everything is still reachable by scrolling.",
                "一覧はフラットではありません。<kbd>?</kbd> を押した画面のキーを先頭に置き、"
                "続いて全画面共通のキー、その下に区切りを挟んでほかの画面 — Worktree一覧、"
                "コミット検索、リポジトリ検出、ブランチログ、ツールメニューを含みます — が並びます。"
                "タイトルにはどの画面のヘルプかを表示し、すべてスクロールで到達できます。")),
            ("keys", [
                (t("q / Ctrl+C", "q / Ctrl+C"), t("Quit", "終了")),
                (t("Esc / h", "Esc / h"), t("Back one screen", "1つ前の画面に戻る")),
                (t("Y", "Y"), t(
                    "Copy menu: the screen, a whole pane, the selected line, a hash or a path",
                    "コピーメニュー（画面、ペイン全体、選択行、ハッシュ、パス）")),
                (t("v", "v"), t(
                    "Show one pane without borders and release the mouse for drag-selection; "
                    "copy with Cmd+C or Ctrl+Shift+C, then press v/Esc to resume",
                    "ペインを枠なしで表示してマウスを解放し、ドラッグ選択。Cmd+Cまたは"
                    "Ctrl+Shift+Cでコピーし、v/Escで通常操作へ戻る")),
                (t("g / G", "g / G"), t("First / last item", "先頭 / 末尾へ")),
                (t("t / T", "t / T"), t("Open a shell in the repository directory", "リポジトリのディレクトリでシェルを開く")),
            ]),
        ],
    ),
]


# --- rendering -------------------------------------------------------------
SECTIONS[3:3] = task_sections(t)

STRINGS = {
    "title": t("git-dashboard-tui: user manual", "git-dashboard-tui: 利用マニュアル"),
    "tagline": t(
        "Find your next task across repositories, from one terminal.",
        "散らばったリポジトリから、次の作業が見つかる。"),
    "desc": t(
        "Install, run and drive git-dashboard-tui: the dashboard, the repository tabs, "
        "the diff viewer, cross-repository search, settings and keybindings.",
        "git-dashboard-tui の導入と操作 — ダッシュボード、リポジトリ各タブ、差分ビューア、"
        "横断検索、設定、キー操作の解説。"),
    "heading": t("User manual", "利用マニュアル"),
    "contents": t("Contents", "目次"),
    "key": t("Key", "キー"),
    "action": t("Action", "動作"),
    "item": t("Item", "項目"),
    "meaning": t("Meaning", "意味"),
}


def plain(markup: str) -> str:
    return html.unescape(re.sub(r"<[^>]+>", "", markup))


def render(lang: int) -> str:
    L = lang
    esc = html.escape
    out = head(L, STRINGS["title"][L], STRINGS["desc"][L], MANUAL_FILES, "manual.css")
    out += ['<div class="field">', *header(L, MANUAL_FILES), '<div class="title wrap">',
            f'<h1>{esc(STRINGS["heading"][L])}</h1>',
            f'<p class="lead">{STRINGS["tagline"][L]}</p>', "</div>", "</div>",
            '<div class="body wrap">',
            f'<nav class="toc"><strong>{esc(STRINGS["contents"][L])}</strong><ol>']
    for sid, title, _ in SECTIONS:
        out.append(f'<li><a href="#{sid}">{esc(title[L])}</a></li>')
    out += ["</ol></nav>", '<main id="main">']

    suffix = "" if L == EN else ".ja"
    for sid, title, blocks in SECTIONS:
        out.append(f'<section id="{sid}">')
        out.append(f'<h2>{esc(title[L])}<a href="#{sid}" aria-label="link">#</a></h2>')
        for block in blocks:
            kind = block[0]
            if kind == "p":
                out.append(f"<p>{block[1][L]}</p>")
            elif kind == "code":
                out.append(f"<pre><code>{esc(block[1][L])}</code></pre>")
            elif kind == "note":
                out.append(f'<div class="aside">{block[1][L]}</div>')
            elif kind == "warn":
                out.append(f'<div class="aside warn">{block[1][L]}</div>')
            elif kind == "shot":
                stem, cap = block[1], block[2]
                out.append(
                    f'<figure><img src="img/{stem}{suffix}.svg" loading="lazy" '
                    f'alt="{esc(plain(cap[L])[:120])}">'
                    f"<figcaption>{cap[L]}</figcaption></figure>"
                )
            elif kind in ("keys", "cols"):
                h1 = STRINGS["key" if kind == "keys" else "item"][L]
                h2 = STRINGS["action" if kind == "keys" else "meaning"][L]
                out.append(f'<div class="table-scroll"><table><thead><tr><th>{esc(h1)}</th>'
                           f"<th>{esc(h2)}</th></tr></thead><tbody>")
                for name, desc in block[1]:
                    label = name[L] if isinstance(name, tuple) else name
                    tag = "kbd" if kind == "keys" else "span"
                    cell_class = "k" if kind == "keys" else "term"
                    out.append(f'<tr><td class="{cell_class}"><{tag}>{esc(label)}</{tag}></td>'
                               f"<td>{desc[L]}</td></tr>")
                out.append("</tbody></table></div>")
        out.append("</section>")

    out += ["</main>", "</div>", *footer(L)]
    return "\n".join(out)


def pages() -> dict[str, str]:
    """Every generated page, by file name."""
    return {files[lang]: page(lang) for files, page in ((MANUAL_FILES, render), (INDEX_FILES, render_index))
            for lang in (EN, JA)}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default="docs")
    args = ap.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    for name, text in pages().items():
        path = out / name
        path.write_text(text, encoding="utf-8")
        print(f"  {path}  ({len(path.read_text(encoding='utf-8')) // 1024} KB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
