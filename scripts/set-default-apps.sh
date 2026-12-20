#!/usr/bin/env bash
# One app per role. Run as the desktop user. The MIME lists live in data/tasks/default-apps.sh.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
ANDALUS_FILES="$here" ANDALUS_DATA="$here/data" exec bash "$here/data/tasks/default-apps.sh" "$@"
