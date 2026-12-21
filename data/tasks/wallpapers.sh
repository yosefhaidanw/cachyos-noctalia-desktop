#!/usr/bin/env bash
# The Andalus wallpaper collection in ~/Pictures/Wallpapers/<Category> -- a LARGE DOWNLOAD (~1.4 GB,
# ~1.2 GB kept): dharmx/walls (12 categories) + D3Ext/aesthetic-wallpapers (MIT), minus the reviewed
# exclusions (scripts/wallpaper-exclude.txt), plus the reviewed, freely licensed extras in
# wallpapers/extra-sources.tsv (Andalus, Space, ...: Wikimedia Commons, ESA/ESO, NASA) with CREDITS.txt.
# Keeps landscape images >= 1920 px wide, no duplicates. Only what is missing is downloaded again;
# reviewed-out images found in the folder are moved to ~/Backups/andalus-wallpapers-<time>/.
# Needs git, curl and python-pillow. --dry-run lists what would be downloaded.
source "$(dirname "$0")/lib/common.sh"
out="$HOME/Pictures/Wallpapers"
EXCL="$F/scripts/wallpaper-exclude.txt"
MANIFEST="$D/wallpapers/extra-sources.tsv"
[ -f "$MANIFEST" ] || MANIFEST="$F/data/wallpapers/extra-sources.tsv"
[ -f "$EXCL" ] && [ -f "$MANIFEST" ] || { echo "missing $EXCL or $MANIFEST" >&2; exit 2; }
BASE=(Aerial Abstract Calm Cold Fog Mountains Nature Paintings Digital Poly Outrun Stalenhag Aesthetic)

base_missing=(); for c in "${BASE[@]}"; do [ -n "$(ls -A "$out/$c" 2>/dev/null)" ] || base_missing+=("$c"); done
extras_missing=()
while IFS=$'\t' read -r cat file _; do
  [ -s "$out/$cat/$file" ] || extras_missing+=("$cat/$file")
done < <(tail -n +2 "$MANIFEST")
excluded_here=()
while read -r sum rel; do
  case "$sum" in ''|\#*) continue ;; esac
  [ -f "$out/$rel" ] && [ "$(md5sum < "$out/$rel" | cut -d' ' -f1)" = "$sum" ] && excluded_here+=("$rel")
done < "$EXCL"
credits_ok=1; [ -s "$out/CREDITS.txt" ] || credits_ok=0

if [ "$CHECK" = 1 ] || [ "$DRY" = 1 ]; then
  [ ${#base_missing[@]} = 0 ] || differ "download dharmx/walls + D3Ext/aesthetic-wallpapers (~1.2 GB) for: ${base_missing[*]}"
  [ ${#extras_missing[@]} = 0 ] || differ "download $(plural ${#extras_missing[@]} "reviewed extra wallpaper" "reviewed extra wallpapers") (Wikimedia/ESA/ESO/NASA, ~240 MB total)"
  [ ${#excluded_here[@]} = 0 ] || differ "move $(plural ${#excluded_here[@]} "reviewed-out wallpaper" "reviewed-out wallpapers") to the backup folder"
  [ $credits_ok = 1 ] || differ "write ~/Pictures/Wallpapers/CREDITS.txt"
  [ "$DRY" = 0 ] || { [ "$DIFFS" = 0 ] && echo "nothing to download"; exit 0; }
  finish
fi

for rel in "${excluded_here[@]}"; do backup "$out/$rel"; rm -f "$out/$rel"; echo "  removed (reviewed out): $rel"; done
if [ ${#base_missing[@]} = 0 ] && [ ${#extras_missing[@]} = 0 ] && [ $credits_ok = 1 ]; then
  echo "Wallpapers: the collection is complete."; backup_note; exit 0
fi
for t in git curl python3; do have $t || { echo "$t is missing" >&2; exit 1; }; done
python3 -I -c 'import PIL' 2>/dev/null || { echo "python-pillow is missing (sudo pacman -S python-pillow)" >&2; exit 1; }
mkdir -p "$out"

if [ ${#base_missing[@]} -gt 0 ]; then
  tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
  echo "Downloading dharmx/walls and D3Ext/aesthetic-wallpapers (about 1.2 GB)..."
  git clone -q --depth 1 --filter=blob:none --sparse https://github.com/dharmx/walls.git "$tmp/dharmx"
  git -C "$tmp/dharmx" sparse-checkout set aerial abstract calm cold fogsmoke mountain nature painting digital poly outrun stalenhag
  git clone -q --depth 1 https://github.com/D3Ext/aesthetic-wallpapers.git "$tmp/d3ext"
  python3 -I - "$tmp" "$out" "$EXCL" <<'PY'
import os, sys, hashlib, shutil
from PIL import Image
Image.MAX_IMAGE_PIXELS = None
D, out, excl = sys.argv[1], sys.argv[2], sys.argv[3]; n = {}
md5 = lambda p: hashlib.md5(open(p, 'rb').read()).hexdigest()
# reviewed exclusions (md5 + name) and the images already here count as seen: nothing is copied twice
seen = {l.split()[0] for l in open(excl) if l.strip() and not l.startswith('#')}
for r, _, fs in os.walk(out):
    for f in fs: seen.add(md5(os.path.join(r, f)))
def take(p, cat):
    if os.path.splitext(p)[1].lower() not in ('.jpg', '.jpeg', '.png', '.webp'): return
    try:
        with Image.open(p) as im: w, h = im.size
    except Exception: return
    if w < 1920 or h < 1000 or w < h: return
    hs = md5(p)
    if hs in seen: return
    seen.add(hs); os.makedirs(os.path.join(out, cat), exist_ok=True)
    d = os.path.join(out, cat, os.path.basename(p))
    if os.path.exists(d): d = os.path.join(out, cat, hs[:6] + '-' + os.path.basename(p))
    shutil.copy2(p, d); n[cat] = n.get(cat, 0) + 1
names = {'aerial': 'Aerial', 'abstract': 'Abstract', 'calm': 'Calm', 'cold': 'Cold', 'fogsmoke': 'Fog', 'mountain': 'Mountains', 'nature': 'Nature', 'painting': 'Paintings', 'digital': 'Digital', 'poly': 'Poly', 'outrun': 'Outrun', 'stalenhag': 'Stalenhag'}
for c, nm in names.items():
    for r, _, fs in os.walk(os.path.join(D, 'dharmx', c)):
        for f in fs: take(os.path.join(r, f), nm)
for r, _, fs in os.walk(os.path.join(D, 'd3ext')):
    if '.git' in r: continue
    for f in fs: take(os.path.join(r, f), 'Aesthetic')
for k, v in sorted(n.items()): print(f'  {k:12}{v}')
print('  new images:', sum(n.values()))
PY
fi

# extras: one file per manifest row (category, file, size, license, author, page, URL)
tail -n +2 "$MANIFEST" | while IFS=$'\t' read -r cat file _ lic author page url; do
  [ -s "$out/$cat/$file" ] && continue
  mkdir -p "$out/$cat"
  curl -fsSL --retry 3 --retry-delay 5 -A "andalus-wallpapers/1.0" -o "$out/$cat/$file.part" "$url" \
    && mv "$out/$cat/$file.part" "$out/$cat/$file" || { rm -f "$out/$cat/$file.part"; echo "  skipped $cat/$file"; }
  sleep 1   # Wikimedia rate-limits bursts
done
python3 -I - "$MANIFEST" "$out/CREDITS.txt" <<'PY'
import sys, csv
rows = list(csv.reader(open(sys.argv[1]), delimiter='\t'))[1:]
out = ["Wallpapers added by Andalus (wallpapers task, wallpapers/extra-sources.tsv).",
       "Each image is used under the license shown; CC BY / CC BY-SA require this attribution.",
       "Images were only resized or re-encoded, not otherwise changed.", ""]
for cat, fn, size, lic, author, page, url in rows:
    out.append(f"{cat}/{fn}\n  {author} — {lic}\n  {page}\n")
open(sys.argv[2], "w").write("\n".join(out))
print("  extras:", len(rows), "listed in CREDITS.txt")
PY
# Andalus Studio shows the new images after re-indexing
bin="$HOME/.local/bin/andalus-desktop"; [ -x "$bin" ] || bin="$(command -v andalus-desktop || true)"
[ -z "$bin" ] || "$bin" index >/dev/null 2>&1 || true
backup_note
echo "Wallpapers: done ($out)."
