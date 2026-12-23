#!/usr/bin/env bash
# Plasma desktop under Noctalia: remove Plasma's panels (Noctalia's taskbar replaces them) and clean
# the desktop right-click menu (no Plasma-widget items that mean nothing with Noctalia; no Plasma
# wallpaper dialog, which bypasses Noctalia's colour chain). Restarts plasmashell when it changes
# something. Backup of the Plasma layout file in ~/Backups/andalus-desktop-menu-<time>/.
# ANDALUS_PANELS=keep leaves the panels alone (scripts/apply-desktop-menu.sh uses that).
source "$(dirname "$0")/lib/common.sh"
NAME=plasma-org.kde.plasma.desktop-appletsrc
RC="$CFG/$NAME"
if [ ! -f "$RC" ]; then
  [ "$CHECK" = 1 ] && cannot "no $NAME yet (log into Plasma once)"
  echo "No $RC yet: log into Plasma once first." >&2; exit 1
fi
have kreadconfig6 || { [ "$CHECK" = 1 ] && cannot "kreadconfig6 missing"; exit 1; }

MENU=(_context=true _open_terminal=true _display_settings=true configure=true
      _wallpaper=false _run_command=false _lock_screen=false _logout=false "_add panel=false"
      "add widgets=false" "edit mode=false" "manage activities=false" remove=false
      "configure shortcuts=false" _sep1=true _sep2=true _sep3=true _sep4=true)

folders() { awk '/^\[Containments\]\[[0-9]+\]$/{id=$0; gsub(/[^0-9]/,"",id)} /^plugin=org.kde.plasma.folder$/{print id}' "$RC" | sort -u; }
panels() { awk '/^\[Containments\]\[[0-9]+\]$/{id=$0; gsub(/[^0-9]/,"",id)} /^plugin=org.kde.panel$/{print id}' "$RC" | sort -u; }

todo_menu=()
for id in $(folders); do
  for kv in "${MENU[@]}"; do
    k="${kv%%=*}"; v="${kv#*=}"
    got="$(kreadconfig6 --file "$NAME" --group Containments --group "$id" --group ActionPlugins --group 0 --group "RightButton;NoModifier" --key "$k")"
    [ "$got" = "$v" ] || { todo_menu+=("$id"); break; }
  done
done
todo_panels=()
# never a desktop without any panel: Plasma's go only where Noctalia's taskbar is there instead
if ! have noctalia && ! have noctalia-shell; then
  [ "$CHECK" = 1 ] || echo "  Noctalia is not installed: Plasma's panels stay"
  ANDALUS_PANELS=keep
fi
[ "${ANDALUS_PANELS:-}" = keep ] || mapfile -t todo_panels < <(panels)

if [ "$CHECK" = 1 ]; then
  for id in "${todo_menu[@]}"; do differ "desktop right-click menu of containment $id"; done
  for id in "${todo_panels[@]}"; do differ "remove Plasma panel (containment $id)"; done
  finish
fi

[ ${#todo_menu[@]} -gt 0 ] || [ ${#todo_panels[@]} -gt 0 ] || { echo "Desktop menu and panels: already done"; exit 0; }
backup "$RC"
live=0
if user_bus && systemctl --user is-active -q plasma-plasmashell 2>/dev/null; then
  live=1; systemctl --user stop plasma-plasmashell; sleep 1
fi
for id in "${todo_menu[@]}"; do
  for kv in "${MENU[@]}"; do
    kwriteconfig6 --file "$NAME" --group Containments --group "$id" --group ActionPlugins --group 0 --group "RightButton;NoModifier" --key "${kv%%=*}" "${kv#*=}"
  done
  echo "  desktop containment $id: menu cleaned"
done
if [ ${#todo_panels[@]} -gt 0 ]; then
  # drop each panel containment with all its nested groups (applets, their settings)
  python3 -I - "$RC" "${todo_panels[@]}" <<'PY'
import sys
rc, ids = sys.argv[1], sys.argv[2:]
heads = tuple(f"[Containments][{i}]" for i in ids)
out, drop = [], False
for line in open(rc, encoding="utf-8").read().splitlines(keepends=True):
    s = line.strip()
    if s.startswith("[") and s.endswith("]"):
        drop = s.startswith(heads)
    if not drop:
        out.append(line)
open(rc, "w", encoding="utf-8").write("".join(out))
PY
  if [ ${#todo_panels[@]} = 1 ]; then echo "  removed Plasma panel: ${todo_panels[*]}"; else echo "  removed Plasma panels: ${todo_panels[*]}"; fi
fi
[ $live = 0 ] || systemctl --user start plasma-plasmashell
backup_note
