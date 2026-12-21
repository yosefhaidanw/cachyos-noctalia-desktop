# Shared helpers for the Andalus desktop tasks (sourced by data/tasks/*.sh; not a task itself).
#
# A task runs as the desktop user (never root), from the repository or from the read-only copy in
# /usr/share/andalus. The engine gives it:
#   ANDALUS_FILES  data root with dotfiles/, icons/, system/, scripts/, packages/ (repo root / /usr/share/andalus)
#   ANDALUS_DATA   the data dir with catalog/, tweaks/, tasks/, wallpapers/ (repo data/ / /usr/share/andalus)
# Modes:
#   (none)      apply; idempotent; files it replaces are backed up to ~/Backups/andalus-<task>-<time>/
#   --check     read-only: exit 0 = this machine already matches, 1 = the task would change something,
#               2 = cannot tell. The differences go to stderr.
#   --dry-run   (tasks that download) say what would be done, change nothing
#   --undo      (tasks that set TASK_CAN_UNDO=1 before sourcing this) put back what the task changed
set -euo pipefail
shopt -s nullglob

TASK="$(basename "$0" .sh)"
TASKS_DIR="$(cd "$(dirname "$0")" && pwd)"
if [ -z "${ANDALUS_FILES:-}" ]; then
  # run by hand: repo checkout (data/tasks -> repo root) or the installed copy (tasks -> /usr/share/andalus)
  if [ -d "$TASKS_DIR/../../dotfiles" ]; then ANDALUS_FILES="$(cd "$TASKS_DIR/../.." && pwd)"
  else ANDALUS_FILES="$(cd "$TASKS_DIR/.." && pwd)"; fi
fi
: "${ANDALUS_DATA:=$(cd "$TASKS_DIR/.." && pwd)}"
F="$ANDALUS_FILES"; D="$ANDALUS_DATA"
export ANDALUS_FILES ANDALUS_DATA

CHECK=0; DRY=0; UNDO=0
case "${1:-}" in
  --check) CHECK=1 ;;
  --dry-run) DRY=1 ;;
  --undo) [ "${TASK_CAN_UNDO:-0}" = 1 ] || { echo "$TASK: no --undo" >&2; exit 2; }; UNDO=1 ;;
  "") ;;
  *) echo "usage: $TASK.sh [--check|--dry-run${TASK_CAN_UNDO:+|--undo}]" >&2; exit 2 ;;
esac
[ "$(id -u)" -ne 0 ] || { echo "$TASK: run as the desktop user, not root" >&2; exit 2; }
[ -n "${HOME:-}" ] && [ -d "$HOME" ] || { echo "$TASK: HOME is not set" >&2; exit 2; }

CFG="${XDG_CONFIG_HOME:-$HOME/.config}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA_HOME/applications"

DIFFS=0
# differ <what>: record one difference (check mode)
differ() { echo "  would change: $*" >&2; DIFFS=$((DIFFS + 1)); }
# cannot <why>: check mode cannot tell
cannot() { echo "  cannot tell: $*" >&2; exit 2; }
# plural <n> <singular> <plural>: "1 change", "3 changes"
plural() { if [ "$1" = 1 ]; then echo "$1 $2"; else echo "$1 $3"; fi; }
# end of a task: in check mode exit 0/1 by the recorded differences
finish() {
  if [ "$CHECK" = 1 ]; then
    [ "$DIFFS" = 0 ] && { echo "$TASK: up to date" >&2; exit 0; }
    echo "$TASK: $(plural "$DIFFS" change changes) needed" >&2; exit 1
  fi
  exit 0
}
have() { command -v "$1" >/dev/null 2>&1; }

_BK=""
# backup <absolute path>: copy it into this run's backup folder (path kept relative to $HOME)
backup() {
  [ -e "$1" ] || [ -L "$1" ] || return 0
  [ -n "$_BK" ] || _BK="$HOME/Backups/andalus-$TASK-$(date +%Y%m%d-%H%M%S)"
  local rel="${1#"$HOME"/}"
  mkdir -p "$_BK/$(dirname "$rel")"
  cp -a "$1" "$_BK/$rel"
}
backup_note() { [ -z "$_BK" ] || echo "  backup: $_BK"; }

# render <source>: a text dotfile as it should be in this home (the reference home -> $HOME)
render() { sed "s|/home/akrab|$HOME|g" "$1"; }

# sync_file <source> <dest> [mode] [render]: dest = source (rendered when the 4th arg is "render").
# Check mode records a difference; apply mode backs up and replaces (and sets CHANGED=1).
CHANGED=0
sync_file() {
  local src="$1" dst="$2" mode="${3:-644}" how="${4:-}"
  [ -f "$src" ] || { echo "$TASK: missing source $src" >&2; exit 2; }
  if [ "$how" = render ]; then cmp -s <(render "$src") "$dst" && return 0
  else cmp -s "$src" "$dst" && return 0; fi
  if [ "$CHECK" = 1 ]; then differ "${dst/#$HOME/\~}"; return 0; fi
  backup "$dst"
  mkdir -p "$(dirname "$dst")"
  if [ "$how" = render ]; then render "$src" > "$dst.andalus-new" && chmod "$mode" "$dst.andalus-new" && mv -f "$dst.andalus-new" "$dst"
  else install -m"$mode" "$src" "$dst"; fi
  echo "  ${dst/#$HOME/\~}"
  CHANGED=1
}

# Systemd user units: enabled = the [Install] WantedBy symlinks exist (what `systemctl --user enable` makes).
user_bus() { systemctl --user show-environment >/dev/null 2>&1; }
unit_targets() { sed -n 's/^WantedBy=//p' "$1" | tr ' ' '\n' | sed '/^$/d'; }
unit_enabled() {  # unit_enabled <unit file in ~/.config/systemd/user>
  local u t ok=0; u="$(basename "$1")"
  for t in $(unit_targets "$1"); do [ -L "$CFG/systemd/user/$t.wants/$u" ] || ok=1; done
  return $ok
}
enable_unit() {  # enable_unit <unit file>; works without a session bus too (fresh account, tests)
  local u t; u="$(basename "$1")"
  if user_bus; then systemctl --user daemon-reload; systemctl --user enable "$u" >/dev/null 2>&1 && return 0; fi
  for t in $(unit_targets "$1"); do mkdir -p "$CFG/systemd/user/$t.wants"; ln -sfn "$1" "$CFG/systemd/user/$t.wants/$u"; done
}

# Default apps (~/.config/mimeapps.list). On KDE Plasma 6, `xdg-mime default` takes its KDE branch,
# which calls `qtpaths` ("qtpaths: command not found" on a fresh install without it); the generic
# branch writes the same file ([Default Applications], which KDE reads too), so writes go that way.
# Queries stay as they are: on Plasma 6 they already use the generic lookup, and they must still see
# the desktop's own list (/usr/share/applications/kde-mimeapps.list through XDG_CURRENT_DESKTOP).
mime_query() { xdg-mime query default "$1" 2>/dev/null || true; }     # mime_query <type>: the default app or ""
mime_default() {  # mime_default <app.desktop> <type>...
  local app="$1" m; shift
  mkdir -p "$CFG"   # xdg-mime does not create it (a brand-new account)
  for m in "$@"; do env -u KDE_SESSION_VERSION -u KDE_FULL_SESSION XDG_CURRENT_DESKTOP=X-Generic xdg-mime default "$app" "$m"; done
}

refresh_menus() {
  update-desktop-database "$APPS" 2>/dev/null || true
  kbuildsycoca6 >/dev/null 2>&1 || true
}
