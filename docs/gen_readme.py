#!/usr/bin/env python3
"""Take the README's opening picture and the link preview from the front page, so
that the README looks like the site, per language and for GitHub's two themes.

    python3 docs/gen_readme.py

Run it again after changing the front page, site.css, index.css or img/home*.svg.
Needs Playwright with Chromium (pip install playwright && playwright install chromium)
and a Japanese font (fonts-noto-cjk on Linux).
"""
from pathlib import Path

from playwright.sync_api import sync_playwright

DOCS = Path(__file__).resolve().parent
# GitHub shows a picture about 900px wide and offers no way to press parts of it:
# drawn larger than on the site, without the menu, the buttons and the command.
STYLE = """
.skip,.site .links,.site>a:not(.brand),#theme,.start,.hero .lead{display:none!important}
.site{padding:18px 44px 0}.brand{font-size:24px}.brand img{width:36px;height:36px}
.hero{grid-template-columns:400px minmax(0,1fr);gap:40px;padding:0 0 0 44px}
.hero .text{padding:0 0 40px}
.hero h1{font-size:46px}:lang(ja) .hero h1{font-size:40px}
.hero .screen{padding:12px 0 36px}.hero .screen img{width:900px}
html,body{background:none}.field{border-radius:16px}
"""
SOCIAL = """
.field{width:1200px;height:630px;border-radius:0}
.site{padding:44px 64px 0}.brand{font-size:32px}.brand img{width:48px;height:48px}
.hero{grid-template-columns:480px minmax(0,1fr);gap:48px;padding-left:64px;height:500px}
.hero h1{font-size:58px}.hero .screen img{width:1100px}
"""


def main():
    with sync_playwright() as pw:
        browser = pw.chromium.launch()

        def take(lang, theme, out, extra="", width=1000, scale=2):
            page = browser.new_page(viewport={"width": width, "height": 900}, device_scale_factor=scale,
                                    color_scheme=theme)
            page.goto((DOCS / f"index{lang}.html").as_uri())
            page.add_style_tag(content=STYLE + extra)
            page.wait_for_function("document.querySelector('.screen img').naturalWidth > 0")
            path = DOCS / "img" / out
            page.locator("body>.field").screenshot(path=path, animations="disabled", omit_background=True)
            page.close()
            print(path.name, path.stat().st_size // 1024, "KB")

        for lang in ("", ".ja"):
            for theme in ("light", "dark"):
                take(lang, theme, f"readme-hero{'-dark' if theme == 'dark' else ''}{lang}.png")
        take("", "light", "social.png", SOCIAL, width=1200, scale=1)
        browser.close()


if __name__ == "__main__":
    main()
