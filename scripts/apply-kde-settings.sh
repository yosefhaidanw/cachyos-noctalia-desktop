#!/usr/bin/env bash
# Apply the reference KDE/KWin/Klassy/Darkly settings key by key (hardware-independent), plus the
# matching GTK gsettings. Run as the desktop user inside the Plasma Wayland session. Safe to re-run.
# The key list lives in data/tasks/kde-settings.sh (also run by Andalus Studio; --check = read-only).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/kde-settings.sh" "$@"
