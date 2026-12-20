#!/usr/bin/env python3
"""Capture every desktop layout as a transparent overlay (widgets only) for Andalus Studio.

How: open windows are minimized by a KWin script (and restored after), each layout is applied, and the screen is shot
twice: once over a pure black wallpaper and once over a pure white one. Plasma draws the
wallpaper directly, so Noctalia's theme does not change. From the two shots, per pixel:
    alpha = 1 - (white - black),  colour = black / alpha
which recovers the widgets with their real transparency (glass, shadows, glow). Andalus Studio
lays these overlays over the *current* wallpaper, so the Layouts tab always previews what you
will really get.

Writes:
  ~/.local/share/andalus-studio/overlays/<id>.png      960x540 RGBA, used by the app
  <repo>/dotfiles/.local/share/andalus-studio/overlays/<id>.png   (with --repo)
  <repo>/docs/images/layouts/<id>.jpg + overview.jpg   (with --repo; over the current wallpaper)

Run in the desktop session with nothing playing (media widgets would show the track) and do not
touch the mouse for ~1 minute. Afterwards the wallpaper, layout and windows are restored.
Usage: capture-layout-previews.py [--repo] [id ...]
       capture-layout-previews.py --compose   (repo overlays + docs images from the current overlays)
Needs: python-pillow, python-numpy, spectacle, andalus-studio.
"""
import os
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HOME = Path.home()
REPO = Path(__file__).resolve().parent.parent
LAYOUTS = Path(os.environ.get("DESKTOP_LAYOUTS", HOME / ".config/desktop-layouts/layouts.toml"))
OUT = HOME / ".local/share/andalus-studio/overlays"
W, H = 960, 540


def run(*cmd, check=True):
    return subprocess.run(cmd, check=check, capture_output=True, text=True).stdout.strip()


def set_plasma_wallpaper(path):
    run("plasma-apply-wallpaperimage", str(path))


def shot(path):
    run("spectacle", "-b", "-n", "-m", "-o", str(path))  # -m: the monitor under the cursor
    for _ in range(50):
        if path.exists() and path.stat().st_size > 0:
            return
        time.sleep(0.1)
    raise RuntimeError("spectacle produced no file")


def kwin_script(name, js):
    """Run a one-shot KWin script; returns what it print()ed (read back from the journal)."""
    f = Path(tempfile.mkstemp(prefix=name, suffix=".js")[1])
    tag = f"ANDALUS_{name.upper()}_{os.getpid()}_{time.time_ns()}"
    f.write_text(js.replace("@TAG@", tag))
    sid = run("qdbus6", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting.loadScript", str(f), name)
    run("qdbus6", "org.kde.KWin", f"/Scripting/Script{sid}", "org.kde.kwin.Script.run")
    time.sleep(0.6)
    run("qdbus6", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting.unloadScript", name, check=False)
    f.unlink()
    log = run("journalctl", "--user", "-b", "--since=-30s", "-o", "cat", "--no-pager", check=False)
    out = [l.split(tag, 1)[1].strip() for l in log.splitlines() if tag in l]
    return out[-1] if out else ""


HIDE_JS = """var ids = [];
for (const w of workspace.windowList()) {
  if (w.normalWindow && w.minimizable && !w.minimized &&
      w.resourceClass != "noctalia" && w.resourceClass != "andalus-studio") {
    w.minimized = true; ids.push(String(w.internalId));
  }
}
print("@TAG@ " + ids.join(","));
"""
RESTORE_JS = """var ids = "@IDS@".split(",");
for (const w of workspace.windowList()) { if (ids.indexOf(String(w.internalId)) >= 0) w.minimized = false; }
print("@TAG@ ok");
"""


def matte(black_png, white_png):
    b = np.asarray(Image.open(black_png).convert("RGB"), dtype=np.float32) / 255.0
    w = np.asarray(Image.open(white_png).convert("RGB"), dtype=np.float32) / 255.0
    a = np.clip(1.0 - (w - b).mean(axis=2), 0.0, 1.0)
    a[a < 0.02] = 0.0
    c = np.where(a[..., None] > 0, np.clip(b / np.maximum(a[..., None], 1e-3), 0, 1), 0)
    rgba = np.dstack([c, a]) * 255.0
    img = Image.fromarray(rgba.astype(np.uint8), "RGBA")
    return img.resize((W, H), Image.LANCZOS)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    to_repo = "--repo" in sys.argv
    doc = tomllib.load(open(LAYOUTS, "rb"))
    ids = args or [l["id"] for l in doc["layout"]]
    # width/height 0 = "the monitor's size" (output = "auto"); the mattes only need to cover it
    sw, sh = int(doc.get("width") or 0) or 2560, int(doc.get("height") or 0) or 1440
    OUT.mkdir(parents=True, exist_ok=True)
    if "--compose" in sys.argv:  # only rebuild the repo copies and docs images from the overlays
        compose(doc, run("noctalia", "msg", "wallpaper-get", check=False))
        return
    tmp = Path(tempfile.mkdtemp(prefix="andalus-capture-"))
    black, white = tmp / "black.png", tmp / "white.png"
    Image.new("RGB", (sw, sh), (0, 0, 0)).save(black)
    Image.new("RGB", (sw, sh), (255, 255, 255)).save(white)

    wall = run("noctalia", "msg", "wallpaper-get", check=False)
    layout = (HOME / ".local/state/desktop-layouts/current").read_text().strip() if (HOME / ".local/state/desktop-layouts/current").exists() else "clean"
    hidden = kwin_script("andalushide", HIDE_JS)
    time.sleep(1.0)
    try:
        for lid in ids:
            print(f"capturing {lid} …", flush=True)
            run("andalus-studio", "layout", "set", lid)
            time.sleep(3.5)  # plugins load, widgets settle
            set_plasma_wallpaper(black)
            time.sleep(2.2)  # Plasma cross-fade
            shot(tmp / f"{lid}-b.png")
            set_plasma_wallpaper(white)
            time.sleep(2.2)
            shot(tmp / f"{lid}-w.png")
            matte(tmp / f"{lid}-b.png", tmp / f"{lid}-w.png").save(OUT / f"{lid}.png", optimize=True)
    finally:
        if wall:
            set_plasma_wallpaper(wall)
        run("andalus-studio", "layout", "set", layout, check=False)
        time.sleep(1.0)
        if hidden:
            kwin_script("andalusrestore", RESTORE_JS.replace("@IDS@", hidden))
        for f in tmp.iterdir():
            f.unlink()
        tmp.rmdir()

    if to_repo:
        compose(doc, wall)
    print(f"overlays in {OUT}")


def compose(doc, wall):
    if True:
        repo_ov = REPO / "dotfiles/.local/share/andalus-studio/overlays"
        docs = REPO / "docs/images/layouts"
        repo_ov.mkdir(parents=True, exist_ok=True)
        docs.mkdir(parents=True, exist_ok=True)
        bg = Image.open(wall).convert("RGB") if wall else Image.new("RGB", (W, H), (30, 30, 36))
        r = max(1600 / bg.width, 900 / bg.height)
        bg = bg.resize((round(bg.width * r), round(bg.height * r)), Image.LANCZOS)
        bg = bg.crop(((bg.width - 1600) // 2, (bg.height - 900) // 2, (bg.width - 1600) // 2 + 1600, (bg.height - 900) // 2 + 900))
        tiles = []
        for l in doc["layout"]:
            ov_path = OUT / f"{l['id']}.png"
            if not ov_path.exists():
                continue
            ov = Image.open(ov_path)
            ov.save(repo_ov / ov_path.name, optimize=True)
            img = bg.copy()
            img = Image.alpha_composite(img.convert("RGBA"), ov.resize((1600, 900), Image.LANCZOS)).convert("RGB")
            img.save(docs / f"{l['id']}.jpg", quality=84)
            tiles.append((l["name"], img))
        cols, tw, th, pad, lab = 3, 620, 349, 8, 34
        rows = (len(tiles) + cols - 1) // cols
        sheet = Image.new("RGB", (cols * (tw + 2 * pad), rows * (th + 2 * pad + lab)), (22, 24, 28))
        try:
            font = ImageFont.truetype("/usr/share/fonts/inter/Inter.ttc", 20)
        except OSError:
            font = ImageFont.load_default()
        d = ImageDraw.Draw(sheet)
        for i, (name, img) in enumerate(tiles):
            x, y = (i % cols) * (tw + 2 * pad) + pad, (i // cols) * (th + 2 * pad + lab) + pad
            sheet.paste(img.resize((tw, th), Image.LANCZOS), (x, y))
            d.text((x + tw // 2, y + th + 18), name, fill=(230, 230, 230), font=font, anchor="mm")
        sheet.save(docs / "overview.jpg", quality=85)


if __name__ == "__main__":
    main()
