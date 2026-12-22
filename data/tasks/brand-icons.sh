#!/usr/bin/env bash
# Current app icons for WhatsApp, Discord and Microsoft Teams (teams-for-linux) in the launcher and
# the taskbar:
#  - WhatsApp (the Brave app, Icon=whatsapp): today's WhatsApp mark, white on its green circle. The
#    mark is NOT in this repository (a trademark): it is downloaded when applied from Simple Icons
#    (CC0), a pinned version checked against its sha256, and drawn into the user's home only.
#  - Microsoft Teams (teams-for-linux, whose own icon is a "T" with a penguin): the Teams-style icon
#    of the Fluent icon theme (GPL-3.0, icons/brand/teams-for-linux.svg).
#  - Discord: the Discord package's own (current, official) icon, also in the klassy-dark layer
#    (Win11, which klassy-dark inherits, still has the old logo); the older Fluent stand-in that
#    "App icon overrides" used to install is taken away.
# Installed as ~/.local/share/icons/hicolor/{scalable,<N>x<N>}/apps/<name> (the sizes in PNG too:
# the packages' fixed-size PNGs would win over a scalable icon at those sizes) and, when "App icon
# overrides" made it, into the klassy-dark theme's andalus/scalable layer (it comes before the
# themes klassy-dark inherits). --dry-run says what would be downloaded; --undo puts every file back.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"

STATE="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/brand-icons"
MANIFEST="$STATE/manifest"
SI_VERSION="16.41.0"
WA_URL="https://cdn.jsdelivr.net/npm/simple-icons@$SI_VERSION/icons/whatsapp.svg"
WA_SHA256="8fb209a53a61618c3483594b3e070481a35575d6aaecbe00a6fe386670c8fb1c"
WA_COLOR="#25D366"
MARK="andalus-brand-icons v1"
TEAMS_SRC="$F/icons/brand/teams-for-linux.svg"
# the Fluent Discord icon "App icon overrides" installed until 0.7.7 (sha256): removed when found as is
OLD_DISCORD_SHA256="4780e5d5c84af872856cf31f80edfec423a3eb21191ed673373d156bc6f59870"
HI="$DATA_HOME/icons/hicolor"
LAYER="$DATA_HOME/icons/klassy-dark/andalus/scalable"
SIZES=(16 22 24 32 48 64 96 128 256 512)

# icon name | source (download:whatsapp or a file)
DISCORD_PNG=/usr/share/icons/hicolor/256x256/apps/discord.png
ICONS=("whatsapp|download:whatsapp" "teams-for-linux|$TEAMS_SRC" "com.github.IsmaelMartinez.teams_for_linux|$TEAMS_SRC")
# the app's own icon, only into the klassy-dark layer (hicolor already has it), when installed
[ -f "$DISCORD_PNG" ] && ICONS+=("discord|pkg:$DISCORD_PNG")

render_png() {  # render_png <svg> <size> <png>
  if have rsvg-convert; then rsvg-convert -w "$2" -h "$2" "$1" -o "$3"
  elif have magick; then magick -background none -density 384 "$1" -resize "$2x$2" "$3"
  else return 1; fi
}

targets() {  # targets <name> <source>: every file this task writes for an icon
  local n="$1" s
  case "$2" in pkg:*) [ -d "$LAYER" ] && echo "$LAYER/$n.png"; return 0 ;; esac
  echo "$HI/scalable/apps/$n.svg"
  if have rsvg-convert || have magick; then for s in "${SIZES[@]}"; do echo "$HI/${s}x${s}/apps/$n.png"; done; fi
  [ -d "$LAYER" ] && echo "$LAYER/$n.svg"
  return 0
}
ours() {  # ours <file>: written by this task (the SVGs carry the mark, the PNGs are listed in the manifest)
  case "$1" in
    *.svg) [ -f "$1" ] && grep -qF "$MARK" "$1" ;;
    *) [ -f "$1" ] && [ -f "$MANIFEST" ] && grep -qF "file|$1|" "$MANIFEST" ;;
  esac
}
old_discord() { local f="$LAYER/discord.svg"; [ -f "$f" ] && [ "$(sha256sum < "$f" | cut -d' ' -f1)" = "$OLD_DISCORD_SHA256" ]; }

# --- undo --------------------------------------------------------------------------------------
if [ "$UNDO" = 1 ]; then
  [ -f "$MANIFEST" ] || { echo "App icons: nothing to undo"; exit 0; }
  echo "App icons: putting the earlier icons back"
  while IFS='|' read -r kind path had; do
    [ "$kind" = file ] || continue
    if [ "$had" = 1 ] && [ -f "$STATE/before/${path#/}" ]; then mkdir -p "$(dirname "$path")"; cp -f "$STATE/before/${path#/}" "$path"
    else
      rm -f "$path"
      # the size folders this task made, now empty (only the ones above this file, under hicolor)
      d="$(dirname "$path")"
      while [ "${d#"$HI"/}" != "$d" ] && rmdir "$d" 2>/dev/null; do d="$(dirname "$d")"; done
    fi
  done < <(tac "$MANIFEST")
  rm -rf "$STATE"
  kbuildsycoca6 >/dev/null 2>&1 || true
  echo "  done (restart Noctalia or log out to refresh the cached icons)"
  exit 0
fi

# --- check / dry run ---------------------------------------------------------------------------
need_wa=0
for e in "${ICONS[@]}"; do
  IFS='|' read -r name src <<< "$e"
  missing=0
  while IFS= read -r t; do ours "$t" || missing=$((missing + 1)); done < <(targets "$name" "$src")
  [ $missing = 0 ] && continue
  [ "$src" = download:whatsapp ] && need_wa=1
  [ "$CHECK" = 1 ] && differ "icon $name ($(plural $missing file files))"
  [ "$DRY" = 1 ] && echo "would write the icon $name ($(plural $missing file files))"
done
if old_discord; then
  [ "$CHECK" = 1 ] && differ "remove the old Fluent Discord icon (the app's own icon shows)"
  [ "$DRY" = 1 ] && echo "would remove the old Fluent Discord icon ${LAYER/#$HOME/\~}/discord.svg"
fi
[ "$CHECK" = 1 ] && finish
if [ "$DRY" = 1 ]; then
  [ $need_wa = 0 ] || echo "would download the WhatsApp mark (Simple Icons $SI_VERSION, about 1 KB): $WA_URL"
  exit 0
fi

# --- apply -------------------------------------------------------------------------------------
mkdir -p "$STATE"
[ -f "$MANIFEST" ] || : > "$MANIFEST"
echo "App icons:"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT

# the WhatsApp mark: downloaded into an empty folder, checked, then only its path data is used
WA_SVG="$STATE/whatsapp.svg"
if [ $need_wa = 1 ] || [ ! -f "$WA_SVG" ]; then
  have curl || { echo "curl is missing (sudo pacman -S curl)" >&2; exit 1; }
  mkdir -p "$TMP/dl"
  echo "  downloading the WhatsApp mark (Simple Icons $SI_VERSION)"
  curl -fsSL --max-time 60 --proto '=https' -o "$TMP/dl/whatsapp.svg" "$WA_URL" || { echo "download failed: $WA_URL" >&2; exit 1; }
  [ "$(sha256sum < "$TMP/dl/whatsapp.svg" | cut -d' ' -f1)" = "$WA_SHA256" ] || { echo "the downloaded file does not match its sha256: not used" >&2; exit 1; }
  python3 -I - "$TMP/dl/whatsapp.svg" "$WA_COLOR" "$MARK" "$TMP/whatsapp.svg" <<'PY'
import re, sys, xml.etree.ElementTree as ET
src, color, mark, out = sys.argv[1:5]
root = ET.parse(src).getroot()
paths = [e.get("d") or "" for e in root.iter() if e.tag.split("}")[-1] == "path"]
# one path of plain path data, nothing else is taken from the file
if len(paths) != 1 or not re.fullmatch(r"[0-9a-zA-Z.,\- ]+", paths[0]) or not re.fullmatch(r"#[0-9A-Fa-f]{6}", color):
    sys.exit("unexpected WhatsApp SVG")
s = 128 * 0.56 / 24; o = (128 - 24 * s) / 2
open(out, "w").write(
    f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><!-- {mark}: WhatsApp mark from Simple Icons (CC0); '
    f'WhatsApp is a trademark of its owner --><circle cx="64" cy="64" r="60" fill="{color}"/>'
    f'<path transform="translate({o:.3f} {o:.3f}) scale({s:.4f})" fill="#fff" d="{paths[0]}"/></svg>\n')
PY
  install -m644 "$TMP/whatsapp.svg" "$WA_SVG"
fi
# Teams: the shipped file, marked
[ -f "$TEAMS_SRC" ] || { echo "missing $TEAMS_SRC" >&2; exit 2; }
sed "s|^<svg |<!-- $MARK: Fluent icon theme (GPL-3.0) -->\n<svg |" "$TEAMS_SRC" > "$TMP/teams.svg"

record() {  # record <file>: before the first change, keep what was there for --undo
  local f="$1"
  grep -qF "file|$f|" "$MANIFEST" && return 0
  if [ -e "$f" ]; then mkdir -p "$STATE/before/$(dirname "${f#/}")"; cp -f "$f" "$STATE/before/${f#/}"; echo "file|$f|1" >> "$MANIFEST"
  else echo "file|$f|0" >> "$MANIFEST"; fi
}
n=0
for e in "${ICONS[@]}"; do
  IFS='|' read -r name src <<< "$e"
  case "$src" in download:whatsapp) svg="$WA_SVG" ;; pkg:*) svg="${src#pkg:}" ;; *) svg="$TMP/teams.svg" ;; esac
  while IFS= read -r t; do
    ours "$t" && cmp -s "$svg" "$t" 2>/dev/null && continue
    case "$t" in *.png) ours "$t" && continue ;; esac
    record "$t"; backup "$t"; mkdir -p "$(dirname "$t")"
    case "$t" in
      *.svg) install -m644 "$svg" "$t" ;;
      "$LAYER"/*.png) install -m644 "$svg" "$t" ;;
      *.png) s="$(basename "$(dirname "$(dirname "$t")")")"; render_png "$svg" "${s%%x*}" "$t" ;;
    esac
    n=$((n + 1))
  done < <(targets "$name" "$src")
  echo "  $name"
done
if old_discord; then
  record "$LAYER/discord.svg"; backup "$LAYER/discord.svg"; rm -f "$LAYER/discord.svg"
  echo "  discord: the app's own icon (the old Fluent one is removed)"; n=$((n + 1))
fi
# GTK's icon cache of the user hicolor folder, when there is one, must not hide the new files
[ ! -f "$HI/icon-theme.cache" ] || { have gtk-update-icon-cache && gtk-update-icon-cache -q -f -t "$HI" 2>/dev/null || rm -f "$HI/icon-theme.cache"; }
kbuildsycoca6 >/dev/null 2>&1 || true
[ $n = 0 ] && echo "  already in place" || echo "  $(plural $n file files) (restart Noctalia or log out to refresh the cached icons)"
backup_note
finish
