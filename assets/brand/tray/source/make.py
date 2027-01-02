"""Draws the tray icons. Needs Python and Node with Playwright: python3 make.py"""
import json, subprocess, sys
from pathlib import Path

sys.dont_write_bytecode = True
import icon

OUT = Path(__file__).resolve().parent.parent
NAMES = {"locked": ("locked", 0), "unlocked": ("open", 0), "locked-notification": ("locked", 1), "unlocked-notification": ("open", 1), "critical": ("alert", 0)}
# macOS colours a menu bar icon itself, and uses only its shape.
icon.SETS["macTemplate"] = {name: "#000000" for name in icon.SETS["dark"]}


def drawing(grid, state, theme, badge, size):
    return icon.icon(grid, state, theme, badge).replace(f'width="{grid}" height="{grid}"', f'width="{size}" height="{size}"', 1)


files = []
for name, (state, badge) in NAMES.items():
    # Windows: each size as it is drawn for its own pixels.
    for theme in ("dark", "light"):
        files += [(f"{theme}/{name}-{size}.png", size, drawing(size, state, theme, badge, size)) for size in (16, 20, 24, 32)]
    # Linux panels show about 24 pixels, or 48 on a fine screen. The drawing for 24 is right for both.
    files.append((f"tile/{name}.png", 48, drawing(24, state, "tile", badge, 48)))
    files.append((f"macTemplate/{name}@2x.png", 36, drawing(20, state, "macTemplate", badge, 36)))
for path, _, _ in files:
    (OUT / path).parent.mkdir(exist_ok=True)
DRAW = """
const { chromium } = require('playwright');
(async () => {
  const [out, files] = JSON.parse(require('fs').readFileSync(0, 'utf8'));
  const browser = await chromium.launch();
  const page = await browser.newPage();
  for (const [path, size, svg] of files) {
    await page.setContent('<style>body{margin:0}svg{display:block}</style>' + svg);
    await page.screenshot({ path: out + '/' + path, omitBackground: true, clip: { x: 0, y: 0, width: size, height: size } });
  }
  await browser.close();
})();
"""
subprocess.run(["node", "-e", DRAW], input=json.dumps([str(OUT), files]), text=True, check=True)
