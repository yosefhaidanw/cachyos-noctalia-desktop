#!/usr/bin/env bash
# Andalus (tweak desktop-refresh): "Refresh Desktop" in the Plasma desktop's right-click menu, and
# Andalus in its Edit Mode.
#
# Plasma 6's desktop has the action (F5 on the desktop) but leaves it out of its menu. Plasma takes
# a desktop package from ~/.local/share/plasma/plasmoids before the system one, so this keeps a
# copy of the installed org.kde.desktopcontainment there with "refresh" added to the menu.
# "Enter Edit Mode" opens Andalus's widgets screen, or Plasma's own mode when that is chosen: the
# copy loads AndalusEditMode.qml (desktop-edit-mode.qml beside this script) while the mode is on. It is a
# Loader of its own: should that file not load in some Plasma, the desktop is as before.
#   start  made fresh from the installed Plasma (at every login, before the desktop starts, so the
#          copy never lags behind an update); a Plasma whose menu line differs gets no copy (the
#          stock menu stays). Restarts the desktop when it is running and the copy changed.
#   stop   at logout: nothing. When the service was turned off (Undo): removes the copy and
#          restarts the desktop.
# A copy that this script did not make (no marker file) is never touched.
set -u
PKG=org.kde.desktopcontainment
UNIT=andalus-desktop-refresh.service
DST="${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/$PKG"
MARK="$DST/.andalus-desktop-refresh"
WANT='property var sharedActions: ["newMenu", "paste", "undo", "emptyTrash"]'
NEW='property var sharedActions: ["newMenu", "paste", "undo", "refresh", "emptyTrash"]'

# where the Edit Mode part goes: before the first of these lines in main.qml, once there
EDIT="$(dirname "${BASH_SOURCE[0]}")/desktop-edit-mode.qml"
EDIT_AT='        PlasmaCore.Action {
            id: configAction'
EDIT_NEW='        Loader { // Andalus
            id: andalusEditMode
            anchors.fill: parent
            z: 10
            active: Plasmoid.isContainment && Plasmoid.containment.corona.editMode
            source: "AndalusEditMode.qml"
            Connections {
                target: andalusEditMode.item
                function onLeave() { Plasmoid.containment.corona.editMode = false; }
            }
        }

'
live() { systemctl --user is-active -q plasma-plasmashell.service 2>/dev/null; }
# --no-block: the desktop is ordered after this service, waiting for it here would deadlock
restart() { live && systemctl --user --no-block restart plasma-plasmashell.service; }
ours() { [ -e "$MARK" ]; }
drop() { ours && rm -rf "$DST"; }

src=""
IFS=: read -ra dirs <<< "${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
for d in "${dirs[@]}"; do
  [ -f "$d/plasma/plasmoids/$PKG/contents/ui/FolderViewLayer.qml" ] && { src="$d/plasma/plasmoids/$PKG"; break; }
done

case "${1:-}" in
  start)
    if [ -e "$DST" ] && ! ours; then echo "desktop-refresh: $DST is not ours, left alone"; exit 0; fi
    if [ -z "$src" ] || ! grep -qF "$WANT" "$src/contents/ui/FolderViewLayer.qml"; then
      # no Plasma desktop, or a Plasma whose menu this does not know: the stock menu
      ours && { drop; restart; }
      echo "desktop-refresh: this Plasma's desktop menu is not known; left as it is"
      exit 0
    fi
    tmp="$DST.andalus-new"
    rm -rf "$tmp"
    mkdir -p "$(dirname "$DST")"
    cp -r "$src" "$tmp" || { rm -rf "$tmp"; exit 1; }
    chmod -R u+w "$tmp"
    q="$tmp/contents/ui/FolderViewLayer.qml"
    WANT="$WANT" NEW="$NEW" python3 -I -c 'import os,sys; p=sys.argv[1]; t=open(p,encoding="utf-8").read(); open(p,"w",encoding="utf-8").write(t.replace(os.environ["WANT"], os.environ["NEW"], 1))' "$q" || { rm -rf "$tmp"; exit 1; }
    if [ -f "$EDIT" ]; then
      EDIT_AT="$EDIT_AT" EDIT_NEW="$EDIT_NEW" python3 -I -c '
import os, shutil, sys
ui, part = sys.argv[1:]
p = ui + "/main.qml"
t = open(p, encoding="utf-8").read()
at = os.environ["EDIT_AT"]
if t.count(at) == 1 and "corona.editMode" in t:
    shutil.copyfile(part, ui + "/AndalusEditMode.qml")
    open(p, "w", encoding="utf-8").write(t.replace(at, os.environ["EDIT_NEW"] + at))
else:
    print("desktop-refresh: this Plasma has another Edit Mode; Andalus is not shown in it")
' "$tmp/contents/ui" "$EDIT" || { rm -rf "$tmp"; exit 1; }
    fi
    : > "$tmp/.andalus-desktop-refresh"
    if ours && diff -rq "$tmp" "$DST" >/dev/null 2>&1; then rm -rf "$tmp"; exit 0; fi
    drop
    mv "$tmp" "$DST"
    restart
    ;;
  stop)
    # logout stops the service too: keep the copy unless the service was turned off
    systemctl --user is-enabled -q "$UNIT" 2>/dev/null && exit 0
    ours && { drop; restart; }
    ;;
  *) echo "usage: desktop-refresh.sh start|stop" >&2; exit 2 ;;
esac
exit 0
