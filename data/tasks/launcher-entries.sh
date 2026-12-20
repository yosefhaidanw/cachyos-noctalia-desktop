#!/usr/bin/env bash
# Hide launcher noise (developer tools, test apps, duplicates, terminal-only tools: the list in
# packages/hidden-launcher-entries.txt) with local NoDisplay copies in ~/.local/share/applications.
# Nothing is uninstalled; entries of apps that are not installed are skipped, and an existing local
# copy is never overwritten. To show one again: delete ~/.local/share/applications/<name>.desktop.
source "$(dirname "$0")/lib/common.sh"
LIST="$F/packages/hidden-launcher-entries.txt"
[ -f "$LIST" ] || { echo "missing $LIST" >&2; exit 2; }
[ "$CHECK" = 1 ] || mkdir -p "$APPS"
n=0
for a in $(sed 's/#.*//' "$LIST"); do
  src="/usr/share/applications/$a.desktop"
  [ -f "$src" ] || continue          # not installed
  [ -f "$APPS/$a.desktop" ] && continue
  if [ "$CHECK" = 1 ]; then differ "hide $a"; continue; fi
  cp "$src" "$APPS/$a.desktop"
  sed -i '0,/^\[Desktop Entry\]/s//[Desktop Entry]\nNoDisplay=true/' "$APPS/$a.desktop"
  echo "  hidden: $a"; n=$((n + 1))
done
[ "$CHECK" = 1 ] || { [ $n = 0 ] && echo "Launcher entries: nothing to hide"; [ $n = 0 ] || refresh_menus; }
finish
