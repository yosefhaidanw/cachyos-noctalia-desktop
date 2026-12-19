#!/usr/bin/env bash
# Hide noise from the launcher (dev tools, test apps, duplicates, terminal-only tools) by writing
# local NoDisplay copies. Nothing is uninstalled. To unhide: delete ~/.local/share/applications/<name>.desktop
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
dst="$HOME/.local/share/applications"; mkdir -p "$dst"
for a in $(cat "$here/packages/hidden-launcher-entries.txt"); do
  src="/usr/share/applications/$a.desktop"
  [ -f "$src" ] || { echo "skip (not installed): $a"; continue; }
  [ -f "$dst/$a.desktop" ] && { echo "exists: $a"; continue; }
  cp "$src" "$dst/$a.desktop"
  sed -i '0,/^\[Desktop Entry\]/s//[Desktop Entry]\nNoDisplay=true/' "$dst/$a.desktop"
  echo "hidden: $a"
done
update-desktop-database "$dst" 2>/dev/null || true
kbuildsycoca6 >/dev/null 2>&1 || true
