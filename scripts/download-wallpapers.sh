#!/usr/bin/env bash
# Rebuild ~/Pictures/Wallpapers/<Category>: dharmx/walls (12 categories) + D3Ext/aesthetic-wallpapers (MIT),
# minus the reviewed exclusions in wallpaper-exclude.txt, plus the reviewed, freely licensed extras in
# data/wallpapers/extra-sources.tsv (Andalus, Space, ...: Wikimedia Commons, ESA/ESO, NASA) with CREDITS.txt.
# Keeps landscape images >= 1920 px wide, removes duplicates. ~1.3 GB download, ~1.2 GB kept.
# Done by data/tasks/wallpapers.sh (only what is missing is downloaded; --dry-run / --check).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/wallpapers.sh" "$@"
