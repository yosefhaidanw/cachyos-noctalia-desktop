#!/usr/bin/env bash
# Clean the desktop right-click menu (Plasma folder view): hide Plasma-widget items that are
# meaningless with Noctalia, and hide Plasma's wallpaper dialog (it bypasses Noctalia's color chain).
# Restarts plasmashell. Done by data/tasks/desktop-menu.sh; here the Plasma panels are kept
# (Andalus Center's task also removes them, as docs/01 E1 does by hand).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
ANDALUS_PANELS=keep ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/desktop-menu.sh" "$@"
