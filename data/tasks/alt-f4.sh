#!/usr/bin/env bash
# Alt+F4 like Windows: it closes the active window; with the desktop in front it opens the power menu
# (shut down, restart, log out): Noctalia's when it runs, else Plasma's.
#  - a KWin script (~/.local/share/kwin/scripts/andalus-altf4) and a one-shot user unit that opens the menu
#  - Alt+F4 moves from KWin's "Window Close" to the script, only once KWin has loaded it, so Alt+F4
#    never stops working. Needs the Plasma session.
# --undo gives the key back, turns the script off and moves both files into ~/Backups.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
ID=andalus-altf4
ACTION="Andalus Close Window or Power Menu"
SCRIPT="$DATA_HOME/kwin/scripts/$ID"
UNIT="$CFG/systemd/user/andalus-power-menu.service"
RC="$CFG/kglobalshortcutsrc"

kwin() { qdbus6 org.kde.KWin "$@"; }
loaded() { [ "$(kwin /Scripting org.kde.kwin.Scripting.isScriptLoaded "$ID" 2>/dev/null)" = true ]; }
# keys_of <action>: its active keys in kglobalshortcutsrc
keys_of() { kreadconfig6 --file "$RC" --group kwin --key "$1" --default "" | sed 's/,.*//; s/^none$//'; }

# move_key <from action> <its name> <to action> <its name> [forget]: Alt+F4 only; other keys stay.
# "forget" also takes the first action out of KDE's list (its script is off).
move_key() {
  python3 -I - "$@" <<'PY'
import dbus, sys
src, src_name, dst, dst_name = sys.argv[1:5]
F4 = 0x08000000 | 0x01000033
ka = dbus.Interface(dbus.SessionBus().get_object("org.kde.kglobalaccel", "/kglobalaccel"), "org.kde.KGlobalAccel")
aid = lambda a, n: dbus.Array(["kwin", a, "KWin", n], signature="s")
def put(i, keys):
    ka.setForeignShortcutKeys(i, dbus.Array([dbus.Struct((dbus.Array([k, 0, 0, 0], signature="i"),)) for k in keys], signature="(ai)"))
a, b = aid(src, src_name), aid(dst, dst_name)
put(a, [int(k) for k in ka.shortcut(a) if int(k) and int(k) != F4])
if "forget" in sys.argv[5:]:
    ka.unregister("kwin", src)
have = [int(k) for k in ka.shortcut(b) if int(k)]
if F4 not in have:
    put(b, have + [F4])
sys.exit(0 if F4 in [int(k) for k in ka.shortcut(b)] else 1)
PY
}

need_session() {
  user_bus && kwin /KWin >/dev/null 2>&1 || { echo "alt-f4: needs the Plasma session; log in and run again" >&2; exit 1; }
  python3 -I -c 'import dbus' 2>/dev/null || { echo "alt-f4: python-dbus is missing (sudo pacman -S python-dbus)" >&2; exit 1; }
}

if [ "$UNDO" = 1 ]; then
  need_session
  kwriteconfig6 --file kwinrc --group Plugins --key "${ID}Enabled" --type bool false
  kwin /Scripting org.kde.kwin.Scripting.unloadScript "$ID" >/dev/null 2>&1 || true
  move_key "$ACTION" "$ACTION" "Window Close" "Close Window" forget
  for _ in $(seq 20); do case "$(keys_of "Window Close")" in *Alt+F4*) break ;; esac; sleep 0.2; done
  old="$HOME/Backups/andalus-$TASK-undo-$(date +%Y%m%d-%H%M%S)"
  mkdir -p "$old"
  [ ! -d "$SCRIPT" ] || mv "$SCRIPT" "$old/"
  [ ! -f "$UNIT" ] || mv "$UNIT" "$old/"
  systemctl --user daemon-reload || true
  echo "alt-f4: Alt+F4 is KWin's own Close Window again (the script is in ${old/#$HOME/\~})"
  exit 0
fi

have kreadconfig6 && have qdbus6 || { [ "$CHECK" = 1 ] && cannot "KDE's tools are missing"; echo "alt-f4: KDE's tools are missing" >&2; exit 1; }
[ "$CHECK" = 1 ] || need_session
for f in metadata.json contents/code/main.js; do sync_file "$TASKS_DIR/files/$ID/$f" "$SCRIPT/$f"; done
NEW=$CHANGED
sync_file "$TASKS_DIR/files/andalus-power-menu.service" "$UNIT"
if [ "$CHECK" = 1 ]; then
  [ "$(kreadconfig6 --file kwinrc --group Plugins --key "${ID}Enabled" --default false)" = true ] || differ "KWin script $ID: on"
  case "$(keys_of "$ACTION")" in *Alt+F4*) ;; *) differ "Alt+F4 -> $ACTION" ;; esac
  finish
fi
systemctl --user daemon-reload
kwriteconfig6 --file kwinrc --group Plugins --key "${ID}Enabled" --type bool true
if [ "$NEW" = 1 ] && loaded; then kwin /Scripting org.kde.kwin.Scripting.unloadScript "$ID" >/dev/null || true; fi
kwin /KWin org.kde.KWin.reconfigure >/dev/null
for _ in $(seq 25); do loaded && break; sleep 0.2; done
loaded || { echo "alt-f4: KWin did not load the script; Alt+F4 stays as it was" >&2; exit 1; }
sleep 0.3   # the script registers its action as it starts
move_key "Window Close" "Close Window" "$ACTION" "Close Window or Open the Power Menu" || { echo "alt-f4: Alt+F4 could not be moved" >&2; exit 1; }
# KDE writes its key file a moment later: wait, so a check right after this sees it
for _ in $(seq 20); do case "$(keys_of "$ACTION")" in *Alt+F4*) break ;; esac; sleep 0.2; done
backup_note
echo "alt-f4: Alt+F4 closes the window, and opens the power menu on the desktop"
