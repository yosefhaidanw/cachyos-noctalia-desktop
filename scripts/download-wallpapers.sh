#!/usr/bin/env bash
# Rebuild ~/Pictures/Wallpapers/<Category>: dharmx/walls (12 categories) + D3Ext/aesthetic-wallpapers (MIT),
# minus the reviewed exclusions in wallpaper-exclude.txt.
# Keeps landscape images >= 1920 px wide, removes duplicates. ~1.3 GB download, ~1.2 GB kept.
set -euo pipefail
out="$HOME/Pictures/Wallpapers"; tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
git clone -q --depth 1 --filter=blob:none --sparse https://github.com/dharmx/walls.git "$tmp/dharmx"
git -C "$tmp/dharmx" sparse-checkout set aerial abstract calm cold fogsmoke mountain nature painting digital poly outrun stalenhag
git clone -q --depth 1 https://github.com/D3Ext/aesthetic-wallpapers.git "$tmp/d3ext"
python3 -I - "$tmp" "$out" "$(dirname "$0")/wallpaper-exclude.txt" <<'PY'
import os,sys,hashlib,shutil
from PIL import Image
Image.MAX_IMAGE_PIXELS=None
D,out,excl=sys.argv[1],sys.argv[2],sys.argv[3]; n={}
# reviewed exclusions (wallpaper-exclude.txt: md5 + name): treated as already seen
seen={l.split()[0] for l in open(excl) if l.strip() and not l.startswith('#')}
def take(p,cat):
    if os.path.splitext(p)[1].lower() not in ('.jpg','.jpeg','.png','.webp'): return
    try:
        with Image.open(p) as im: w,h=im.size
    except Exception: return
    if w<1920 or h<1000 or w<h: return
    hs=hashlib.md5(open(p,'rb').read()).hexdigest()
    if hs in seen: return
    seen.add(hs); os.makedirs(os.path.join(out,cat),exist_ok=True)
    d=os.path.join(out,cat,os.path.basename(p))
    if os.path.exists(d): d=os.path.join(out,cat,hs[:6]+'-'+os.path.basename(p))
    shutil.copy2(p,d); n[cat]=n.get(cat,0)+1
names={'aerial':'Aerial','abstract':'Abstract','calm':'Calm','cold':'Cold','fogsmoke':'Fog','mountain':'Mountains','nature':'Nature','painting':'Paintings','digital':'Digital','poly':'Poly','outrun':'Outrun','stalenhag':'Stalenhag'}
for c,nm in names.items():
    for r,_,fs in os.walk(os.path.join(D,'dharmx',c)):
        for f in fs: take(os.path.join(r,f),nm)
for r,_,fs in os.walk(os.path.join(D,'d3ext')):
    if '.git' in r: continue
    for f in fs: take(os.path.join(r,f),'Aesthetic')
for k,v in sorted(n.items()): print(f'{k:12}{v}')
print('total',sum(n.values()))
PY
