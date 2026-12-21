#!/usr/bin/env bash
# Colours from the wallpaper (KDE Material You Colors, docs/14 §4.4): its colour schemes exist once
# the program has run in this session. This starts it when its MaterialYouDark scheme is still
# missing and waits (up to 20 s) for the scheme file; the look option then applies the scheme with
# plasma-apply-colorscheme (journalled, so Undo puts the old colours back). Its config file and
# autostart entry are typed actions of the same option.
source "$(dirname "$0")/lib/common.sh"
scheme="$DATA_HOME/color-schemes/MaterialYouDark.colors"
if [ -f "$scheme" ]; then [ "$CHECK" = 1 ] || echo "Material You colours: ready"; finish; fi
if [ "$CHECK" = 1 ]; then differ "generate the Material You colour schemes (kde-material-you-colors)"; finish; fi
have kde-material-you-colors || { echo "kde-material-you-colors is not installed (catalog app KDE Material You Colors, AUR)" >&2; exit 1; }
user_bus || { echo "no session bus: the colours are generated at the next login (autostart)"; exit 0; }
pgrep -f kde-material-you-colors >/dev/null 2>&1 || setsid -f kde-material-you-colors >/dev/null 2>&1 < /dev/null
for _ in $(seq 40); do [ -f "$scheme" ] && break; sleep 0.5; done
[ -f "$scheme" ] && { echo "Material You colours: generated"; exit 0; }
echo "Material You colours: not generated yet (they follow at the next login)"; exit 0
