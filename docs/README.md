# Documentation sources and maintenance

The READMEs introduce installation and the first workflow. Detailed keys and config
live in `reference.md` / `reference.ja.md`. The illustrated manual is generated from
bilingual Python content; edit its sources, then regenerate the HTML.

| File | Purpose |
|---|---|
| `gen_manual.py` | Manual rendering and screen reference; writes the four HTML pages |
| `front_page.py` | Paired English/Japanese front page, shared header and footer, and the documented version (`VERSION`) |
| `site.css` / `site.js` | Colours, header, footer, theme switch and copy buttons for every page |
| `index.css` / `manual.css` | Styles of the front page and of the manual |
| `gen_readme.py` | Takes the README opening picture and the link preview (`img/social.png`) from the front page |
| `manual_tasks.py` | Paired English/Japanese tasks, release scope, status semantics, editor examples, support matrix and troubleshooting |
| `reference.md` / `reference.ja.md` | Hand-maintained keyboard and configuration tables |
| `gen_demo.py` | Synthetic Git repositories with fixed commit timestamps and invented authors |
| `gen_shots.py` | Drives the real binary in a PTY and writes terminal screenshots as SVG |
| `gen_tour.py` | Captures a 28-second registration → attention → diff → shell tour |
| `check_docs.py` | Checks generated HTML, local links/anchors, image assets, language structure and MSRV consistency |
| `img/` | Captured SVGs; `<stem>.svg` is English and `<stem>.ja.svg` is Japanese |

## Text-only changes

Use Python 3.11 or newer. Generation and validation use only the standard library.
Run from the repository root:

```bash
python3 docs/gen_manual.py
python3 docs/check_docs.py
python3 -m unittest discover -s docs -p 'test_check_docs.py'
```

The checker resolves repository-relative links plus this project's GitHub Pages,
GitHub `blob/main` and raw `main` URLs against the checkout, including fragments.
It checks SVG XML, paired image names, application text colors (excluding window decorations), HTML alt text, generated-file freshness, and
README/reference heading, table, code-block and link structure across languages.
It does not check external websites' availability or translation meaning. Review
wording in both languages and open external links changed by your edit.
Generated OpenWiki content is not traversed or edited; links into it must exist.

CI runs these checks on main pushes and PRs. The independent MSRV job checks the
locked dependency graph and all Rust targets with the version declared in
`Cargo.toml`. When raising MSRV, update its CI job, READMEs, manual and developer guide.

## After changing the front page

The README opens with a picture of the front page. Take it again after editing `front_page.py`,
`site.css`, `index.css` or recapturing `img/home*.svg`. On Linux, install `fonts-noto-cjk` first.

```bash
python3 -m venv /tmp/gdt-site-venv
/tmp/gdt-site-venv/bin/pip install playwright
/tmp/gdt-site-venv/bin/playwright install chromium
/tmp/gdt-site-venv/bin/python docs/gen_readme.py
```

## Recapture after visible UI changes

Build the binary matching the source you are documenting. PTY capture needs a Unix
host and the third-party `pyte` terminal emulator; use an isolated environment:

```bash
cargo build --release --locked
python3 -m venv /tmp/gdt-docs-venv
/tmp/gdt-docs-venv/bin/pip install pyte
/tmp/gdt-docs-venv/bin/python docs/gen_demo.py /tmp/gdt-demo
/tmp/gdt-docs-venv/bin/python docs/gen_shots.py --bin target/release/git-dashboard-tui --workspace /tmp/gdt-demo --lang en
/tmp/gdt-docs-venv/bin/python docs/gen_shots.py --bin target/release/git-dashboard-tui --workspace /tmp/gdt-demo --lang ja
/tmp/gdt-docs-venv/bin/python docs/gen_tour.py --bin target/release/git-dashboard-tui --workspace /tmp/gdt-demo --lang en
/tmp/gdt-docs-venv/bin/python docs/gen_tour.py --bin target/release/git-dashboard-tui --workspace /tmp/gdt-demo --lang ja
python3 docs/gen_manual.py
python3 docs/check_docs.py
```

For a custom `CARGO_TARGET_DIR`, pass that build's absolute binary path to `--bin`.
Use `gen_shots.py --only <scene>` to recapture one scene in each language.
Captures set an isolated `GIT_DASHBOARD_CONFIG_DIR` and do not use your real TUI
configuration. They remove inherited `NO_COLOR` only from the captured child process,
so an automation environment cannot silently produce monochrome reference images. The tour's final tool is a plain shell.

Fixed demo commit timestamps do **not** guarantee byte-identical screenshots.
Home records actual local/GitHub check times; terminal size, fonts, build version
and asynchronous completion can also affect output. A screenshot records the
captured build and must be recaptured after relevant UI changes. Do not regenerate
all images for a prose-only edit just to change their timestamps.

## Visual review and publishing

1. Serve `docs/` locally with `python3 -m http.server 8000 --directory docs`.
2. Open `http://localhost:8000/`, `index.ja.html`, `manual.html` and `manual.ja.html` there.
   Check both themes, navigation, tables, screenshots and
   code blocks at desktop and narrow mobile widths.
3. When changing tour assets, check the animation and the `prefers-reduced-motion`
   still image. Record the binary commit, OS and verification in the change description.
4. Commit generated HTML with its source changes. The site and README state the version they describe; keep it aligned with the
   published binary, and label features only on main as unreleased. Keep unreleased features
   under `Unreleased` in `CHANGELOG.md` and retain a visible version note on the site.
5. At release time, move shipped changelog entries to the new version, update the documented version to the actual shipping release, and confirm the published
   site matches the intended branch in GitHub Pages settings. A documentation commit
   alone does not create a release binary.

OpenWiki is separate generated architecture context. Its workflow is manual-only;
check `openwiki/.last-update.json` for the source commit and refresh via its workflow
when needed. Do not hand-edit generated wiki pages.

## Product evaluation

- [v0.4.0 reassessment (Japanese)](product-reassessment.ja.md): improvements, release verification, evidence and remaining limitations.
- [First-use study kit (Japanese)](usability-study.ja.md): tasks and recording sheet for a future participant study; no participant results yet.
- [jj support plan (Japanese)](jj-support-plan.ja.md): phased plan for Jujutsu-backed repositories, with the behaviour verified against jj 0.45.1 and the open scope decisions. Planning only — implementation has not started.
- [v0.4.1 independent evaluation (Japanese)](product-evaluation-v0.4.1.ja.md): responsiveness measurements, display-trust and hand-off findings, numbered ①–⑮, each marked with the commit that resolved it. Carries both the pre-fix baseline and the post-fix re-measurement, all single-run; the post-fix figures cover local git work only, since the fixtures have no GitHub remotes. ⑨ is only partly closed and jj support is unstarted.
