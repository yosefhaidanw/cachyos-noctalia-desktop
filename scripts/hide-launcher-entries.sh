#!/usr/bin/env bash
# Hide noise from the launcher (dev tools, test apps, duplicates, terminal-only tools) by writing
# local NoDisplay copies. Nothing is uninstalled. To unhide: delete ~/.local/share/applications/<name>.desktop
# The list is packages/hidden-launcher-entries.txt; done by data/tasks/launcher-entries.sh.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/launcher-entries.sh" "$@"
