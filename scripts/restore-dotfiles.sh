#!/usr/bin/env bash
# Copy the portable dotfiles into $HOME (with a timestamped backup in ~/Backups of anything replaced),
# write $HOME for @HOME@ in them, then enable the Noctalia user service.
# Hardware-specific reference files (kwinoutputconfig.json, plasma-org.kde.plasma.desktop-appletsrc,
# kglobalshortcutsrc, kdeglobals, kwinrc, noctalia settings.toml) are NOT copied: the apply-*.sh/py
# scripts set those key by key.
# The work is done by the Andalus desktop tasks (data/tasks/: dotfiles, noctalia, mangohud-config),
# which Andalus Center also runs from its installed copy. Each has --check (read-only).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
export ANDALUS_FILES="$here" ANDALUS_DATA="$here/data"
bash "$here/data/tasks/dotfiles.sh"
bash "$here/data/tasks/noctalia.sh"
bash "$here/data/tasks/mangohud-config.sh"
echo "Done. Start Noctalia now with: systemctl --user restart noctalia"
