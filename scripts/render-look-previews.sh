#!/usr/bin/env bash
# Renders the preview images of the Look page (docs/14 §7): a specimen per font, a grid of twelve
# icons per icon theme and four pointers per cursor theme, for the look options in
# data/appearance whose preview kind is font / icons / cursor. Andalus Center shows these images
# when the font or theme is not installed on the user's PC (installed ones are drawn live).
#
# Run it in a throwaway VM with a graphical session, never on a PC you use: it downloads every
# candidate package (repositories: `pacman -Sp` URLs; AUR: `paru -G` + `makepkg -d`), unpacks them
# into a temporary directory (no root, nothing installed system-wide), points fontconfig and
# XDG_DATA_DIRS at it and draws the previews with `andalus-center --render-previews`, the same
# widgets the Look page uses. It also writes CREDITS.md from each package's .PKGINFO (name,
# version, licence, upstream URL).
#
# usage: scripts/render-look-previews.sh [out-dir]       (default data/appearance/previews)
#   ANDALUS_CENTER=<path>   the andalus-center binary (default: on PATH)
#   ANDALUS_DATA=<dir>      the data directory (default: ./data)
#   KEEP=1                  keep the work directory
#   TMPDIR_PREVIEWS=<dir>   where to build (default ~/.cache; the builds need a few GB)
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "${1:-data/appearance/previews}")
CENTER=${ANDALUS_CENTER:-andalus-center}
export ANDALUS_DATA=${ANDALUS_DATA:-$PWD/data}
[ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || { echo "needs a graphical session (WAYLAND_DISPLAY or DISPLAY)" >&2; exit 1; }
for t in pacman paru makepkg bsdtar curl python3; do command -v $t >/dev/null || { echo "missing: $t" >&2; exit 1; }; done
# big theme builds (Colloid: several GB) do not fit in a tmpfs /tmp
W=$(mktemp -d "${TMPDIR_PREVIEWS:-$HOME/.cache}/look-previews.XXXXXX")
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$W"' EXIT
ROOT=$W/root
mkdir -p "$ROOT" "$W/pkgs" "$W/aur" "$OUT"

# the packages behind the previews, from the data: each option's `packages` action and the
# repository / AUR packages of its `requires_apps` (catalog)
python3 - "$ANDALUS_DATA" > "$W/list" <<'PY'
import glob, sys, tomllib
d = sys.argv[1]
cat = {}
for f in glob.glob(f"{d}/catalog/*.toml"):
    for a in tomllib.load(open(f, "rb")).get("app", []):
        cat[a["id"]] = a
repo, aur = set(), set()
for f in glob.glob(f"{d}/appearance/*.toml"):
    for t in tomllib.load(open(f, "rb")).get("tweak", []):
        if t.get("preview", {}).get("kind") not in ("font", "icons", "cursor"):
            continue
        for a in t.get("action", []):
            if a.get("type") == "packages":
                repo.update(a.get("install", []))
        for r in t.get("requires_apps", []):
            p = cat.get(r, {}).get("packages", {})
            repo.update(p.get("pacman", []))
            aur.update(p.get("aur", []) or p.get("aur_fallback", []) if not p.get("pacman") else [])
print("repo", *sorted(repo))
print("aur", *sorted(aur))
PY
read -r -a REPO < <(grep '^repo' "$W/list")
read -r -a AUR < <(grep '^aur' "$W/list")
REPO=("${REPO[@]:1}")
AUR=("${AUR[@]:1}")
echo "repository: ${REPO[*]}"
echo "AUR: ${AUR[*]}"

# repository packages: download and unpack (pacman -Sp only prints the URLs; no root)
for p in "${REPO[@]}"; do
  url=$(pacman -Sp --print-format '%l' "$p" 2>/dev/null | tail -1) || true
  [ -n "$url" ] || { echo "  ! $p: not in the enabled repositories"; continue; }
  f=$W/pkgs/$(basename "$url")
  curl -fsSL -o "$f" "$url" && bsdtar -xpf "$f" -C "$ROOT" && cp "$ROOT/.PKGINFO" "$W/pkgs/$p.PKGINFO" && echo "  · $p"
done
# AUR packages: build as this user without their dependencies, unpack
for p in "${AUR[@]}"; do
  ( cd "$W/aur" && paru -G "$p" >/dev/null 2>&1 ) || { echo "  ! $p: not found in the AUR"; continue; }
  # paru -G names the directory after the pkgbase: the newest one
  d=$(ls -td "$W/aur"/*/ | head -1)
  if ( cd "$d" && PKGDEST=$d makepkg -d --noconfirm --noprogressbar >"$d/build.log" 2>&1 ); then
    for f in "$d"/"$p"-*.pkg.tar.*; do bsdtar -xpf "$f" -C "$ROOT"; cp "$ROOT/.PKGINFO" "$W/pkgs/$p.PKGINFO"; done
    echo "  · $p (AUR)"
  else
    echo "  ! $p: build failed (see $d/build.log)"
  fi
done

# fonts and themes from the unpacked tree, the system's for the rest
cat > "$W/fonts.conf" <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>
  <dir>$ROOT/usr/share/fonts</dir>
  <cachedir>$W/fc-cache</cachedir>
</fontconfig>
EOF
export FONTCONFIG_FILE=$W/fonts.conf
fc-cache -f >/dev/null 2>&1 || true
export XDG_DATA_DIRS=$ROOT/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}
"$CENTER" --render-previews "$OUT"

# who made what is shown
python3 - "$W/pkgs" "$OUT" <<'PY'
import glob, os, sys
src, out = sys.argv[1], sys.argv[2]
rows = []
for f in sorted(glob.glob(f"{src}/*.PKGINFO")):
    info = {}
    for line in open(f, encoding="utf-8", errors="replace"):
        if " = " in line:
            k, v = line.rstrip("\n").split(" = ", 1)
            info.setdefault(k, []).append(v)
    g = lambda k: ", ".join(info.get(k, ["?"]))
    rows.append(f"| {g('pkgname')} | {g('pkgver')} | {g('license')} | {g('url')} |")
with open(os.path.join(out, "CREDITS.md"), "w") as o:
    o.write("# Credits of the look previews\n\n")
    o.write("The images in fonts/, icons/ and cursors/ are drawn by `scripts/render-look-previews.sh`\n")
    o.write("(`andalus-center --render-previews`) from these packages: a line of sample text in each\n")
    o.write("font (OFL / Apache / MIT fonts allow this), twelve icons of each icon theme and four\n")
    o.write("pointers of each cursor theme, unchanged. The themes keep their licences (mostly GPL-3.0 or\n")
    o.write("LGPL); their sources are at the URLs below. Nothing here is a font or theme file itself.\n\n")
    o.write("| Package | Version | Licence | Upstream |\n|---|---|---|---|\n")
    o.write("\n".join(rows) + "\n")
print(f"{len(rows)} packages credited in {out}/CREDITS.md")
PY
du -sh "$OUT"
