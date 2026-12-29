#!/usr/bin/env bash
# Colours from the wallpaper (KDE Material You Colors, docs/14 §4.4): its colour schemes, light and
# dark, exist once the program has run in this session, and follow the wallpaper while it runs. This
# starts it when a scheme is missing or it is not running, and waits (up to 20 s) for the scheme the
# config asks for (`light`). Then the look option's scheme is applied with plasma-apply-colorscheme
# (journalled, so Undo puts the old colours back). Its config file and autostart entry are typed
# actions of the same option.
# --undo stops the program if this task started it (it would go on painting the colours) and removes
# the schemes and Klassy outline colours it made, when there were none before.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
# (no config yet on a new PC: that is dark, not an error)
light="$(sed -n 's/^light *= *//p' "$CFG/kde-material-you-colors/config.conf" 2>/dev/null | tail -1 || true)"
[ "$light" = True ] && side=Light || side=Dark
scheme="$DATA_HOME/color-schemes/MaterialYou$side.colors"
PROG='^([^ ]*python[0-9.]* )?[^ ]*/kde-material-you-colors( |$)'
running() { pgrep -u "$(id -u)" -f "$PROG" >/dev/null 2>&1; }
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/material-you"
OUTLINE=(ThinWindowOutlineCustomColorActive ThinWindowOutlineCustomColorInactive ThinWindowOutlineStyleActive ThinWindowOutlineStyleInactive WindowOutlineCustomColorActive WindowOutlineCustomColorInactive)
if [ "$UNDO" = 1 ]; then
  echo "Material You colours: undo"
  [ -d "$STATE" ] || { echo "  nothing to undo (a run of an older version: the program stops by itself once its settings are gone)"; exit 0; }
  if [ "$(cat "$STATE/side" 2>/dev/null)" != "$side" ]; then echo "  the $side side was chosen since: the program stays"; exit 0; fi
  if [ -f "$STATE/started" ] && running; then
    pkill -u "$(id -u)" -f "$PROG" || true
    for _ in $(seq 20); do running || break; sleep 0.25; done
  fi
  if [ -f "$STATE/no-schemes" ]; then
    rm -f "$DATA_HOME"/color-schemes/MaterialYou{Dark,Light}{,2,_darker_titlebar,_darker_titlebar2}.colors "$DATA_HOME/kde-material-you-colors/kde-material-you-colors.log"
    rmdir "$DATA_HOME/color-schemes" "$DATA_HOME/kde-material-you-colors" 2>/dev/null || true
  fi
  if [ -f "$STATE/no-outline" ] && [ -f "$CFG/klassy/klassyrc" ]; then
    for k in "${OUTLINE[@]}"; do kwriteconfig6 --file klassy/klassyrc --group WindowOutlineStyle --key "$k" --delete "" 2>/dev/null || true; done
  fi
  rm -rf "$STATE"
  exit 0
fi
in_plasma() { case ":${XDG_CURRENT_DESKTOP:-}:" in *:KDE:*) user_bus ;; *) false ;; esac; }
made() { [ -f "$DATA_HOME/color-schemes/MaterialYouDark.colors" ] && [ -f "$DATA_HOME/color-schemes/MaterialYouLight.colors" ]; }
if made && { running || ! in_plasma; }; then [ "$CHECK" = 1 ] || echo "Material You colours: ready"; finish; fi
if [ "$CHECK" = 1 ]; then differ "start kde-material-you-colors (it makes the colour schemes and follows the wallpaper)"; finish; fi
have kde-material-you-colors || { echo "kde-material-you-colors is not installed (catalog app KDE Material You Colors, AUR)" >&2; exit 1; }
user_bus || { echo "no session bus: the colours are generated at the next login (autostart)"; exit 0; }
# (the colours are there and only the program was closed: it is started again, and what the first time
# noted for Undo stays as it is)
if made && [ -d "$STATE" ]; then
  setsid -f kde-material-you-colors >/dev/null 2>&1 < /dev/null
  echo "Material You colours: started again"; exit 0
fi
if [ ! -d "$STATE" ]; then
  mkdir -p "$STATE"
  [ -n "$(echo "$DATA_HOME"/color-schemes/MaterialYou*.colors)" ] || : > "$STATE/no-schemes"
  grep -qs '^WindowOutlineCustomColorActive=' "$CFG/klassy/klassyrc" || : > "$STATE/no-outline"
fi
echo "$side" > "$STATE/side"
running || : > "$STATE/started"
running || setsid -f kde-material-you-colors >/dev/null 2>&1 < /dev/null
for _ in $(seq 40); do [ -f "$scheme" ] && break; sleep 0.5; done
if [ -f "$scheme" ]; then
  # the theme action before this could not apply a scheme that did not exist yet
  [ "$(kreadconfig6 --file kdeglobals --group General --key ColorScheme 2>/dev/null)" = "MaterialYou$side" ] || plasma-apply-colorscheme "MaterialYou$side" >/dev/null 2>&1 || true
  echo "Material You colours: generated"; exit 0
fi
echo "Material You colours: not generated yet (they follow at the next login)"; exit 0
