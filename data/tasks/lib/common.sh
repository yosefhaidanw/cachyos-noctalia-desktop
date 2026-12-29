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
#   --record    (tasks that call `records`) only remember what is there now: the engine asks for it
#               before the first change of a run, so that Undo knows the desktop from before all of it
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

CHECK=0; DRY=0; UNDO=0; RECORD=0
case "${1:-}" in
  --check) CHECK=1 ;;
  --dry-run) DRY=1 ;;
  --undo) [ "${TASK_CAN_UNDO:-0}" = 1 ] || { echo "$TASK: no --undo" >&2; exit 2; }; UNDO=1 ;;
  --record) RECORD=1 ;;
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
  [ "$RECORD" = 0 ] || exit 0
  if [ "$CHECK" = 1 ]; then
    [ "$DIFFS" = 0 ] && { echo "$TASK: up to date" >&2; exit 0; }
    echo "$TASK: $(plural "$DIFFS" change changes) needed" >&2; exit 1
  fi
  exit 0
}
have() { command -v "$1" >/dev/null 2>&1; }

# records "<kind>|<path>"...: what this task may change (kinds: lib/record.py). Call it before the
# first change. Applying: the state from before is kept, once, until the undo. --record: only that,
# and the task ends. --undo: everything goes back; the task then does what is not a file (services)
# and ends with `undone`. RECORDED tells whether there is a record from before: "legacy" = an
# Andalus without records set this up, so what was there before is not known.
RECORDS="${XDG_STATE_HOME:-$HOME/.local/state}/andalus/undo/$TASK"
RECORDED=""
record_py() { python3 -I "$TASKS_DIR/lib/record.py" "$1" "$RECORDS" "${@:2}"; }
tell() { local IFS=$'\t'; echo "@andalus $*"; }   # tell <key> <args...>: said by the engine in the person's language (apply.rs, task_said)
records() {
  [ "$CHECK" = 0 ] && [ "$DRY" = 0 ] || return 0
  if ! have python3; then [ "$RECORD" = 0 ] || exit 0; [ "$UNDO" = 0 ] || { echo "$TASK: python3 is missing" >&2; exit 1; }; return 0; fi
  # the engine knows whether a run in effect did this before; by hand, the marker of a past run tells
  local first="${ANDALUS_TASK_FIRST:-}"
  if [ -z "$first" ]; then first=1; [ ! -e "${XDG_STATE_HOME:-$HOME/.local/state}/andalus/tasks/$TASK.sh.done" ] || first=0; fi
  if [ "$RECORD" = 1 ]; then record_py begin "$first" "$@"; exit 0; fi
  if [ "$UNDO" = 1 ]; then
    RECORDED="$(record_py state)"
    [ "$RECORDED" != none ] || RECORDED=legacy
    [ "$RECORDED" != applied ] || record_py undo
    return 0
  fi
  record_py start "$first" "$@"
  RECORDED="$(record_py state)"
  trap 'record_py end || true' EXIT
}
was_there() { record_py was "$1"; }   # was_there <path of a record>: it was there before the first apply
undone() { record_py forget; exit 0; }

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

# backup_remember <file>: this run's backup folder is noted there, for backup_forget after the undo.
backup_remember() { [ -z "$_BK" ] || { mkdir -p "$(dirname "$1")"; printf '%s\n' "$_BK" >> "$1"; }; }
# backup_forget <file>: of the folders noted there (this task's own, nothing else in ~/Backups), every
# copy that is again what the home has goes, and what is empty then. A copy that differs stays.
backup_forget() {
  [ -f "$1" ] || return 0
  local b f
  while IFS= read -r b; do
    [[ "$b" == "$HOME/Backups/andalus-$TASK-"* && "$b" != *..* && -d "$b" && ! -L "$b" ]] || continue
    while IFS= read -r -d '' f; do
      ! diff -qB "$f" "$HOME/${f#"$b"/}" >/dev/null 2>&1 || rm -f "$f"
    done < <(find "$b" -type f -print0)
    find "$b" -depth -type d -empty -delete
  done < "$1"
  rm -f "$1"
}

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

# autostart_off <file>: the entry is there and switched off (Hidden=true, as KDE and Andalus write it)
autostart_off() { [ -f "$1" ] && sed -n '/^\[Desktop Entry\]/,/^\[Desktop Action/p' "$1" | grep -qiE '^Hidden *= *(true|1|yes|on) *\r?$'; }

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

disable_unit() {  # disable_unit <unit file or name>: stop it and take its start with the session away
  local u l; u="$(basename "$1")"
  # what runs inside the unit (this very program, when it was started from there) would end with it
  if user_bus; then
    if grep -q "/$u\(/\|$\)" /proc/self/cgroup 2>/dev/null; then
      systemctl --user disable "$u" >/dev/null 2>&1 || true; tell undo_next_login "$u"
    else systemctl --user disable --now "$u" >/dev/null 2>&1 || true; fi
  fi
  for l in "$CFG"/systemd/user/*.wants/"$u"; do rm -f "$l"; done
}

refresh_menus() {
  update-desktop-database "$APPS" 2>/dev/null || true
  kbuildsycoca6 >/dev/null 2>&1 || true
}
