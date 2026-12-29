#!/usr/bin/env bash
# Plasma desktop under Noctalia: remove Plasma's panels (Noctalia's taskbar replaces them) and clean
# the desktop right-click menu (no Plasma-widget items that mean nothing with Noctalia; no Plasma
# wallpaper dialog, which bypasses Noctalia's colour chain). Restarts plasmashell when it changes
# something. Backup of the Plasma layout file in ~/Backups/andalus-desktop-menu-<time>/.
# ANDALUS_PANELS=keep leaves the panels alone (scripts/apply-desktop-menu.sh uses that).
# --undo: the panels as they were, with their widgets, and the menu's own lines (lib/plasma-panels.py).
# Without a record (set up by an older Andalus) the panel comes from the first copy in ~/Backups that
# has one, else it is KDE's standard panel. A panel the person made since stays, and none is added to it.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
NAME=plasma-org.kde.plasma.desktop-appletsrc
RC="$CFG/$NAME"
if [ ! -f "$RC" ]; then
  [ "$CHECK" = 1 ] && cannot "no $NAME yet (log into Plasma once)"
  echo "No $RC yet: log into Plasma once first." >&2; exit 1
fi
records "copy|$RC" "copy|$CFG/plasmashellrc"
have kreadconfig6 || { [ "$CHECK" = 1 ] && cannot "kreadconfig6 missing"; exit 1; }

MENU=(_context=true _open_terminal=true _display_settings=true configure=true
      _wallpaper=false _run_command=false _lock_screen=false _logout=false "_add panel=false"
      "add widgets=false" "edit mode=false" "manage activities=false" remove=false
      "configure shortcuts=false" _sep1=true _sep2=true _sep3=true _sep4=true)

folders() { awk '/^\[Containments\]\[[0-9]+\]$/{id=$0; gsub(/[^0-9]/,"",id)} /^plugin=org.kde.plasma.folder$/{print id}' "$RC" | sort -u; }
panels() { awk '/^\[Containments\]\[[0-9]+\]$/{id=$0; gsub(/[^0-9]/,"",id)} /^plugin=org.kde.panel$/{print id}' "$RC" | sort -u; }

plasma_stop() {
  live=0
  if user_bus && systemctl --user is-active -q plasma-plasmashell 2>/dev/null; then live=1; systemctl --user stop plasma-plasmashell; sleep 1; fi
}
if [ "$UNDO" = 1 ]; then
  echo "Plasma's panel and desktop menu: back to before"
  PP="$TASKS_DIR/lib/plasma-panels.py"
  how="" was="" views="" menu="[]"
  if [ "$RECORDED" = applied ]; then
    was="$(record_py file "$RC")"; views="$(record_py file "$CFG/plasmashellrc")"; menu="$(record_py keys "$RC")"
  else
    # the menu lines this task writes (Plasma has none of its own)
    menu="$(for id in $(folders); do printf '%s\n' "${MENU[@]/#/[Containments][$id][ActionPlugins][0][RightButton;NoModifier]|}"; done | python3 -I -c '
import json, sys
print(json.dumps([[l.split("|")[0], *l.split("|", 1)[1].split("=")[:1], None, l.split("=", 1)[1]] for l in sys.stdin.read().splitlines()]))')"
    for b in "$HOME"/Backups/andalus-desktop-menu-2*/"${CFG#"$HOME"/}/$NAME"; do   # (oldest first)
      if python3 -I "$PP" has "$b"; then was="$b"; how=backup; break; fi
    done
  fi
  python3 -I "$PP" has "$RC" && had=1 || had=0
  backup "$RC"; backup "$CFG/plasmashellrc"
  plasma_stop
  # Plasma comes back whatever happens
  [ $live = 0 ] || trap 'systemctl --user start plasma-plasmashell' EXIT
  said="$(python3 -I "$PP" restore "${was:-/dev/null}" "$RC" "$views" "$CFG/plasmashellrc" "$menu")"
  if [ $live = 1 ]; then trap - EXIT; systemctl --user start plasma-plasmashell; fi
  while read -r w x; do
    case "$w" in
      panels) echo "  panels back: $x"; [ -z "$how" ] || tell undo_panel_copy "${was/#$HOME/\~}" ;;
      own) tell undo_panel_own ;;
      changed) tell undo_changed "$x (${RC/#$HOME/\~})" ;;
    esac
  done <<< "$said"
  if [ "$RECORDED" = legacy ] && [ $had = 0 ] && [ -z "$how" ]; then
    # nothing is known about the earlier panel: KDE's standard one, made by Plasma itself
    ok=0
    if [ $live = 1 ]; then
      for _ in $(seq 40); do
        qdbus6 org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript 'if (panels().length == 0) loadTemplate("org.kde.plasma.desktop.defaultPanel"); print(panels().length)' 2>/dev/null | grep -q '^[1-9]' && { ok=1; break; }
        sleep 0.5
      done
    fi
    [ $ok = 1 ] || { echo "desktop-menu: Plasma does not answer: log in to Plasma and undo again" >&2; exit 1; }
    tell undo_panel_standard
  fi
  backup_note
  undone
fi

# menu_of <id>: the menu lines as the file has them, key=value (one read instead of a program per
# line; where it does not find them all, KDE's own reader below has the last word)
menu_of() { awk -v want="[Containments][$1][ActionPlugins][0][RightButton;NoModifier]" '/^\[/{on=($0==want); next} on' "$RC"; }
todo_menu=()
for id in $(folders); do
  in_file="$(menu_of "$id")"; all=1
  for kv in "${MENU[@]}"; do case $'\n'"$in_file"$'\n' in *$'\n'"$kv"$'\n'*) ;; *) all=0; break ;; esac; done
  [ $all = 0 ] || continue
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
plasma_stop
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
