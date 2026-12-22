"""Draws Orchard's app icon at every size Windows wants. Run from the repo root.

Needs Pillow and Playwright's Chromium.
"""
import subprocess, tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent

MARK = """<path d="M50 15c-8.6 0-15.8 5.9-17.9 13.9C22.600 30.100 15.500 38.200 15.500 48c0 10.700 8.600 19.300 19.300 19.300
 4.100 0 7.900-1.300 11-3.500V83c0 2.300 1.900 4.200 4.200 4.200s4.200-1.900 4.200-4.200V63.800c3.100 2.200 6.900 3.500 11 3.500 10.700 0 19.300-8.600
 19.300-19.300 0-9.800-7.100-17.900-16.600-19.100C65.800 20.900 58.600 15 50 15z"/>"""


def app_icon():
    out = ROOT / "src-tauri" / "icons"
    out.mkdir(parents=True, exist_ok=True)
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="1024" height="1024">
      <defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="#7ad06a"/><stop offset="1" stop-color="#12805a"/></linearGradient>
      <linearGradient id="w" x2="0" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#e4f5e3"/></linearGradient></defs>
      <rect x="5" y="5" width="90" height="90" rx="21" fill="url(#g)"/>
      <rect x="5.500" y="5.500" width="89" height="89" rx="20.500" fill="none" stroke="#fff" stroke-opacity=".28"/>
      <g fill="url(#w)" transform="translate(50 50) scale(.78) translate(-50 -50)">{MARK}</g></svg>"""
    with tempfile.TemporaryDirectory() as d:
        page, png = Path(d) / "i.html", Path(d) / "i.png"
        page.write_text(f"<style>*{{margin:0}}svg{{display:block}}</style>{svg}")
        js = ("const {chromium}=require('playwright');(async()=>{const b=await chromium.launch();"
              "const p=await b.newPage({viewport:{width:1024,height:1024}});await p.goto('file://'+process.argv[1]);"
              "await p.screenshot({path:process.argv[2],omitBackground:true});await b.close()})()")
        subprocess.run(["node", "-e", js, str(page), str(png)], check=True)
        big = Image.open(png).convert("RGBA")
    for name, size in {"32x32": 32, "128x128": 128, "128x128@2x": 256, "icon": 512}.items():
        big.resize((size, size), Image.LANCZOS).save(out / f"{name}.png", optimize=True)
    big.save(out / "icon.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    big.resize((256, 256), Image.LANCZOS).save(ROOT / "ui" / "icon.png", optimize=True)


if __name__ == "__main__":
    app_icon()
