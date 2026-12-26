#!/usr/bin/env bash
# Windows-style global shortcuts: Win+E files, Win+S search, Win+A control center, Win+V clipboard,
# Win+X power menu, Win+D minimise all, Win+arrows tiling, Win+Tab overview, Ctrl+Shift+Esc Mission
# Center, Print / Win+Shift+S screenshots, Alt+Space / Win+R KRunner, Win+Space and Alt+Shift keyboard layout,
# Win+Alt+W / L / B Andalus Studio (wallpapers, layouts, taskbars).
# The table is scripts/apply-shortcuts.py (applied through KDE's kglobalaccel D-Bus API, so it needs
# the Plasma session and python-dbus). The check reads ~/.config/kglobalshortcutsrc.
# Run after noctalia.sh and andalus-desktop.sh: their launchers must exist.
# --undo gives every action the keys it had (lib: `apply-shortcuts.py undo`); keys the person chose
# since stay. Without a record (set up by an older Andalus): KDE's standard keys.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
PY="$F/scripts/apply-shortcuts.py"
[ -f "$PY" ] || { echo "missing $PY" >&2; exit 2; }
have python3 || { [ "$CHECK" = 1 ] && cannot "python3 is missing"; echo "python3 is missing" >&2; exit 1; }

RC="$CFG/kglobalshortcutsrc"
session() { user_bus && [ -n "${DBUS_SESSION_BUS_ADDRESS:-}${XDG_RUNTIME_DIR:-}" ] && python3 -I -c 'import dbus' 2>/dev/null; }
if [ "$UNDO" = 1 ]; then
  session || { echo "shortcuts: needs the Plasma session and python-dbus; log in and undo again" >&2; exit 1; }
  records "copy|$RC"
  echo "Shortcuts: back to before"
  if [ "$RECORDED" = applied ]; then
    record_py keys "$RC" | python3 -I "$PY" undo "$RECORDS/codes.json" | while read -r a; do tell undo_changed "$a"; done
  else
    python3 -I "$PY" standard; tell undo_shortcuts_standard
  fi
  undone
fi
records "copy|$RC"
if [ "$CHECK" = 1 ]; then
  python3 -I - "$PY" "$CFG/kglobalshortcutsrc" "$DATA_HOME" "${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" <<'PY'
import os, sys, re
sys.dont_write_bytecode = True
src, rc, data_home, data_dirs = sys.argv[1:5]

def launcher_default(comp):
    """The keys a launcher brings itself (X-KDE-Shortcuts in its .desktop file, the first one in
    XDG order). KDE keeps such a launcher's key out of kglobalshortcutsrc while it is unchanged:
    a missing entry there means "the launcher's own keys", not "no key"."""
    for d in [data_home] + [x for x in data_dirs.split(":") if x]:
        path = os.path.join(d, "applications", comp)
        if not os.path.isfile(path):
            continue
        entry = False
        try:
            text = open(path, encoding="utf-8").read().splitlines()
        except OSError:
            return None
        for l in text:
            l = l.strip()
            if l.startswith("["):
                entry = l == "[Desktop Entry]"
            elif entry and l.startswith("X-KDE-Shortcuts="):
                return [k.strip() for k in l.split("=", 1)[1].split(",") if k.strip()]
        return None
    return None

# the table of apply-shortcuts.py (it imports dbus only when it applies)
import importlib.util
spec = importlib.util.spec_from_file_location("apply_shortcuts", src)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
groups, cur = {}, None
try:
    lines = open(rc, encoding="utf-8").read().splitlines()
except FileNotFoundError:
    lines = []
for l in lines:
    m = re.fullmatch(r"\[(.*)\]", l.strip())
    if m:
        cur = groups.setdefault(m.group(1), {})
    elif cur is not None and "=" in l:
        k, v = l.split("=", 1)
        cur[k] = v
table = mod.effective(groups)
need = 0
for comp, action, friendly, keys in table:
    # desktop-file components live in [services][<file>] with only the active keys;
    # the others in [<component>] as "active,default,friendly name"
    if comp.endswith(".desktop"):
        v = groups.get("services][" + comp, {}).get(action)
        active = v
        if v is None and action == "_launch":
            d = launcher_default(comp)
            if d is not None:
                active = "\\t".join(d)
    else:
        v = groups.get(comp, {}).get(action)
        active = None if v is None else v.split(",")[0]
    have = [] if active in (None, "", "none") else active.split("\\t")
    if sorted(have) != sorted(keys):
        print(f"  would change: {comp} / {action}: {', '.join(have) or 'none'} -> {', '.join(keys) or 'none'}", file=sys.stderr)
        need += 1
# keys this table gives out that another action still holds (KDE would fire only one of them)
for comp, action, _c, _f, keep, clash in mod.conflicts(mod.read_rc(rc), table):
    print(f"  would free: {comp} / {action}: {', '.join(clash)} (also used by Andalus)", file=sys.stderr)
    need += 1
print(f"shortcuts: {need} change(s) needed" if need else "shortcuts: up to date", file=sys.stderr)
sys.exit(1 if need else 0)
PY
  exit $?
fi

user_bus && [ -n "${DBUS_SESSION_BUS_ADDRESS:-}${XDG_RUNTIME_DIR:-}" ] || { echo "shortcuts: needs the Plasma session (D-Bus); log in and run again" >&2; exit 1; }
python3 -I -c 'import dbus' 2>/dev/null || { echo "shortcuts: python-dbus is missing (sudo pacman -S python-dbus)" >&2; exit 1; }
kbuildsycoca6 >/dev/null 2>&1 || true   # the launchers must be known to KDE first
# the keys of every action as KDE has them, before the first change (undo gives them back)
[ "$RECORDED" != applied ] || [ -s "$RECORDS/codes.json" ] || { python3 -I "$PY" codes > "$RECORDS/codes.new" && mv "$RECORDS/codes.new" "$RECORDS/codes.json"; } || true
python3 -I "$PY" || exit $?
# Andalus Studio's three shortcuts: make sure KDE runs the installed launchers (an update can leave
# them pointing at a removed copy until the next login)
if command -v andalus-desktop >/dev/null 2>&1; then andalus-desktop shortcuts repair || true; fi
# KDE writes its key file a moment later: the record of what this task changed reads that file
for _ in $(seq 25); do sleep 0.2; ANDALUS_TASK_FIRST= bash "$0" --check 2>/dev/null && break; done || true
