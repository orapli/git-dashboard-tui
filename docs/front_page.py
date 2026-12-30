"""Front page of the site, and the header and footer it shares with the manual.

Both languages sit next to each other, as in gen_manual.py, which writes the files.
"""

from __future__ import annotations

import html

EN, JA = 0, 1
VERSION = "v0.7.0"  # the published release that the site describes
SITE = "https://orapli.github.io/git-dashboard-tui/"
REPO = "https://github.com/orapli/git-dashboard-tui"
INSTALL = ("curl -fsSL https://raw.githubusercontent.com/orapli/"
           "git-dashboard-tui/main/install.sh | sh")
INDEX_FILES = ("index.html", "index.ja.html")
MANUAL_FILES = ("manual.html", "manual.ja.html")

T = {
    "title": ("git-dashboard-tui: find your next task across repositories",
              "git-dashboard-tui: 散らばったリポジトリから、次の作業が見つかる"),
    "h1": ("Find your next task across repositories",
           "散らばったリポジトリから、次の作業が見つかる"),
    "lead": ("Uncommitted changes, unfinished merges, sync differences and failing CI from all "
             "your checkouts, in one terminal. Open the diff, or the tool you already use.",
             "未コミットの変更、途中のマージ、同期の差、CIの失敗を、ひとつのターミナルで一覧。"
             "そこから差分も、いつものツールも開けます。"),
    "manual": ("Manual", "マニュアル"),
    "keys": ("Keys", "キー一覧"),
    "read_manual": ("Read the manual", "マニュアルを読む"),
    "skip": ("Skip to main content", "本文へ移動"),
    "hero_alt": ("The dashboard: five repositories with their branch, sync state and uncommitted "
                 "changes. One was left in the middle of a merge with a conflict",
                 "ダッシュボード画面。5つのリポジトリのブランチ、同期状態、未コミットの変更が並び、"
                 "1つはコンフリクトのあるマージの途中"),
    "changelog": ("Changelog", "変更履歴"),
    "foot": (f"MIT license. No telemetry. This site describes {VERSION}; "
             "screenshots are captured from the running program.",
             f"MITライセンス。利用状況の送信はありません。このサイトは{VERSION}の説明です。"
             "画面は実行中のプログラムから取得しています。"),
}


def head(lang: int, title: str, desc: str, files: tuple[str, str], css: str) -> list[str]:
    esc = html.escape
    url = [SITE + ("" if name == "index.html" else name) for name in files]
    return [
        "<!doctype html>", f'<html lang="{("en", "ja")[lang]}">', "<head>",
        '<meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        f"<title>{esc(title)}</title>",
        f'<meta name="description" content="{esc(desc)}">',
        f'<link rel="canonical" href="{url[lang]}">',
        f'<link rel="alternate" hreflang="en" href="{url[EN]}">',
        f'<link rel="alternate" hreflang="ja" href="{url[JA]}">',
        '<meta property="og:type" content="website">',
        f'<meta property="og:url" content="{url[lang]}">',
        f'<meta property="og:title" content="{esc(title)}">',
        f'<meta property="og:description" content="{esc(desc)}">',
        # link previews do not draw SVG, so this one is a PNG (gen_readme.py)
        f'<meta property="og:image" content="{SITE}img/social.png">',
        '<meta property="og:image:width" content="1200">',
        '<meta property="og:image:height" content="630">',
        '<meta name="twitter:card" content="summary_large_image">',
        '<link rel="icon" href="icon.svg">',
        '<link rel="stylesheet" href="site.css">',
        f'<link rel="stylesheet" href="{css}">',
        '<script src="site.js"></script>',
        "</head>", "<body>",
        f'<a class="skip" href="#main">{T["skip"][lang]}</a>',
    ]


def header(lang: int, files: tuple[str, str]) -> list[str]:
    here = ' aria-current="page"' if files == MANUAL_FILES else ""
    reference = ("reference.md", "reference.ja.md")[lang]
    other = 1 - lang
    return [
        '<header class="site wrap">',
        f'<a class="brand" href="{INDEX_FILES[lang]}"><img src="icon.svg" width="28" height="28" '
        'alt="" role="presentation">git-dashboard-tui</a>',
        '<nav class="links">',
        f'<a href="{MANUAL_FILES[lang]}"{here}>{T["manual"][lang]}</a>',
        f'<a href="{REPO}/blob/main/docs/{reference}">{T["keys"][lang]}</a>',
        f'<a href="{REPO}">GitHub</a>',
        "</nav>",
        f'<a href="{files[other]}" hreflang="{("en", "ja")[other]}" lang="{("en", "ja")[other]}">'
        f'{("English", "日本語")[other]}</a>',
        '<button id="theme" type="button"></button>',
        "</header>",
    ]


def footer(lang: int) -> list[str]:
    return [
        '<footer class="site-foot"><div class="wrap">',
        f'<p>{T["foot"][lang]}</p>',
        f'<a href="{REPO}">GitHub</a>',
        f'<a href="{REPO}/releases">Releases</a>',
        f'<a href="{REPO}/blob/main/CHANGELOG.md">{T["changelog"][lang]}</a>',
        "</div></footer>", "</body></html>", "",
    ]


# The body of the front page. {manual} and {ja} are filled in by render_index.
BODY = (
    """<section class="band"><div class="wrap">
<h2>From the list to the change in a few keys</h2>
<p>Import a folder of repositories, narrow the list to what needs you, read the diff, and drop into a shell in the right place.</p>
<div class="tour"><img src="img/quick-tour{ja}.svg" width="1018" height="{tour_h}" loading="lazy" alt="Four steps in the terminal: import a folder, filter to what needs attention, open the diff, work in a shell"></div>
</div></section>

<section class="band wash split"><div class="wrap">
<div>
<h2>See only what needs a response</h2>
<p>Press <kbd>n</kbd>. What stays is a conflict, an unfinished merge or rebase, failing CI on your branch, a review someone asked you for, or a repository that can’t be read. The reason is written below the list.</p>
<p>Uncommitted work and being behind are normal, so they don’t count.</p>
<p><a href="{manual}#freshness">What counts as attention</a></p>
</div>
<div class="crop"><img src="img/home-attention{ja}.svg" width="1216" height="569" loading="lazy" alt="The list narrowed to one repository, with the reason: one unresolved conflict, merge in progress"></div>
</div></section>

<section class="band"><div class="wrap">
<h2>Keep working in the tools you have</h2>
<div class="ways">
<div><h3>Editor and Git client</h3><p><kbd>O</kbd> opens the repository in your editor, lazygit or GitUI, or runs a command of your own.</p><a href="{manual}#work-tools">Set up your tools</a></div>
<div><h3>Shell</h3><p><kbd>t</kbd> starts a shell in the selected repository. <code>exit</code> brings you back to the same place.</p><a href="{manual}#tasks">Task walkthroughs</a></div>
<div><h3>Worktrees</h3><p><kbd>W</kbd> lists the worktrees of every local repository, with your notes and favorites.</p><a href="{manual}#worktree-workspace">Worktrees across repositories</a></div>
</div>
</div></section>

<section class="band" style="padding-top:0"><div class="wrap">
<h2>Ask all repositories at once</h2>
<dl class="more">
<div><dt>Find a commit</dt><dd><kbd>S</kbd> searches the messages in every repository, by author, path and date too. <a href="{manual}#cross-repo">Commit search</a></dd></div>
<div><dt>Who works where</dt><dd><kbd>M</kbd> counts commits by person and repository, for the period you choose. <a href="{manual}#cross-repo">Contributors</a></dd></div>
<div><dt>Read a change</dt><dd>Diffs by hunk, blame, branch comparison and stashes, without leaving the terminal. <a href="{manual}#diff">Reading a diff</a></dd></div>
<div><dt>Use it in a script</dt><dd><code>git-dashboard-tui --json</code> prints the status of every repository and makes no network calls. <a href="{manual}#command-line">Command line</a></dd></div>
</dl>
</div></section>

<section class="band wash"><div class="wrap">
<h2>Looking never changes a repository</h2>
<dl class="more">
<div><dt>You decide when Git writes</dt><dd>Pull, fetch, stash apply and stash drop run when you press their key. Staging, commits and pushes stay in your own tools.</dd></div>
<div><dt>Safe with code you didn’t write</dt><dd>Repository settings that could run a command are switched off while it reads, and escape sequences are removed before text reaches your terminal. <a href="{manual}#trust">How it works</a></dd></div>
</dl>
</div></section>""",
    """<section class="band"><div class="wrap">
<h2>一覧から変更箇所まで、数回のキー操作で</h2>
<p>フォルダごとリポジトリを登録し、対応が要るものに絞り、差分を読み、その場所でシェルを開くまでの流れです。</p>
<div class="tour"><img src="img/quick-tour{ja}.svg" width="1018" height="{tour_h}" loading="lazy" alt="ターミナルでの4つの手順。フォルダの登録、要対応への絞り込み、差分の表示、シェルでの作業"></div>
</div></section>

<section class="band wash split"><div class="wrap">
<div>
<h2>対応が要るものだけを見る</h2>
<p><kbd>n</kbd> を押すと、コンフリクト、途中のマージやリベース、作業ブランチのCI失敗、自分へのレビュー依頼、読み取れないリポジトリだけが残ります。理由は一覧の下に出ます。</p>
<p>未コミットの変更や遅れは普段の状態なので、ここには含めません。</p>
<p><a href="{manual}#freshness">要対応になる条件</a></p>
</div>
<div class="crop"><img src="img/home-attention{ja}.svg" width="1216" height="569" loading="lazy" alt="1つのリポジトリに絞り込まれた一覧。理由は未解決のコンフリクト1件と、マージの途中"></div>
</div></section>

<section class="band"><div class="wrap">
<h2>作業は、いつものツールで</h2>
<div class="ways">
<div><h3>エディタとGitクライアント</h3><p><kbd>O</kbd> で、エディタ、lazygit、GitUIを開きます。自分で登録したコマンドも実行できます。</p><a href="{manual}#work-tools">ツールを設定する</a></div>
<div><h3>シェル</h3><p><kbd>t</kbd> で、選んだリポジトリのシェルを開きます。<code>exit</code> で元の画面に戻ります。</p><a href="{manual}#tasks">目的別の操作手順</a></div>
<div><h3>Worktree</h3><p><kbd>W</kbd> で、すべてのローカルリポジトリのWorktreeを一覧します。メモとお気に入りも付けられます。</p><a href="{manual}#worktree-workspace">Worktreeの一覧</a></div>
</div>
</div></section>

<section class="band" style="padding-top:0"><div class="wrap">
<h2>全リポジトリをまとめて調べる</h2>
<dl class="more">
<div><dt>コミットを探す</dt><dd><kbd>S</kbd> で全リポジトリのメッセージを検索します。作者、パス、日付でも絞れます。<a href="{manual}#cross-repo">コミット検索</a></dd></div>
<div><dt>誰がどこで作業しているか</dt><dd><kbd>M</kbd> で、選んだ期間のコミット数を人とリポジトリごとに数えます。<a href="{manual}#cross-repo">メンバー分析</a></dd></div>
<div><dt>変更を読む</dt><dd>hunk単位の差分、blame、ブランチの比較、stashを、ターミナルの中で確認できます。<a href="{manual}#diff">差分を読む</a></dd></div>
<div><dt>スクリプトで使う</dt><dd><code>git-dashboard-tui --json</code> で全リポジトリの状態を出力します。ネットワークには接続しません。<a href="{manual}#command-line">コマンドライン</a></dd></div>
</dl>
</div></section>

<section class="band wash"><div class="wrap">
<h2>見るだけでは、リポジトリは変わらない</h2>
<dl class="more">
<div><dt>書き込みは、キーを押したときだけ</dt><dd>pull、fetch、stashの適用と削除は、そのキーを押したときに実行します。ステージング、コミット、pushは普段のツールで行います。</dd></div>
<div><dt>他人のコードでも安心して開ける</dt><dd>読み取り中は、コマンドの実行につながるリポジトリ側の設定を無効にします。表示する文字からはエスケープシーケンスを取り除きます。<a href="{manual}#trust">仕組み</a></dd></div>
</dl>
</div></section>""",
)

END = (
    ("See your own repositories",
     'Linux and macOS. The installer checks the SHA-256 and never uses sudo. '
     '<a href="{manual}#install">Windows and other ways to install</a>'),
    ("自分のリポジトリで試す",
     'LinuxとmacOSに対応。インストーラはSHA-256を照合し、sudoを使いません。'
     '<a href="{manual}#install">Windowsなど、ほかの導入方法</a>'),
)


def start(lang: int) -> str:
    return (f'<div class="start"><div class="command"><code>{html.escape(INSTALL)}</code></div>'
            f'<a class="button" href="{MANUAL_FILES[lang]}#first-run">{T["read_manual"][lang]}</a></div>')


def render_index(lang: int) -> str:
    fill = lambda text: (text.replace("{manual}", MANUAL_FILES[lang])
                         .replace("{ja}", ("", ".ja")[lang]).replace("{tour_h}", "529"))
    out = head(lang, T["title"][lang], T["lead"][lang], INDEX_FILES, "index.css")
    out += ['<div class="field">', *header(lang, INDEX_FILES), '<div class="hero wrap">',
            f'<div class="text"><h1>{T["h1"][lang]}</h1><p class="lead">{T["lead"][lang]}</p>',
            start(lang), "</div>",
            f'<div class="screen"><img src="img/home{("", ".ja")[lang]}.svg" width="1216" height="569" '
            f'alt="{html.escape(T["hero_alt"][lang])}"></div>',
            "</div>", "</div>", '<main id="main">', fill(BODY[lang]),
            '<section class="band field end"><div class="wrap">',
            f"<div><h2>{END[lang][0]}</h2><p>{fill(END[lang][1])}</p></div>",
            start(lang), "</div></section>", "</main>", *footer(lang)]
    return "\n".join(out)
